//! The plugin's data in the design (`storage@0.1`): every gear's specification and what the
//! plugin made for it, so later commands can find and edit it.
//!
//! A gear's specification is stored as its Create Gear parameters (`to_params`, with `pos_*` and
//! `axis`, without `gear_id`) and read back with `read_create` (not validated, so a gear saved
//! before a rule was tightened still loads), so the stored form is the plugin's public parameter
//! format, not the shape of its internal types. A record that cannot be read at all is kept aside
//! as its raw JSON and written back unchanged, so one bad record does not lock the others.

use crate::host::{Host, HostError, HostErrorKind};
use crate::params::{read_create, to_params, Placement};
use gear_math::spec::GearSpec;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

/// One gear: its specification and the names of everything made for it.
#[derive(Clone, Debug, PartialEq)]
pub struct GearRecord {
    pub spec: GearSpec,
    pub placement: Placement,
    pub component: String,
    pub occurrence: String,
    pub body: String,
    pub joint: String,
    pub features: Vec<String>,
    pub sketches: Vec<String>,
    /// The id of the gear's placement (`component.create`'s `occurrence`); none in a record
    /// saved by stage 1.
    pub occurrence_id: Option<u64>,
    /// The gear's own joint when it is locked to another gear's shaft (`joint` is then the shared one).
    pub lock: Option<String>,
}

impl GearRecord {
    /// The joint that holds this gear's own placement: `lock` if set, else `joint`.
    pub fn own_joint(&self) -> &str {
        self.lock.as_deref().unwrap_or(&self.joint)
    }
}

/// A relation between two gears, by id.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Link {
    pub a: String,
    pub b: String,
    pub kind: String,
}

/// The kinds of link between two gears.
pub mod kinds {
    /// Two gears meshing on parallel axes: a `joint.gear` link between their joints.
    pub const GEAR: &str = "gear";
    /// Two gears meshing on crossed axes: also a `joint.gear` link.
    pub const CROSSED: &str = "crossed";
    /// Gear `b` locked to gear `a`'s shaft by a rigid joint, its `lock`.
    pub const SHAFT: &str = "shaft";
    /// A pinion meshing inside a ring gear (either one `a`): a `joint.gear` link with `internal: true`.
    pub const INTERNAL: &str = "internal";
    /// A pinion meshing with a rack (either one `a`): a `joint.rack_pinion` link between the
    /// pinion's axis and the rack's slider.
    pub const RACK: &str = "rack";
    /// A worm and its wheel (either one `a`, the gear that was picked): a `joint.gear` link with
    /// the worm's axis always SolidCraft's `a` (`ra` its starts, `rb` the wheel's teeth), so that
    /// the worm drives.
    pub const WORM: &str = "worm";
}

/// The design's joints and motion links as `joint.list` gives them: joint ids by name, and each
/// link's two joint ids with its coupling type; `ratios` holds each link's `ratio` (b's turn per
/// a's), in the order of `links` (none when the reply leaves it out).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Joints {
    pub ids: BTreeMap<String, u64>,
    pub links: Vec<(u64, u64, String)>,
    pub ratios: Vec<Option<f64>>,
}

/// A SolidCraft gear or rack and pinion link between the joints of two Gears gears that no stored
/// link explains (left behind when a gear was deleted by hand): its two joints and the gears they
/// belong to, in the link's order, its ratio and its coupling type (`gear` or `rack_pinion`).
#[derive(Clone, Debug, PartialEq)]
pub struct Untracked {
    pub joints: [String; 2],
    pub gears: [String; 2],
    pub ratio: Option<f64>,
    pub coupling: String,
}

/// A component of the design as [`gear_is_there`] reads it: its name, how many bodies it holds and
/// the ids of its placements.
pub(crate) struct Listed<'a> {
    pub name: &'a str,
    pub bodies: usize,
    pub occurrences: Vec<u64>,
}

/// Whether the gear whose record names `component` (and its placement's id, when it has one) is
/// still in the design whose components are `listed`: by the placement's id when the record has
/// one (its own component, still of the stored name: a renamed component counts as gone), else
/// by the component's name; and with a body in it. [`Store::reconcile`] drops a gear that is not;
/// the dialog hook takes no link to it as a reason to narrow or grey anything (`crate::dialog`).
pub(crate) fn gear_is_there(component: &str, occurrence_id: Option<u64>, listed: &[Listed]) -> bool {
    match occurrence_id {
        Some(id) => listed.iter().any(|c| c.occurrences.contains(&id) && c.name == component && c.bodies > 0),
        None => listed.iter().filter(|c| c.name == component).any(|c| c.bodies > 0),
    }
}

/// Whether SolidCraft still holds the stored link of `kind` between gears `a` and `b` (`gear`
/// gives a readable gear's axis joint and lock): a meshing link by a coupling of its type between
/// the two axis joints, either way round; a shaft link by `b`'s lock joint. A link to a gear whose
/// record cannot be read is kept. [`Store::check_links`] drops the others; the dialog hook lets
/// only a held link narrow or grey anything (`crate::dialog`).
pub(crate) fn link_held<'g>(kind: &str, a: &str, b: &str, gear: impl Fn(&str) -> Option<(&'g str, Option<&'g str>)>, joints: &Joints) -> bool {
    let id_of = |g: &str| gear(g).map(|(joint, _)| joints.ids.get(joint).copied());
    match (kind, coupling_of(kind)) {
        (_, Some(wanted)) => match (id_of(a), id_of(b)) {
            (Some(Some(a)), Some(Some(b))) => {
                joints.links.iter().any(|(x, y, coupling)| coupling == wanted && ((*x, *y) == (a, b) || (*x, *y) == (b, a)))
            }
            (Some(_), Some(_)) => false,
            _ => true,
        },
        // Without a `lock` the gear's `joint` is the base gear's shared axis, not its own.
        (kinds::SHAFT, _) => match (gear(a), gear(b)) {
            (Some(_), Some((_, lock))) => lock.is_some_and(|lock| joints.ids.contains_key(lock)),
            _ => true,
        },
        _ => true,
    }
}

/// Whether a gear on a shaft has lost its `lock` (the rigid joint SolidCraft no longer holds):
/// [`Store::check_links`] counts it as on no shaft, as does the dialog hook.
pub(crate) fn lock_lost(lock: Option<&str>, joints: &Joints) -> bool {
    lock.is_some_and(|lock| !joints.ids.contains_key(lock))
}

/// Whether a link SolidCraft holds drives the axis joint `joint`: Mate gives no worm to such a
/// gear (a joint follows one link only), and the dialog hook offers none.
pub(crate) fn joint_driven(joint: &str, joints: &Joints) -> bool {
    joints.ids.get(joint).is_some_and(|j| joints.links.iter().any(|(_, b, _)| b == j))
}

/// The coupling type of SolidCraft's link for a stored link of `kind`: `rack_pinion` for a rack
/// link, `gear` for the other meshing kinds (none for a shaft link or a kind this version does
/// not know).
pub(crate) fn coupling_of(kind: &str) -> Option<&'static str> {
    match kind {
        kinds::GEAR | kinds::CROSSED | kinds::INTERNAL | kinds::WORM => Some("gear"),
        kinds::RACK => Some("rack_pinion"),
        _ => None,
    }
}

/// The couplings SolidCraft holds that drive one gear from another: those `mate` makes.
const MESH_COUPLINGS: [&str; 2] = ["gear", "rack_pinion"];

/// Reads the design's joints and links (`joint.list {}`); an entry missing a key is left out.
pub fn read_joints(host: &mut dyn Host) -> Result<Joints, HostError> {
    let reply = host.run("joint.list", json!({}))?;
    let ids = reply["joints"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|j| Some((j["name"].as_str()?.to_string(), j["id"].as_u64()?)))
        .collect();
    let (links, ratios) = reply["links"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|l| Some(((l["a"].as_u64()?, l["b"].as_u64()?, l["coupling"]["type"].as_str()?.to_string()), l["ratio"].as_f64())))
        .unzip();
    Ok(Joints { ids, links, ratios })
}

/// The data format the design's gears data was saved in, and the one this plugin writes, as
/// `storage.get` reports them (`format` is null in a design without gears data).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Formats {
    pub data: Option<u64>,
    pub plugin: Option<u64>,
    /// `storage.get` says the plugin's data in this design cannot be written.
    pub read_only: bool,
}

/// The plugin's main document.
#[derive(Clone, Debug, PartialEq)]
pub struct Store {
    /// The number of the next gear id.
    pub next_id: u32,
    pub gears: BTreeMap<String, GearRecord>,
    pub links: Vec<Link>,
    /// Read from the design; not part of the document.
    pub formats: Formats,
    /// Records whose stored data cannot be read, by id: kept aside and written back as they are.
    pub unreadable: BTreeMap<String, Unreadable>,
    /// Links that cannot be read: kept aside and written back after the readable ones.
    pub unreadable_links: Vec<Unreadable>,
    /// Every component name [`Store::reconcile`] saw in the design; not part of the document.
    pub component_names: BTreeSet<String>,
    /// The gears whose `lock` [`Store::check_links`] did not find among the design's joints: they
    /// no longer turn with their shaft. Not part of the document.
    pub lost_locks: BTreeSet<String>,
    /// The gear links SolidCraft holds that no stored link explains ([`Store::check_links`]).
    /// Not part of the document.
    pub untracked: Vec<Untracked>,
    /// The manual's record of the page it drew (`manual_page`, [`crate::manual::shown`]), as the
    /// document holds it: written back unless a run removes the page.
    pub manual_page: Option<Value>,
    /// A warning for the reply when the manual's page was left in the design
    /// ([`crate::manual::shown::remove_page`]). Not part of the document.
    pub page_warning: Option<Value>,
}

/// A stored record that cannot be read: its JSON as saved, and why.
#[derive(Clone, Debug, PartialEq)]
pub struct Unreadable {
    pub raw: Value,
    pub reason: String,
}

impl Default for Store {
    fn default() -> Self {
        Store {
            next_id: 1,
            gears: BTreeMap::new(), links: Vec::new(), formats: Formats::default(), unreadable: BTreeMap::new(),
            unreadable_links: Vec::new(),
            component_names: BTreeSet::new(),
            lost_locks: BTreeSet::new(),
            untracked: Vec::new(),
            manual_page: None,
            page_warning: None,
        }
    }
}

/// A gear as the document holds it.
#[derive(Serialize, Deserialize)]
struct StoredRecord {
    spec: Value,
    component: String,
    occurrence: String,
    body: String,
    joint: String,
    features: Vec<String>,
    sketches: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    occurrence_id: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    lock: Option<String>,
}

/// The document as `storage.set` writes it; each gear is read on its own.
#[derive(Serialize, Deserialize)]
struct StoredDocument {
    /// Absent only in a document the manual alone wrote (only `manual_page`; [`Store::from_reply`]
    /// refuses any other document without it).
    #[serde(default = "first_id")]
    next_id: u32,
    #[serde(default)]
    gears: BTreeMap<String, Value>,
    #[serde(default)]
    links: Vec<Value>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    manual_page: Option<Value>,
}

fn first_id() -> u32 {
    1
}

/// Whether `pick`, as a selection names a body, is `body` of a gear in `component`: the first
/// placement names it plainly ("g1 Gear"), every other one adds the placement
/// ("g1 Gear (Spur m2 z20:2)").
pub(crate) fn names_body(pick: &str, body: &str, component: &str) -> bool {
    pick == body
        || pick
            .strip_prefix(body)
            .and_then(|rest| rest.strip_prefix(" ("))
            .and_then(|rest| rest.strip_suffix(')'))
            .and_then(|placement| placement.strip_prefix(component))
            .and_then(|n| n.strip_prefix(':'))
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()))
}

/// What [`Store::reconcile`] changed: the gears dropped, and those whose body name was refreshed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reconciled {
    pub dropped: Vec<String>,
    pub refreshed: Vec<String>,
}

impl Reconciled {
    pub fn changed(&self) -> bool {
        !self.dropped.is_empty() || !self.refreshed.is_empty()
    }
}

fn failed(message: String) -> HostError {
    HostError { kind: HostErrorKind::CommandFailed, message }
}

impl Store {
    /// Reads the store from the design; an empty one when the design has no gears data
    /// (`storage.get` answers `"document": null`). Data saved by a newer version of the plugin
    /// (`format` above `plugin_format`) is refused.
    pub fn load(host: &mut dyn Host) -> Result<Store, HostError> {
        let reply = host.run("storage.get", json!({}))?;
        Store::from_reply(&reply)
    }

    /// [`Store::load`] from a `storage.get` reply already made.
    pub fn from_reply(reply: &Value) -> Result<Store, HostError> {
        let formats = Formats { data: reply["format"].as_u64(), plugin: reply["plugin_format"].as_u64(), read_only: reply["read_only"] == true };
        if let (Some(data), Some(plugin)) = (formats.data, formats.plugin) {
            if data > plugin {
                return Err(failed(format!(
                    "the gears data in this design was saved by a newer version of Gearwright (data format {data}, this version reads {plugin}): update the plugin"
                )));
            }
        }
        let document = match &reply["document"] {
            Value::Null => return Ok(Store { formats, ..Store::default() }),
            document => document,
        };
        let unreadable = |why: String| failed(format!("the gears data in this design cannot be read: {why}"));
        let Some(object) = document.as_object() else { return Err(unreadable("it is not a JSON object".into())) };
        // `next_id` and `gears` may be missing only from a document the manual alone wrote
        if !object.keys().all(|k| k == "manual_page") {
            for key in ["next_id", "gears"] {
                if !object.contains_key(key) {
                    return Err(unreadable(format!("missing field `{key}`")));
                }
            }
        }
        let stored: StoredDocument = serde_json::from_value(document.clone()).map_err(|e| unreadable(e.to_string()))?;
        let mut gears = BTreeMap::new();
        let mut unreadable = BTreeMap::new();
        let mut links = Vec::new();
        let mut unreadable_links = Vec::new();
        for raw in stored.links {
            match serde_json::from_value::<Link>(raw.clone()) {
                Ok(link) => links.push(link),
                Err(e) => unreadable_links.push(Unreadable { raw, reason: e.to_string() }),
            }
        }
        for (id, raw) in stored.gears {
            let read = serde_json::from_value::<StoredRecord>(raw.clone())
                .map_err(|e| e.to_string())
                .and_then(|r| read_create(&r.spec).map(|p| (r, p)).map_err(|e| format!("{}: {}", e.field, e.reason)));
            let (r, params) = match read {
                Ok(read) => read,
                Err(reason) => {
                    unreadable.insert(id, Unreadable { raw, reason });
                    continue;
                }
            };
            let record = GearRecord {
                spec: params.spec,
                placement: params.placement,
                component: r.component,
                occurrence: r.occurrence,
                body: r.body,
                joint: r.joint,
                features: r.features,
                sketches: r.sketches,
                occurrence_id: r.occurrence_id,
                lock: r.lock,
            };
            gears.insert(id, record);
        }
        let manual_page = stored.manual_page;
        Ok(Store { next_id: stored.next_id, gears, links, formats, unreadable, unreadable_links, manual_page, ..Store::default() })
    }

    /// Writes the store into the design (one undo step with the rest of the run).
    pub fn save(&self, host: &mut dyn Host) -> Result<(), HostError> {
        let gears = self
            .gears
            .iter()
            .map(|(id, r)| {
                let stored = StoredRecord {
                    spec: to_params(&r.spec, &r.placement, None),
                    component: r.component.clone(),
                    occurrence: r.occurrence.clone(),
                    body: r.body.clone(),
                    joint: r.joint.clone(),
                    features: r.features.clone(),
                    sketches: r.sketches.clone(),
                    occurrence_id: r.occurrence_id,
                    lock: r.lock.clone(),
                };
                (id.clone(), serde_json::to_value(stored))
            })
            .chain(self.unreadable.iter().map(|(id, u)| (id.clone(), Ok(u.raw.clone()))))
            .map(|(id, v)| v.map(|v| (id, v)))
            .collect::<Result<BTreeMap<String, Value>, _>>()
            .map_err(|e| failed(format!("the gears data cannot be written: {e}")))?;
        let links = self
            .links
            .iter()
            .map(serde_json::to_value)
            .collect::<Result<Vec<Value>, _>>()
            .map_err(|e| failed(format!("the gears data cannot be written: {e}")))?
            .into_iter()
            .chain(self.unreadable_links.iter().map(|u| u.raw.clone()))
            .collect();
        let document = StoredDocument { next_id: self.next_id, gears, links, manual_page: self.manual_page.clone() };
        let document = serde_json::to_value(document).map_err(|e| failed(format!("the gears data cannot be written: {e}")))?;
        host.run("storage.set", json!({"document": document}))?;
        Ok(())
    }

    /// Checks every gear against its component (`component.list`): the component holding the
    /// record's placement id, if it still has the stored name; for a record without an id (stage
    /// 1), the components of the stored name, whose bodies are taken together, since SolidCraft
    /// allows a shared name. A gear whose component is gone, or holds no body, is dropped with
    /// every link naming it. A gear whose body is not in
    /// its component under the stored name (the user renamed it) is kept; its `body` is refreshed
    /// to the one body there that no other gear names, or, among several, to the one named
    /// `<id> ...`; otherwise the stored name stays. An unreadable record is left as it is, except
    /// that one whose raw `component` names no component, or one without a body, is dropped too
    /// (a record without a text `component` is kept); unreadable links naming a dropped id go.
    /// Every component name seen is kept in `component_names`. Nothing is saved here.
    pub fn reconcile(&mut self, host: &mut dyn Host) -> Result<Reconciled, HostError> {
        let reply = host.run("component.list", json!({}))?;
        let listed: Vec<Listed> = reply["components"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| {
                Some(Listed {
                    name: c["name"].as_str()?,
                    bodies: c["bodies"].as_array().map_or(0, Vec::len),
                    occurrences: c["occurrences"].as_array().into_iter().flatten().filter_map(|o| o["id"].as_u64()).collect(),
                })
            })
            .collect();
        self.reconcile_with(&reply, &listed)
    }

    /// [`Store::reconcile`] with the `component.list` reply read, and its components as
    /// [`gear_is_there`] reads them.
    fn reconcile_with(&mut self, reply: &Value, listed: &[Listed]) -> Result<Reconciled, HostError> {
        let mut bodies: BTreeMap<String, Vec<String>> = BTreeMap::new();
        // Each placement id with its component's name and bodies.
        let mut placed: BTreeMap<u64, (String, Vec<String>)> = BTreeMap::new();
        self.component_names.clear();
        for c in reply["components"].as_array().into_iter().flatten() {
            if let Some(name) = c["name"].as_str() {
                self.component_names.insert(name.to_string());
                let names: Vec<String> = c["bodies"].as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect();
                for occurrence in c["occurrences"].as_array().into_iter().flatten().filter_map(|o| o["id"].as_u64()) {
                    placed.insert(occurrence, (name.to_string(), names.clone()));
                }
                bodies.entry(name.to_string()).or_default().extend(names);
            }
        }
        let claimed: Vec<(String, String)> = self
            .gears
            .iter()
            .map(|(id, r)| (id.clone(), r.body.clone()))
            .chain(self.unreadable.iter().filter_map(|(id, u)| Some((id.clone(), u.raw["body"].as_str()?.to_string()))))
            .collect();
        let mut result = Reconciled::default();
        for (id, record) in self.gears.iter_mut() {
            if !gear_is_there(&record.component, record.occurrence_id, listed) {
                result.dropped.push(id.clone());
                continue;
            }
            let own = match record.occurrence_id {
                Some(occurrence) => placed.get(&occurrence).map(|(_, b)| b),
                None => bodies.get(&record.component),
            };
            let Some(names) = own else { continue };
            if names.contains(&record.body) {
                continue;
            }
            let others: BTreeSet<&str> = claimed.iter().filter(|(g, _)| g != id).map(|(_, b)| b.as_str()).collect();
            let free: Vec<&String> = names.iter().filter(|n| !others.contains(n.as_str())).collect();
            let prefix = format!("{id} ");
            let pick = match free.as_slice() {
                [only] => Some(*only),
                several => several.iter().find(|n| n.starts_with(&prefix)).copied(),
            };
            if let Some(body) = pick {
                record.body = body.clone();
                result.refreshed.push(id.clone());
            }
        }
        for (id, u) in &self.unreadable {
            if let Some(component) = u.raw["component"].as_str() {
                if bodies.get(component).is_none_or(|names| names.is_empty()) {
                    result.dropped.push(id.clone());
                }
            }
        }
        for id in &result.dropped {
            self.gears.remove(id);
            self.unreadable.remove(id);
        }
        self.links.retain(|l| !result.dropped.contains(&l.a) && !result.dropped.contains(&l.b));
        self.unreadable_links.retain(|u| {
            !["a", "b"].iter().any(|k| u.raw[k].as_str().is_some_and(|id| result.dropped.iter().any(|d| d == id)))
        });
        Ok(result)
    }

    /// The id of the gear whose body is `body`, as a selection names it.
    /// The first placement of a component names its bodies plainly ("g1 Gear"), every other one
    /// adds the placement ("g1 Gear (Spur m2 z20:2)").
    pub fn find_by_body(&self, body: &str) -> Option<&str> {
        self.gears.iter().find(|(_, r)| names_body(body, &r.body, &r.component)).map(|(id, _)| id.as_str())
    }

    /// The id of the unreadable record whose stored body is `body`, as a selection names it.
    pub fn find_unreadable_by_body(&self, body: &str) -> Option<&str> {
        self.unreadable
            .iter()
            .find(|(_, u)| match (u.raw["body"].as_str(), u.raw["component"].as_str()) {
                (Some(b), component) => names_body(body, b, component.unwrap_or_default()),
                _ => false,
            })
            .map(|(id, _)| id.as_str())
    }

    /// Removes and returns the links SolidCraft no longer holds: a `gear`, `crossed`, `internal` or
    /// `worm` link is kept while `joints` has a `gear` coupling between the two gears' `joint`s (either way
    /// round), a `rack` link while it has a `rack_pinion` coupling between them, a `shaft` link
    /// while `joints` has gear `b`'s `lock` (without one it is lost). A link of another kind, or
    /// naming a gear that is not readable here, is kept. Nothing is saved here.
    ///
    /// Also records in `lost_locks` the readable gears whose `lock` is not among `joints`, and in
    /// `untracked` the gear links ([`Store::untracked_links`]) no kept link explains.
    pub fn check_links(&mut self, joints: &Joints) -> Vec<Link> {
        self.lost_locks = self
            .gears
            .iter()
            .filter(|(_, r)| lock_lost(r.lock.as_deref(), joints))
            .map(|(id, _)| id.clone())
            .collect();
        let gear = |id: &str| self.gears.get(id).map(|r| (r.joint.as_str(), r.lock.as_deref()));
        let (kept, lost): (Vec<Link>, Vec<Link>) =
            std::mem::take(&mut self.links).into_iter().partition(|l| link_held(&l.kind, &l.a, &l.b, gear, joints));
        self.links = kept;
        self.untracked = self.untracked_links(joints);
        lost
    }

    /// The axis joint gear `id` turns on as its record names it (readable or not).
    fn joint_of(&self, id: &str) -> Option<&str> {
        match self.gears.get(id) {
            Some(r) => Some(&r.joint),
            None => self.unreadable.get(id)?.raw["joint"].as_str(),
        }
    }

    /// The gear joint `name` belongs to: the gear that owns it as its axis joint (a record naming
    /// it without a `lock`; a rack's is its slider) or as its `lock`, readable or not; else, for a
    /// name `<id> Axis`, `<id> Shaft` or `<id> Slide`, a gear the design had and lost (an id below
    /// `next_id` that no record holds).
    fn joint_owner(&self, name: &str) -> Option<String> {
        let readable = self.gears.iter().find(|(_, r)| (r.lock.is_none() && r.joint == name) || r.lock.as_deref() == Some(name));
        let unreadable = || {
            self.unreadable.iter().find(|(_, u)| (u.raw["lock"].is_null() && u.raw["joint"] == name) || u.raw["lock"] == name)
        };
        if let Some(id) = readable.map(|(id, _)| id).or_else(|| unreadable().map(|(id, _)| id)) {
            return Some(id.clone());
        }
        let id = [" Axis", " Shaft", " Slide"].iter().find_map(|suffix| name.strip_suffix(suffix))?;
        let n: u32 = id.strip_prefix('g').filter(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()))?.parse().ok()?;
        let lost = n >= 1 && n < self.next_id && !self.gears.contains_key(id) && !self.unreadable.contains_key(id);
        lost.then(|| id.to_string())
    }

    /// The `gear` and `rack_pinion` couplings in `joints` between two joints that belong to Gears
    /// gears ([`Store::joint_owner`]) that no stored link of a meshing kind (any but `shaft`)
    /// explains: a link explains the coupling between its two gears' axis joints (a rack's
    /// slider), either way round.
    pub fn untracked_links(&self, joints: &Joints) -> Vec<Untracked> {
        let names: BTreeMap<u64, &str> = joints.ids.iter().map(|(name, id)| (*id, name.as_str())).collect();
        let explained: Vec<(&str, &str)> = self
            .links
            .iter()
            .filter(|l| l.kind != kinds::SHAFT)
            .filter_map(|l| Some((self.joint_of(&l.a)?, self.joint_of(&l.b)?)))
            .collect();
        joints
            .links
            .iter()
            .enumerate()
            .filter(|(_, (_, _, coupling))| MESH_COUPLINGS.contains(&coupling.as_str()))
            .filter_map(|(i, (a, b, coupling))| {
                let (a, b) = (*names.get(a)?, *names.get(b)?);
                if explained.iter().any(|pair| *pair == (a, b) || *pair == (b, a)) {
                    return None;
                }
                let gears = [self.joint_owner(a)?, self.joint_owner(b)?];
                let ratio = joints.ratios.get(i).copied().flatten();
                Some(Untracked { joints: [a.to_string(), b.to_string()], gears, ratio, coupling: coupling.clone() })
            })
            .collect()
    }

    /// The other ends of gear `id`'s links of every kind but `shaft`, sorted: the gears it meshes
    /// with. A kind this version does not know (a later version's ring or rack link) counts.
    pub fn mates_of(&self, id: &str) -> Vec<String> {
        let mut mates: Vec<String> = self
            .links
            .iter()
            .filter(|l| l.kind != kinds::SHAFT)
            .filter_map(|l| if l.a == id { Some(l.b.clone()) } else if l.b == id { Some(l.a.clone()) } else { None })
            .collect();
        mates.sort();
        mates
    }

    /// The id of the gear that owns gear `id`'s axis joint: `id` itself when it has no `lock`,
    /// else the gear, readable or not, that names the same `joint` without a `lock` (none when
    /// there is no such gear).
    pub fn shaft_base(&self, id: &str) -> Option<String> {
        let record = self.gears.get(id)?;
        if record.lock.is_none() {
            return Some(id.to_string());
        }
        let readable = self.gears.iter().find(|(_, r)| r.joint == record.joint && r.lock.is_none()).map(|(g, _)| g.clone());
        readable.or_else(|| {
            self.unreadable
                .iter()
                .find(|(_, u)| u.raw["joint"] == record.joint.as_str() && u.raw["lock"].is_null())
                .map(|(g, _)| g.clone())
        })
    }

    /// The other readable gears on gear `id`'s shaft: those naming the same axis joint, of
    /// which one owns it and the others are locked to it (a gear whose lock is lost is on no
    /// shaft). Derived from the records and joints, so a deleted gear between two others leaves
    /// them on one shaft. Sorted.
    pub fn shaft_members(&self, id: &str) -> Vec<String> {
        let Some(record) = self.gears.get(id).filter(|_| !self.lost_locks.contains(id)) else { return Vec::new() };
        let mut members: Vec<String> = self
            .gears
            .iter()
            .filter(|(g, r)| g.as_str() != id && r.joint == record.joint && !self.lost_locks.contains(g.as_str()))
            .map(|(g, _)| g.clone())
            .collect();
        members.sort();
        members
    }

    /// A fresh gear id: "g1", "g2", ..., never one a record already has.
    pub fn new_id(&mut self) -> String {
        loop {
            let id = format!("g{}", self.next_id);
            self.next_id += 1;
            if !self.gears.contains_key(&id) && !self.unreadable.contains_key(&id) {
                return id;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::Axis;
    use crate::host::{FakeComponent, FakeHost};
    use crate::params::to_params;
    use gear_math::spec::{Bore, GearType};
    use serde_json::Value;

    fn record(n: u32, spec: GearSpec) -> GearRecord {
        GearRecord {
            spec,
            placement: Placement { origin: [n as f64 * 50.0, 1.5, -2.0], axis: Axis::X },
            component: format!("Spur m2 z20 (g{n})"),
            occurrence: format!("Spur m2 z20 (g{n}):1"),
            body: format!("g{n} Gear"),
            joint: format!("g{n} Axis"),
            features: vec![format!("g{n} Teeth"), format!("g{n} Bore")],
            sketches: vec![format!("g{n} Profile"), format!("g{n} Bore")],
            occurrence_id: None,
            lock: None,
        }
    }

    fn two_gears() -> Store {
        let mut helical = GearSpec { gear_type: GearType::Helical, teeth: 33, ..GearSpec::default() };
        helical.centre.bore = Bore::D { d: 6.0, flat_depth: 0.5 };
        Store {
            next_id: 3,
            gears: BTreeMap::from([("g1".into(), record(1, GearSpec::default())), ("g2".into(), record(2, helical))]),
            links: vec![Link { a: "g1".into(), b: "g2".into(), kind: "mesh".into() }],
            ..Store::default()
        }
    }

    #[test]
    fn store_round_trip() {
        let store = two_gears();
        let mut host = FakeHost::default();
        store.save(&mut host).unwrap();
        assert_eq!(host.calls.len(), 1);
        assert_eq!(host.calls[0].0, "storage.set");
        assert!(host.document.is_object());
        let back = Store::load(&mut host).unwrap();
        assert_eq!((back.next_id, &back.gears, &back.links), (store.next_id, &store.gears, &store.links));
        assert_eq!(back.formats, Formats { data: Some(1), plugin: Some(1), read_only: false });
        assert_eq!(host.calls[1].0, "storage.get");
    }

    #[test]
    fn a_record_stores_its_spec_as_create_params() {
        let store = two_gears();
        let mut host = FakeHost::default();
        store.save(&mut host).unwrap();
        let g2 = &host.document["gears"]["g2"];
        let r = &store.gears["g2"];
        assert_eq!(g2["spec"], to_params(&r.spec, &r.placement, None));
        assert_eq!((&g2["spec"]["pos_x"], &g2["spec"]["axis"], &g2["spec"]["type"]), (&json!(100.0), &json!("X"), &json!("helical")));
        assert!(g2["spec"].get("gear_id").is_none());
        let mut keys: Vec<&str> = g2.as_object().unwrap().keys().map(String::as_str).collect();
        keys.sort();
        assert_eq!(keys, ["body", "component", "features", "joint", "occurrence", "sketches", "spec"]);
        assert_eq!(host.document["next_id"], 3);
    }

    #[test]
    fn occurrence_id_and_lock_are_stored_only_when_set() {
        let mut store = two_gears();
        let g2 = store.gears.get_mut("g2").unwrap();
        assert_eq!(g2.own_joint(), "g2 Axis");
        g2.occurrence_id = Some(5);
        g2.lock = Some("g2 Shaft".into());
        assert_eq!(g2.own_joint(), "g2 Shaft");
        let mut host = FakeHost::default();
        store.save(&mut host).unwrap();
        assert_eq!((&host.document["gears"]["g2"]["occurrence_id"], &host.document["gears"]["g2"]["lock"]), (&json!(5), &json!("g2 Shaft")));
        assert!(host.document["gears"]["g1"].get("occurrence_id").is_none() && host.document["gears"]["g1"].get("lock").is_none());
        assert_eq!(Store::load(&mut host).unwrap().gears, store.gears);
    }

    #[test]
    fn load_refuses_data_from_a_newer_plugin() {
        struct Newer;
        impl Host for Newer {
            fn run(&mut self, _: &str, _: Value) -> Result<Value, HostError> {
                Ok(json!({"document": {"next_id": 1, "gears": {}, "links": []}, "format": 2, "plugin_format": 1}))
            }
            fn open_form(&mut self, _: &str, _: Value) -> Result<(), HostError> {
                Ok(())
            }
        }
        let e = Store::load(&mut Newer).unwrap_err();
        assert_eq!(e.kind, HostErrorKind::CommandFailed);
        assert!(e.message.contains("newer version"), "{}", e.message);
    }

    #[test]
    fn an_unreadable_record_is_kept_aside_and_written_back_unchanged() {
        let mut host = FakeHost::default();
        two_gears().save(&mut host).unwrap();
        host.document["gears"]["g2"]["spec"]["teeth"] = json!("many");
        host.document["gears"]["g3"] = json!({"spec": 7, "odd": [1, 2]});
        let raw2 = host.document["gears"]["g2"].clone();
        let raw3 = host.document["gears"]["g3"].clone();
        let store = Store::load(&mut host).unwrap();
        assert_eq!(store.gears.keys().collect::<Vec<_>>(), ["g1"]);
        assert_eq!(store.unreadable.keys().collect::<Vec<_>>(), ["g2", "g3"]);
        assert!(store.unreadable["g2"].reason.contains("teeth"), "{}", store.unreadable["g2"].reason);
        store.save(&mut host).unwrap();
        assert_eq!((&host.document["gears"]["g2"], &host.document["gears"]["g3"]), (&raw2, &raw3));
        // the whole document unreadable is still an error
        host.document = json!({"gears": 5});
        let e = Store::load(&mut host).unwrap_err();
        assert_eq!(e.kind, HostErrorKind::CommandFailed);
    }

    #[test]
    fn a_stored_spec_is_read_without_validation() {
        let mut host = FakeHost::default();
        two_gears().save(&mut host).unwrap();
        host.document["gears"]["g1"]["spec"]["dedendum"] = json!(0.5);
        let store = Store::load(&mut host).unwrap();
        assert_eq!(store.gears["g1"].spec.dedendum, 0.5);
        assert!(store.gears["g1"].spec.validate().is_err());
        assert!(store.unreadable.is_empty());
    }

    #[test]
    fn new_ids_skip_unreadable_records() {
        let mut host = FakeHost::default();
        two_gears().save(&mut host).unwrap();
        host.document["gears"]["g2"]["spec"] = json!("broken");
        host.document["next_id"] = json!(2);
        let mut store = Store::load(&mut host).unwrap();
        assert_eq!(store.new_id(), "g3");
    }

    fn three_gears() -> Store {
        Store {
            next_id: 4,
            gears: BTreeMap::from([
                ("g1".into(), record(1, GearSpec::default())),
                ("g2".into(), record(2, GearSpec::default())),
                ("g3".into(), record(3, GearSpec::default())),
            ]),
            links: vec![
                Link { a: "g1".into(), b: "g2".into(), kind: "mesh".into() },
                Link { a: "g3".into(), b: "g1".into(), kind: "mesh".into() },
                Link { a: "g1".into(), b: "g3".into(), kind: "mesh".into() },
            ],
            ..Store::default()
        }
    }

    /// A design holding the components of `store`'s gears, each with its body.
    fn design_of(store: &Store) -> FakeHost {
        let mut host = FakeHost::default();
        host.parts = store
            .gears
            .values()
            .map(|r| FakeComponent { name: r.component.clone(), bodies: vec![r.body.clone()], ..FakeComponent::default() })
            .collect();
        host
    }

    #[test]
    fn reconcile_drops_a_gear_whose_component_is_gone_and_its_links() {
        let mut store = three_gears();
        let mut host = design_of(&store);
        host.parts.retain(|p| p.name != "Spur m2 z20 (g2)");
        let r = store.reconcile(&mut host).unwrap();
        assert_eq!((r.dropped.as_slice(), r.refreshed.as_slice()), (["g2".to_string()].as_slice(), [].as_slice()));
        assert_eq!(store.gears.keys().collect::<Vec<_>>(), ["g1", "g3"]);
        assert_eq!(store.links.len(), 2);
        assert!(store.links.iter().all(|l| l.a != "g2" && l.b != "g2"));
        assert_eq!(store.next_id, 4);
        assert_eq!(host.calls, [("component.list".to_string(), json!({}))]);
    }

    #[test]
    fn reconcile_drops_a_gear_whose_component_holds_no_body() {
        // a native body delete leaves the component and its features, without a body
        let mut store = three_gears();
        let mut host = design_of(&store);
        host.parts[2].bodies.clear();
        assert_eq!(store.reconcile(&mut host).unwrap().dropped, ["g3"]);
        assert!(store.links.iter().all(|l| l.a != "g3" && l.b != "g3"));
    }

    #[test]
    fn reconcile_keeps_a_renamed_body_and_refreshes_its_name() {
        let mut store = three_gears();
        let mut host = design_of(&store);
        host.parts[1].bodies = vec!["Big gear".into()];
        let r = store.reconcile(&mut host).unwrap();
        assert_eq!((r.dropped.len(), r.refreshed.as_slice()), (0, ["g2".to_string()].as_slice()));
        assert_eq!(store.gears["g2"].body, "Big gear");
        assert_eq!(store.find_by_body("Big gear"), Some("g2"));
        // nothing else changed
        assert_eq!(store.gears["g1"].body, "g1 Gear");
        assert_eq!(store.links.len(), 3);
    }

    #[test]
    fn reconcile_merges_same_named_components() {
        // a user's empty component of the same name, listed first, does not drop the gear
        let mut store = three_gears();
        let mut host = design_of(&store);
        host.parts.insert(0, FakeComponent { name: "Spur m2 z20 (g1)".into(), ..FakeComponent::default() });
        let r = store.reconcile(&mut host).unwrap();
        assert_eq!(r, Reconciled::default());
        assert_eq!(store.gears.len(), 3);
    }

    #[test]
    fn reconcile_adopts_only_an_unclaimed_body_it_can_tell_apart() {
        let mut store = three_gears();
        let mut host = design_of(&store);
        // a body the user added beside the renamed gear body: no way to tell which is the gear's
        host.parts[0].bodies = vec!["Drive gear".into(), "Body1".into()];
        // another gear's body name is never adopted
        host.parts[1].bodies = vec!["g3 Gear".into()];
        // several bodies, one with the gear's prefix: that one
        host.parts[2].bodies = vec!["Body1".into(), "g3 Gear copy".into()];
        let r = store.reconcile(&mut host).unwrap();
        assert_eq!((r.dropped.len(), r.refreshed.as_slice()), (0, ["g3".to_string()].as_slice()));
        assert_eq!(store.gears["g1"].body, "g1 Gear");
        assert_eq!(store.gears["g2"].body, "g2 Gear");
        assert_eq!(store.gears["g3"].body, "g3 Gear copy");
    }

    /// `three_gears()` with occurrence ids 11, 21, 31 and a design holding their components (ids
    /// 10, 20, 30) with their bodies.
    fn three_gears_by_id() -> (Store, FakeHost) {
        let mut store = three_gears();
        for (n, record) in store.gears.values_mut().enumerate() {
            record.occurrence_id = Some(10 * (n as u64 + 1) + 1);
        }
        let mut host = FakeHost::default();
        host.parts = store
            .gears
            .values()
            .map(|r| FakeComponent {
                name: r.component.clone(),
                id: r.occurrence_id.unwrap() - 1,
                occurrence_id: r.occurrence_id.unwrap(),
                bodies: vec![r.body.clone()],
                ..FakeComponent::default()
            })
            .collect();
        (store, host)
    }

    #[test]
    fn reconcile_by_occurrence_id_takes_only_the_gears_own_component() {
        let (mut store, mut host) = three_gears_by_id();
        // a user's component of g1's name holding a body, listed first
        host.parts.insert(0, FakeComponent { name: "Spur m2 z20 (g1)".into(), id: 50, occurrence_id: 51, bodies: vec!["Body1".into()], ..FakeComponent::default() });
        // g1 renamed its body: adopted from its own component, the user's Body1 does not count
        host.parts[1].bodies = vec!["Big gear".into()];
        let r = store.reconcile(&mut host).unwrap();
        assert_eq!((r.dropped.as_slice(), r.refreshed.as_slice()), ([].as_slice(), ["g1".to_string()].as_slice()));
        assert_eq!(store.gears["g1"].body, "Big gear");
        // g1's own component without a body: dropped, although the same-named one holds one
        host.parts[1].bodies.clear();
        assert_eq!(store.reconcile(&mut host).unwrap().dropped, ["g1"]);
    }

    #[test]
    fn reconcile_drops_a_stale_occurrence_id() {
        let (mut store, mut host) = three_gears_by_id();
        // g2's placement is gone; a component of its name (another placement id) is there
        host.parts[1].occurrence_id = 99;
        assert_eq!(store.reconcile(&mut host).unwrap().dropped, ["g2"]);
        assert_eq!(store.gears.keys().collect::<Vec<_>>(), ["g1", "g3"]);
        assert!(store.links.iter().all(|l| l.a != "g2" && l.b != "g2"));
    }

    #[test]
    fn reconcile_drops_an_occurrence_id_of_a_component_of_another_name() {
        let (mut store, mut host) = three_gears_by_id();
        // g3's placement id now belongs to a component of another name (renamed by the user)
        host.parts[2].name = "My gear".into();
        assert_eq!(store.reconcile(&mut host).unwrap().dropped, ["g3"]);
        // a record without an id is still found by name
        let (mut store, mut host) = three_gears_by_id();
        store.gears.get_mut("g2").unwrap().occurrence_id = None;
        host.parts[1].occurrence_id = 99;
        assert!(store.reconcile(&mut host).unwrap().dropped.is_empty());
    }

    #[test]
    fn find_by_body_takes_any_placement_of_the_gear() {
        let store = three_gears();
        assert_eq!(store.find_by_body("g2 Gear"), Some("g2"));
        assert_eq!(store.find_by_body("g2 Gear (Spur m2 z20 (g2):2)"), Some("g2"));
        assert_eq!(store.find_by_body("g2 Gear (Other:2)"), None);
        assert_eq!(store.find_by_body("g2 Gear Upper"), None);
        assert_eq!(store.find_by_body("Body1"), None);
    }

    #[test]
    fn empty_design_loads_empty_store() {
        let mut host = FakeHost::default();
        assert_eq!(host.document, Value::Null);
        let mut store = Store::load(&mut host).unwrap();
        assert_eq!(store, Store { formats: Formats { data: None, plugin: Some(1), read_only: false }, ..Store::default() });
        assert_eq!((store.next_id, store.gears.len(), store.links.len()), (1, 0, 0));
        assert_eq!(store.new_id(), "g1");
        assert_eq!(store.new_id(), "g2");
        assert_eq!(store.next_id, 3);
    }

    /// `two_gears()` saved, with g2's spec unreadable, loaded; the design holds `components` of g1/g2.
    fn broken_g2(g2_body: Option<Vec<String>>) -> (Store, FakeHost) {
        let store = two_gears();
        let mut host = design_of(&store);
        store.save(&mut host).unwrap();
        host.document["gears"]["g2"]["spec"]["teeth"] = json!("many");
        match g2_body {
            None => host.parts.retain(|p| p.name != "Spur m2 z20 (g2)"),
            Some(bodies) => host.parts[1].bodies = bodies,
        }
        let store = Store::load(&mut host).unwrap();
        (store, host)
    }

    #[test]
    fn reconcile_drops_an_unreadable_record_whose_component_is_gone() {
        let (mut store, mut host) = broken_g2(None);
        assert_eq!(store.unreadable.keys().collect::<Vec<_>>(), ["g2"]);
        let r = store.reconcile(&mut host).unwrap();
        assert_eq!(r.dropped, ["g2"]);
        assert!(store.unreadable.is_empty());
        assert!(store.links.is_empty());
        store.save(&mut host).unwrap();
        assert_eq!(host.document["gears"].as_object().unwrap().keys().collect::<Vec<_>>(), ["g1"]);
    }

    #[test]
    fn an_unreadable_record_whose_component_has_no_body_is_dropped() {
        let (mut store, mut host) = broken_g2(Some(vec![]));
        assert_eq!(store.reconcile(&mut host).unwrap().dropped, ["g2"]);
        assert!(store.unreadable.is_empty());
    }

    #[test]
    fn an_unreadable_record_without_a_component_name_is_kept() {
        let (_, mut host) = broken_g2(Some(vec!["g2 Gear".into()]));
        host.document["gears"]["g3"] = json!({"spec": 7});
        let mut store = Store::load(&mut host).unwrap();
        assert!(store.reconcile(&mut host).unwrap().dropped.is_empty());
        assert_eq!(store.unreadable.keys().collect::<Vec<_>>(), ["g2", "g3"]);
    }

    #[test]
    fn one_unreadable_link_is_kept_aside() {
        let mut host = FakeHost::default();
        two_gears().save(&mut host).unwrap();
        host.document["links"] = json!([{"a": "g1", "b": "g2", "kind": "gear"}, {"a": 5}, "x"]);
        let store = Store::load(&mut host).unwrap();
        assert_eq!(store.links.len(), 1);
        assert_eq!(store.unreadable_links.len(), 2);
        assert!(store.unreadable_links.iter().all(|u| !u.reason.is_empty()));
        store.save(&mut host).unwrap();
        assert_eq!(host.document["links"], json!([{"a": "g1", "b": "g2", "kind": "gear"}, {"a": 5}, "x"]));
    }

    #[test]
    fn absent_links_read_as_none() {
        let mut host = FakeHost::default();
        two_gears().save(&mut host).unwrap();
        host.document.as_object_mut().unwrap().remove("links");
        let store = Store::load(&mut host).unwrap();
        assert!(store.links.is_empty() && store.unreadable_links.is_empty());
    }

    #[test]
    fn links_that_are_not_an_array_fail_the_document() {
        let mut host = FakeHost::default();
        two_gears().save(&mut host).unwrap();
        host.document["links"] = json!(5);
        let e = Store::load(&mut host).unwrap_err();
        assert_eq!(e.kind, HostErrorKind::CommandFailed);
        assert!(e.message.contains("cannot be read"), "{}", e.message);
    }

    fn link(a: &str, b: &str, kind: &str) -> Link {
        Link { a: a.into(), b: b.into(), kind: kind.into() }
    }

    #[test]
    fn check_links_drops_links_solidcraft_lost() {
        let mut store = two_gears();
        store.gears.get_mut("g2").unwrap().lock = Some("g2 Shaft".into());
        let ids = BTreeMap::from([("g1 Axis".to_string(), 5), ("g2 Axis".to_string(), 10), ("g2 Shaft".to_string(), 11)]);
        let gear = link("g1", "g2", kinds::GEAR);
        let crossed = link("g2", "g1", kinds::CROSSED);
        let shaft = link("g1", "g2", kinds::SHAFT);
        // a kind this version does not know (a later version's)
        let later = link("g1", "g2", "bevel");
        store.links = vec![gear.clone(), crossed.clone(), shaft.clone(), later.clone()];

        // a gear link either way round keeps both gear and crossed links
        let joints = Joints { ids: ids.clone(), links: vec![(10, 5, "gear".into())], ..Joints::default() };
        assert!(store.check_links(&joints).is_empty());
        assert_eq!(store.links.len(), 4);

        // a coupling of another type does not count; the shaft link stays while g2 Shaft is there
        let joints = Joints { ids: ids.clone(), links: vec![(5, 10, "rack_pinion".into())], ..Joints::default() };
        assert_eq!(store.check_links(&joints), [gear.clone(), crossed.clone()]);
        assert_eq!(store.links, [shaft.clone(), later.clone()]);

        // g2 Shaft gone: the shaft link goes; an unknown kind is kept
        let mut without_shaft = ids.clone();
        without_shaft.remove("g2 Shaft");
        assert_eq!(store.check_links(&Joints { ids: without_shaft, ..Joints::default() }), [shaft]);
        assert_eq!(store.links, [later]);
    }

    /// A pinion and its ring are linked by an internal `gear` coupling: the link holds while one
    /// joins their joints, either way round, and is lost without it.
    #[test]
    fn check_links_keeps_an_internal_link_while_a_gear_coupling_joins_the_joints() {
        let mut store = two_gears();
        let internal = link("g1", "g2", kinds::INTERNAL);
        store.links = vec![internal.clone()];
        let ids = BTreeMap::from([("g1 Axis".to_string(), 5), ("g2 Axis".to_string(), 10)]);
        for coupling in [(5, 10), (10, 5)] {
            let joints = Joints { ids: ids.clone(), links: vec![(coupling.0, coupling.1, "gear".into())], ..Joints::default() };
            assert!(store.check_links(&joints).is_empty(), "{coupling:?}");
            assert_eq!(store.links, std::slice::from_ref(&internal));
            assert!(store.untracked.is_empty(), "{:?}", store.untracked);
        }
        let joints = Joints { ids: ids.clone(), links: vec![(5, 10, "rack_pinion".into())], ..Joints::default() };
        assert_eq!(store.check_links(&joints), [internal]);
        assert!(store.links.is_empty());
    }

    /// A pinion and its rack are linked by a `rack_pinion` coupling between the pinion's axis and
    /// the rack's slider: the link holds while one joins them, either way round, and is lost
    /// without it (a `gear` coupling does not count). A `rack_pinion` coupling between a gear's axis
    /// and a lost gear's slider is untracked, with its coupling type.
    #[test]
    fn rack_links_and_untracked_rack_couplings() {
        let mut store = two_gears();
        store.gears.get_mut("g2").unwrap().joint = "g2 Slide".into();
        let rack = link("g1", "g2", kinds::RACK);
        store.links = vec![rack.clone()];
        let ids = BTreeMap::from([("g1 Axis".to_string(), 5), ("g2 Slide".to_string(), 10)]);
        for coupling in [(5, 10), (10, 5)] {
            let joints = Joints { ids: ids.clone(), links: vec![(coupling.0, coupling.1, "rack_pinion".into())], ratios: vec![Some(0.349066)] };
            assert!(store.check_links(&joints).is_empty(), "{coupling:?}");
            assert_eq!(store.links, std::slice::from_ref(&rack));
            assert!(store.untracked.is_empty(), "{:?}", store.untracked);
        }
        let joints = Joints { ids: ids.clone(), links: vec![(5, 10, "gear".into())], ..Joints::default() };
        assert_eq!(store.check_links(&joints), [rack]);
        assert!(store.links.is_empty());

        // g2 deleted by hand (its record gone, id below next_id): its slider still drives
        store.gears.remove("g2");
        let joints = Joints { ids, links: vec![(5, 10, "rack_pinion".into())], ratios: vec![Some(0.349066)] };
        store.check_links(&joints);
        let untracked = Untracked {
            joints: ["g1 Axis".into(), "g2 Slide".into()],
            gears: ["g1".into(), "g2".into()],
            ratio: Some(0.349066),
            coupling: "rack_pinion".into(),
        };
        assert_eq!(store.untracked, [untracked]);
    }

    #[test]
    fn check_links_keeps_links_of_gears_it_cannot_read() {
        let mut store = two_gears();
        store.links = vec![link("g1", "g7", kinds::GEAR), link("g7", "g2", kinds::SHAFT)];
        assert!(store.check_links(&Joints::default()).is_empty());
        assert_eq!(store.links.len(), 2);
        // a shaft link whose gear has no lock is lost: its joint is the base gear's shared axis
        store.links = vec![link("g1", "g2", kinds::SHAFT), link("g2", "g1", kinds::GEAR)];
        let joints = Joints { ids: BTreeMap::from([("g2 Axis".to_string(), 10)]), ..Joints::default() };
        assert_eq!(store.check_links(&joints), [link("g1", "g2", kinds::SHAFT), link("g2", "g1", kinds::GEAR)]);
    }

    #[test]
    fn mates_of_lists_every_partner_but_a_shaft_neighbour_sorted() {
        let mut store = three_gears();
        store.links = vec![
            link("g3", "g1", kinds::CROSSED),
            link("g1", "g2", kinds::GEAR),
            link("g1", "g4", kinds::SHAFT),
            link("g5", "g1", "rack"),
        ];
        // a link of a kind this version does not know (a later version's ring or rack) counts
        assert_eq!(store.mates_of("g1"), ["g2", "g3", "g5"]);
        assert_eq!(store.mates_of("g2"), ["g1"]);
        assert_eq!(store.mates_of("g5"), ["g1"]);
        assert!(store.mates_of("g4").is_empty());
    }

    #[test]
    fn untracked_links_are_gear_links_between_gears_joints_that_no_link_explains() {
        // g1 and g3 readable, g2 gone (ids below next_id 4), g9 never made
        let mut store = three_gears();
        store.gears.remove("g2");
        store.links.clear();
        let ids = BTreeMap::from([
            ("g1 Axis".to_string(), 5),
            ("g2 Axis".to_string(), 8),
            ("g3 Axis".to_string(), 15),
            ("Mine".to_string(), 20),
            ("g9 Axis".to_string(), 25),
        ]);
        let links = vec![(5, 15, "gear".into()), (15, 20, "gear".into()), (25, 15, "gear".into()), (8, 5, "gear".into()), (5, 15, "screw".into())];
        let joints = Joints { ids, links, ratios: vec![Some(-0.45), None, None, Some(-1.0), None] };
        store.check_links(&joints);
        let untracked = |a: &str, b: &str, ga: &str, gb: &str, ratio| Untracked {
            joints: [a.into(), b.into()],
            gears: [ga.into(), gb.into()],
            ratio,
            coupling: "gear".into(),
        };
        assert_eq!(store.untracked, [untracked("g1 Axis", "g3 Axis", "g1", "g3", Some(-0.45)), untracked("g2 Axis", "g1 Axis", "g2", "g1", Some(-1.0))]);
        // a stored link explains its joints' link, either way round, of any kind but shaft
        for kind in [kinds::GEAR, kinds::CROSSED, "ring"] {
            store.links = vec![link("g3", "g1", kind)];
            store.check_links(&joints);
            assert_eq!(store.untracked, [untracked("g2 Axis", "g1 Axis", "g2", "g1", Some(-1.0))], "{kind}");
        }
        store.links = vec![link("g1", "g3", kinds::SHAFT)];
        store.check_links(&joints);
        assert_eq!(store.untracked.len(), 2);
    }

    #[test]
    fn a_shaft_gear_link_is_explained_through_the_shared_axis() {
        // g2 locked on g1's shaft (joint g1 Axis), g3 meshing g2: SolidCraft links g1 Axis-g3 Axis
        let mut store = three_gears();
        let g2 = store.gears.get_mut("g2").unwrap();
        (g2.joint, g2.lock) = ("g1 Axis".into(), Some("g2 Shaft".into()));
        store.links = vec![link("g1", "g2", kinds::SHAFT), link("g2", "g3", kinds::GEAR)];
        let ids = BTreeMap::from([("g1 Axis".to_string(), 5), ("g2 Shaft".to_string(), 10), ("g3 Axis".to_string(), 15)]);
        let joints = Joints { ids, links: vec![(5, 15, "gear".into())], ratios: vec![Some(-0.45)] };
        store.check_links(&joints);
        assert!(store.untracked.is_empty(), "{:?}", store.untracked);
        // the base gear's record gone: its joint is still known by its name
        store.gears.remove("g1");
        store.check_links(&joints);
        assert!(store.untracked.is_empty(), "{:?}", store.untracked);
    }

    #[test]
    fn read_joints_reads_joint_list() {
        struct Listed;
        impl Host for Listed {
            fn run(&mut self, command: &str, params: Value) -> Result<Value, HostError> {
                assert_eq!((command, params), ("joint.list", json!({})));
                Ok(json!({
                    "joints": [{"id": 7, "name": "g1 Axis", "type": "revolute", "a": 0, "b": 2}, {"id": 9, "name": "g2 Axis"}, {"id": 4}],
                    "links": [{"a": 7, "b": 9, "coupling": {"type": "gear", "ra": 20.0, "rb": 40.0}, "ratio": -0.5}, {"a": 7}],
                }))
            }
            fn open_form(&mut self, _: &str, _: Value) -> Result<(), HostError> {
                Ok(())
            }
        }
        let joints = read_joints(&mut Listed).unwrap();
        assert_eq!(joints.ids, BTreeMap::from([("g1 Axis".to_string(), 7), ("g2 Axis".to_string(), 9)]));
        assert_eq!(joints.links, [(7, 9, "gear".to_string())]);
        assert_eq!(joints.ratios, [Some(-0.5)]);
    }

    #[test]
    fn an_unreadable_link_naming_a_dropped_gear_goes_with_it() {
        let (_, mut host) = broken_g2(None);
        host.document["links"] = json!([{"a": "g2", "b": 3}]);
        let mut store = Store::load(&mut host).unwrap();
        assert_eq!(store.unreadable_links.len(), 1);
        store.reconcile(&mut host).unwrap();
        assert!(store.unreadable_links.is_empty());
    }

    /// Only a document that holds nothing but the manual's record may lack `next_id` and
    /// `gears`; any other document without them, or one that is not an object, is unreadable.
    #[test]
    fn only_the_manuals_own_document_may_lack_the_gears() {
        let reply = |document: Value| json!({"document": document, "format": 1, "plugin_format": 1});
        let only_page = Store::from_reply(&reply(json!({"manual_page": {"sketches": []}}))).unwrap();
        assert!(only_page.gears.is_empty() && only_page.next_id == 1 && only_page.manual_page.is_some());
        for document in [json!({"links": []}), json!({"next_id": 2}), json!({"gears": {}, "manual_page": {}}), json!([1, 2]), json!("x")] {
            let e = Store::from_reply(&reply(document.clone())).unwrap_err();
            assert!(e.message.contains("cannot be read"), "{document}: {}", e.message);
        }
    }
}

