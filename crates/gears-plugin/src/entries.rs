//! The plugin's entries, against any host.

use crate::build::assembly::{begin_component, component_frame, finish_component, remove_geometry, rename_component};
use crate::build::centre::build_centre;
use crate::build::teeth::build_teeth;
use crate::frame::Frame;
use crate::host::{Host, HostError};
use crate::params::{parse_create, to_params, Placement};
use crate::store::{GearRecord, Store};
use gear_math::dims::{cyl_dims, CylDims};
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

/// The message SolidCraft shows for a refused parameter, which shows only the reason: the reason
/// as it is when it already starts with the field (its key, or the key with spaces for
/// underscores, as a whole word), else the key, a colon and the reason.
pub fn refusal_message(e: &SpecError) -> String {
    let starts_with_field = [e.field.to_string(), e.field.replace('_', " ")].iter().any(|f| {
        e.reason.strip_prefix(f.as_str()).is_some_and(|rest| !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_'))
    });
    if starts_with_field {
        e.reason.clone()
    } else {
        format!("{}: {}", e.field, e.reason)
    }
}

/// Runs `entry` with its parameters and returns its reply.
pub fn execute(host: &mut dyn Host, entry: &str, params: &Value) -> Result<Value, EntryError> {
    match entry {
        "create" => create(host, params),
        "edit" => edit(host, params),
        "list" => list(host),
        other => Err(EntryError::Invalid(SpecError { field: "entry", reason: format!("unknown entry {other}") })),
    }
}

/// Create Gear: builds the gear in its own component on a revolute joint and saves its
/// specification in the design. With `gear_id` it rebuilds that gear in place instead. The
/// parameters are checked before any host call.
fn create(host: &mut dyn Host, raw: &Value) -> Result<Value, EntryError> {
    let params = parse_create(raw).map_err(EntryError::Invalid)?;
    let spec = &params.spec;
    let preview = host.is_preview()?;
    let mut store = Store::load(host)?;
    // Gears whose component or body is gone are dropped, and renamed bodies refreshed, before
    // any lookup; the save below keeps that.
    store.reconcile(host)?;
    let dims = cyl_dims(spec);
    let mut notes = Vec::new();

    let (id, record) = match &params.gear_id {
        None => {
            let id = store.new_id();
            let placement = params.placement.clone();
            let frame = Frame::new(placement.origin, placement.axis);
            let (component, occurrence) = begin_component(host, &id, &component_name(spec, &id))?;
            let mut built = build_teeth(host, &id, spec, &frame, preview)?;
            build_centre(host, &id, spec, &dims, &frame, &mut built, preview)?;
            let joint = finish_component(host, &id, &occurrence, &frame)?;
            let record = GearRecord {
                spec: spec.clone(),
                placement,
                component,
                occurrence,
                body: built.body,
                joint,
                features: built.features,
                sketches: built.sketches,
            };
            (id, record)
        }
        Some(id) => {
            let Some(old) = store.gears.get(id) else {
                return Err(unknown_gear_id(id));
            };
            if moves_the_gear(raw, &params.placement, &old.placement) {
                notes.push(json!({"code": "placement_ignored", "message": PLACEMENT_IGNORED}));
            }
            (id.clone(), rebuild(host, id, old, spec, &dims, preview)?)
        }
    };
    let reply = json!({
        "gear": id,
        "component": record.component,
        "body": record.body,
        "joint": record.joint,
        "dims": {
            "pitch_diameter": 2.0 * dims.pitch_r,
            "tip_diameter": 2.0 * dims.tip_r,
            "root_diameter": 2.0 * dims.root_r,
            "base_diameter": 2.0 * dims.base_r,
            "profile_shift": dims.x,
        },
        "warnings": warnings(spec, &dims)
            .into_iter()
            .map(|w| json!({"code": w.code, "message": w.message}))
            .chain(notes)
            .collect::<Vec<_>>(),
    });
    store.gears.insert(id, record);
    store.save(host)?;
    // Also in a preview: the first preview drawn applies the run's last view command.
    host.run("view.fit", json!({}))?;
    Ok(reply)
}

const PLACEMENT_IGNORED: &str =
    "a gear cannot be moved by editing it: the rebuild keeps its position and axis, so pos_x, pos_y, pos_z and axis were not applied";

/// Whether the create params `raw` ask for a placement other than `stored`: a key left out
/// asks for nothing.
fn moves_the_gear(raw: &Value, asked: &Placement, stored: &Placement) -> bool {
    let given = |key: &str| raw.get(key).is_some();
    (0..3).any(|i| given(["pos_x", "pos_y", "pos_z"][i]) && asked.origin[i] != stored.origin[i])
        || (given("axis") && asked.axis != stored.axis)
}

/// Rebuilds gear `id` with `spec` inside its own component, where it stands: the component, its
/// placement and the joint are kept, so `pos_*` and `axis` of the new params do not apply. The
/// gear is built in its component's frame, so a gear its joint has turned rebuilds turned. When
/// the type, module, tooth count or helix angle change, the component takes the name a new gear
/// of `spec` would get. Returns the updated record.
fn rebuild(
    host: &mut dyn Host,
    id: &str,
    old: &GearRecord,
    spec: &GearSpec,
    dims: &CylDims,
    preview: bool,
) -> Result<GearRecord, HostError> {
    let frame = component_frame(host, id, old)?;
    host.run("component.activate", json!({"component": old.component}))?;
    remove_geometry(host, id, old)?;
    let mut built = build_teeth(host, id, spec, &frame, preview)?;
    build_centre(host, id, spec, dims, &frame, &mut built, preview)?;
    host.run("component.activate.parent", json!({}))?;
    let name = component_name(spec, id);
    let (component, occurrence) = if name != component_name(&old.spec, id) {
        rename_component(host, id, old, &name)?
    } else {
        (old.component.clone(), old.occurrence.clone())
    };
    Ok(GearRecord {
        spec: spec.clone(),
        component,
        occurrence,
        body: built.body,
        features: built.features,
        sketches: built.sketches,
        ..old.clone()
    })
}

fn unknown_gear_id(id: &str) -> EntryError {
    EntryError::Invalid(SpecError { field: "gear_id", reason: format!("there is no gear {id} in this design") })
}

/// List Gears: every gear in the design with its parameters, after dropping the gears whose
/// component or body is gone. A read entry: the dropped gears and current body names are
/// reported, not saved.
fn list(host: &mut dyn Host) -> Result<Value, EntryError> {
    let mut store = Store::load(host)?;
    let dropped = store.reconcile(host)?.dropped;
    let gears: Vec<Value> = store
        .gears
        .iter()
        .map(|(id, r)| {
            json!({
                "gear": id,
                "component": r.component,
                "body": r.body,
                "joint": r.joint,
                "spec": to_params(&r.spec, &r.placement, None),
            })
        })
        .collect();
    let links: Vec<Value> = store.links.iter().map(|l| json!({"a": l.a, "b": l.b, "kind": l.kind})).collect();
    Ok(json!({"gears": gears, "links": links, "dropped": dropped}))
}

const EDIT_NOTE: &str = "call gears.create with these params and gear_id to change the gear";

/// Edit Gear. A picked gear body (the dialog) opens the Create Gear form with the gear's saved
/// values and its id. `gear_id` (a script) replies with those params instead: SolidCraft fails a
/// whole scripted run that calls `forms.open` (commands.md), so it is not called there.
fn edit(host: &mut dyn Host, params: &Value) -> Result<Value, EntryError> {
    let invalid = |field, reason: String| EntryError::Invalid(SpecError { field, reason });
    let picks = params.get("gear").and_then(Value::as_array).filter(|p| !p.is_empty());
    let gear_id = match params.get("gear_id") {
        None => None,
        Some(v) => Some(v.as_str().ok_or_else(|| invalid("gear_id", "gear_id must be text".into()))?),
    };
    let body = match (picks, gear_id) {
        (Some(_), Some(_)) => return Err(invalid("gear", "pick a gear or give gear_id, not both".into())),
        (None, None) => return Err(invalid("gear", "pick the gear to edit".into())),
        (None, Some(_)) => None,
        (Some(picks), None) => Some(
            match picks.as_slice() {
                [pick] if pick["type"] == "body" => pick["name"].as_str(),
                _ => None,
            }
            .ok_or_else(|| invalid("gear", "pick one gear body".into()))?,
        ),
    };
    let mut store = Store::load(host)?;
    let reconciled = store.reconcile(host)?;
    let id = match (body, gear_id) {
        (Some(body), _) => store.find_by_body(body).ok_or_else(|| invalid("gear", format!("{body} was not made by Gears")))?,
        (None, Some(id)) => store.gears.get_key_value(id).map(|(k, _)| k.as_str()).ok_or_else(|| unknown_gear_id(id))?,
        (None, None) => unreachable!("refused above"),
    };
    let record = &store.gears[id];
    let form = to_params(&record.spec, &record.placement, Some(id));
    let id = id.to_string();
    if reconciled.changed() {
        store.save(host)?;
    }
    if body.is_none() {
        return Ok(json!({"gear": id, "params": form, "note": EDIT_NOTE}));
    }
    host.open_form("create", form)?;
    Ok(json!({"gear": id}))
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
    use crate::host::HostErrorKind;
    use crate::params::Placement;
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

    fn invalid_field(result: Result<Value, EntryError>) -> SpecError {
        match result {
            Err(EntryError::Invalid(e)) => e,
            other => panic!("expected invalid input, got {other:?}"),
        }
    }

    fn body_pick(name: &str) -> Value {
        json!({"gear": [{"type": "body", "name": name}]})
    }

    #[test]
    fn list_reports_dropped() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        execute(&mut host, "create", &json!({"type": "helical", "teeth": 31, "pos_x": 50})).unwrap();
        host.parts[0].bodies.clear();
        host.calls.clear();
        let reply = execute(&mut host, "list", &json!({})).unwrap();
        let record = Store::load(&mut host).unwrap().gears["g2"].clone();
        assert_eq!(
            reply,
            json!({
                "gears": [{"gear": "g2", "component": "Helical m2 z31 β20 (g2)", "body": "g2 Gear", "joint": "g2 Axis",
                           "spec": to_params(&record.spec, &record.placement, None)}],
                "links": [],
                "dropped": ["g1"],
            })
        );
        assert_eq!(reply["gears"][0]["spec"]["teeth"], 31);
        // a read entry does not save
        assert!(!commands(&host).contains(&"storage.set"));
    }

    #[test]
    fn edit_unknown_body_is_refused() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        let e = invalid_field(execute(&mut host, "edit", &body_pick("Body1")));
        assert_eq!((e.field, e.reason.as_str()), ("gear", "Body1 was not made by Gears"));
        assert!(host.forms.is_empty());
    }

    #[test]
    fn edit_needs_exactly_one_gear() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        assert_eq!(invalid_field(execute(&mut host, "edit", &json!({}))).field, "gear");
        assert_eq!(invalid_field(execute(&mut host, "edit", &json!({"gear": []}))).field, "gear");
        let both = json!({"gear": [{"type": "body", "name": "g1 Gear"}], "gear_id": "g1"});
        assert_eq!(invalid_field(execute(&mut host, "edit", &both)).field, "gear");
        assert_eq!(invalid_field(execute(&mut host, "edit", &json!({"gear": [{"type": "face", "body": "g1 Gear", "index": 2}]}))).field, "gear");
        assert_eq!(invalid_field(execute(&mut host, "edit", &json!({"gear_id": "g9"}))).field, "gear_id");
        assert!(host.forms.is_empty());
    }

    #[test]
    fn edit_opens_create_form_with_saved_params_and_id() {
        let mut host = FakeHost::default();
        let params = json!({"teeth": 31, "hub": true, "pos_x": 30, "axis": "Y"});
        execute(&mut host, "create", &params).unwrap();
        let reply = execute(&mut host, "edit", &body_pick("g1 Gear")).unwrap();
        let saved = parse_create(&params).unwrap();
        assert_eq!(host.forms, [("create".to_string(), to_params(&saved.spec, &saved.placement, Some("g1")))]);
        let form = &host.forms[0].1;
        assert_eq!((form["gear_id"].as_str(), form["teeth"].as_u64(), form["pos_x"].as_f64()), (Some("g1"), Some(31), Some(30.0)));
        assert_eq!(reply["gear"], "g1");
        // the form's params read back as the saved gear
        let back = parse_create(form).unwrap();
        assert_eq!((back.spec, back.placement, back.gear_id.as_deref()), (saved.spec, saved.placement, Some("g1")));
    }

    #[test]
    fn edit_by_gear_id_returns_params_without_a_form() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({"teeth": 24})).unwrap();
        // forms.open would fail the whole scripted run, so it must not be called
        host.form_refusal = Some(HostError { kind: HostErrorKind::Other, message: "interactive_required".into() });
        let reply = execute(&mut host, "edit", &json!({"gear_id": "g1"})).unwrap();
        let record = Store::load(&mut host).unwrap().gears["g1"].clone();
        assert_eq!(
            reply,
            json!({"gear": "g1", "params": to_params(&record.spec, &record.placement, Some("g1")),
                   "note": "call gears.create with these params and gear_id to change the gear"})
        );
        assert_eq!(reply["params"]["teeth"], 24);
        assert!(host.forms.is_empty());
    }

    #[test]
    fn edit_pick_propagates_a_form_refusal() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        let refusal = HostError { kind: HostErrorKind::Other, message: "interactive_required".into() };
        host.form_refusal = Some(refusal.clone());
        assert_eq!(execute(&mut host, "edit", &body_pick("g1 Gear")), Err(EntryError::Host(refusal)));
    }

    #[test]
    fn rebuild_keeps_joint_and_placement_and_renames_component() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({"pos_x": 30})).unwrap();
        let before = Store::load(&mut host).unwrap().gears["g1"].clone();
        host.calls.clear();
        let reply = execute(&mut host, "create", &json!({"gear_id": "g1", "face_width": 20, "teeth": 30, "pos_x": 99, "axis": "X"})).unwrap();

        let order = commands(&host);
        for absent in ["component.create", "occurrence.ground", "joint.as_built"] {
            assert!(!order.contains(&absent), "{absent} in {order:?}");
        }
        assert_eq!(find(&host, "component.activate"), [&json!({"component": "Spur m2 z20"})]);
        assert_eq!(find(&host, "timeline.delete"), [&json!({"features": ["g1 Teeth", "g1 Bore", "g1 Profile", "g1 Bore"]})]);
        let at = |c: &str| order.iter().position(|o| *o == c).unwrap();
        assert!(at("component.activate") < at("timeline.delete"));
        assert!(at("timeline.delete") < at("sketch.create"));
        let last_feature = order.iter().rposition(|c| c.starts_with("solid.")).unwrap();
        assert!(last_feature < at("component.activate.parent"));
        assert!(at("component.activate.parent") < at("storage.set"));
        assert_eq!(*order.last().unwrap(), "view.fit");
        // built where the gear stands, not at the new pos_x and axis
        assert_eq!(find(&host, "sketch.create")[0]["plane"]["origin"], json!([30.0, 0.0, 0.0]));
        assert_eq!(find(&host, "solid.extrude")[0]["distance"], 20.0);
        // every feature and sketch is named "g1 <role>" (the component's name is not)
        assert!(host
            .calls
            .iter()
            .filter(|(c, _)| c != "component.rename")
            .all(|(_, p)| p.get("name").and_then(Value::as_str).is_none_or(|n| n.starts_with("g1 "))));

        // 30 teeth: the component takes the name a new gear of that spec gets
        assert_eq!(find(&host, "component.rename"), [&json!({"component": "Spur m2 z20", "name": "Spur m2 z30"})]);
        assert!(at("component.activate.parent") < at("component.rename") && at("component.rename") < at("storage.set"));
        assert_eq!((&reply["gear"], &reply["component"], &reply["body"], &reply["joint"]), (&json!("g1"), &json!("Spur m2 z30"), &json!("g1 Gear"), &json!("g1 Axis")));
        assert_eq!(reply["dims"]["pitch_diameter"], 60.0);
        // pos_x and axis were sent and differ from where the gear stands
        assert_eq!(reply["warnings"][0]["code"], "placement_ignored");
        let store = Store::load(&mut host).unwrap();
        assert_eq!(store.gears.len(), 1);
        assert_eq!(store.next_id, 2);
        let after = &store.gears["g1"];
        assert_eq!((after.spec.face_width, after.spec.teeth), (20.0, 30));
        assert_eq!(after.placement, before.placement);
        assert_eq!((&after.component, &after.occurrence), (&"Spur m2 z30".to_string(), &"Spur m2 z30:1".to_string()));
        assert_eq!((&after.joint, &after.body), (&before.joint, &before.body));
        assert!(after.features.contains(&"g1 Teeth".to_string()) && after.sketches.contains(&"g1 Profile".to_string()));
    }

    #[test]
    fn rebuild_renames_the_component_only_when_its_name_changes() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        execute(&mut host, "create", &json!({"pos_x": 50})).unwrap();
        // width and bore: no rename
        host.calls.clear();
        execute(&mut host, "create", &json!({"gear_id": "g2", "face_width": 20, "bore_type": "none"})).unwrap();
        assert!(find(&host, "component.rename").is_empty());
        // type, module, teeth and helix angle are in the name; g2 keeps its id suffix
        for (params, name) in [
            (json!({"gear_id": "g2", "type": "helical"}), "Helical m2 z20 β20 (g2)"),
            (json!({"gear_id": "g2", "type": "helical", "helix_angle": 25}), "Helical m2 z20 β25 (g2)"),
            (json!({"gear_id": "g2", "type": "helical", "helix_angle": 25, "module": 1.5}), "Helical m1.5 z20 β25 (g2)"),
            (json!({"gear_id": "g2", "type": "spur", "module": 1.5, "teeth": 21}), "Spur m1.5 z21 (g2)"),
        ] {
            let before = Store::load(&mut host).unwrap().gears["g2"].component.clone();
            host.calls.clear();
            let reply = execute(&mut host, "create", &params).unwrap();
            assert_eq!(find(&host, "component.rename"), [&json!({"component": before, "name": name})], "{params}");
            assert_eq!(reply["component"], name);
            let after = Store::load(&mut host).unwrap().gears["g2"].clone();
            assert_eq!((after.component.as_str(), after.occurrence), (name, format!("{name}:1")));
            // the next rebuild finds the renamed component and its placement
            assert!(host.parts.iter().any(|p| p.name == name));
        }
        execute(&mut host, "create", &json!({"gear_id": "g2", "module": 1.5, "teeth": 21, "face_width": 5})).unwrap();
    }

    #[test]
    fn rebuild_warns_only_when_the_params_move_the_gear() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({"pos_x": 30, "axis": "Y"})).unwrap();
        let codes = |host: &mut FakeHost, params: Value| -> Vec<Value> {
            let reply = execute(host, "create", &params).unwrap();
            reply["warnings"].as_array().unwrap().iter().map(|w| w["code"].clone()).collect()
        };
        // left out, or the same as stored: no warning
        assert!(codes(&mut host, json!({"gear_id": "g1"})).is_empty());
        assert!(codes(&mut host, json!({"gear_id": "g1", "pos_x": 30, "pos_y": 0, "pos_z": 0, "axis": "Y"})).is_empty());
        for moved in [json!({"pos_x": 31}), json!({"pos_y": 1}), json!({"pos_z": -1}), json!({"axis": "Z"})] {
            let mut params = moved.clone();
            params["gear_id"] = json!("g1");
            assert_eq!(codes(&mut host, params), [json!("placement_ignored")], "{moved}");
        }
        let mut params = json!({"gear_id": "g1", "pos_x": 99});
        let reply = execute(&mut host, "create", &params).unwrap();
        assert!(reply["warnings"][0]["message"].as_str().unwrap().contains("cannot be moved by editing"));
        // a new gear is placed where its params say: no warning
        params = json!({"pos_x": 99});
        assert!(codes(&mut host, params).is_empty());
    }

    #[test]
    fn refusal_messages_name_the_field_once() {
        let msg = |field, reason: &str| refusal_message(&SpecError { field, reason: reason.into() });
        // a reason that starts with the field (its underscores read as spaces) is shown as it is
        assert_eq!(msg("teeth", "teeth must be between 4 and 400"), "teeth must be between 4 and 400");
        assert_eq!(msg("pressure_angle", "pressure angle must be between 14.5 and 30 degrees"), "pressure angle must be between 14.5 and 30 degrees");
        assert_eq!(msg("set_screw", "set_screw: unknown value \"m3\""), "set_screw: unknown value \"m3\"");
        // any other reason is prefixed with the field's key
        assert_eq!(msg("bore_diameter", "bore must leave at least 1 module of material below the root circle"), "bore_diameter: bore must leave at least 1 module of material below the root circle");
        assert_eq!(msg("gear_id", "there is no gear g9 in this design"), "gear_id: there is no gear g9 in this design");
        // a word that only begins like the field is not the field
        assert_eq!(msg("hub", "hubs need a bore"), "hub: hubs need a bore");
        // every refusal parse_create gives reads well under the rule
        for params in [json!({"teeth": 2}), json!({"pressure_angle": 40}), json!({"hub": "yes"}), json!({"type": "bevel"}), json!({"bore_diameter": 40})] {
            let e = parse_create(&params).unwrap_err();
            let m = refusal_message(&e);
            assert!(!m.starts_with(&format!("{}: {}", e.field, e.field.replace('_', " "))), "{m}");
            assert!(!m.starts_with(&format!("{}: {}", e.field, e.field)), "{m}");
        }
    }

    #[test]
    fn plugin_failures_are_command_failures_naming_the_gear_id() {
        // a stored placement that is not in the design
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        let mut store = Store::load(&mut host).unwrap();
        store.gears.get_mut("g1").unwrap().occurrence = "Elsewhere:1".into();
        store.save(&mut host).unwrap();
        match execute(&mut host, "create", &json!({"gear_id": "g1"})) {
            Err(EntryError::Host(e)) => {
                assert_eq!(e.kind, HostErrorKind::CommandFailed);
                assert!(e.message.contains("gear g1") && !e.message.contains("g1 Gear"), "{}", e.message);
            }
            other => panic!("{other:?}"),
        }
        // unreadable gears data
        host.document["gears"]["g1"]["spec"] = json!({"teeth": "many"});
        match execute(&mut host, "list", &json!({})) {
            Err(EntryError::Host(e)) => assert_eq!((e.kind, e.message.contains("gear g1")), (HostErrorKind::CommandFailed, true), "{}", e.message),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn rebuild_of_a_turned_gear_builds_in_its_component_frame() {
        let mut host = FakeHost::default();
        let params = json!({"pos_x": 30, "hub": true, "hub_diameter": 20, "hub_height": 8, "set_screw": "M3", "bore_type": "d"});
        execute(&mut host, "create", &params).unwrap();
        // the joint has turned the gear 90 degrees about its axis, through (30, 0, 0)
        host.parts[0].transform =
            Some([[0.0, 1.0, 0.0, 0.0], [-1.0, 0.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [30.0, -30.0, 0.0, 1.0]]);
        host.calls.clear();
        let mut rebuild = params.clone();
        rebuild["gear_id"] = json!("g1");
        rebuild["face_width"] = json!(12);
        execute(&mut host, "create", &rebuild).unwrap();

        let sketches = find(&host, "sketch.create");
        let profile = sketches.iter().find(|p| p["name"] == "g1 Profile").unwrap();
        assert_eq!(profile["plane"], json!({"origin": [30.0, 0.0, 0.0], "x_dir": [0.0, 1.0, 0.0], "y_dir": [-1.0, 0.0, 0.0]}));
        let bore = sketches.iter().find(|p| p["name"] == "g1 Bore").unwrap();
        assert_eq!(bore["plane"]["x_dir"], json!([0.0, 1.0, 0.0]));
        let cylinders = find(&host, "solid.cylinder");
        let hub = cylinders.iter().find(|p| p["name"] == "g1 Hub").unwrap();
        assert_eq!((&hub["base"], &hub["axis"]), (&json!([30.0, 0.0, 12.0]), &json!([0.0, 0.0, 1.0])));
        let screw = cylinders.iter().find(|p| p["name"] == "g1 Set Screw").unwrap();
        assert_eq!((&screw["base"], &screw["axis"]), (&json!([30.0, 0.0, 16.0]), &json!([0.0, 1.0, 0.0])));
        // the stored placement is still the one the gear was created at
        assert_eq!(Store::load(&mut host).unwrap().gears["g1"].placement, Placement { origin: [30.0, 0.0, 0.0], axis: crate::frame::Axis::Z });
    }

    #[test]
    fn rebuild_after_a_feature_was_deleted_by_hand() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({"hub": true})).unwrap();
        host.parts[0].features.retain(|f| f != "g1 Hub");
        host.calls.clear();
        execute(&mut host, "create", &json!({"gear_id": "g1", "hub": true})).unwrap();
        let deleted = &find(&host, "timeline.delete")[0]["features"];
        assert!(!deleted.as_array().unwrap().contains(&json!("g1 Hub")), "{deleted}");
        assert!(deleted.as_array().unwrap().contains(&json!("g1 Teeth")));
        assert!(host.parts[0].features.contains(&"g1 Hub".to_string()));
    }

    #[test]
    fn rebuild_of_dropped_gear_is_refused() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        host.parts[0].bodies.clear(); // the body was deleted natively
        host.calls.clear();
        let e = invalid_field(execute(&mut host, "create", &json!({"gear_id": "g1"})));
        assert_eq!((e.field, e.reason.as_str()), ("gear_id", "there is no gear g1 in this design"));
        assert!(commands(&host).iter().all(|c| !c.starts_with("sketch.") && !c.starts_with("solid.") && *c != "timeline.delete"), "{:?}", host.calls);
    }

    #[test]
    fn edit_of_dropped_gear_is_refused() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        host.parts[0].bodies.clear();
        let e = invalid_field(execute(&mut host, "edit", &json!({"gear_id": "g1"})));
        assert_eq!((e.field, e.reason.as_str()), ("gear_id", "there is no gear g1 in this design"));
        let e = invalid_field(execute(&mut host, "edit", &body_pick("g1 Gear")));
        assert_eq!((e.field, e.reason.as_str()), ("gear", "g1 Gear was not made by Gears"));
        assert!(host.forms.is_empty());
    }

    #[test]
    fn edit_saves_the_dropped_gears() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        execute(&mut host, "create", &json!({"pos_x": 50})).unwrap();
        host.parts[0].bodies.clear();
        host.calls.clear();
        execute(&mut host, "edit", &json!({"gear_id": "g2"})).unwrap();
        assert_eq!(commands(&host).iter().filter(|c| **c == "storage.set").count(), 1);
        assert_eq!(Store::load(&mut host).unwrap().gears.keys().collect::<Vec<_>>(), ["g2"]);

        // nothing dropped: nothing saved
        host.calls.clear();
        execute(&mut host, "edit", &json!({"gear_id": "g2"})).unwrap();
        assert!(!commands(&host).contains(&"storage.set"));
    }

    #[test]
    fn create_drops_gone_gears_before_saving() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        host.parts[0].bodies.clear();
        let reply = execute(&mut host, "create", &json!({"pos_x": 50})).unwrap();
        assert_eq!(reply["gear"], "g2");
        assert_eq!(Store::load(&mut host).unwrap().gears.keys().collect::<Vec<_>>(), ["g2"]);
    }

    #[test]
    fn rebuild_of_a_renamed_component_is_refused() {
        // A renamed component is gone by name (its placement is renamed with it, commands.md),
        // so the gear is dropped and its id refused.
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        host.parts[0].name = "Renamed".into();
        host.calls.clear();
        let e = invalid_field(execute(&mut host, "create", &json!({"gear_id": "g1"})));
        assert_eq!((e.field, e.reason.as_str()), ("gear_id", "there is no gear g1 in this design"));
        let order = commands(&host);
        assert!(!order.contains(&"timeline.delete") && !order.contains(&"storage.set"), "{order:?}");
    }

    #[test]
    fn list_reports_a_renamed_body_without_saving() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        host.parts[0].bodies = vec!["Big gear".into()];
        host.calls.clear();
        let reply = execute(&mut host, "list", &json!({})).unwrap();
        assert_eq!((&reply["gears"][0]["gear"], &reply["gears"][0]["body"], &reply["dropped"]), (&json!("g1"), &json!("Big gear"), &json!([])));
        assert!(!commands(&host).contains(&"storage.set"));
        // the stored record still has the old name
        assert_eq!(Store::load(&mut host).unwrap().gears["g1"].body, "g1 Gear");
    }

    #[test]
    fn edit_saves_a_refreshed_body_name() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        host.parts[0].bodies = vec!["Big gear".into()];
        host.calls.clear();
        let reply = execute(&mut host, "edit", &json!({"gear_id": "g1"})).unwrap();
        assert_eq!(reply["gear"], "g1");
        assert_eq!(commands(&host).iter().filter(|c| **c == "storage.set").count(), 1);
        assert_eq!(Store::load(&mut host).unwrap().gears["g1"].body, "Big gear");
        // a pick of the renamed body finds the gear
        execute(&mut host, "edit", &body_pick("Big gear")).unwrap();
        assert_eq!(host.forms.len(), 1);
    }

    #[test]
    fn rebuild_of_a_gear_with_a_renamed_body_keeps_it() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        host.parts[0].bodies = vec!["Big gear".into()];
        let reply = execute(&mut host, "create", &json!({"gear_id": "g1", "face_width": 12})).unwrap();
        assert_eq!(reply["gear"], "g1");
        assert_eq!(Store::load(&mut host).unwrap().gears["g1"].spec.face_width, 12.0);
    }

    #[test]
    fn rebuild_unknown_id_is_refused() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        host.calls.clear();
        let e = invalid_field(execute(&mut host, "create", &json!({"gear_id": "g9"})));
        assert_eq!(e.field, "gear_id");
        // reconcile reads component.list; nothing is made, activated or saved
        assert!(commands(&host).iter().all(|c| !c.starts_with("sketch.") && !c.starts_with("solid.") && (!c.starts_with("component.") || *c == "component.list") && *c != "storage.set"), "{:?}", host.calls);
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
