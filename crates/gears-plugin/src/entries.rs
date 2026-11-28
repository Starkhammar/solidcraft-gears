//! The plugin's entries, against any host.

use crate::build::assembly::{begin_component, finish_component};
use crate::build::centre::build_centre;
use crate::build::teeth::build_teeth;
use crate::frame::Frame;
use crate::host::{Host, HostError};
use crate::params::parse_create;
use crate::store::{GearRecord, Store};
use gear_math::dims::cyl_dims;
use gear_math::spec::{GearSpec, GearType, SpecError};
use gear_math::warnings::warnings;
use serde_json::{json, Value};

/// Why an entry failed: its parameters (named by field), or a SolidCraft command.
#[derive(Debug, PartialEq)]
pub enum EntryError {
    Invalid(SpecError),
    Host(HostError),
}

impl From<HostError> for EntryError {
    fn from(e: HostError) -> Self {
        EntryError::Host(e)
    }
}

/// Runs `entry` with its parameters and returns its reply.
pub fn execute(host: &mut dyn Host, entry: &str, params: &Value) -> Result<Value, EntryError> {
    match entry {
        "create" => create(host, params),
        other => Err(EntryError::Invalid(SpecError { field: "entry", reason: format!("unknown entry {other}") })),
    }
}

/// Create Gear: builds the gear in its own component on a revolute joint and saves its
/// specification in the design. The parameters are checked before any host call.
fn create(host: &mut dyn Host, params: &Value) -> Result<Value, EntryError> {
    let params = parse_create(params).map_err(EntryError::Invalid)?;
    let spec = &params.spec;
    let placement = params.placement;
    let preview = host.is_preview()?;
    let mut store = Store::load(host)?;
    let id = store.new_id();
    let frame = Frame::new(placement.origin, placement.axis);
    let dims = cyl_dims(spec);

    let (component, occurrence) = begin_component(host, &id, &component_name(spec, &id))?;
    let mut built = build_teeth(host, &id, spec, &frame, preview)?;
    build_centre(host, &id, spec, &dims, &frame, &mut built, preview)?;
    let joint = finish_component(host, &id, &occurrence, &frame)?;

    let record = GearRecord {
        spec: spec.clone(),
        placement,
        component: component.clone(),
        occurrence,
        body: built.body.clone(),
        joint: joint.clone(),
        features: built.features,
        sketches: built.sketches,
    };
    store.gears.insert(id.clone(), record);
    store.save(host)?;
    // Also in a preview: the first preview drawn applies the run's last view command.
    host.run("view.fit", json!({}))?;

    let warnings: Vec<Value> =
        warnings(spec, &dims).into_iter().map(|w| json!({"code": w.code, "message": w.message})).collect();
    Ok(json!({
        "gear": id,
        "component": component,
        "body": built.body,
        "joint": joint,
        "dims": {
            "pitch_diameter": 2.0 * dims.pitch_r,
            "tip_diameter": 2.0 * dims.tip_r,
            "root_diameter": 2.0 * dims.root_r,
            "base_diameter": 2.0 * dims.base_r,
            "profile_shift": dims.x,
        },
        "warnings": warnings,
    }))
}

/// "Spur m2 z20", "Helical m2 z20 β20", "Herringbone m2 z20 β20"; from the second gear on the id
/// is appended, "Spur m2 z20 (g2)", so names stay unique.
fn component_name(spec: &GearSpec, id: &str) -> String {
    let (kind, helix) = match spec.gear_type {
        GearType::Spur => ("Spur", String::new()),
        GearType::Helical => ("Helical", format!(" β{}", spec.helix_angle_deg)),
        GearType::Herringbone => ("Herringbone", format!(" β{}", spec.helix_angle_deg)),
    };
    let name = format!("{kind} m{} z{}{helix}", spec.module, spec.teeth);
    if id == "g1" {
        name
    } else {
        format!("{name} ({id})")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::Axis;
    use crate::host::FakeHost;
    use crate::params::{parse_create, Placement};
    use crate::store::Store;
    use serde_json::json;

    fn commands(host: &FakeHost) -> Vec<&str> {
        host.calls.iter().map(|(c, _)| c.as_str()).collect()
    }

    fn find<'a>(host: &'a FakeHost, command: &str) -> Vec<&'a Value> {
        host.calls.iter().filter(|(c, _)| c == command).map(|(_, p)| p).collect()
    }

    #[test]
    fn create_makes_component_and_joint_around_the_build() {
        let mut host = FakeHost::default();
        let reply = execute(&mut host, "create", &json!({"pos_x": 30, "axis": "Y"})).unwrap();
        let order = commands(&host);
        let create = order.iter().position(|c| *c == "component.create").unwrap();
        let first_sketch = order.iter().position(|c| *c == "sketch.create").unwrap();
        let parent = order.iter().position(|c| *c == "component.activate.parent").unwrap();
        let last_feature = order.iter().rposition(|c| c.starts_with("solid.")).unwrap();
        assert!(create < first_sketch && last_feature < parent);
        assert_eq!(
            find(&host, "component.create")[0],
            &json!({"name": "Spur m2 z20", "parent": "root", "activate": true})
        );
        assert_eq!(
            find(&host, "occurrence.ground")[0],
            &json!({"occurrence": "Spur m2 z20:1", "grounded": false})
        );
        assert_eq!(
            find(&host, "joint.as_built")[0],
            &json!({"type": "revolute", "a": 0, "b": "Spur m2 z20:1",
                    "at": {"point": [30.0, 0.0, 0.0], "z": [0.0, 1.0, 0.0]}, "name": "g1 Axis"})
        );
        assert_eq!(reply["gear"], "g1");
        assert_eq!(reply["component"], "Spur m2 z20");
        assert_eq!(reply["body"], "g1 Gear");
        assert_eq!(reply["joint"], "g1 Axis");
        assert_eq!(reply["dims"]["pitch_diameter"], 40.0);
        assert_eq!(reply["dims"]["tip_diameter"], 44.0);
        assert_eq!(reply["dims"]["root_diameter"], 35.0);
        assert_eq!(reply["dims"]["profile_shift"], 0.0);
        assert!((reply["dims"]["base_diameter"].as_f64().unwrap() - 40.0 * 20f64.to_radians().cos()).abs() < 1e-9);
        assert_eq!(reply["warnings"], json!([]));
        assert_eq!(*order.last().unwrap(), "view.fit");
    }

    #[test]
    fn second_gear_gets_g2_and_suffixed_name() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        host.calls.clear();
        let reply = execute(&mut host, "create", &json!({"type": "helical", "pos_x": 50})).unwrap();
        assert_eq!(reply["gear"], "g2");
        assert_eq!(reply["component"], "Helical m2 z20 β20 (g2)");
        assert_eq!(reply["body"], "g2 Gear");
        assert_eq!(reply["joint"], "g2 Axis");
        assert_eq!(find(&host, "component.create")[0]["name"], "Helical m2 z20 β20 (g2)");
        assert_eq!(find(&host, "joint.as_built")[0]["b"], "Helical m2 z20 β20 (g2):1");
        assert!(host.calls.iter().all(|(_, p)| p.get("name").and_then(Value::as_str).is_none_or(|n| !n.starts_with("g1 "))));
        let store = Store::load(&mut host).unwrap();
        assert_eq!(store.gears.keys().collect::<Vec<_>>(), ["g1", "g2"]);
        assert_eq!(store.next_id, 3);
    }

    #[test]
    fn component_names_follow_type_module_and_teeth() {
        let mut host = FakeHost::default();
        let name = |host: &mut FakeHost, params: Value| execute(host, "create", &params).unwrap()["component"].clone();
        assert_eq!(name(&mut host, json!({"type": "herringbone", "module": 1.5, "teeth": 31, "helix_angle": 30})), "Herringbone m1.5 z31 β30");
        assert_eq!(name(&mut host, json!({"module": 0.8, "teeth": 12})), "Spur m0.8 z12 (g2)");
    }

    #[test]
    fn create_saves_record_with_all_feature_names() {
        let mut host = FakeHost::default();
        let params = json!({"type": "spur", "teeth": 40, "tooth_chamfer": 0.5, "hub": true, "hub_diameter": 18, "hub_height": 8,
                            "set_screw": "M3", "nut_trap": true, "body_style": "holes", "pos_z": 5});
        execute(&mut host, "create", &params).unwrap();
        let features: Vec<String> = host
            .calls
            .iter()
            .filter(|(c, _)| c.starts_with("solid."))
            .map(|(_, p)| p["name"].as_str().unwrap().to_string())
            .collect();
        let sketches: Vec<String> =
            find(&host, "sketch.create").iter().map(|p| p["name"].as_str().unwrap().to_string()).collect();
        assert!(features.len() >= 6, "{features:?}");
        // saved once, just before the final view command
        let order = commands(&host);
        assert_eq!(order.iter().filter(|c| **c == "storage.set").count(), 1);
        assert_eq!(order[order.len() - 2..], ["storage.set", "view.fit"]);

        let store = Store::load(&mut host).unwrap();
        let record = &store.gears["g1"];
        let expected = parse_create(&params).unwrap();
        assert_eq!(record.spec, expected.spec);
        assert_eq!(record.placement, Placement { origin: [0.0, 0.0, 5.0], axis: Axis::Z });
        assert_eq!(record.component, "Spur m2 z40");
        assert_eq!(record.occurrence, "Spur m2 z40:1");
        assert_eq!(record.body, "g1 Gear");
        assert_eq!(record.joint, "g1 Axis");
        let sorted = |mut v: Vec<String>| {
            v.sort();
            v
        };
        assert_eq!(sorted(record.features.clone()), sorted(features));
        assert_eq!(sorted(record.sketches.clone()), sorted(sketches));
    }

    #[test]
    fn preview_run_also_fits_view() {
        // plugins.md "Preview": the first successful preview applies the run's last view command.
        let mut host = FakeHost::previewing();
        let reply = execute(&mut host, "create", &json!({"type": "herringbone"})).unwrap();
        assert_eq!(find(&host, "solid.mirror")[0]["combine"], false);
        assert_eq!(reply["body"], "g1 Gear");
        assert_eq!(find(&host, "joint.as_built").len(), 1);
        assert_eq!(*commands(&host).last().unwrap(), "view.fit");
    }

    #[test]
    fn invalid_params_make_no_host_calls() {
        for (params, field) in [
            (json!({"bore_diameter": 40}), "bore_diameter"),
            (json!({"teeth": "many"}), "teeth"),
            (json!({"type": "bevel"}), "type"),
        ] {
            let mut host = FakeHost::default();
            match execute(&mut host, "create", &params) {
                Err(EntryError::Invalid(e)) => assert_eq!(e.field, field),
                other => panic!("{params}: {other:?}"),
            }
            assert!(host.calls.is_empty(), "{params}: {:?}", host.calls);
        }
    }

    #[test]
    fn unknown_entry_is_invalid() {
        let mut host = FakeHost::default();
        match execute(&mut host, "explode", &json!({})) {
            Err(EntryError::Invalid(e)) => assert_eq!(e.field, "entry"),
            other => panic!("{other:?}"),
        }
        assert!(host.calls.is_empty());
    }

    #[test]
    fn preview_failure_is_an_error() {
        struct NoPreview(FakeHost);
        impl Host for NoPreview {
            fn run(&mut self, command: &str, params: Value) -> Result<Value, HostError> {
                if command == "plugin.preview" {
                    return Err(HostError { kind: crate::host::HostErrorKind::CommandFailed, message: "plugin.preview: refused".into() });
                }
                self.0.run(command, params)
            }
            fn open_form(&mut self, _: &str, _: Value) -> Result<(), HostError> {
                Ok(())
            }
        }
        let mut host = NoPreview(FakeHost::default());
        assert!(matches!(execute(&mut host, "create", &json!({})), Err(EntryError::Host(_))));
        assert!(host.0.calls.is_empty());
    }
}
