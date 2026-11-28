//! The plugin's data in the design (`storage@0.1`): every gear's specification and what the
//! plugin made for it, so later commands can find and edit it.

use crate::host::{Host, HostError, HostErrorKind};
use crate::params::Placement;
use gear_math::spec::GearSpec;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

/// One gear: its specification and the names of everything made for it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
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

/// The plugin's main document.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Store {
    /// The number of the next gear id.
    pub next_id: u32,
    pub gears: BTreeMap<String, GearRecord>,
    pub links: Vec<Link>,
}

impl Default for Store {
    fn default() -> Self {
        Store { next_id: 1, gears: BTreeMap::new(), links: Vec::new() }
    }
}

impl Store {
    /// Reads the store from the design; an empty one when the design has no gears data
    /// (`storage.get` answers `"document": null`).
    pub fn load(host: &mut dyn Host) -> Result<Store, HostError> {
        let reply = host.run("storage.get", json!({}))?;
        match &reply["document"] {
            Value::Null => Ok(Store::default()),
            document => serde_json::from_value(document.clone()).map_err(|e| HostError {
                kind: HostErrorKind::Other,
                message: format!("the gears data in this design cannot be read: {e}"),
            }),
        }
    }

    /// Writes the store into the design (one undo step with the rest of the run).
    pub fn save(&self, host: &mut dyn Host) -> Result<(), HostError> {
        let document = serde_json::to_value(self).map_err(|e| HostError {
            kind: HostErrorKind::Other,
            message: format!("the gears data cannot be written: {e}"),
        })?;
        host.run("storage.set", json!({"document": document}))?;
        Ok(())
    }

    /// Drops each gear whose body is no longer in the design, and every link naming it. Returns
    /// the ids dropped. The change is not saved here.
    pub fn reconcile(&mut self, host: &mut dyn Host) -> Result<Vec<String>, HostError> {
        let reply = host.run("inspect.measure", json!({"names_only": true}))?;
        // Each placement of a component has its own world name ("g1 Gear (Spur m2 z20:2)");
        // `definition` is the body's own name in its component.
        let present: BTreeSet<&str> = reply["bodies"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|b| [&b["definition"], &b["name"]])
            .filter_map(Value::as_str)
            .collect();
        let dropped: Vec<String> =
            self.gears.iter().filter(|(_, r)| !present.contains(r.body.as_str())).map(|(id, _)| id.clone()).collect();
        for id in &dropped {
            self.gears.remove(id);
        }
        self.links.retain(|l| !dropped.contains(&l.a) && !dropped.contains(&l.b));
        Ok(dropped)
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
    use crate::host::FakeHost;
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

    #[test]
    fn store_round_trip() {
        let mut helical = GearSpec { gear_type: GearType::Helical, teeth: 33, ..GearSpec::default() };
        helical.centre.bore = Bore::D { d: 6.0, flat_depth: 0.5 };
        let store = Store {
            next_id: 3,
            gears: BTreeMap::from([("g1".into(), record(1, GearSpec::default())), ("g2".into(), record(2, helical))]),
            links: vec![Link { a: "g1".into(), b: "g2".into(), kind: "mesh".into() }],
        };
        let mut host = FakeHost::default();
        store.save(&mut host).unwrap();
        assert_eq!(host.calls.len(), 1);
        assert_eq!(host.calls[0].0, "storage.set");
        assert!(host.document.is_object());
        assert_eq!(Store::load(&mut host).unwrap(), store);
        assert_eq!(host.calls[1].0, "storage.get");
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
        }
    }

    #[test]
    fn reconcile_drops_missing_body_and_its_links() {
        let mut store = three_gears();
        let mut host = FakeHost::default();
        host.bodies = vec!["g1 Gear".into(), "g3 Gear".into(), "Body1".into()];
        assert_eq!(store.reconcile(&mut host).unwrap(), ["g2"]);
        assert_eq!(store.gears.keys().collect::<Vec<_>>(), ["g1", "g3"]);
        assert_eq!(store.links.len(), 2);
        assert!(store.links.iter().all(|l| l.a != "g2" && l.b != "g2"));
        assert_eq!(store.next_id, 4);
        assert_eq!(host.calls, [("inspect.measure".to_string(), json!({"names_only": true}))]);

        host.bodies = vec!["g1 Gear".into()];
        assert_eq!(store.reconcile(&mut host).unwrap(), ["g3"]);
        assert!(store.links.is_empty());
    }

    #[test]
    fn reconcile_reads_the_definition_of_each_placement() {
        // A second placement of a component names its bodies "<body> (<occurrence>)".
        let mut store = three_gears();
        struct Placed;
        impl Host for Placed {
            fn run(&mut self, _: &str, _: Value) -> Result<Value, HostError> {
                Ok(json!({"bodies": [{"name": "g2 Gear (Spur m2 z20 (g2):2)", "definition": "g2 Gear"}], "body_count": 1}))
            }
            fn open_form(&mut self, _: &str, _: Value) -> Result<(), HostError> {
                Ok(())
            }
        }
        assert_eq!(store.reconcile(&mut Placed).unwrap(), ["g1", "g3"]);
        assert_eq!(store.gears.keys().collect::<Vec<_>>(), ["g2"]);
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
        assert_eq!(store, Store { next_id: 1, gears: BTreeMap::new(), links: Vec::new() });
        assert_eq!(store.new_id(), "g1");
        assert_eq!(store.new_id(), "g2");
        assert_eq!(store.next_id, 3);
    }
}
