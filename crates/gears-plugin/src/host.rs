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
#[derive(Default)]
pub struct FakeHost {
    /// Every command run, with its parameters, in order.
    pub calls: Vec<(String, Value)>,
    /// What `plugin.preview` answers.
    pub preview: bool,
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
    components: u64,
    sketches: u64,
    features: u64,
    /// Curves made in the current sketch, per id prefix (s, a, l, c).
    curves: std::collections::HashMap<&'static str, usize>,
}

/// A component of the fake design.
#[cfg(test)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FakeComponent {
    pub name: String,
    /// Its id and its placement's id (`component.create` gives 2k and 2k + 1 for the k-th).
    pub id: u64,
    pub occurrence_id: u64,
    /// Its placement's transform, column-major (`m[column][row]`); none leaves it out.
    pub transform: Option<[[f64; 4]; 4]>,
    /// Every `body_name` a feature made in it gave, until a test changes the list.
    pub bodies: Vec<String>,
    pub features: Vec<String>,
    pub sketches: Vec<String>,
}

#[cfg(test)]
impl FakeComponent {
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

    /// A host whose runs are previews.
    pub fn previewing() -> FakeHost {
        FakeHost { preview: true, ..FakeHost::default() }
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
        let reply = match command {
            "sketch.create" => {
                self.made(true, &params);
                self.sketches += 1;
                self.curves.clear();
                json!({"sketch": self.sketches, "name": params["name"]})
            }
            "sketch.spline.fit_tolerance" => self.new_curves("s", 1),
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
                self.features += 1;
                json!({"joint": self.features, "name": params["name"]})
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
                            let mut occurrence = json!({"id": p.occurrence_id, "component": p.id, "name": format!("{}:1", p.name)});
                            if let Some(t) = p.transform {
                                occurrence["transform"] = json!(t);
                            }
                            json!({"id": p.id, "name": p.name, "bodies": p.bodies, "features": p.features, "sketches": p.sketches, "occurrences": [occurrence]})
                        })
                        .collect();
                json!({"components": parts})
            }
            "timeline.delete" => {
                let names: Vec<&str> = params["features"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
                for part in &mut self.parts {
                    part.features.retain(|f| !names.contains(&f.as_str()));
                    part.sketches.retain(|f| !names.contains(&f.as_str()));
                }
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
