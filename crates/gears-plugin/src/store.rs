//! The plugin's data in the design (`storage@0.1`): every gear's specification and what the
//! plugin made for it, so later commands can find and edit it.
//!
//! A gear's specification is stored as its Create Gear parameters (`to_params`, with `pos_*` and
//! `axis`, without `gear_id`) and read back with `parse_create`, so the stored form is the
//! plugin's public parameter format, not the shape of its internal types.

use crate::host::{Host, HostError, HostErrorKind};
use crate::params::{parse_create, to_params, Placement};
use gear_math::spec::GearSpec;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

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
}

/// A relation between two gears, by id.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Link {
    pub a: String,
    pub b: String,
    pub kind: String,
}

/// The data format the design's gears data was saved in, and the one this plugin writes, as
/// `storage.get` reports them (`format` is null in a design without gears data).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Formats {
    pub data: Option<u64>,
    pub plugin: Option<u64>,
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
}

impl Default for Store {
    fn default() -> Self {
        Store { next_id: 1, gears: BTreeMap::new(), links: Vec::new(), formats: Formats::default() }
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
}

/// The document as `storage.set` writes it.
#[derive(Serialize, Deserialize)]
struct StoredDocument {
    next_id: u32,
    gears: BTreeMap<String, StoredRecord>,
    links: Vec<Link>,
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
        let formats = Formats { data: reply["format"].as_u64(), plugin: reply["plugin_format"].as_u64() };
        if let (Some(data), Some(plugin)) = (formats.data, formats.plugin) {
            if data > plugin {
                return Err(failed(format!(
                    "the gears data in this design was saved by a newer version of Gears (data format {data}, this version reads {plugin}): update the plugin"
                )));
            }
        }
        let document = match &reply["document"] {
            Value::Null => return Ok(Store { formats, ..Store::default() }),
            document => document,
        };
        let stored: StoredDocument = serde_json::from_value(document.clone())
            .map_err(|e| failed(format!("the gears data in this design cannot be read: {e}")))?;
        let mut gears = BTreeMap::new();
        for (id, r) in stored.gears {
            let params = parse_create(&r.spec)
                .map_err(|e| failed(format!("gear {id} in this design cannot be read: {}: {}", e.field, e.reason)))?;
            let record = GearRecord {
                spec: params.spec,
                placement: params.placement,
                component: r.component,
                occurrence: r.occurrence,
                body: r.body,
                joint: r.joint,
                features: r.features,
                sketches: r.sketches,
            };
            gears.insert(id, record);
        }
        Ok(Store { next_id: stored.next_id, gears, links: stored.links, formats })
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
                };
                (id.clone(), stored)
            })
            .collect();
        let document = StoredDocument { next_id: self.next_id, gears, links: self.links.clone() };
        let document = serde_json::to_value(document).map_err(|e| failed(format!("the gears data cannot be written: {e}")))?;
        host.run("storage.set", json!({"document": document}))?;
        Ok(())
    }

    /// Checks every gear against its component (`component.list`): a gear whose component is
    /// gone, or holds no body, is dropped with every link naming it; a gear whose component holds
    /// its body under another name (the user renamed it) is kept, its `body` refreshed. Nothing
    /// is saved here.
    pub fn reconcile(&mut self, host: &mut dyn Host) -> Result<Reconciled, HostError> {
        let reply = host.run("component.list", json!({}))?;
        let mut bodies: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for c in reply["components"].as_array().into_iter().flatten() {
            if let Some(name) = c["name"].as_str() {
                let names = c["bodies"].as_array().into_iter().flatten().filter_map(Value::as_str);
                bodies.entry(name).or_insert_with(|| names.collect());
            }
        }
        let mut result = Reconciled::default();
        for (id, record) in self.gears.iter_mut() {
            match bodies.get(record.component.as_str()).map(Vec::as_slice) {
                None | Some([]) => result.dropped.push(id.clone()),
                Some(names) if names.contains(&record.body.as_str()) => {}
                Some(names) => {
                    record.body = names[0].to_string();
                    result.refreshed.push(id.clone());
                }
            }
        }
        for id in &result.dropped {
            self.gears.remove(id);
        }
        self.links.retain(|l| !result.dropped.contains(&l.a) && !result.dropped.contains(&l.b));
        Ok(result)
    }

    /// The id of the gear whose body is `body`, as a selection names it.
    /// The first placement of a component names its bodies plainly ("g1 Gear"), every other one
    /// adds the placement ("g1 Gear (Spur m2 z20:2)").
    pub fn find_by_body(&self, body: &str) -> Option<&str> {
        self.gears
            .iter()
            .find(|(_, r)| {
                body == r.body
                    || body
                        .strip_prefix(r.body.as_str())
                        .and_then(|rest| rest.strip_prefix(" ("))
                        .and_then(|rest| rest.strip_suffix(')'))
                        .and_then(|placement| placement.strip_prefix(r.component.as_str()))
                        .and_then(|n| n.strip_prefix(':'))
                        .is_some_and(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()))
            })
            .map(|(id, _)| id.as_str())
    }

    /// A fresh gear id: "g1", "g2", ...
    pub fn new_id(&mut self) -> String {
        let id = format!("g{}", self.next_id);
        self.next_id += 1;
        id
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
        assert_eq!(back.formats, Formats { data: Some(1), plugin: Some(1) });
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
    fn unreadable_record_names_the_gear() {
        let mut host = FakeHost::default();
        two_gears().save(&mut host).unwrap();
        host.document["gears"]["g2"]["spec"]["teeth"] = json!("many");
        let e = Store::load(&mut host).unwrap_err();
        assert_eq!(e.kind, HostErrorKind::CommandFailed);
        assert!(e.message.contains("gear g2") && e.message.contains("teeth"), "{}", e.message);
        host.document = json!({"gears": 5});
        let e = Store::load(&mut host).unwrap_err();
        assert_eq!(e.kind, HostErrorKind::CommandFailed);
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
        assert_eq!(store, Store { formats: Formats { data: None, plugin: Some(1) }, ..Store::default() });
        assert_eq!((store.next_id, store.gears.len(), store.links.len()), (1, 0, 0));
        assert_eq!(store.new_id(), "g1");
        assert_eq!(store.new_id(), "g2");
        assert_eq!(store.next_id, 3);
    }
}
