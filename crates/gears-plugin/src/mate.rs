//! Mate Gear: builds a partner gear for a picked one, in its own component. A partner that
//! meshes gets its own revolute joint, is placed in mesh and its joint is linked to the picked
//! gear's with SolidCraft's gear joint; a gear on the same shaft is locked to the picked gear by a
//! rigid joint and turns on the picked gear's axis joint.

use crate::build::assembly::{begin_component, component_frame_from, finish_locked, finish_partner, link_gears};
use crate::build::centre::build_centre;
use crate::build::teeth::build_teeth;
use crate::entries::{dims_reply, unique_component_name, unknown_gear_id, unreadable_gear, warnings_reply, EntryError};
use crate::frame::{cross, dot, reference_frame, rotation_in, Axis, Frame};
use crate::host::Host;
use crate::mate_params::{parse_mate, MateParams, Relation, Side, Size};
use crate::params::{to_params, Placement, Target};
use crate::store::{kinds, read_joints, GearRecord, Joints, Link, Store};
use gear_math::crossed::{check_crossed, crossed_partner};
use gear_math::dims::cyl_dims;
use gear_math::mesh::{mesh_partner, parallel_geometry, teeth_for_ratio};
use gear_math::phase::external_phase;
use gear_math::spec::{GearSpec, GearType, Hand, Print, SpecError};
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

/// A partner worked out for one relation: its spec, where it stands, its phase (radians), the
/// relation as the reply names it, the link kind, and the relation's own numbers for the reply.
struct Planned {
    partner: GearSpec,
    placed: Frame,
    phase: f64,
    relation: &'static str,
    kind: &'static str,
    numbers: Vec<(&'static str, Value)>,
}

/// Mate Gear. Every refusal comes before any build command.
pub fn mate(host: &mut dyn Host, raw: &Value) -> Result<Value, EntryError> {
    let params = parse_mate(raw).map_err(EntryError::Invalid)?;
    let preview = host.is_preview()?;
    let mut store = Store::load(host)?;
    store.reconcile(host)?;
    let joints = read_joints(host)?;
    store.check_links(&joints);
    let list = host.run("component.list", json!({}))?;
    let picked = pick(&store, &joints, &params.target, &list)?;
    if params.relation == Relation::SameShaft {
        return same_shaft(host, store, &list, &picked, &params, preview);
    }
    let spec = &picked.record.spec;

    let teeth = match params.size {
        Size::Teeth(z) => z,
        Size::Ratio(r) => teeth_for_ratio(spec.teeth, r).map_err(EntryError::Invalid)?,
    };
    let plan = match params.relation {
        Relation::Crossed => plan_crossed(&picked, &params, teeth)?,
        _ => plan_meshes(&picked, &params, teeth)?,
    };
    let Planned { partner, placed, phase, relation, kind, numbers } = plan;

    let axis = picked.record.placement.axis;
    let (id, record) = build_partner(host, &mut store, &partner, &placed, axis, Joining::Own, preview)?;
    link_gears(host, &picked.record.joint, &record.joint, spec.teeth, partner.teeth, false)?;

    let dims = cyl_dims(&partner);
    let notes = overlap_warnings(&store, &list, &id, &partner, &placed, &[picked.id.as_str()]);
    let link = Link { a: picked.id.clone(), b: id.clone(), kind: kind.into() };
    let mut reply = json!({
        "gear": id,
        "component": record.component,
        "body": record.body,
        "joint": record.joint,
        "relation": relation,
        "link": {"a": link.a, "b": link.b, "kind": link.kind},
        "phase": phase.to_degrees(),
        "partner": to_params(&partner, &record.placement, None),
        "dims": dims_reply(&dims),
        "warnings": warnings_reply(&partner, &dims, notes),
    });
    for (key, value) in numbers {
        reply[key] = value;
    }
    store.gears.insert(id, record);
    store.links.push(link);
    store.save(host)?;
    host.run("view.fit", json!({}))?;
    Ok(reply)
}

/// The direction at `angle` (radians) from `reference`'s x, in its plane.
fn in_plane(reference: &Frame, angle: f64) -> [f64; 3] {
    std::array::from_fn(|i| angle.cos() * reference.x[i] + angle.sin() * reference.y[i])
}

/// Meshes with, on a parallel axis.
fn plan_meshes(picked: &Picked, params: &MateParams, teeth: u32) -> Result<Planned, EntryError> {
    let spec = &picked.record.spec;
    // mesh_partner refuses a pair that check_external refuses, its 2D mesh check included; the
    // pair's geometry is then read without running that check a second time.
    let partner = mesh_partner(spec, &params.request(spec, teeth)).map_err(EntryError::Invalid)?;
    let pair = parallel_geometry(spec, &partner);

    // The partner's centre sits at the position angle from the picked gear's reference x, its
    // mid-plane in the picked gear's, and its face turned by the phase in the same reference.
    let (reference, current) = (&picked.reference, &picked.current);
    let angle = params.angle_deg.to_radians();
    let towards = in_plane(reference, angle);
    let phase = external_phase(spec, &partner, picked.rotation, angle);
    let rise = (spec.face_width - partner.face_width) / 2.0;
    let origin = std::array::from_fn(|i| current.origin[i] + pair.centre_distance * towards[i] + rise * current.z[i]);
    let x = in_plane(reference, phase);
    let placed = Frame { origin, x, y: cross(current.z, x), z: current.z };
    let numbers = vec![
        ("centre_distance", json!(pair.centre_distance)),
        ("ratio", json!(pair.ratio)),
        ("working_pressure_angle", json!(pair.working_pressure_angle.to_degrees())),
        ("contact_ratio", json!(pair.contact_ratio)),
    ];
    Ok(Planned { partner, placed, phase, relation: "meshes", kind: kinds::GEAR, numbers })
}

/// Meshes with, on crossed axes: a helical partner whose axis is the picked axis turned by the
/// shaft angle about the line of centres, through the contact centre on the common
/// perpendicular (mid-plane to mid-plane). The phase is `external_phase`: the tooth lines meet
/// at that point, both gears' mid-planes pass through it, and z1/z2 is the ratio of the normal
/// offsets there (docs/reference/commands.md, crossed helical partners).
fn plan_crossed(picked: &Picked, params: &MateParams, teeth: u32) -> Result<Planned, EntryError> {
    let spec = &picked.record.spec;
    if params.gear_type.as_ref().is_some_and(|t| *t != GearType::Helical) {
        return Err(refuse("type", "crossed axes need two helical gears".into()));
    }
    let request = params.request(spec, teeth);
    let named = |mut e: SpecError| {
        e.reason = e.reason.replace("the picked gear", &format!("gear {}", picked.id));
        EntryError::Invalid(e)
    };
    let partner = crossed_partner(spec, &request, params.helix_angle_deg, params.hand.clone()).map_err(named)?;
    let pair = check_crossed(spec, &partner).map_err(named)?;

    let (reference, current) = (&picked.reference, &picked.current);
    let angle = params.angle_deg.to_radians();
    let towards = in_plane(reference, angle);
    let phase = external_phase(spec, &partner, picked.rotation, angle);
    let centre: [f64; 3] =
        std::array::from_fn(|i| current.origin[i] + spec.face_width / 2.0 * current.z[i] + pair.centre_distance * towards[i]);
    let x = in_plane(reference, phase);
    let flat = Frame { origin: centre, x, y: cross(current.z, x), z: current.z };
    let tilted = flat.rotated_about(centre, towards, pair.shaft_angle);
    let placed = tilted.moved(tilted.z.map(|c| -partner.face_width / 2.0 * c));
    let numbers = vec![
        ("shaft_angle", json!(pair.shaft_angle.to_degrees().abs())),
        ("centre_distance", json!(pair.centre_distance)),
        ("ratio", json!(pair.ratio)),
    ];
    Ok(Planned { partner, placed, phase, relation: "crossed", kind: kinds::CROSSED, numbers })
}

/// The specification of a gear on the picked gear's shaft: free (the two do not mesh). Type
/// `same` takes the picked gear's type, helix angle, hand and groove; a type of its own takes
/// them from the fields. Teeth, width and print settings are the fields', the bore the picked
/// gear's unless one is chosen.
fn shaft_spec(picked: &GearSpec, params: &MateParams, teeth: u32) -> Result<GearSpec, EntryError> {
    let free = &params.free;
    let (gear_type, helix_angle_deg, hand, groove_width) = match &params.gear_type {
        None => (picked.gear_type.clone(), picked.helix_angle_deg, picked.hand.clone(), picked.groove_width),
        // as create reads a spur gear
        Some(GearType::Spur) => (GearType::Spur, 20.0, Hand::Right, 0.0),
        Some(t) => {
            let groove = if *t == GearType::DoubleHelical { free.groove_width } else { 0.0 };
            (t.clone(), params.helix_angle_deg, params.hand.clone(), groove)
        }
    };
    let spur = gear_type == GearType::Spur;
    let spec = GearSpec {
        gear_type,
        module: free.module,
        teeth,
        pressure_angle_deg: free.pressure_angle_deg,
        face_width: params.face_width.unwrap_or(picked.face_width),
        helix_angle_deg,
        hand,
        groove_width,
        shift: free.shift.clone(),
        addendum: free.addendum,
        dedendum: free.dedendum,
        centre: params.centre_for(picked),
        print: Print {
            backlash: free.backlash,
            bore_oversize: params.bore_oversize,
            tooth_chamfer: if spur { params.tooth_chamfer } else { 0.0 },
            root_fillet: params.root_fillet,
        },
    };
    spec.validate().map_err(EntryError::Invalid)?;
    Ok(spec)
}

/// The height of a gear's hub above its upper face (0 without one).
pub(crate) fn hub_height(spec: &GearSpec) -> f64 {
    spec.centre.hub.map_or(0.0, |(_, h)| h)
}

/// On the same shaft: a gear of free specification on the picked gear's axis, beyond its hub
/// (above) or with its own hub towards it (below), `gap` apart, in the picked gear's reference
/// axes (no tie to its rotation: the two do not mesh). It is locked to the picked gear's
/// placement by a rigid joint and turns on the picked gear's axis joint, which its record names.
fn same_shaft(
    host: &mut dyn Host,
    mut store: Store,
    list: &Value,
    picked: &Picked,
    params: &MateParams,
    preview: bool,
) -> Result<Value, EntryError> {
    // parse_mate sizes a same-shaft gear by teeth
    let Size::Teeth(teeth) = params.size else {
        return Err(refuse("size_by", "a gear on the same shaft is sized by its teeth".into()));
    };
    let spec = &picked.record.spec;
    let partner = shaft_spec(spec, params, teeth)?;
    let offset = match params.side {
        Side::Above => spec.face_width + hub_height(spec) + params.gap,
        Side::Below => -(params.gap + partner.face_width + hub_height(&partner)),
    };
    let placed = picked.reference.moved(picked.current.z.map(|c| offset * c));

    let base = picked.record.occurrence_id.map_or_else(|| json!(picked.record.occurrence), |id| json!(id));
    let joining = Joining::Locked { base, shared: picked.record.joint.clone() };
    let axis = picked.record.placement.axis;
    let (id, record) = build_partner(host, &mut store, &partner, &placed, axis, joining, preview)?;

    let dims = cyl_dims(&partner);
    let notes = overlap_warnings(&store, list, &id, &partner, &placed, &[picked.id.as_str()]);
    let link = Link { a: picked.id.clone(), b: id.clone(), kind: kinds::SHAFT.into() };
    let reply = json!({
        "gear": id,
        "component": record.component,
        "body": record.body,
        "joint": record.joint,
        "lock": record.lock,
        "relation": "same_shaft",
        "link": {"a": link.a, "b": link.b, "kind": link.kind},
        "offset": offset,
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

/// How a new gear is held: on a revolute joint of its own, or locked by a rigid joint to the
/// placement `base` (an id, or a name for a record saved without one) of a gear turning on
/// `shared`.
pub(crate) enum Joining {
    Own,
    Locked { base: Value, shared: String },
}

/// Builds `spec` as a new gear in its own component: a new id and unique component name, the
/// teeth and centre built at `placed`'s origin in the frame of `axis` (as `create` builds a gear
/// at its placement), then moved onto `placed` and joined there as `joining` says. Returns the
/// id and the record, whose stored placement is `placed`'s origin with `axis` (a locked gear's
/// `joint` is the shared one, its `lock` its rigid joint).
pub(crate) fn build_partner(
    host: &mut dyn Host,
    store: &mut Store,
    spec: &GearSpec,
    placed: &Frame,
    axis: Axis,
    joining: Joining,
    preview: bool,
) -> Result<(String, GearRecord), EntryError> {
    let id = store.new_id();
    let built = Frame::new(placed.origin, axis);
    let (component, occurrence, occurrence_id) = begin_component(host, &id, &unique_component_name(store, spec, &id))?;
    let mut made = build_teeth(host, &id, spec, &built, preview)?;
    build_centre(host, &id, spec, &cyl_dims(spec), &built, &mut made, preview)?;
    let (joint, lock) = match joining {
        Joining::Own => (finish_partner(host, &id, &occurrence, &built, placed)?, None),
        Joining::Locked { base, shared } => (shared, Some(finish_locked(host, &id, &occurrence, &built, placed, base)?)),
    };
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
        lock,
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

    /// A mate `on the same shaft` of `gear_id` with `extra` params.
    fn shaft(gear_id: &str, extra: Value) -> Value {
        let mut p = json!({"gear_id": gear_id, "relation": "same_shaft"});
        p.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        p
    }

    #[test]
    fn same_shaft_stacks_above_the_hub() {
        let mut host = with_g1(json!({"hub": true, "hub_diameter": 12, "hub_height": 6}));
        let reply = execute(&mut host, "mate", &shaft("g1", json!({"gap": 1, "type": "spur", "module": 1.5, "teeth": 30}))).unwrap();
        assert_eq!(profile(&host, "g2")["plane"]["origin"], json!([0.0, 0.0, 17.0]));
        assert!(find(&host, "occurrence.move").is_empty(), "{:?}", find(&host, "occurrence.move"));
        assert_eq!(find(&host, "joint.as_built"), [&json!({"type": "rigid", "a": 3, "b": "Spur m1.5 z30 (g2):1", "name": "g2 Shaft"})]);
        assert!(find(&host, "joint.gear").is_empty());
        let store = Store::load(&mut host).unwrap();
        let g2 = &store.gears["g2"];
        assert_eq!((g2.joint.as_str(), g2.lock.as_deref(), g2.own_joint()), ("g1 Axis", Some("g2 Shaft"), "g2 Shaft"));
        assert_eq!((g2.spec.module, g2.spec.teeth, g2.spec.face_width), (1.5, 30, 10.0));
        assert_eq!(g2.placement, Placement { origin: [0.0, 0.0, 17.0], axis: Axis::Z });
        assert_eq!(store.links, [Link { a: "g1".into(), b: "g2".into(), kind: "shaft".into() }]);

        assert_eq!((&reply["gear"], &reply["component"], &reply["body"]), (&json!("g2"), &json!("Spur m1.5 z30 (g2)"), &json!("g2 Gear")));
        assert_eq!((&reply["joint"], &reply["lock"], &reply["relation"]), (&json!("g1 Axis"), &json!("g2 Shaft"), &json!("same_shaft")));
        assert_eq!(reply["link"], json!({"a": "g1", "b": "g2", "kind": "shaft"}));
        assert!(near(&reply["offset"], 17.0), "{reply}");
        assert_eq!((&reply["partner"]["module"], &reply["partner"]["teeth"], &reply["partner"]["pos_z"]), (&json!(1.5), &json!(30), &json!(17.0)));
        assert_eq!(reply["dims"]["pitch_diameter"], 45.0);
        assert_eq!(reply["warnings"], json!([]));
        assert!(reply.get("phase").is_none() && reply.get("centre_distance").is_none(), "{reply}");
    }

    #[test]
    fn same_shaft_below_puts_its_hub_towards_the_picked_gear() {
        let mut host = with_g1(json!({"hub": true}));
        let params = shaft("g1", json!({"side": "below", "gap": 2, "face_width": 8, "hub": true, "hub_height": 5}));
        let reply = execute(&mut host, "mate", &params).unwrap();
        assert_eq!(profile(&host, "g2")["plane"]["origin"], json!([0.0, 0.0, -15.0]));
        assert!(near(&reply["offset"], -15.0), "{reply}");
        let g2 = &Store::load(&mut host).unwrap().gears["g2"];
        assert_eq!((g2.spec.face_width, g2.spec.centre.hub), (8.0, Some((12.0, 5.0))));
    }

    #[test]
    fn same_shaft_bore_defaults_to_the_picked_gears() {
        let mut host = with_g1(json!({"bore_type": "d", "bore_diameter": 6, "d_flat_depth": 0.5}));
        execute(&mut host, "mate", &shaft("g1", json!({"teeth": 30}))).unwrap();
        let start = host.calls.iter().position(|(c, p)| c == "sketch.create" && p["name"] == "g2 Bore").expect("a g2 Bore sketch");
        let line = host.calls[start..].iter().find(|(c, _)| c == "sketch.line").map(|(_, p)| p).unwrap();
        // (6 + 0.2) / 2 - 0.5 = 2.6 from the centre
        for point in line["points"].as_array().unwrap() {
            assert!(near(&point[0], 2.6), "{line}");
        }
        let g2 = &Store::load(&mut host).unwrap().gears["g2"];
        assert_eq!(g2.spec.centre.bore, gear_math::spec::Bore::D { d: 6.0, flat_depth: 0.5 });
    }

    #[test]
    fn same_shaft_type_same_copies_helix_and_hand() {
        let mut host = with_g1(json!({"type": "helical", "helix_angle": 25, "hand": "left"}));
        let reply = execute(&mut host, "mate", &shaft("g1", json!({"teeth": 30}))).unwrap();
        let p = &reply["partner"];
        assert_eq!((&p["type"], &p["helix_angle"], &p["hand"]), (&json!("helical"), &json!(25.0), &json!("left")));
        // the free teeth are the fields' (module 2 by default), not the picked gear's
        assert_eq!((&p["module"], &p["teeth"]), (&json!(2.0), &json!(30)));
        // a type of its own takes helix, hand and groove from the fields
        let mut host = with_g1(json!({"type": "helical", "helix_angle": 25, "hand": "left"}));
        let params = shaft("g1", json!({"type": "double_helical", "helix_angle": 30, "hand": "right", "groove_width": 4}));
        let p = execute(&mut host, "mate", &params).unwrap()["partner"].clone();
        assert_eq!((&p["type"], &p["helix_angle"], &p["hand"], &p["groove_width"]), (&json!("double_helical"), &json!(30.0), &json!("right"), &json!(4.0)));
        let mut host = with_g1(json!({"type": "helical", "helix_angle": 25, "hand": "left"}));
        let p = execute(&mut host, "mate", &shaft("g1", json!({"type": "spur"}))).unwrap()["partner"].clone();
        assert_eq!(p["type"], "spur");
        assert!(p.get("hand").is_none() && p.get("helix_angle").is_none(), "{p}");
    }

    #[test]
    fn same_shaft_refuses_before_building() {
        let cases = [
            (shaft("g1", json!({"module": 50})), "module"),
            (shaft("g1", json!({"face_width": 0})), "face_width"),
            (shaft("g9", json!({})), "gear_id"),
        ];
        for (params, field) in cases {
            let mut host = with_g1(json!({}));
            assert_eq!(invalid(execute(&mut host, "mate", &params)).field, field, "{params}");
            assert!(find(&host, "component.create").is_empty() && find(&host, "storage.set").is_empty(), "{params}");
        }
    }

    #[test]
    fn same_shaft_does_not_follow_the_picked_rotation() {
        let mut host = with_g1(json!({}));
        let (s, c) = 30f64.to_radians().sin_cos();
        host.parts[0].transform = Some([[c, s, 0.0, 0.0], [-s, c, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]);
        execute(&mut host, "mate", &shaft("g1", json!({}))).unwrap();
        // built and placed in the picked gear's reference: no move, the rigid joint keeps the pose
        assert!(find(&host, "occurrence.move").is_empty());
        assert_eq!(profile(&host, "g2")["plane"]["x_dir"], json!([1.0, 0.0, 0.0]));
    }

    #[test]
    fn meshing_a_shaft_gear_drives_the_shared_axis() {
        let mut host = with_g1(json!({}));
        execute(&mut host, "mate", &shaft("g1", json!({"type": "spur", "module": 1.5, "teeth": 30}))).unwrap();
        host.calls.clear();
        let reply = execute(&mut host, "mate", &json!({"gear_id": "g2", "teeth": 60})).unwrap();
        assert_eq!(find(&host, "joint.gear"), [&json!({"a": "g1 Axis", "b": "g3 Axis", "ra": 30, "rb": 60})]);
        // at (30 + 60) * 1.5 / 2 on +x, in g2's plane
        assert_eq!(profile(&host, "g3")["plane"]["origin"], json!([67.5, 0.0, 10.0]));
        assert_eq!(reply["link"], json!({"a": "g2", "b": "g3", "kind": "gear"}));
        // every link holds: the shaft link by g2's lock, the gear link by g1 Axis and g3 Axis
        let listed = execute(&mut host, "list", &json!({})).unwrap();
        assert!(listed.get("lost_links").is_none(), "{listed}");
        let store = Store::load(&mut host).unwrap();
        assert_eq!(store.links, [Link { a: "g1".into(), b: "g2".into(), kind: "shaft".into() }, Link { a: "g2".into(), b: "g3".into(), kind: "gear".into() }]);
        let joints = crate::store::read_joints(&mut host).unwrap();
        let mut checked = store.clone();
        assert!(checked.check_links(&joints).is_empty());
        // deleting g2's lock loses its shaft link only
        host.joints.retain(|j| j.name != "g2 Shaft");
        let joints = crate::store::read_joints(&mut host).unwrap();
        let mut checked = store.clone();
        assert_eq!(checked.check_links(&joints), [Link { a: "g1".into(), b: "g2".into(), kind: "shaft".into() }]);
    }

    #[test]
    fn crossed_with_a_shaft_gear_drives_the_shared_axis() {
        let mut host = with_g1(json!({}));
        execute(&mut host, "mate", &shaft("g1", json!({"type": "helical", "teeth": 20, "bore_type": "none"}))).unwrap();
        host.calls.clear();
        let params = json!({"gear_id": "g2", "relation": "crossed", "helix_angle": 25, "hand": "right", "teeth": 15});
        execute(&mut host, "mate", &params).unwrap();
        assert_eq!(find(&host, "joint.gear"), [&json!({"a": "g1 Axis", "b": "g3 Axis", "ra": 20, "rb": 15})]);
    }

    #[test]
    fn same_shaft_on_a_shaft_gear_stacks_a_third() {
        let mut host = with_g1(json!({}));
        execute(&mut host, "mate", &shaft("g1", json!({"teeth": 30}))).unwrap();
        host.calls.clear();
        let reply = execute(&mut host, "mate", &shaft("g2", json!({"teeth": 40, "gap": 1}))).unwrap();
        // above g2 (z 10..20), locked to g2's placement (5), turning on g1 Axis
        assert_eq!(profile(&host, "g3")["plane"]["origin"], json!([0.0, 0.0, 21.0]));
        assert_eq!(find(&host, "joint.as_built"), [&json!({"type": "rigid", "a": 5, "b": "Spur m2 z40 (g3):1", "name": "g3 Shaft"})]);
        assert_eq!((&reply["joint"], &reply["lock"]), (&json!("g1 Axis"), &json!("g3 Shaft")));
        assert_eq!(reply["link"], json!({"a": "g2", "b": "g3", "kind": "shaft"}));
        let store = Store::load(&mut host).unwrap();
        assert_eq!(store.gears["g3"].joint, "g1 Axis");
        let joints = crate::store::read_joints(&mut host).unwrap();
        assert!(store.clone().check_links(&joints).is_empty());
    }

    fn close_to(a: &Value, b: &[f64], tol: f64) -> bool {
        let a: Vec<f64> = a.as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
        a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < tol)
    }

    #[test]
    fn crossed_tilts_the_partner_about_the_line_of_centres() {
        let mut host = with_g1(json!({"type": "helical", "bore_type": "none"}));
        let params = json!({"gear_id": "g1", "relation": "crossed", "helix_angle": 25, "hand": "right", "teeth": 15});
        let reply = execute(&mut host, "mate", &params).unwrap();
        let joint = find(&host, "joint.as_built")[0];
        let h = std::f64::consts::FRAC_1_SQRT_2;
        assert!(close_to(&joint["at"]["z"], &[0.0, h, h], 1e-6), "{joint}");
        assert!(close_to(&joint["at"]["point"], &[37.834224, -3.535534, 1.464466], 1e-6), "{joint}");
        assert_eq!(find(&host, "joint.gear"), [&json!({"a": "g1 Axis", "b": "g2 Axis", "ra": 20, "rb": 15})]);
        // built upright at the stored origin, then turned by the phase about its axis and tilted by
        // -45 degrees about +X (the line of centres) through the contact centre (37.834224, 0, 5)
        let origin = [37.834224, -3.535534, 1.464466];
        let built = Frame::new(origin, Axis::Z);
        let centre = [37.834224, 0.0, 5.0];
        let flat = Frame::new(centre, Axis::Z).turned(9.396482f64.to_radians());
        let placed = Frame { origin, ..flat.rotated_about(centre, [1.0, 0.0, 0.0], (-45f64).to_radians()) };
        let expected = placement_matrix(&built, &placed);
        assert!(close_to(&find(&host, "occurrence.move")[0]["to_matrix"], &expected, 1e-5), "{:?}", find(&host, "occurrence.move"));
        assert!(close_to(&profile(&host, "g2")["plane"]["origin"], &origin, 1e-6), "{}", profile(&host, "g2"));

        assert_eq!((&reply["gear"], &reply["relation"]), (&json!("g2"), &json!("crossed")));
        assert_eq!(reply["link"], json!({"a": "g1", "b": "g2", "kind": "crossed"}));
        let approx = |key: &str, expected: f64| (reply[key].as_f64().unwrap() - expected).abs() < 1e-6;
        assert!(approx("shaft_angle", 45.0) && approx("centre_distance", 37.834224), "{reply}");
        assert!(approx("ratio", 0.75) && approx("phase", 9.396482), "{reply}");
        assert!(reply.get("working_pressure_angle").is_none() && reply.get("contact_ratio").is_none(), "{reply}");
        assert_eq!((&reply["partner"]["type"], &reply["partner"]["hand"], &reply["partner"]["teeth"]), (&json!("helical"), &json!("right"), &json!(15)));
        assert_eq!(reply["partner"]["helix_angle"], 25.0);
        let store = Store::load(&mut host).unwrap();
        assert_eq!(store.links, [Link { a: "g1".into(), b: "g2".into(), kind: "crossed".into() }]);
        let g2 = &store.gears["g2"];
        assert_eq!((g2.spec.teeth, g2.joint.as_str(), g2.placement.axis), (15, "g2 Axis", Axis::Z));
        assert!((0..3).all(|i| (g2.placement.origin[i] - origin[i]).abs() < 1e-6), "{:?}", g2.placement);
    }

    #[test]
    fn crossed_partner_of_its_own_width_starts_half_its_width_before_the_contact() {
        let mut host = with_g1(json!({"type": "helical", "bore_type": "none"}));
        let params = json!({"gear_id": "g1", "relation": "crossed", "helix_angle": 25, "hand": "right", "teeth": 15,
                            "own_face_width": true, "face_width": 6});
        execute(&mut host, "mate", &params).unwrap();
        // contact centre C = (37.834224, 0, 5) on g1's mid-plane; the partner's axis z2 = (0, h, h);
        // its origin is C - (6 / 2) z2
        let h = std::f64::consts::FRAC_1_SQRT_2;
        let origin = [37.834224, -3.0 * h, 5.0 - 3.0 * h];
        let joint = find(&host, "joint.as_built")[0];
        assert!(close_to(&joint["at"]["point"], &origin, 1e-6) && close_to(&joint["at"]["z"], &[0.0, h, h], 1e-9), "{joint}");
        assert!(close_to(&profile(&host, "g2")["plane"]["origin"], &origin, 1e-6), "{}", profile(&host, "g2"));
        let g2 = &Store::load(&mut host).unwrap().gears["g2"];
        assert_eq!(g2.spec.face_width, 6.0);
        assert!((0..3).all(|i| (g2.placement.origin[i] - origin[i]).abs() < 1e-6), "{:?}", g2.placement);
    }

    #[test]
    fn crossed_refusals() {
        let crossed = |extra: Value| {
            let mut p = json!({"gear_id": "g1", "relation": "crossed", "helix_angle": 25, "hand": "right", "teeth": 15});
            p.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            p
        };
        let cases = [
            (json!({}), crossed(json!({})), "type", "crossed axes need two helical gears"),
            (json!({"type": "helical"}), crossed(json!({"helix_angle": 20, "hand": "left"})), "helix_angle", "shaft angle 0"),
            (json!({"type": "helical", "teeth": 12}), crossed(json!({})), "gear", "gear g1 has a shift"),
            (json!({"type": "helical"}), crossed(json!({"type": "herringbone"})), "type", "crossed axes need two helical gears"),
        ];
        for (g1, params, field, reason) in cases {
            let mut host = with_g1(g1);
            let e = invalid(execute(&mut host, "mate", &params));
            assert_eq!(e.field, field, "{params}: {}", e.reason);
            assert!(e.reason.contains(reason), "{params}: {}", e.reason);
            assert!(find(&host, "component.create").is_empty() && find(&host, "storage.set").is_empty(), "{params}");
        }
    }
}
