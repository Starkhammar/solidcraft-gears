//! The plugin's data in the design (`storage@0.1`): every gear's specification and what the
//! plugin made for it, so later commands can find and edit it.

use crate::host::{Host, HostError, HostErrorKind};
use crate::params::Placement;
use gear_math::spec::GearSpec;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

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
