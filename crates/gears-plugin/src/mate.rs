//! Mate Gear: builds a partner gear for a picked one, in its own component on its own revolute
//! joint, places it in mesh and links the two joints with SolidCraft's gear joint.

use crate::build::assembly::{begin_component, component_frame_from, finish_partner, link_gears};
use crate::build::centre::build_centre;
use crate::build::teeth::build_teeth;
use crate::entries::{dims_reply, unique_component_name, unknown_gear_id, unreadable_gear, warnings_reply, EntryError};
use crate::frame::{cross, dot, reference_frame, rotation_in, Axis, Frame};
use crate::host::Host;
use crate::mate_params::{parse_mate, Relation, Size};
use crate::params::{to_params, Placement, Target};
use crate::store::{kinds, read_joints, GearRecord, Joints, Link, Store};
use gear_math::dims::cyl_dims;
use gear_math::mesh::{mesh_partner, parallel_geometry, teeth_for_ratio};
use gear_math::phase::external_phase;
use gear_math::spec::{GearSpec, SpecError};
use serde_json::{json, Value};

/// The gear a mate starts from: its id and record, where it now stands (`current`), its
/// stationary reference (its placement's axes made square to the current axis) and how far it
/// has turned from that reference (radians, counter-clockwise seen from +z).
pub(crate) struct Picked {
    pub id: String,
    pub record: GearRecord,
    pub current: Frame,
    pub reference: Frame,
    pub rotation: f64,
}

fn refuse(field: &'static str, reason: String) -> EntryError {
    EntryError::Invalid(SpecError { field, reason })
}

/// Mate Gear. Every refusal comes before any build command.
pub fn mate(host: &mut dyn Host, raw: &Value) -> Result<Value, EntryError> {
    let params = parse_mate(raw).map_err(EntryError::Invalid)?;
    if params.relation != Relation::Meshes {
        return Err(refuse("relation", "not built yet".into()));
    }
    let preview = host.is_preview()?;
    let mut store = Store::load(host)?;
    store.reconcile(host)?;
    let joints = read_joints(host)?;
    store.check_links(&joints);
    let list = host.run("component.list", json!({}))?;
    let picked = pick(&store, &joints, &params.target, &list)?;
    let spec = &picked.record.spec;

    let teeth = match params.size {
        Size::Teeth(z) => z,
        Size::Ratio(r) => teeth_for_ratio(spec.teeth, r).map_err(EntryError::Invalid)?,
    };
    // mesh_partner refuses a pair that check_external refuses, its 2D mesh check included; the
    // pair's geometry is then read without running that check a second time.
    let partner = mesh_partner(spec, &params.request(spec, teeth)).map_err(EntryError::Invalid)?;
    let pair = parallel_geometry(spec, &partner);

    // The partner's centre sits at the position angle from the picked gear's reference x, its
    // mid-plane in the picked gear's, and its face turned by the phase in the same reference.
    let (reference, current) = (&picked.reference, &picked.current);
    let angle = params.angle_deg.to_radians();
    let in_plane = |a: f64| -> [f64; 3] { std::array::from_fn(|i| a.cos() * reference.x[i] + a.sin() * reference.y[i]) };
    let towards = in_plane(angle);
    let phase = external_phase(spec, &partner, picked.rotation, angle);
    let rise = (spec.face_width - partner.face_width) / 2.0;
    let origin = std::array::from_fn(|i| current.origin[i] + pair.centre_distance * towards[i] + rise * current.z[i]);
    let x = in_plane(phase);
    let placed = Frame { origin, x, y: cross(current.z, x), z: current.z };

    let axis = picked.record.placement.axis;
    let (id, record) = build_partner(host, &mut store, &partner, &placed, axis, preview)?;
    link_gears(host, &picked.record.joint, &record.joint, spec.teeth, partner.teeth, false)?;

    let dims = cyl_dims(&partner);
    let notes = overlap_warnings(&store, &list, &id, &partner, &placed, &[picked.id.as_str()]);
    let link = Link { a: picked.id.clone(), b: id.clone(), kind: kinds::GEAR.into() };
    let reply = json!({
        "gear": id,
        "component": record.component,
        "body": record.body,
        "joint": record.joint,
        "relation": "meshes",
        "link": {"a": link.a, "b": link.b, "kind": link.kind},
        "centre_distance": pair.centre_distance,
        "ratio": pair.ratio,
        "working_pressure_angle": pair.working_pressure_angle.to_degrees(),
        "contact_ratio": pair.contact_ratio,
        "phase": phase.to_degrees(),
        "partner": to_params(&partner, &record.placement, None),
        "dims": dims_reply(&dims),
        "warnings": warnings_reply(&partner, &dims, notes),
    });
    store.gears.insert(id, record);
    store.links.push(link);
    store.save(host)?;
    host.run("view.fit", json!({}))?;
    Ok(reply)
}

/// The gear `target` names, with where it stands. A pick of a body of another placement of the
/// gear's component is refused (it has no joint of its own), as is a gear whose joint is gone.
pub(crate) fn pick(store: &Store, joints: &Joints, target: &Target, list: &Value) -> Result<Picked, EntryError> {
    let id = match target {
        Target::Body(body) => match (store.find_by_body(body), store.find_unreadable_by_body(body)) {
            (Some(id), _) if *body != store.gears[id].body => {
                let reason = format!(
                    "{body} is another placement of gear {id}'s component and has no joint of its own; pick {}",
                    store.gears[id].body
                );
                return Err(refuse("gear", reason));
            }
            (Some(id), _) => id,
            (None, Some(id)) => return Err(unreadable_gear("gear", id)),
            (None, None) => return Err(refuse("gear", format!("{body} was not made by Gears"))),
        },
        Target::Id(id) if store.unreadable.contains_key(id.as_str()) => return Err(unreadable_gear("gear_id", id)),
        Target::Id(id) => store.gears.get_key_value(id.as_str()).map(|(k, _)| k.as_str()).ok_or_else(|| unknown_gear_id(id))?,
    };
    let record = store.gears[id].clone();
    if !joints.ids.contains_key(&record.joint) {
        let reason = format!("gear {id} has lost its axis joint {}, so nothing can be linked to it", record.joint);
        return Err(refuse("gear", reason));
    }
    let current = component_frame_from(list, id, &record)?;
    let built = Frame::new(record.placement.origin, record.placement.axis);
    let reference = reference_frame(&built, &current);
    let rotation = rotation_in(&reference, &current);
    Ok(Picked { id: id.to_string(), record, current, reference, rotation })
}

/// Builds `spec` as a new gear in its own component: a new id and unique component name, the
/// teeth and centre built at `placed`'s origin in the frame of `axis` (as `create` builds a gear
/// at its placement), then moved onto `placed` and joined to the root there. Returns the id and
/// the record, whose stored placement is `placed`'s origin with `axis`.
pub(crate) fn build_partner(
    host: &mut dyn Host,
    store: &mut Store,
    spec: &GearSpec,
    placed: &Frame,
    axis: Axis,
    preview: bool,
) -> Result<(String, GearRecord), EntryError> {
    let id = store.new_id();
    let built = Frame::new(placed.origin, axis);
    let (component, occurrence, occurrence_id) = begin_component(host, &id, &unique_component_name(store, spec, &id))?;
    let mut made = build_teeth(host, &id, spec, &built, preview)?;
    build_centre(host, &id, spec, &cyl_dims(spec), &built, &mut made, preview)?;
    let joint = finish_partner(host, &id, &occurrence, &built, placed)?;
    let record = GearRecord {
        spec: spec.clone(),
        placement: Placement { origin: placed.origin, axis },
        component,
        occurrence,
        body: made.body,
        joint,
        features: made.features,
        sketches: made.sketches,
        occurrence_id,
        lock: None,
    };
    Ok((id, record))
}

/// An `overlaps_gear` warning for each readable gear, other than `new_id` and those in `skip`,
/// whose teeth the new gear's reach into: axes parallel (within 1e-9), face widths overlapping
/// along the axis, and centres closer across it than the two tip radii summed (less 1e-6). Where a
/// gear stands is read from `list`; a gear whose placement cannot be read there is left out.
pub(crate) fn overlap_warnings(store: &Store, list: &Value, new_id: &str, spec: &GearSpec, placed: &Frame, skip: &[&str]) -> Vec<Value> {
    let tip = cyl_dims(spec).tip_r;
    store
        .gears
        .iter()
        .filter(|(id, _)| id.as_str() != new_id && !skip.contains(&id.as_str()))
        .filter(|(id, record)| {
            let Ok(other) = component_frame_from(list, id, record) else { return false };
            let c = cross(placed.z, other.z);
            if dot(c, c).sqrt() > 1e-9 {
                return false;
            }
            let v: [f64; 3] = std::array::from_fn(|i| other.origin[i] - placed.origin[i]);
            let along = dot(v, placed.z);
            // The other gear's faces along the new gear's axis: its axis may point either way.
            let reach = record.spec.face_width * dot(other.z, placed.z).signum();
            let (low, high) = (along.min(along + reach), along.max(along + reach));
            if high <= 0.0 || low >= spec.face_width {
                return false;
            }
            let across: [f64; 3] = std::array::from_fn(|i| v[i] - along * placed.z[i]);
            dot(across, across).sqrt() < tip + cyl_dims(&record.spec).tip_r - 1e-6
        })
        .map(|(id, _)| json!({"code": "overlaps_gear", "message": format!("the new gear overlaps gear {id}")}))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entries::execute;
    use crate::frame::{placement_matrix, Axis, Frame};
    use crate::host::FakeHost;
    use crate::params::Placement;
    use crate::store::{Link, Store};
    use serde_json::json;

    fn find<'a>(host: &'a FakeHost, command: &str) -> Vec<&'a Value> {
        host.calls.iter().filter(|(c, _)| c == command).map(|(_, p)| p).collect()
    }

    fn profile<'a>(host: &'a FakeHost, id: &str) -> &'a Value {
        let name = format!("{id} Profile");
        find(host, "sketch.create").into_iter().find(|p| p["name"] == name.as_str()).unwrap()
    }

    fn close(a: &Value, b: &[f64]) -> bool {
        let a: Vec<f64> = a.as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
        a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-9)
    }

    fn near(v: &Value, expected: f64) -> bool {
        (v.as_f64().unwrap() - expected).abs() < 1e-9
    }

    fn invalid(result: Result<Value, EntryError>) -> SpecError {
        match result {
            Err(EntryError::Invalid(e)) => e,
            other => panic!("expected invalid input, got {other:?}"),
        }
    }

    /// A design holding g1, made by `create` with `params`.
    fn with_g1(params: Value) -> FakeHost {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &params).unwrap();
        host.calls.clear();
        host
    }

    #[test]
    fn meshes_at_the_working_centre_distance() {
        let mut host = with_g1(json!({}));
        let reply = execute(&mut host, "mate", &json!({"gear_id": "g1", "teeth": 40})).unwrap();
        assert_eq!(find(&host, "component.create")[0]["name"], "Spur m2 z40 (g2)");
        assert_eq!(profile(&host, "g2")["plane"]["origin"], json!([60.0, 0.0, 0.0]));
        // the partner is turned by its phase, 4.5 degrees, about its axis through (60, 0, 0)
        let built = Frame::new([60.0, 0.0, 0.0], Axis::Z);
        let expected = placement_matrix(&built, &built.turned(4.5f64.to_radians()));
        assert!(close(&find(&host, "occurrence.move")[0]["to_matrix"], &expected), "{:?}", find(&host, "occurrence.move"));
        let joint = find(&host, "joint.as_built")[0];
        assert!(close(&joint["at"]["point"], &[60.0, 0.0, 0.0]) && close(&joint["at"]["z"], &[0.0, 0.0, 1.0]), "{joint}");
        assert_eq!(joint["name"], "g2 Axis");
        assert_eq!(find(&host, "joint.gear"), [&json!({"a": "g1 Axis", "b": "g2 Axis", "ra": 20, "rb": 40})]);
        let order: Vec<&str> = host.calls.iter().map(|(c, _)| c.as_str()).collect();
        assert_eq!(order[order.len() - 2..], ["storage.set", "view.fit"]);
        let store = Store::load(&mut host).unwrap();
        assert_eq!(store.links, [Link { a: "g1".into(), b: "g2".into(), kind: "gear".into() }]);
        let g2 = &store.gears["g2"];
        assert_eq!((g2.spec.teeth, g2.joint.as_str(), g2.occurrence_id), (40, "g2 Axis", Some(5)));
        assert_eq!(g2.placement, Placement { origin: [60.0, 0.0, 0.0], axis: Axis::Z });

        assert_eq!((&reply["gear"], &reply["component"], &reply["body"], &reply["joint"]), (&json!("g2"), &json!("Spur m2 z40 (g2)"), &json!("g2 Gear"), &json!("g2 Axis")));
        assert_eq!((&reply["relation"], &reply["link"]), (&json!("meshes"), &json!({"a": "g1", "b": "g2", "kind": "gear"})));
        assert!(near(&reply["centre_distance"], 60.0) && near(&reply["ratio"], 2.0) && near(&reply["phase"], 4.5), "{reply}");
        assert!(near(&reply["working_pressure_angle"], 20.0), "{reply}");
        assert!(reply["contact_ratio"].as_f64().unwrap() > 1.0);
        assert_eq!((&reply["partner"]["bore_type"], &reply["partner"]["bore_diameter"]), (&json!("round"), &json!(5.0)));
        assert!(reply["partner"].get("hand").is_none());
        assert_eq!(reply["partner"]["teeth"], 40);
        assert_eq!(reply["dims"]["pitch_diameter"], 80.0);
        assert_eq!(reply["warnings"], json!([]));
    }

    #[test]
    fn meshes_reads_the_picked_rotation() {
        let mut host = with_g1(json!({}));
        let (s, c) = 30f64.to_radians().sin_cos();
        host.parts[0].transform = Some([[c, s, 0.0, 0.0], [-s, c, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]);
        let reply = execute(&mut host, "mate", &json!({"gear_id": "g1", "teeth": 40})).unwrap();
        // 180 + 4.5 - 30 / 2 = 169.5, which is 7.5 in a pitch of 9
        assert!(near(&reply["phase"], 7.5), "{reply}");
        // the position angle is measured from the reference, not from the turned gear
        assert_eq!(profile(&host, "g2")["plane"]["origin"], json!([60.0, 0.0, 0.0]));
    }

    #[test]
    fn meshes_on_an_x_axis_gear() {
        let mut host = with_g1(json!({"axis": "X", "pos_x": 50, "pos_y": 10}));
        let reply = execute(&mut host, "mate", &json!({"gear_id": "g1", "teeth": 20, "angle": 90})).unwrap();
        let plane = &profile(&host, "g2")["plane"];
        assert!(close(&plane["origin"], &[50.0, 10.0, 40.0]), "{plane}");
        assert_eq!((&plane["x_dir"], &plane["y_dir"]), (&json!([0.0, 1.0, 0.0]), &json!([0.0, 0.0, 1.0])));
        assert!(close(&find(&host, "joint.as_built")[0]["at"]["z"], &[1.0, 0.0, 0.0]));
        // phase 90 + 180 + 9 + 90 = 369, which is 9 in a pitch of 18; turned about +X through the centre
        assert!(near(&reply["phase"], 9.0), "{reply}");
        let built = Frame::new([50.0, 10.0, 40.0], Axis::X);
        let expected = placement_matrix(&built, &built.turned(9f64.to_radians()));
        assert!(close(&find(&host, "occurrence.move")[0]["to_matrix"], &expected), "{:?}", find(&host, "occurrence.move"));
        let placement = Store::load(&mut host).unwrap().gears["g2"].placement.clone();
        assert_eq!(placement.axis, Axis::X);
        assert!((0..3).all(|i| (placement.origin[i] - [50.0, 10.0, 40.0][i]).abs() < 1e-9), "{placement:?}");
    }

    #[test]
    fn meshes_refuses_a_copy_placement() {
        let mut host = with_g1(json!({}));
        let e = invalid(execute(&mut host, "mate", &json!({"gear": [{"type": "body", "name": "g1 Gear (Spur m2 z20:2)"}]})));
        assert_eq!(e.field, "gear");
        assert!(e.reason.contains("another placement") && e.reason.contains("pick g1 Gear"), "{}", e.reason);
        assert!(find(&host, "component.create").is_empty());
    }

    #[test]
    fn meshes_warns_when_it_overlaps_another_gear() {
        let mut host = with_g1(json!({}));
        let first = execute(&mut host, "mate", &json!({"gear_id": "g1", "teeth": 20, "angle": 0})).unwrap();
        assert_eq!(first["warnings"], json!([]));
        let reply = execute(&mut host, "mate", &json!({"gear_id": "g1", "teeth": 20, "angle": 0})).unwrap();
        assert_eq!(reply["gear"], "g3");
        let warnings = reply["warnings"].as_array().unwrap();
        assert!(
            warnings.iter().any(|w| w["code"] == "overlaps_gear" && w["message"].as_str().unwrap().contains("g2")),
            "{warnings:?}"
        );
        // the other side of the picked gear is free
        let reply = execute(&mut host, "mate", &json!({"gear_id": "g1", "teeth": 20, "angle": 180})).unwrap();
        assert_eq!(reply["warnings"], json!([]));
    }

    #[test]
    fn meshes_refuses_before_building() {
        let cases = [
            (json!({"gear_id": "g1", "type": "helical"}), "type"),
            (json!({"gear_id": "g1", "size_by": "ratio", "ratio": 1.53}), "ratio"),
            (json!({"gear_id": "g9"}), "gear_id"),
            (json!({"gear": [{"type": "body", "name": "Body1"}]}), "gear"),
        ];
        for (params, field) in cases {
            let mut host = with_g1(json!({}));
            assert_eq!(invalid(execute(&mut host, "mate", &params)).field, field, "{params}");
            assert!(find(&host, "component.create").is_empty() && find(&host, "storage.set").is_empty(), "{params}");
        }
        let mut host = with_g1(json!({}));
        host.joints.retain(|j| j.name != "g1 Axis");
        let e = invalid(execute(&mut host, "mate", &json!({"gear_id": "g1"})));
        assert_eq!((e.field, e.reason.as_str()), ("gear", "gear g1 has lost its axis joint g1 Axis, so nothing can be linked to it"));
        assert!(find(&host, "component.create").is_empty() && find(&host, "storage.set").is_empty());
        // the ratio refusal names the neighbouring whole-tooth ratios
        let mut host = with_g1(json!({}));
        let e = invalid(execute(&mut host, "mate", &json!({"gear_id": "g1", "size_by": "ratio", "ratio": 1.53})));
        assert!(e.reason.contains("1.55 (31 teeth)"), "{}", e.reason);
    }

    #[test]
    fn meshes_refuses_an_unreadable_gear() {
        let mut host = with_g1(json!({}));
        execute(&mut host, "create", &json!({"pos_x": 50})).unwrap();
        host.document["gears"]["g2"]["spec"]["teeth"] = json!("many");
        host.calls.clear();
        let reason = "the saved data of gear g2 cannot be read";
        let e = invalid(execute(&mut host, "mate", &json!({"gear_id": "g2", "teeth": 30})));
        assert_eq!((e.field, e.reason.as_str()), ("gear_id", reason));
        let e = invalid(execute(&mut host, "mate", &json!({"gear": [{"type": "body", "name": "g2 Gear"}], "teeth": 30})));
        assert_eq!((e.field, e.reason.as_str()), ("gear", reason));
        let built: Vec<&str> = host
            .calls
            .iter()
            .map(|(c, _)| c.as_str())
            .filter(|c| c.starts_with("solid.") || c.starts_with("sketch.") || *c == "component.create" || *c == "storage.set")
            .collect();
        assert!(built.is_empty(), "{built:?}");
    }

    #[test]
    fn meshes_from_a_pick_and_in_preview() {
        let mut host = FakeHost::previewing();
        execute(&mut host, "create", &json!({})).unwrap();
        let reply = execute(&mut host, "mate", &json!({"gear": [{"type": "body", "name": "g1 Gear"}], "teeth": 30})).unwrap();
        assert_eq!(reply["gear"], "g2");
        assert_eq!(find(&host, "joint.gear").len(), 1);
        assert_eq!(Store::load(&mut host).unwrap().gears["g2"].spec.teeth, 30);
    }

    #[test]
    fn herringbone_partner_aligns_mid_planes() {
        let mut host = with_g1(json!({"type": "herringbone"}));
        let reply = execute(&mut host, "mate", &json!({"gear_id": "g1", "teeth": 30, "own_face_width": true, "face_width": 6})).unwrap();
        assert!(near(&profile(&host, "g2")["plane"]["origin"][2], 2.0), "{}", profile(&host, "g2"));
        assert_eq!(reply["partner"]["hand"], "left");
        assert_eq!(reply["partner"]["face_width"], 6.0);
    }

    #[test]
    fn crossed_and_same_shaft_are_not_built_yet() {
        for relation in ["crossed", "same_shaft"] {
            let mut host = with_g1(json!({}));
            assert_eq!(invalid(execute(&mut host, "mate", &json!({"gear_id": "g1", "relation": relation}))).field, "relation");
            assert!(host.calls.is_empty());
        }
    }
}
