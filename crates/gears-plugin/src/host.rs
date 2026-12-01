//! The plugin's view of SolidCraft, so the logic can be tested without a host.

use serde_json::{json, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostErrorKind {
    CommandFailed,
    InvalidInput,
    /// The host does not offer this here (WIT `unsupported`).
    Unsupported,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostError {
    pub kind: HostErrorKind,
    pub message: String,
}

pub trait Host {
    /// Runs a SolidCraft command and returns its reply.
    fn run(&mut self, command: &str, params: Value) -> Result<Value, HostError>;
    /// True when the run is a preview whose result is discarded (`plugin.preview`). A failure of
    /// that command is an error, never taken to mean "not a preview".
    fn is_preview(&mut self) -> Result<bool, HostError> {
        let reply = self.run("plugin.preview", json!({}))?;
        reply["preview"].as_bool().ok_or_else(|| HostError {
            kind: HostErrorKind::Other,
            message: format!("plugin.preview replied without `preview`: {reply}"),
        })
    }
    /// Asks the host to open the entry's form filled with `params`.
    fn open_form(&mut self, entry: &str, params: Value) -> Result<(), HostError>;
}

/// A host that records every call and answers with replies shaped like SolidCraft's.
#[cfg(test)]
#[derive(Clone, Default)]
pub struct FakeHost {
    /// Every command run, with its parameters, in order.
    pub calls: Vec<(String, Value)>,
    /// What `plugin.preview` answers.
    pub preview: bool,
    /// `joint.gear` and `joint.rack_pinion` may give a joint a second link to follow (SolidCraft
    /// refuses it): for a test
    /// of data changed by other means.
    pub loose_links: bool,
    /// The plugin's main document in the design (`storage.get` / `storage.set`).
    pub document: Value,
    /// Every form requested with `open_form`: entry and params.
    pub forms: Vec<(String, Value)>,
    /// What `open_form` answers instead of opening the form, if set.
    pub form_refusal: Option<HostError>,
    /// The design's components with the names of their bodies, features and sketches
    /// (`component.list`), and which one is active (none: the root).
    pub parts: Vec<FakeComponent>,
    pub active: Option<usize>,
    /// The design's joints (`joint.as_built`) and the motion links between them (`joint.gear`,
    /// `joint.rack_pinion`), as `joint.list` gives them.
    pub joints: Vec<FakeJoint>,
    pub motion_links: Vec<FakeLink>,
    /// The sketches made in the root component (no component active), with their timeline ids
    /// (`component.list` lists them on the root, id 0; `document.inspect` with their ids).
    pub root_sketches: Vec<(u64, String)>,
    /// The user's features in the root built on a root sketch: (id, name, the sketch's name);
    /// deleting the sketch deletes them (`timeline.dependents`, `timeline.delete`).
    pub built_on: Vec<(u64, String, String)>,
    /// The placements from the design down to the active component (`component.list`'s
    /// `active_path`), when a test sets one.
    pub active_path: Vec<u64>,
    /// The user's own bodies in the root, with their plan boxes [min x, min y, max x, max y]
    /// (`component.list` lists them on the root; `inspect.measure {within}` finds them).
    pub root_bodies: Vec<(String, [f64; 4])>,
    /// A command that fails as SolidCraft's kernel refuses a result: its name and which of its
    /// calls (1 for the first) fails, with SMLib's message.
    pub fail: Option<(String, usize)>,
    components: u64,
    sketches: u64,
    features: u64,
    /// Curves made in the current sketch, per id prefix (s, a, l, c).
    curves: std::collections::HashMap<&'static str, usize>,
}

/// A joint of the fake design: its id, name, type and the ids of the two placements it joins (0:
/// the root), as `joint.list` gives them.
#[cfg(test)]
#[derive(Clone, Debug, PartialEq)]
pub struct FakeJoint {
    pub id: u64,
    pub name: String,
    pub kind: String,
    pub a: Value,
    pub b: Value,
    /// Its frame on side `a` (`at` of `joint.as_built`: a point and z, in world), when given.
    pub at: Option<([f64; 3], [f64; 3])>,
    /// The turn `joint.edit` gave it about its z, degrees.
    pub angle: f64,
}

/// A motion link between two joints, by joint id, with its coupling as `joint.list` gives it.
#[cfg(test)]
#[derive(Clone, Debug, PartialEq)]
pub struct FakeLink {
    pub a: u64,
    pub b: u64,
    pub coupling: Value,
    /// b's motion per a's, as `joint.gear` or `joint.rack_pinion` replied.
    pub ratio: f64,
    /// The unit of b's motion, which `joint.list` gives for a rack and pinion link only: `mm`
    /// when the pinion drives the slider, `deg` when the slider drives the pinion.
    pub unit: Option<&'static str>,
}

/// A component of the fake design.
#[cfg(test)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FakeComponent {
    pub name: String,
    /// Its id and its placement's id (`component.create` gives 2k and 2k + 1 for the k-th).
    pub id: u64,
    pub occurrence_id: u64,
    /// The number in its placement's name, `<name>:<number>` (none: 1). A rename makes it 1, as
    /// SolidCraft does (commands.md).
    pub number: Option<u32>,
    /// Its placement's transform, column-major (`m[column][row]`); none leaves it out.
    pub transform: Option<[[f64; 4]; 4]>,
    /// Every `body_name` a feature made in it gave, until a test changes the list.
    pub bodies: Vec<String>,
    pub features: Vec<String>,
    pub sketches: Vec<String>,
}

#[cfg(test)]
impl FakeComponent {
    /// Its placement's name.
    fn placement(&self) -> String {
        format!("{}:{}", self.name, self.number.unwrap_or(1))
    }

    /// Whether a command's `component` names this one: by name, or by its numeric id (V5).
    fn is(&self, component: &Value) -> bool {
        *component == self.name.as_str() || component.as_u64() == Some(self.id)
    }
}

#[cfg(test)]
impl FakeHost {
    /// Records a feature or sketch made in the active component.
    fn made(&mut self, sketch: bool, params: &Value) {
        let (Some(i), Some(name)) = (self.active, params["name"].as_str()) else { return };
        let part = &mut self.parts[i];
        if sketch { &mut part.sketches } else { &mut part.features }.push(name.to_string());
    }

    /// Makes the user's feature `feature` in the root, built on the root sketch `sketch`.
    pub fn build_on(&mut self, sketch: &str, feature: &str) {
        self.sketches += 1;
        self.built_on.push((self.sketches, feature.to_string(), sketch.to_string()));
    }

    /// A host whose runs are previews.
    pub fn previewing() -> FakeHost {
        FakeHost { preview: true, ..FakeHost::default() }
    }

    /// The id of the joint a command names, by name or by id.
    fn joint_id(&self, joint: &Value) -> Option<u64> {
        self.joints.iter().find(|j| *joint == j.name.as_str() || joint.as_u64() == Some(j.id)).map(|j| j.id)
    }

    /// The id of the placement a command names: 0 for the root, a placement's id, or its name
    /// (`<component>:1`).
    fn occurrence_id(&self, occurrence: &Value) -> Option<u64> {
        if occurrence.as_u64() == Some(0) {
            return Some(0);
        }
        self.parts
            .iter()
            .find(|p| *occurrence == p.placement().as_str() || occurrence.as_u64() == Some(p.occurrence_id))
            .map(|p| p.occurrence_id)
    }

    /// Records a refused command and returns its failure.
    fn refuse(&mut self, command: &str, params: Value, message: String) -> Result<Value, HostError> {
        self.calls.push((command.to_string(), params));
        Err(HostError { kind: HostErrorKind::CommandFailed, message: format!("{command}: {message}") })
    }

    fn new_curves(&mut self, prefix: &'static str, count: usize) -> Value {
        let next = self.curves.entry(prefix).or_default();
        let ids: Vec<String> = (1..=count).map(|i| format!("{prefix}{}", *next + i)).collect();
        *next += count;
        json!({"curve": ids[0], "created": {"curves": ids}})
    }
}

#[cfg(test)]
impl Host for FakeHost {
    fn run(&mut self, command: &str, params: Value) -> Result<Value, HostError> {
        if let Some((failing, nth)) = &self.fail {
            if failing == command && self.calls.iter().filter(|(c, _)| c == command).count() + 1 == *nth {
                return self.refuse(command, params, "SMLib's check refuses the result: 80 failed tests: Bad CurveCusp".into());
            }
        }
        let reply = match command {
            "sketch.create" => {
                // A sketch's name is unique in the whole design (2026-11-30, commands.md).
                if let Some(name) = params["name"].as_str() {
                    let taken = self.root_sketches.iter().any(|(_, n)| n == name) || self.parts.iter().any(|p| p.sketches.iter().any(|n| n == name));
                    if taken {
                        return self.refuse(command, params.clone(), format!("another feature is called `{name}`"));
                    }
                }
                self.made(true, &params);
                self.sketches += 1;
                if let (None, Some(name)) = (self.active, params["name"].as_str()) {
                    self.root_sketches.push((self.sketches, name.to_string()));
                }
                self.curves.clear();
                json!({"sketch": self.sketches, "name": params["name"]})
            }
            "sketch.spline.fit_tolerance" | "sketch.spline.fit_point" => self.new_curves("s", 1),
            "sketch.arc.center_point" => self.new_curves("a", 1),
            "sketch.circle.center" => self.new_curves("c", 1),
            "sketch.polygon.circumscribed" => self.new_curves("l", 6),
            "sketch.line" => {
                let points = params["points"].as_array().map_or(2, Vec::len);
                self.new_curves("l", points.saturating_sub(1).max(1))
            }
            "sketch.move" if params["copy"] == true => {
                let mut ids = Vec::new();
                for entity in params["entities"].as_array().into_iter().flatten() {
                    let prefix = match entity.as_str().and_then(|e| e.chars().next()) {
                        Some('s') => "s",
                        Some('a') => "a",
                        Some('c') => "c",
                        _ => "l",
                    };
                    ids.extend(self.new_curves(prefix, 1)["created"]["curves"].as_array().unwrap().clone());
                }
                json!({"created": {"curves": ids}})
            }
            "sketch.pattern.circular" => json!({"pattern": "pat1", "created": {"curves": []}}),
            "sketch.finish" => json!({"profiles": 1, "sketch": self.sketches}),
            "plugin.preview" => json!({"preview": self.preview}),
            "storage.get" => {
                let format = if self.document.is_null() { Value::Null } else { json!(1) };
                json!({"document": self.document, "format": format, "plugin_format": 1, "read_only": false, "blobs": []})
            }
            "storage.set" => {
                self.document = params["document"].clone();
                json!({})
            }
            "document.inspect" => {
                // Only the root's sketches and the user's features built on them carry ids here;
                // the plugin asks only about its own page.
                let sketches: Vec<Value> = self.root_sketches.iter().map(|(id, name)| json!({"id": id, "name": name})).collect();
                let mut timeline: Vec<(u64, &str, &str)> = self.root_sketches.iter().map(|(id, n)| (*id, n.as_str(), "Sketch")).collect();
                timeline.extend(self.built_on.iter().map(|(id, n, _)| (*id, n.as_str(), "ExtrudeFeature")));
                timeline.sort();
                let timeline: Vec<Value> = timeline.iter().map(|(id, name, kind)| json!({"id": id, "name": name, "type": kind})).collect();
                json!({"sketches": sketches, "timeline": timeline})
            }
            "inspect.measure" if params["within"].is_object() => {
                // only the user's root bodies have boxes here
                let w = &params["within"];
                let (lo, hi) = ([0, 1].map(|i| w["min"][i].as_f64().unwrap_or(0.0)), [0, 1].map(|i| w["max"][i].as_f64().unwrap_or(0.0)));
                let meets = |b: &[f64; 4]| b[0] <= hi[0] && lo[0] <= b[2] && b[1] <= hi[1] && lo[1] <= b[3];
                let bodies: Vec<Value> = self.root_bodies.iter().filter(|(_, b)| meets(b)).map(|(n, _)| json!({"name": n})).collect();
                json!({"body_count": bodies.len(), "bodies": bodies})
            }
            "timeline.dependents" => {
                let sketch = self.root_sketches.iter().find(|(id, n)| params["feature"].as_u64() == Some(*id) || params["feature"] == n.as_str());
                let Some((_, name)) = sketch.cloned() else {
                    return self.refuse(command, params.clone(), format!("no feature `{}`", params["feature"]));
                };
                let on: Vec<&str> = self.built_on.iter().filter(|(_, _, s)| *s == name).map(|(_, f, _)| f.as_str()).collect();
                json!({"deleted_with_it": on, "would_fail": []})
            }
            "component.create" => {
                self.components += 1;
                let n = self.components * 2;
                let name = params["name"].as_str().unwrap_or_default().to_string();
                self.parts.push(FakeComponent { name, id: n, occurrence_id: n + 1, ..FakeComponent::default() });
                if params["activate"] == true {
                    self.active = Some(self.parts.len() - 1);
                }
                json!({"component": n, "occurrence": n + 1, "grounded": self.components == 1, "name": params["name"], "parent": 0})
            }
            "joint.as_built" => {
                // The types the plugin makes; SolidCraft takes more, and refuses an unknown one.
                if !matches!(params["type"].as_str(), Some("revolute" | "slider" | "rigid")) {
                    let message = format!("invalid parameters: `type` must be rigid, revolute, slider, ...: {}", params["type"]);
                    return self.refuse(command, params, message);
                }
                let (Some(a), Some(b)) = (self.occurrence_id(&params["a"]), self.occurrence_id(&params["b"])) else {
                    let message = format!("no placement {} or {}", params["a"], params["b"]);
                    return self.refuse(command, params, message);
                };
                self.features += 1;
                let name = params["name"].as_str().unwrap_or_default().to_string();
                let kind = params["type"].as_str().unwrap_or_default().to_string();
                let at = serde_json::from_value(params["at"]["point"].clone()).ok().zip(serde_json::from_value(params["at"]["z"].clone()).ok());
                self.joints.push(FakeJoint { id: self.features, name, kind, a: json!(a), b: json!(b), at, angle: 0.0 });
                json!({"joint": self.features, "name": params["name"]})
            }
            "joint.inspect" => {
                let joints: Vec<Value> = self
                    .joints
                    .iter()
                    .map(|j| {
                        // as SolidCraft keeps a joint made as built: a frame
                        let snap = j.at.map_or(Value::Null, |(point, z)| json!({"type": "frame", "origin": point, "z": z, "x": [z[1], z[2], z[0]]}));
                        json!({"id": j.id, "name": j.name, "type": j.kind, "angle": j.angle, "a": {"occurrence": j.a, "snap": snap}})
                    })
                    .collect();
                json!({"joints": joints})
            }
            "joint.edit" => {
                // side a moved to another point of the root, a revolute joint turned to `angle`:
                // its placement, and every placement locked to it, move with it (commands.md)
                let Some(i) = self.joint_id(&params["joint"]).and_then(|id| self.joints.iter().position(|j| j.id == id)) else {
                    let message = format!("no joint {}", params["joint"]);
                    return self.refuse(command, params, message);
                };
                let Some((point, z)) = self.joints[i].at else {
                    return self.refuse(command, params, "the fake knows no frame of this joint".into());
                };
                let to: [f64; 3] = serde_json::from_value(params["a"]["point"].clone()).unwrap_or(point);
                let angle = params["angle"].as_f64().unwrap_or(self.joints[i].angle);
                let turn = (angle - self.joints[i].angle).to_radians();
                self.joints[i].at = Some((to, z));
                self.joints[i].angle = angle;
                // a world point p goes to R (p - point) + to, R the turn about z
                let (s, c) = turn.sin_cos();
                let cross = [[0.0, -z[2], z[1]], [z[2], 0.0, -z[0]], [-z[1], z[0], 0.0]];
                let r: [[f64; 3]; 3] =
                    std::array::from_fn(|row| std::array::from_fn(|col| f64::from(u8::from(row == col)) * c + s * cross[row][col] + (1.0 - c) * z[row] * z[col]));
                let rotate = |v: [f64; 3]| -> [f64; 3] { std::array::from_fn(|row| (0..3).map(|col| r[row][col] * v[col]).sum()) };
                let turned = rotate(point);
                let offset: [f64; 3] = std::array::from_fn(|k| to[k] - turned[k]);
                let mut carried = vec![self.joints[i].b.as_u64().unwrap_or(0)];
                let mut k = 0;
                while k < carried.len() {
                    let base = carried[k];
                    for j in &self.joints {
                        if j.kind == "rigid" && self.occurrence_id(&j.a) == Some(base) {
                            if let Some(b) = self.occurrence_id(&j.b) {
                                carried.push(b);
                            }
                        }
                    }
                    k += 1;
                }
                for part in self.parts.iter_mut().filter(|p| carried.contains(&p.occurrence_id)) {
                    let m = part.transform.unwrap_or(std::array::from_fn(|col| std::array::from_fn(|row| f64::from(u8::from(row == col)))));
                    let mut out = m;
                    for col in 0..3 {
                        let v = rotate([m[col][0], m[col][1], m[col][2]]);
                        out[col] = [v[0], v[1], v[2], 0.0];
                    }
                    let t = rotate([m[3][0], m[3][1], m[3][2]]);
                    out[3] = [t[0] + offset[0], t[1] + offset[1], t[2] + offset[2], 1.0];
                    part.transform = Some(out);
                }
                json!({"joint": self.joints[i].id})
            }
            "joint.gear" if params["link"].is_u64() => {
                let index = params["link"].as_u64().unwrap() as usize;
                let (Some(a), Some(b)) = (self.joint_id(&params["a"]), self.joint_id(&params["b"])) else {
                    let message = format!("no joint {} or {}", params["a"], params["b"]);
                    return self.refuse(command, params, message);
                };
                if index >= self.motion_links.len() {
                    return self.refuse(command, params, format!("no link {index}"));
                }
                let mut coupling = json!({"type": "gear", "ra": params["ra"], "rb": params["rb"]});
                let internal = params["internal"] == true;
                if internal {
                    coupling["internal"] = json!(true);
                }
                let ratio = params["ra"].as_f64().unwrap_or(0.0) / params["rb"].as_f64().unwrap_or(1.0);
                let ratio = if internal { ratio } else { -ratio };
                self.motion_links[index] = FakeLink { a, b, coupling, ratio, unit: None };
                json!({"link": index, "ratio": ratio})
            }
            "joint.rack_pinion" if params["link"].is_u64() => {
                let index = params["link"].as_u64().unwrap() as usize;
                if index >= self.motion_links.len() {
                    return self.refuse(command, params, format!("no link {index}"));
                }
                let radius = params["radius"].as_f64().unwrap_or(0.0);
                let link = &mut self.motion_links[index];
                link.coupling = json!({"type": "rack_pinion", "radius": radius});
                let per_degree = radius * std::f64::consts::PI / 180.0;
                link.ratio = if link.unit == Some("mm") { per_degree } else { 1.0 / per_degree };
                json!({"link": index, "ratio": link.ratio})
            }
            "joint.gear" => {
                let (Some(a), Some(b)) = (self.joint_id(&params["a"]), self.joint_id(&params["b"])) else {
                    let message = format!("no joint {} or {}", params["a"], params["b"]);
                    return self.refuse(command, params, message);
                };
                if a == b {
                    let message = format!("joint {} cannot be geared to itself", params["a"]);
                    return self.refuse(command, params, message);
                }
                // As SolidCraft refuses (commands.md, "Moving a built gear": a joint follows one link at most).
                if !self.loose_links && self.motion_links.iter().any(|l| l.b == b) {
                    let message = format!("invalid parameters for `joint.gear`: {} already follows a motion link: couple it the other way round (as a)", params["b"].as_str().unwrap_or_default());
                    return self.refuse(command, params, message);
                }
                let mut coupling = json!({"type": "gear", "ra": params["ra"], "rb": params["rb"]});
                let internal = params["internal"] == true;
                if internal {
                    coupling["internal"] = json!(true);
                }
                let ratio = params["ra"].as_f64().unwrap_or(0.0) / params["rb"].as_f64().unwrap_or(1.0);
                let ratio = if internal { ratio } else { -ratio };
                self.motion_links.push(FakeLink { a, b, coupling, ratio, unit: None });
                json!({"link": self.motion_links.len() - 1, "ratio": ratio})
            }
            "joint.rack_pinion" => {
                // As SolidCraft refuses (commands.md, "Racks").
                let kind = |joint: &Value| self.joints.iter().find(|j| *joint == j.name.as_str() || joint.as_u64() == Some(j.id));
                let (ja, jb) = match (kind(&params["a"]), kind(&params["b"])) {
                    (Some(a), Some(b)) => (a.clone(), b.clone()),
                    (None, _) => return self.refuse(command, params.clone(), format!("invalid parameters: no joint `{}`", params["a"].as_str().unwrap_or_default())),
                    (_, None) => return self.refuse(command, params.clone(), format!("invalid parameters: no joint `{}`", params["b"].as_str().unwrap_or_default())),
                };
                if ja.id == jb.id {
                    return self.refuse(command, params, "invalid parameters: couple two different joints".into());
                }
                // As for `joint.gear`: a joint follows one link at most.
                if !self.loose_links && self.motion_links.iter().any(|l| l.b == jb.id) {
                    let message = format!("invalid parameters for `joint.rack_pinion`: {} already follows a motion link: couple it the other way round (as a)", jb.name);
                    return self.refuse(command, params, message);
                }
                let pinion_first = match (ja.kind.as_str(), jb.kind.as_str()) {
                    ("revolute", "slider") => true,
                    ("slider", "revolute") => false,
                    _ => {
                        let message = "invalid parameters: couple a joint that turns (revolute) with one that slides (slider)".into();
                        return self.refuse(command, params, message);
                    }
                };
                let Some(radius) = params["radius"].as_f64() else {
                    let message = "invalid parameters: `radius` must be a length (mm or an expression) or a round face ({circle: [x, y, z]})".into();
                    return self.refuse(command, params, message);
                };
                let per_degree = radius * std::f64::consts::PI / 180.0;
                let (ratio, unit) = if pinion_first { (per_degree, "mm") } else { (1.0 / per_degree, "deg") };
                let coupling = json!({"type": "rack_pinion", "radius": radius});
                self.motion_links.push(FakeLink { a: ja.id, b: jb.id, coupling, ratio, unit: Some(unit) });
                json!({"link": self.motion_links.len() - 1, "ratio": ratio})
            }
            "joint.list" => {
                let joints: Vec<Value> =
                    self.joints.iter().map(|j| json!({"id": j.id, "name": j.name, "type": j.kind, "a": j.a, "b": j.b})).collect();
                let links: Vec<Value> = self
                    .motion_links
                    .iter()
                    .map(|l| {
                        let mut link = json!({"a": l.a, "b": l.b, "coupling": l.coupling, "ratio": l.ratio});
                        if let Some(unit) = l.unit {
                            link["unit"] = json!(unit);
                        }
                        link
                    })
                    .collect();
                json!({"joints": joints, "links": links})
            }
            "joint.delete" => {
                // A deleted joint takes its links with it (commands.md).
                if let Some(index) = params["link"].as_u64() {
                    if index as usize >= self.motion_links.len() {
                        return self.refuse(command, params, format!("no link {index}"));
                    }
                    self.motion_links.remove(index as usize);
                    json!({"deleted_link": index})
                } else {
                    let Some(id) = self.joint_id(&params["joint"]) else {
                        let message = format!("no joint {}", params["joint"]);
                        return self.refuse(command, params, message);
                    };
                    self.joints.retain(|j| j.id != id);
                    self.motion_links.retain(|l| l.a != id && l.b != id);
                    json!({"deleted": id})
                }
            }
            "occurrence.move" => {
                // to_matrix: row-major 3x4; the transform is column-major 4x4 (m[column][row]).
                let m: Vec<f64> = params["to_matrix"].as_array().into_iter().flatten().filter_map(Value::as_f64).collect();
                assert_eq!(m.len(), 12, "occurrence.move: to_matrix must be a 3x4 matrix: {params}");
                let t: [[f64; 4]; 4] = std::array::from_fn(|col| {
                    std::array::from_fn(|row| match row {
                        3 => f64::from(u8::from(col == 3)),
                        _ => m[4 * row + col],
                    })
                });
                let Some(id) = self.occurrence_id(&params["occurrence"]).filter(|id| *id != 0) else {
                    let message = format!("no placement {}", params["occurrence"]);
                    return self.refuse(command, params, message);
                };
                let part = self.parts.iter_mut().find(|p| p.occurrence_id == id).expect("a placement the fake holds");
                part.transform = Some(t);
                json!({"occurrence": id, "transform": t, "pending": false})
            }
            "component.activate" if params["component"] == 0 || params["component"] == "root" => {
                self.active = None;
                json!({"active": 0})
            }
            "component.activate" => {
                let Some(i) = self.parts.iter().position(|p| p.is(&params["component"])) else {
                    let message = format!("component.activate: no component {}", params["component"]);
                    self.calls.push((command.to_string(), params));
                    return Err(HostError { kind: HostErrorKind::CommandFailed, message });
                };
                self.active = Some(i);
                json!({"active": i + 1})
            }
            "component.rename" => {
                // The placement is renamed with it ("<name>:1", commands.md).
                let Some(i) = self.parts.iter().position(|p| p.is(&params["component"])) else {
                    let message = format!("component.rename: no component {}", params["component"]);
                    self.calls.push((command.to_string(), params));
                    return Err(HostError { kind: HostErrorKind::CommandFailed, message });
                };
                self.parts[i].name = params["name"].as_str().unwrap_or_default().to_string();
                self.parts[i].number = None;
                json!({"component": i + 1, "name": params["name"]})
            }
            "component.activate.parent" => {
                self.active = None;
                json!({"active": 0})
            }
            "component.list" => {
                let parts: Vec<Value> =
                    self.parts
                        .iter()
                        .map(|p| {
                            let mut occurrence = json!({"id": p.occurrence_id, "component": p.id, "name": p.placement()});
                            if let Some(t) = p.transform {
                                occurrence["transform"] = json!(t);
                            }
                            json!({"id": p.id, "name": p.name, "bodies": p.bodies, "features": p.features, "sketches": p.sketches, "occurrences": [occurrence]})
                        })
                        .collect();
                let root_sketches: Vec<&str> = self.root_sketches.iter().map(|(_, n)| n.as_str()).collect();
                let root_bodies: Vec<&str> = self.root_bodies.iter().map(|(n, _)| n.as_str()).collect();
                let root = json!({"id": 0, "name": "Untitled", "bodies": root_bodies, "features": [], "sketches": root_sketches, "occurrences": []});
                let mut parts: Vec<Value> = std::iter::once(root).chain(parts).collect();
                // `compact: true` gives counts for the lists, as SolidCraft does
                if params["compact"] == true {
                    for part in &mut parts {
                        for key in ["bodies", "features", "sketches"] {
                            part[key] = json!(part[key].as_array().map_or(0, Vec::len));
                        }
                    }
                }
                let active = self.active.map_or(0, |i| self.parts[i].id);
                let path = if self.active.is_some() { self.active_path.clone() } else { Vec::new() };
                json!({"active": active, "active_path": path, "components": parts})
            }
            "timeline.delete" => {
                // An id SolidCraft does not hold fails the whole run (commands.md).
                let ids: Vec<u64> = params["features"].as_array().into_iter().flatten().filter_map(Value::as_u64).collect();
                if let Some(id) = ids.iter().find(|id| !self.root_sketches.iter().any(|(s, _)| s == *id)) {
                    let message = format!("invalid parameters for `timeline.delete`: no feature `{id}`");
                    return self.refuse(command, params, message);
                }
                // a sketch takes the features built on it with it
                let gone: Vec<String> = self.root_sketches.iter().filter(|(id, _)| ids.contains(id)).map(|(_, n)| n.clone()).collect();
                let mut deleted = ids.clone();
                deleted.extend(self.built_on.iter().filter(|(_, _, s)| gone.contains(s)).map(|(id, _, _)| *id));
                self.built_on.retain(|(_, _, s)| !gone.contains(s));
                self.root_sketches.retain(|(id, _)| !ids.contains(id));
                if !ids.is_empty() {
                    self.calls.push((command.to_string(), params));
                    return Ok(json!({"deleted": deleted}));
                }
                let names: Vec<String> = params["features"].as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect();
                for part in &mut self.parts {
                    part.features.retain(|f| !names.contains(f));
                    part.sketches.retain(|f| !names.contains(f));
                }
                self.root_sketches.retain(|(_, n)| !names.contains(n));
                json!({"deleted": names})
            }
            c if c.starts_with("solid.") => {
                if let (Some(name), Some(i)) = (params["body_name"].as_str(), self.active) {
                    let bodies = &mut self.parts[i].bodies;
                    if !bodies.iter().any(|b| b == name) {
                        bodies.push(name.to_string());
                    }
                }
                self.made(false, &params);
                self.features += 1;
                json!({"feature": self.features, "name": params["name"], "created_bodies": ["Body1"]})
            }
            _ => json!({}),
        };
        self.calls.push((command.to_string(), params));
        Ok(reply)
    }

    fn open_form(&mut self, entry: &str, params: Value) -> Result<(), HostError> {
        if let Some(refusal) = &self.form_refusal {
            return Err(refusal.clone());
        }
        self.forms.push((entry.to_string(), params));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn failed(result: Result<Value, HostError>) -> String {
        match result {
            Err(e) if e.kind == HostErrorKind::CommandFailed => e.message,
            other => panic!("expected a command failure, got {other:?}"),
        }
    }

    /// Two components P1 and P2 (placements 3 and 5), each on a revolute joint to the root.
    fn two_parts() -> FakeHost {
        let mut host = FakeHost::default();
        for (name, x) in [("P1", 0.0), ("P2", 40.0)] {
            host.run("component.create", json!({"name": name, "parent": "root", "activate": true})).unwrap();
            host.run("component.activate.parent", json!({})).unwrap();
            let at = json!({"point": [x, 0.0, 0.0], "z": [0.0, 0.0, 1.0]});
            host.run("joint.as_built", json!({"type": "revolute", "a": 0, "b": format!("{name}:1"), "at": at, "name": format!("{name} Axis")}))
                .unwrap();
        }
        host
    }

    /// A joint follows one motion link at most, a rack and pinion link's as a gear link's.
    #[test]
    fn a_joint_follows_one_link_of_either_kind() {
        let mut host = two_parts();
        host.run("component.create", json!({"name": "Rack", "parent": "root", "activate": true})).unwrap();
        let at = json!({"point": [0.0, 20.0, 0.0], "z": [1.0, 0.0, 0.0]});
        host.run("joint.as_built", json!({"type": "slider", "a": 0, "b": "Rack:1", "at": at, "name": "Slide"})).unwrap();
        host.run("joint.rack_pinion", json!({"a": "P1 Axis", "b": "Slide", "radius": 20})).unwrap();
        assert!(failed(host.run("joint.rack_pinion", json!({"a": "P2 Axis", "b": "Slide", "radius": 20}))).contains("already follows a motion link"));
        host.run("joint.gear", json!({"a": "P1 Axis", "b": "P2 Axis", "ra": 20, "rb": 20})).unwrap();
        assert!(failed(host.run("joint.rack_pinion", json!({"a": "Slide", "b": "P2 Axis", "radius": 20}))).contains("already follows a motion link"));
        host.loose_links = true;
        host.run("joint.rack_pinion", json!({"a": "P2 Axis", "b": "Slide", "radius": 20})).unwrap();
    }

    #[test]
    fn joint_list_gives_occurrence_ids() {
        let mut host = two_parts();
        host.run("joint.as_built", json!({"type": "rigid", "a": "P1:1", "b": 5, "name": "Lock"})).unwrap();
        let list = host.run("joint.list", json!({})).unwrap();
        let ends: Vec<(Value, Value)> = list["joints"].as_array().unwrap().iter().map(|j| (j["a"].clone(), j["b"].clone())).collect();
        assert_eq!(ends, [(json!(0), json!(3)), (json!(0), json!(5)), (json!(3), json!(5))]);
    }

    /// A slider is made and listed as SolidCraft lists it (`type: "slider"`, the placement ids);
    /// a joint type SolidCraft does not know is refused.
    #[test]
    fn a_slider_is_listed_and_an_unknown_joint_type_refused() {
        let mut host = FakeHost::default();
        host.run("component.create", json!({"name": "Rack", "parent": "root", "activate": true})).unwrap();
        let at = json!({"point": [0.0, 0.0, 0.0], "z": [1.0, 0.0, 0.0]});
        let reply = host.run("joint.as_built", json!({"type": "slider", "a": 0, "b": "Rack:1", "at": at, "name": "g1 Slide"})).unwrap();
        assert_eq!(reply["name"], "g1 Slide");
        let list = host.run("joint.list", json!({})).unwrap();
        assert_eq!(list["joints"], json!([{"id": 1, "name": "g1 Slide", "type": "slider", "a": 0, "b": 3}]));
        failed(host.run("joint.as_built", json!({"type": "sliding", "a": 0, "b": "Rack:1", "at": at, "name": "X"})));
        assert_eq!(host.joints.len(), 1);
    }

    #[test]
    fn unknown_targets_fail_as_solidcraft_does() {
        let mut host = two_parts();
        let identity = json!([1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0]);
        assert!(failed(host.run("occurrence.move", json!({"occurrence": "P9:1", "to_matrix": identity}))).contains("P9:1"));
        assert!(failed(host.run("occurrence.move", json!({"occurrence": 99, "to_matrix": identity}))).contains("99"));
        let at = json!({"point": [0.0, 0.0, 0.0], "z": [0.0, 0.0, 1.0]});
        failed(host.run("joint.as_built", json!({"type": "revolute", "a": 0, "b": "P9:1", "at": at, "name": "X"})));
        failed(host.run("joint.as_built", json!({"type": "rigid", "a": 77, "b": "P1:1", "name": "X"})));
        failed(host.run("joint.gear", json!({"a": "P1 Axis", "b": "Nothing", "ra": 20, "rb": 20})));
        assert!(failed(host.run("joint.gear", json!({"a": "P1 Axis", "b": "P1 Axis", "ra": 20, "rb": 20}))).contains("itself"));
        failed(host.run("joint.delete", json!({"joint": "Nothing"})));
        failed(host.run("joint.delete", json!({"link": 0})));
        // nothing was made or changed by the refused commands
        assert_eq!(host.joints.len(), 2);
        assert!(host.motion_links.is_empty());
        assert!(host.parts.iter().all(|p| p.transform.is_none()));
        // the known ones work
        host.run("occurrence.move", json!({"occurrence": 5, "to_matrix": identity})).unwrap();
        host.run("joint.gear", json!({"a": "P1 Axis", "b": "P2 Axis", "ra": 20, "rb": 20})).unwrap();
        failed(host.run("joint.delete", json!({"link": 1})));
        assert_eq!(host.run("joint.delete", json!({"link": 0})).unwrap(), json!({"deleted_link": 0}));
        host.run("joint.delete", json!({"joint": "P2 Axis"})).unwrap();
        assert_eq!(host.joints.len(), 1);
    }

    /// `joint.rack_pinion` couples one revolute and one slider, either way round, and is refused
    /// as SolidCraft refuses it otherwise (2026-11-29, commands.md "Racks"): pinion first, its
    /// ratio is r pi / 180 mm per degree; slider first, 180 / (pi r) degrees per mm; `joint.list`
    /// gives the link with the unit of b.
    #[test]
    fn fake_rack_pinion_is_as_strict_as_solidcraft() {
        let mut host = two_parts();
        host.run("component.create", json!({"name": "R", "parent": "root", "activate": true})).unwrap();
        host.run("component.activate.parent", json!({})).unwrap();
        let at = json!({"point": [20.0, 0.0, 0.0], "z": [0.0, 1.0, 0.0]});
        host.run("joint.as_built", json!({"type": "slider", "a": 0, "b": "R:1", "at": at, "name": "R Slide"})).unwrap();
        let refused = |host: &mut FakeHost, params: Value| failed(host.run("joint.rack_pinion", params));
        assert!(refused(&mut host, json!({"a": "P1 Axis", "b": "P2 Axis", "radius": 20})).contains("couple a joint that turns (revolute) with one that slides (slider)"));
        assert!(refused(&mut host, json!({"a": "P1 Axis", "b": "Nothing", "radius": 20})).contains("no joint `Nothing`"));
        assert!(refused(&mut host, json!({"a": "R Slide", "b": "R Slide", "radius": 20})).contains("couple two different joints"));
        assert!(refused(&mut host, json!({"a": "P1 Axis", "b": "R Slide"})).contains("`radius` must be a length"));
        assert!(host.motion_links.is_empty());

        let reply = host.run("joint.rack_pinion", json!({"a": "P1 Axis", "b": "R Slide", "radius": 20})).unwrap();
        assert_eq!(reply["link"], 0);
        assert!((reply["ratio"].as_f64().unwrap() - 0.349066).abs() < 1e-6, "{reply}");
        let reply = host.run("joint.rack_pinion", json!({"a": "R Slide", "b": "P2 Axis", "radius": 20.0})).unwrap();
        assert_eq!(reply["link"], 1);
        assert!((reply["ratio"].as_f64().unwrap() - 2.864789).abs() < 1e-6, "{reply}");
        let list = host.run("joint.list", json!({})).unwrap();
        let links = list["links"].as_array().unwrap();
        let (p1, p2, r) = (host.joints[0].id, host.joints[1].id, host.joints[2].id);
        assert_eq!((&links[0]["a"], &links[0]["b"], &links[0]["coupling"], &links[0]["unit"]), (&json!(p1), &json!(r), &json!({"type": "rack_pinion", "radius": 20.0}), &json!("mm")));
        assert_eq!((&links[1]["a"], &links[1]["b"], &links[1]["unit"]), (&json!(r), &json!(p2), &json!("deg")));
        // a gear link is listed as before (P2 already follows the rack)
        host.loose_links = true;
        host.run("joint.gear", json!({"a": "P1 Axis", "b": "P2 Axis", "ra": 20, "rb": 20})).unwrap();
        let list = host.run("joint.list", json!({})).unwrap();
        assert!(list["links"][2].get("unit").is_none(), "{list}");
    }
}
