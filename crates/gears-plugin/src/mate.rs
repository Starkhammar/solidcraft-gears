//! Mate Gear: builds a partner gear for a picked one, in its own component. A partner that
//! meshes gets its own revolute joint (a rack its slider), is placed in mesh and its joint is
//! linked to the picked gear's with SolidCraft's gear joint (a rack and pinion joint for a rack);
//! a gear on the same shaft is locked to the picked gear by a rigid joint and turns on the picked
//! gear's axis joint. A worm drive is a crossed pair at right angles: a wheel for a picked worm,
//! or a worm for a picked worm wheel or helical gear, placed and phased by their helical
//! stand-ins and linked with the worm driving.

use crate::bounds::shapes_overlap;
use crate::build::assembly::{begin_component, component_frame_from, finish_locked, finish_partner, finish_rack, link_gears, link_rack, link_worm};
use crate::build::centre::build_centre;
use crate::build::teeth::build_teeth;
use crate::entries::{reply_dims, unique_component_name, unknown_gear_id, unreadable_gear, warnings_reply, EntryError};
use crate::frame::{cross, dot, reference_frame, rotation_in, Axis, Frame};
use crate::host::Host;
use crate::mate_params::{field_rules, parse_mate, MateParams, Relation, Side, Size};
use crate::params::{to_params, Placement, Target};
use crate::store::{kinds, read_joints, GearRecord, Joints, Link, Store};
use gear_math::crossed::{check_crossed, crossed_geometry, crossed_partner, crossed_types, CrossedPair};
use gear_math::dims::cyl_dims;
use gear_math::internal::{internal_geometry, internal_phase, pinion_for_ring, pinion_phase_in_ring, ring_form_for, ring_partner, InternalPair};
use gear_math::mesh::{mesh_partner, mesh_types, parallel_geometry, teeth_for_ratio_in, PartnerTeeth};
use gear_math::phase::external_phase;
use gear_math::rack::{rack_length, rack_pitch, rack_shear, rack_space_x};
use gear_math::rack_pair::{
    pinion_for_rack_with_cause, pinion_on_rack_phase, rack_form_for, rack_geometry, rack_holds_pinion_both_ways, rack_partner_with_cause, rack_shift, RackCause, RackPair,
    RackRefusal,
};
use gear_math::limits::STRONG_WHEEL_STARTS_MAX;
use gear_math::ranges::{bound, Range, Unit};
use gear_math::spec::{Form, GearSpec, GearType, Hand, Print, SpecError, WheelKind};
use gear_math::worm::{plain_wheel, wheel_for, worm_as_helical, worm_for, worm_geometry};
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

/// A partner worked out for one relation: its spec, where it stands, its phase (radians; none
/// for a rack, whose placement is given by `rack_shift`), the relation as the reply names it, the
/// link kind, the relation's own numbers for the reply, and its joint.
struct Planned {
    partner: GearSpec,
    placed: Frame,
    phase: Option<f64>,
    relation: &'static str,
    kind: &'static str,
    numbers: Vec<(&'static str, Value)>,
    joining: Joining,
}

/// Mate Gear. Every refusal comes before any build command.
pub fn mate(host: &mut dyn Host, raw: &Value) -> Result<Value, EntryError> {
    let params = parse_mate(raw).map_err(EntryError::Invalid)?;
    let preview = host.is_preview()?;
    let mut store = Store::load(host)?;
    store.reconcile(host)?;
    // The manual's page goes as soon as the user builds (the save drops its record).
    crate::manual::shown::remove_page(host, &mut store)?;
    let joints = read_joints(host)?;
    store.check_links(&joints);
    let list = host.run("component.list", json!({}))?;
    let picked = pick(&store, &joints, &params.target, &list)?;
    let spec = &picked.record.spec;
    // The choices the picked gear cannot take, refused before anything is read further (the
    // dialog hook offers only the others: crate::dialog).
    let ties = picked_ties(&store, &joints, &picked);
    let by_ratio = matches!(params.size, Size::Ratio(_));
    choice_rules(&picked.id, spec, &ties, params.relation, params.gear_type.as_ref(), by_ratio, target_field(&params.target))
        .map_err(EntryError::Invalid)?;
    // A count that could not be read is refused where the pick uses it: a picked wheel's worm
    // drive takes the worm's Starts, not Teeth (greyed); any other the Teeth that size it, not
    // Starts (a picked worm's, greyed).
    let wheel_picked = params.relation == Relation::WormDrive && spec.gear_type != GearType::Worm;
    let unread = if wheel_picked { &params.starts_error } else if by_ratio { &None } else { &params.teeth_error };
    if let Some(e) = unread {
        return Err(EntryError::Invalid(e.clone()));
    }
    if params.relation == Relation::SameShaft {
        return same_shaft(host, store, &list, &picked, &params, preview);
    }
    let plan = if params.relation == Relation::WormDrive {
        // A wheel is sized by its teeth, or by the ratio to the worm's starts; a worm by its starts.
        let teeth = match (&spec.gear_type, params.size) {
            (_, Size::Teeth(z)) => z,
            (GearType::Worm, Size::Ratio(r)) => teeth_for_ratio_in(spec.teeth, r, &wheel_teeth(spec)).map_err(EntryError::Invalid)?,
            (_, Size::Ratio(_)) => spec.teeth,
        };
        plan_worm_drive(&picked, &params, teeth)?
    } else {
        plan_mesh(&picked, &params)?
    };
    let Planned { partner, placed, phase, relation, kind, numbers, joining } = plan;

    let axis = picked.record.placement.axis;
    let (id, record, built_notes) = build_partner(host, &mut store, &partner, &placed, axis, joining, preview)?;
    match kind {
        // The picked gear drives: a pinion its rack, a rack its pinion; the radius is the pinion's.
        kinds::RACK => {
            let pinion = if spec.gear_type == GearType::Rack { &partner } else { spec };
            link_rack(host, &picked.record.joint, &record.joint, cyl_dims(pinion).pitch_r)?;
        }
        // The worm drives, whichever of the two was picked.
        kinds::WORM => {
            let (worm_joint, wheel_joint, worm, wheel) = if spec.gear_type == GearType::Worm {
                (&picked.record.joint, &record.joint, spec, &partner)
            } else {
                (&record.joint, &picked.record.joint, &partner, spec)
            };
            link_worm(host, worm_joint, wheel_joint, worm.worm_starts, wheel.teeth)?;
        }
        _ => {
            link_gears(host, &picked.record.joint, &record.joint, spec.teeth, partner.teeth, kind == kinds::INTERNAL)?;
        }
    }

    let dims = cyl_dims(&partner);
    let mut notes = overlap_warnings(&store, &list, &id, &partner, &placed, &[picked.id.as_str()]);
    notes.extend(built_notes);
    notes.extend(ignored_warnings(spec, &params));
    let link = Link { a: picked.id.clone(), b: id.clone(), kind: kind.into() };
    let mut reply = json!({
        "gear": id,
        "component": record.component,
        "body": record.body,
        "joint": record.joint,
        "relation": relation,
        "link": {"a": link.a, "b": link.b, "kind": link.kind},
        "partner": to_params(&partner, &record.placement, None),
        "dims": reply_dims(&partner),
        "warnings": warnings_reply(&partner, &dims, notes),
    });
    if let Some(phase) = phase {
        reply["phase"] = json!(phase.to_degrees());
    }
    for (key, value) in numbers {
        reply[key] = value;
    }
    // What was built of a worm wheel: a preview of the strong wheel shows the plain one.
    if partner.gear_type == GearType::WormWheel {
        reply["built"] = json!(match (&partner.wheel_kind, preview) {
            (WheelKind::Strong, false) => "strong",
            (WheelKind::Strong, true) => "plain (preview)",
            (WheelKind::Plain, _) => "plain",
        });
    }
    finish(host, store, id, record, link, reply)
}

/// The partner of a relation that meshes (beside, in a ring, on a rack or on a crossed axis),
/// sized by its teeth or by its ratio to the picked gear.
fn plan_mesh(picked: &Picked, params: &MateParams) -> Result<Planned, EntryError> {
    let spec = &picked.record.spec;
    // The relation, type and size were judged by `choice_rules`; `rack_offset` counts only for a
    // picked rack (the dialog greys it for any other gear, so a value left in it is not used).
    let teeth = match params.size {
        Size::Teeth(z) => z,
        Size::Ratio(r) => {
            let partner = ratio_partner(&spec.gear_type, spec.teeth, params.relation, params.gear_type.as_ref());
            teeth_for_ratio_in(spec.teeth, r, &partner).map_err(EntryError::Invalid)?
        }
    };
    // Each plan makes one pair check at most (the partner functions of gear-math), and nothing
    // else in a mate run makes one: the check's own limit is the whole run's work budget
    // (`gear_math::mesh_check::RunWork`), so a mate spends no more fuel on checks than an edit may.
    let plan = match (params.relation, &spec.gear_type, &params.gear_type) {
        (Relation::Crossed, _, _) => plan_crossed(picked, params, teeth)?,
        (_, GearType::Ring, _) => plan_pinion_in_ring(picked, params, teeth)?,
        (_, GearType::Rack, _) => plan_pinion_on_rack(picked, params, teeth)?,
        (_, _, Some(GearType::Ring)) => plan_ring(picked, params, teeth)?,
        (_, _, Some(GearType::Rack)) => plan_rack(picked, params, teeth)?,
        _ => plan_meshes(picked, params, teeth)?,
    };
    Ok(plan)
}

/// A pinion on a picked rack stands along it by `rack_offset`, so a nonzero `angle` was not
/// applied; `rack_offset` counts only for a picked rack. The dialog greys the field that does not
/// count; a value left in it (or a script's) is not used, and the reply says so, as an edit says
/// `placement_ignored`.
fn ignored_warnings(picked: &GearSpec, params: &MateParams) -> Vec<Value> {
    let mut notes = Vec::new();
    if params.relation != Relation::Meshes {
        return notes;
    }
    let rack = picked.gear_type == GearType::Rack;
    if rack && params.angle_deg != 0.0 {
        let message = format!("a pinion on a rack stands along it by rack_offset, so angle {} was not applied", params.angle_deg);
        notes.push(json!({"code": "angle_ignored", "message": message}));
    }
    if !rack && params.rack_offset != 0.0 {
        let message = format!("rack_offset is used only when the picked gear is a rack, so {} mm was not applied", params.rack_offset);
        notes.push(json!({"code": "rack_offset_ignored", "message": message}));
    }
    notes
}

/// Saves the new gear `id` and its link, fits the view and returns `reply`: the end of every
/// relation.
fn finish(host: &mut dyn Host, mut store: Store, id: String, record: GearRecord, link: Link, mut reply: Value) -> Result<Value, EntryError> {
    if let (Some(warning), Some(warnings)) = (store.page_warning.take(), reply["warnings"].as_array_mut()) {
        warnings.push(warning);
    }
    store.gears.insert(id, record);
    store.links.push(link);
    store.save(host)?;
    host.run("view.fit", json!({}))?;
    Ok(reply)
}

/// A refusal of a value copied from gear `picked_id` (`picked`), put on the field the dialog
/// shows for it, saying what was copied and what to choose instead: a copied bore or keyway on
/// `bore_type`; a groove copied with type `same` (same shaft) on `face_width`; for the relations
/// that mesh, a copied face width on `own_face_width` and a copied tooth value (module, pressure
/// angle, addendum, dedendum, backlash, the frozen shift, groove, and on a parallel axis helix
/// angle and hand) on the size field, the only tooth value chosen, and a refusal of the tooth
/// count on `ratio` when sizing by ratio. Any other refusal is unchanged.
fn on_shown_field(e: SpecError, params: &MateParams, picked_id: &str, picked: &GearSpec) -> SpecError {
    let same_shaft = params.relation == Relation::SameShaft;
    let copied = |what: String, choose: &str| format!("gear {picked_id}'s {what} does not fit this gear ({}): {choose}", e.reason.trim_end_matches('.'));
    let (field, reason) = match e.field {
        "bore_diameter" | "d_flat_depth" if params.bore_same => ("bore_type", copied("bore".into(), "choose a bore type of its own")),
        "keyway_width" | "keyway_depth" if params.bore_same => ("bore_type", copied("keyway".into(), "choose a bore type of its own")),
        "groove_width" if same_shaft && params.gear_type.is_none() => {
            ("face_width", copied(format!("{} mm groove", picked.groove_width), "choose a wider face width, or a type of its own"))
        }
        "face_width" if !same_shaft && params.face_width.is_none() => {
            ("own_face_width", copied("face width".into(), "give it a face width of its own"))
        }
        "module" | "pressure_angle" | "addendum" | "dedendum" | "backlash" | "profile_shift" | "groove_width" if !same_shaft => {
            (size_field(params), copied_tooth(&e, picked_id))
        }
        "helix_angle" | "hand" if params.relation == Relation::Meshes => (size_field(params), copied_tooth(&e, picked_id)),
        // A refusal of the tooth count (tip clearance, contact ratio, collision, undercut) when
        // the dialog sizes by ratio and hides `teeth`.
        "teeth" if !same_shaft => match params.size {
            Size::Ratio(r) => return on_ratio(&e, r, params, picked),
            Size::Teeth(_) => return e,
        },
        _ => return e,
    };
    SpecError { field, reason }
}

/// The tooth counts a partner Mate sizes by ratio may have, for a picked gear of `picked_type`
/// and `picked_teeth` teeth: a pinion in a picked ring fewer than the ring's; a ring round the
/// picked pinion at least `RING_TEETH_MIN` and more than the pinion's; any other a wheel's (a
/// rack is never sized by ratio, a worm drive's wheel by [`wheel_teeth`]).
pub(crate) fn ratio_partner(picked_type: &GearType, picked_teeth: u32, relation: Relation, partner_type: Option<&GearType>) -> PartnerTeeth {
    use gear_math::limits::{RING_TEETH_MAX, RING_TEETH_MIN, TEETH_MAX, TEETH_MIN};
    match (relation, picked_type, partner_type) {
        (Relation::Crossed, _, _) => PartnerTeeth::wheel(),
        (_, GearType::Ring, _) => {
            let most = TEETH_MAX.min(picked_teeth.saturating_sub(1)).max(TEETH_MIN);
            PartnerTeeth { fewest: TEETH_MIN, most, needs: format!("a pinion in this {picked_teeth}-tooth ring needs {TEETH_MIN} to {most} teeth") }
        }
        (_, GearType::Rack, _) => PartnerTeeth::wheel(),
        (_, _, Some(GearType::Ring)) => {
            let fewest = RING_TEETH_MIN.max(picked_teeth + 1).min(RING_TEETH_MAX);
            PartnerTeeth {
                fewest,
                most: RING_TEETH_MAX,
                needs: format!("a ring gear round this {picked_teeth}-tooth pinion needs {fewest} to {RING_TEETH_MAX} teeth"),
            }
        }
        _ => PartnerTeeth::wheel(),
    }
}

/// The tooth counts of a worm wheel for the picked `worm`: from the fewest free of undercut at its
/// pressure angle to `WORM_WHEEL_TEETH_MAX`.
pub(crate) fn wheel_teeth(worm: &GearSpec) -> PartnerTeeth {
    let (fewest, most) = (gear_math::wheel_sections::least_wheel_teeth(worm), gear_math::limits::WORM_WHEEL_TEETH_MAX);
    let at = gear_math::ranges::number(worm.pressure_angle_deg);
    PartnerTeeth { fewest, most, needs: format!("a worm wheel for this worm needs {fewest} to {most} teeth at a pressure angle of {at}°") }
}

/// A refusal of the tooth count a ratio gave, on Ratio: as the ratios that give the counts the
/// refusal names ("at least N teeth", "at most N teeth"), in the sentence a ratio out of range
/// gets; any other with the count it gave.
fn on_ratio(e: &SpecError, r: f64, params: &MateParams, picked: &GearSpec) -> SpecError {
    let partner = match params.relation {
        Relation::WormDrive if picked.gear_type == GearType::Worm => wheel_teeth(picked),
        relation => ratio_partner(&picked.gear_type, picked.teeth, relation, params.gear_type.as_ref()),
    };
    let named = |words: &str| {
        e.reason.split(words).nth(1).and_then(|rest| rest.split(' ').next()).and_then(|n| n.parse::<u32>().ok()).filter(|_| e.reason.contains(" teeth"))
    };
    let narrowed = match (named("at least "), named("at most ")) {
        (Some(least), _) => Some(PartnerTeeth { fewest: least.max(partner.fewest), most: partner.most, needs: e.reason.clone() }),
        (None, Some(most)) => Some(PartnerTeeth { fewest: partner.fewest, most: most.min(partner.most), needs: e.reason.clone() }),
        (None, None) => None,
    };
    if let Some(Err(refusal)) = narrowed.filter(|p| p.fewest <= p.most).map(|p| teeth_for_ratio_in(picked.teeth, r, &p)) {
        return refusal;
    }
    let teeth = (r * picked.teeth as f64).round();
    SpecError { field: "ratio", reason: format!("Ratio {} gives {teeth} teeth: {}", gear_math::mesh::format_ratio(r), e.reason) }
}

/// The field that sizes the partner: `ratio` when sized by ratio, else `teeth`.
fn size_field(params: &MateParams) -> &'static str {
    if matches!(params.size, Size::Ratio(_)) {
        "ratio"
    } else {
        "teeth"
    }
}

/// The reason of a refusal of a copied tooth value, for the size field: its advice for a field
/// the dialog does not show (": use ...") left out.
fn copied_tooth(e: &SpecError, picked_id: &str) -> String {
    let rule = e.reason.split(": use ").next().unwrap_or(&e.reason);
    format!("{rule} (with gear {picked_id}'s {}): choose another tooth count", e.field.replace('_', " "))
}

/// The direction at `angle` (radians) from `reference`'s x, in its plane.
fn in_plane(reference: &Frame, angle: f64) -> [f64; 3] {
    std::array::from_fn(|i| angle.cos() * reference.x[i] + angle.sin() * reference.y[i])
}

/// Where a partner on the picked gear's parallel axis stands: its centre `distance` from the
/// picked gear's at `angle` (radians) from its reference x, its mid-plane in the picked gear's
/// (the phase of a helical pair is worked out there), its face turned by `phase` in the same
/// reference.
fn beside(picked: &Picked, partner: &GearSpec, distance: f64, angle: f64, phase: f64) -> Frame {
    let (reference, current) = (&picked.reference, &picked.current);
    let towards = in_plane(reference, angle);
    let rise = (picked.record.spec.face_width - partner.face_width) / 2.0;
    let origin = std::array::from_fn(|i| current.origin[i] + distance * towards[i] + rise * current.z[i]);
    let x = in_plane(reference, phase);
    Frame { origin, x, y: cross(current.z, x), z: current.z }
}

/// Meshes with, on a parallel axis.
fn plan_meshes(picked: &Picked, params: &MateParams, teeth: u32) -> Result<Planned, EntryError> {
    let spec = &picked.record.spec;
    // mesh_partner refuses a pair that check_external refuses, its 2D mesh check included; the
    // pair's geometry is then read without running that check a second time.
    let shown = |e| EntryError::Invalid(on_shown_field(e, params, &picked.id, spec));
    let partner = mesh_partner(spec, &params.request(spec, teeth)).map_err(shown)?;
    let pair = parallel_geometry(spec, &partner);

    let angle = params.angle_deg.to_radians();
    let phase = external_phase(spec, &partner, picked.rotation, angle);
    let placed = beside(picked, &partner, pair.centre_distance, angle, phase);
    let numbers = vec![
        ("centre_distance", json!(pair.centre_distance)),
        ("ratio", json!(pair.ratio)),
        ("working_pressure_angle", json!(pair.working_pressure_angle.to_degrees())),
        ("contact_ratio", json!(pair.contact_ratio)),
    ];
    Ok(Planned { partner, placed, phase: Some(phase), relation: "meshes", kind: kinds::GEAR, numbers, joining: Joining::Own })
}

/// A refusal of a ring row put on a field the dialog shows: the backlash, which both gears of a
/// ring pair take from the picked gear, on the field the gear was picked by (it is the picked
/// gear that needs more); everything else as [`on_shown_field`] puts it.
fn on_ring_field(e: SpecError, params: &MateParams, picked: &Picked) -> SpecError {
    if e.field == "backlash" {
        let reason = format!(
            "gear {}'s backlash of {} mm is too small for a ring pair ({}): give gear {} more backlash with Edit Gear",
            picked.id, picked.record.spec.print.backlash, e.reason, picked.id
        );
        return SpecError { field: target_field(&params.target), reason };
    }
    on_shown_field(e, params, &picked.id, &picked.record.spec)
}

/// A partner of an internal pair at `angle` (radians) from the picked gear's centre in its
/// reference plane, its mid-plane in the picked gear's (both of `pair`), its face turned by
/// `phase` in the same reference, with the reply's numbers.
fn internal_planned(picked: &Picked, partner: GearSpec, pair: &InternalPair, angle: f64, phase: f64) -> Planned {
    let placed = beside(picked, &partner, pair.centre_distance, angle, phase);
    let numbers = vec![
        ("centre_distance", json!(pair.centre_distance)),
        ("ratio", json!(partner.teeth as f64 / picked.record.spec.teeth as f64)),
        ("working_pressure_angle", json!(pair.working_pressure_angle.to_degrees())),
        ("contact_ratio", json!(pair.contact_ratio)),
    ];
    Planned { partner, placed, phase: Some(phase), relation: "meshes", kind: kinds::INTERNAL, numbers, joining: Joining::Own }
}

/// Meshes with, a ring gear around the picked pinion: its centre at the position angle from the
/// pinion's, its face turned by `internal_phase`.
fn plan_ring(picked: &Picked, params: &MateParams, teeth: u32) -> Result<Planned, EntryError> {
    let spec = &picked.record.spec;
    let shown = |e| EntryError::Invalid(on_ring_field(e, params, picked));
    let ring = ring_partner(spec, &params.request(spec, teeth), params.ring_rim).map_err(shown)?;
    let pair = internal_geometry(spec, &ring);
    let angle = params.angle_deg.to_radians();
    let phase = internal_phase(spec, &ring, picked.rotation, angle);
    Ok(internal_planned(picked, ring, &pair, angle, phase))
}

/// Meshes with, a pinion inside the picked ring gear: its centre at the position angle from the
/// ring's, its face turned by `pinion_phase_in_ring`.
fn plan_pinion_in_ring(picked: &Picked, params: &MateParams, teeth: u32) -> Result<Planned, EntryError> {
    let ring = &picked.record.spec;
    let shown = |e| EntryError::Invalid(on_ring_field(e, params, picked));
    let pinion = pinion_for_ring(ring, &params.request(ring, teeth)).map_err(shown)?;
    let pair = internal_geometry(&pinion, ring);
    let angle = params.angle_deg.to_radians();
    let phase = pinion_phase_in_ring(ring, &pinion, picked.rotation, angle);
    Ok(internal_planned(picked, pinion, &pair, angle, phase))
}

/// A refusal of a rack row put on a field the dialog shows, by its cause ([`RackCause`]). With a
/// picked pinion the rack takes the pinion's tooth values and the pair is judged on the endless
/// rack, so a copied value the rack's teeth cannot take, a tip clearance, a collision, a contact
/// ratio under 1 and a check too costly are the picked gear's to change and name the field it was
/// picked by (the cost: "give it some backlash or fewer teeth"); only a rack too short names
/// `teeth`. With a picked rack the pinion takes the rack's values: a rack too short for the
/// pinion, or tooth heights that leave no tip clearance, no pinion tooth count can mend, so they
/// name the pick field; a collision, contact ratio or cost the pinion's size may change stay on
/// `teeth` (the cost saying that the backlash to give is the rack's). Everything else as
/// [`on_shown_field`] puts it.
fn on_rack_field(refusal: RackRefusal, params: &MateParams, picked: &Picked) -> SpecError {
    let RackRefusal { cause, error: e } = refusal;
    let id = &picked.id;
    let picked_rack = picked.record.spec.gear_type == GearType::Rack;
    let copied = matches!(e.field, "module" | "pressure_angle" | "addendum" | "dedendum" | "backlash" | "helix_angle" | "hand");
    let reason = match (picked_rack, cause) {
        (false, RackCause::Spec) if copied => {
            format!("gear {id}'s {} does not suit a rack ({}): change it with Edit Gear", e.field.replace('_', " "), e.reason)
        }
        // The check runs on the endless rack: only the pinion's backlash or teeth change its cost.
        (false, RackCause::Cost) => format!(
            "gear {id} and a rack take longer to check than a plugin run may: change gear {id} with Edit Gear: give it some backlash or fewer teeth"
        ),
        // The pinion copies the rack's backlash.
        (true, RackCause::Cost) => {
            let reason = format!(
                "this pair takes longer to check than a plugin run may: give the rack (gear {id}) some backlash with Edit Gear, or use a pinion with fewer teeth"
            );
            return SpecError { field: size_field(params), reason };
        }
        (false, RackCause::TipClearance | RackCause::Collision | RackCause::ContactRatio) => {
            format!("gear {id} cannot mesh with a rack: {}", e.reason)
        }
        (true, RackCause::TooShort | RackCause::TipClearance) => format!("gear {id} cannot carry this pinion: {}", e.reason),
        _ => return on_shown_field(e, params, id, &picked.record.spec),
    };
    SpecError { field: target_field(&params.target), reason }
}

/// The reply's numbers of a rack pair.
fn rack_numbers(pair: &RackPair) -> Vec<(&'static str, Value)> {
    vec![
        ("pitch_line_distance", json!(pair.pitch_line_distance)),
        ("travel_per_turn", json!(pair.travel_per_turn)),
        ("contact_ratio", json!(pair.contact_ratio)),
    ]
}

/// Meshes with, a rack beside the picked pinion, on a slider of its own. With n the direction at
/// the position angle θ from the pinion's centre (in its reference) and z its axis, a positive
/// pinion turn moves the pitch point along d = z × n; the rack's frame is placed with its x along
/// d (its length, the slider's travel), its y along -n (its teeth towards the pinion) and its z
/// along the pinion's axis, which is right-handed (d × -n = z). Its reference line lies the pitch
/// line distance h from the pinion's centre, its mid-width in the pinion's mid-plane, and its
/// middle space k* = floor(z/2), at k* p + shear/2 along it at mid-width, `rack_shift` e0 along d
/// from the pitch point (the space facing the pinion's tooth on the line of centres): the origin
/// is the picked origin + h n + (e0 - k* p - shear/2) d + ((w1 - w_rack)/2) z. The slider then
/// moves the rack +d as the pinion turns positively, r1 per radian (`joint.rack_pinion`, the
/// pinion first: docs/reference/commands.md, "Mating racks and pinions").
fn plan_rack(picked: &Picked, params: &MateParams, teeth: u32) -> Result<Planned, EntryError> {
    let spec = &picked.record.spec;
    let shown = |e| EntryError::Invalid(on_rack_field(e, params, picked));
    let rack = rack_partner_with_cause(spec, &params.request(spec, teeth), params.rack_height).map_err(shown)?;
    let pair = rack_geometry(spec, &rack);
    let angle = params.angle_deg.to_radians();
    let (reference, current) = (&picked.reference, &picked.current);
    let n = in_plane(reference, angle);
    let d = cross(current.z, n);
    let shift = rack_shift(spec, picked.rotation, angle);
    let along = shift - (rack.teeth / 2) as f64 * rack_pitch(&rack) - rack_shear(&rack) / 2.0;
    let rise = (spec.face_width - rack.face_width) / 2.0;
    let origin = std::array::from_fn(|i| current.origin[i] + pair.pitch_line_distance * n[i] + along * d[i] + rise * current.z[i]);
    let placed = Frame { origin, x: d, y: n.map(|c| -c), z: current.z };
    let mut numbers = rack_numbers(&pair);
    numbers.push(("rack_shift", json!(shift)));
    Ok(Planned { partner: rack, placed, phase: None, relation: "meshes", kind: kinds::RACK, numbers, joining: Joining::Slide })
}

/// The `rack_offset`s at which `pinion` stands over `rack` ([`rack_holds_pinion_both_ways`]: its
/// contact on the teeth through one pitch of the rack's travel either way), rounded inwards to
/// 0.01 mm.
/// The pinion over the rack's middle plus `offset` has the rack's middle space at shift
/// `rack_space_x(k*) - (L/2 + offset)` from its pitch point; the shifts that hold form one range
/// round shift 0 (`check_rack` holds the pinion at any shift within half a pitch), whose ends are
/// found by bisection from there.
pub(crate) fn rack_offset_range(rack: &GearSpec, pinion: &GearSpec) -> (f64, f64) {
    let middle = rack_space_x(rack, rack.teeth / 2) - rack_length(rack) / 2.0;
    let holds = |offset: f64| rack_holds_pinion_both_ways(pinion, rack, middle - offset);
    let far = rack_length(rack) + rack_pitch(rack);
    let edge = |outside: f64| {
        // offset `middle` puts the middle space at the pitch point: shift 0
        let (mut inside, mut outside) = (middle, middle + outside);
        for _ in 0..80 {
            let m = (inside + outside) / 2.0;
            if holds(m) {
                inside = m;
            } else {
                outside = m;
            }
        }
        inside
    };
    ((edge(-far) * 100.0).ceil() / 100.0, (edge(far) * 100.0).floor() / 100.0)
}

/// Meshes with, a pinion beside the picked rack, on its own revolute joint. It stands over the
/// rack's middle plus `rack_offset` (x_F = L/2 + rack_offset along the rack where it now stands,
/// its slider's travel included), its centre C the pitch line distance h above the rack's
/// reference line at the rack's mid-width, its axis the rack's z: the origin is C - (w_pinion/2)
/// z. Seen from it the rack lies at n = -y_rack, so the pitch point moves along z × n = +x_rack as
/// it turns positively, as the rack does when its slider does: `joint.rack_pinion`, the slider
/// first. Its face is turned by `pinion_on_rack_phase` so that a tooth faces the space nearest
/// the foot, measured in the rack's reference. The angle is not used (the pinion is placed along
/// the rack), and an offset that would leave the pinion's contact off the rack's teeth during one
/// pitch of travel either way (a rack slides both ways) is refused, naming the offsets that hold.
fn plan_pinion_on_rack(picked: &Picked, params: &MateParams, teeth: u32) -> Result<Planned, EntryError> {
    let rack = &picked.record.spec;
    let shown = |e| EntryError::Invalid(on_rack_field(e, params, picked));
    let pinion = pinion_for_rack_with_cause(rack, &params.request(rack, teeth)).map_err(shown)?;
    let foot = rack_length(rack) / 2.0 + params.rack_offset;
    let middle = rack_space_x(rack, rack.teeth / 2);
    if !rack_holds_pinion_both_ways(&pinion, rack, middle - foot) {
        let (low, high) = rack_offset_range(rack, &pinion);
        let range = Range::closed(bound(low, true), bound(high, false), Unit::Mm);
        let why = " (the pinion stands over the rack, its contact on the teeth through one tooth of travel either way)";
        return Err(EntryError::Invalid(range.refusal("rack_offset", params.rack_offset, " for this rack and pinion", why)));
    }
    let pair = rack_geometry(&pinion, rack);
    let (reference, current) = (&picked.reference, &picked.current);
    let centre = current.point([foot, pair.pitch_line_distance, rack.face_width / 2.0]);
    let z = current.z;
    let origin = std::array::from_fn(|i| centre[i] - pinion.face_width / 2.0 * z[i]);
    let n = current.y.map(|c| -c);
    let n_angle = dot(n, reference.y).atan2(dot(n, reference.x));
    let phase = pinion_on_rack_phase(rack, &pinion, foot, n_angle);
    let x = in_plane(reference, phase);
    let placed = Frame { origin, x, y: cross(z, x), z };
    let mut numbers = rack_numbers(&pair);
    numbers.push(("rack_offset", json!(params.rack_offset)));
    Ok(Planned { partner: pinion, placed, phase: Some(phase), relation: "meshes", kind: kinds::RACK, numbers, joining: Joining::Own })
}

/// Meshes with, on crossed axes: a helical partner whose axis is the picked axis turned by the
/// shaft angle about the line of centres, through the contact centre on the common
/// perpendicular (mid-plane to mid-plane). The phase is `external_phase`: the tooth lines meet
/// at that point, both gears' mid-planes pass through it, and z1/z2 is the ratio of the normal
/// offsets there (docs/reference/commands.md, crossed helical partners).
fn plan_crossed(picked: &Picked, params: &MateParams, teeth: u32) -> Result<Planned, EntryError> {
    let spec = &picked.record.spec;
    let request = params.request(spec, teeth);
    let named = |mut e: SpecError| {
        e.reason = e.reason.replace("the picked gear", &format!("gear {}", picked.id));
        // A refusal of the picked gear itself names the field it was picked by.
        if e.field == "gear" {
            e.field = target_field(&params.target);
        }
        EntryError::Invalid(on_shown_field(e, params, &picked.id, spec))
    };
    let partner = crossed_partner(spec, &request, params.helix_angle_deg, params.hand.clone()).map_err(named)?;
    let pair = check_crossed(spec, &partner).map_err(named)?;
    let (placed, phase, _) = crossed_placement(picked, spec, &partner, params.angle_deg.to_radians());
    let numbers = vec![
        ("shaft_angle", json!(pair.shaft_angle.to_degrees().abs())),
        ("centre_distance", json!(pair.centre_distance)),
        ("ratio", json!(pair.ratio)),
    ];
    Ok(Planned { partner, placed, phase: Some(phase), relation: "crossed", kind: kinds::CROSSED, numbers, joining: Joining::Own })
}

/// Where a partner on a crossed axis stands, its phase and the pair's geometry, from the picked
/// gear's stand-in `p` (the picked gear itself, or for a worm or worm wheel its helical stand-in)
/// and the partner's `q`: the contact centre on the picked gear's mid-plane, the centre distance
/// from its axis at `angle` (radians) from its reference x; the partner's face turned there by
/// `external_phase` in the picked gear's reference, then its axis tilted by the shaft angle about
/// the line of centres through that centre; its frame then starts half its width before the
/// contact (mid-plane to mid-plane). The one code path of crossed helical pairs and worm drives,
/// in a preview and on Run alike.
fn crossed_placement(picked: &Picked, p: &GearSpec, q: &GearSpec, angle: f64) -> (Frame, f64, CrossedPair) {
    let pair = crossed_geometry(p, q);
    let (reference, current) = (&picked.reference, &picked.current);
    let towards = in_plane(reference, angle);
    let phase = external_phase(p, q, picked.rotation, angle);
    let centre: [f64; 3] = std::array::from_fn(|i| current.origin[i] + p.face_width / 2.0 * current.z[i] + pair.centre_distance * towards[i]);
    let x = in_plane(reference, phase);
    let flat = Frame { origin: centre, x, y: cross(current.z, x), z: current.z };
    let tilted = flat.rotated_about(centre, towards, pair.shaft_angle);
    let placed = tilted.moved(tilted.z.map(|c| -q.face_width / 2.0 * c));
    (placed, phase, pair)
}

/// Why a worm drive is refused for picked gear `id`, whose shaft another gear drives.
pub(crate) fn driven_wheel(id: &str) -> String {
    format!(
        "gear {id} is turned by another gear, and a worm must drive its wheel (a joint follows one link only): \
         give the worm to the gear that drives the train, one that nothing else drives"
    )
}

/// The gear that gear `id` has as its worm, or as its worm's wheel (a `worm` link either way round).
fn worm_of(store: &Store, id: &str) -> Option<String> {
    store.links.iter().filter(|l| l.kind == kinds::WORM).find_map(|l| {
        if l.a == id {
            Some(l.b.clone())
        } else if l.b == id {
            Some(l.a.clone())
        } else {
            None
        }
    })
}

/// Why a worm drive is refused for a picked gear that is neither a worm nor a gear a worm can drive.
const NEEDS_A_WORM: &str = "a worm drive needs a worm, or a helical gear or worm wheel to give a worm to";

/// What the choice rules read of a picked gear besides its spec: the gear a `worm` link joins it
/// to (its worm, or a picked worm's wheel), and whether another gear drives its shaft.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Ties {
    pub worm: Option<String>,
    pub driven: bool,
}

/// Whether a gear of `gear_type` is one a worm drives in a worm drive: a worm wheel, or a helical
/// gear made with Create (the dialog hook greys a worm drive's wheel fields for it).
pub(crate) fn takes_a_worm(gear_type: &GearType) -> bool {
    matches!(gear_type, GearType::WormWheel | GearType::Helical)
}

/// The ties of the picked gear as Mate reads them, from the reconciled gears data and SolidCraft's
/// links: its worm (or a worm's wheel), and whether a link drives its axis joint. The dialog hook
/// reads them from the saved links of gears it has confirmed are there (`crate::dialog`), held to
/// these by `the_hook_offers_what_mate_takes`.
pub(crate) fn picked_ties(store: &Store, joints: &Joints, picked: &Picked) -> Ties {
    Ties { worm: worm_of(store, &picked.id), driven: crate::store::joint_driven(&picked.record.joint, joints) }
}

/// The rules of Mate Gear that the kind of the picked gear `id` (its type and form, a worm's
/// starts), its `ties` and the dialog's choices decide, before any partner is sized: the relation,
/// the partner's type and whether it may be sized by ratio. A refusal names the field to change
/// (`target`: the field the gear was picked by). In order:
///
/// - the dialog's own rules ([`field_rules`]);
/// - a worm meshes only with its wheel and shares its shaft with no gear in this version; a worm
///   wheel meshes only with its worm (Worm drive gives it one) and may carry a gear of a type of
///   its own on its shaft;
/// - a ring gear or a rack carries no gear on its axis;
/// - a worm drive: a wheel that has its worm takes no second one, nor one whose shaft another gear
///   drives (the worm must drive: SolidCraft lets a joint follow one link only), and a picked wheel
///   has its teeth (no ratio); the picked gear is a worm, a worm wheel or a helical gear;
/// - meshing: a ring gear or a rack only on a parallel axis, a picked rack has no turning ratio,
///   and the type rules of the pair gear-math makes (`crossed_types`, the ring and rack pairs'
///   `check_types`, `ring_form_for`, `rack_form_for`, `mesh_types`), which the partner functions
///   apply again.
///
/// The dialog hook offers only the choices that pass (`crate::dialog`), so a choice refused here
/// is one a script asked for.
pub(crate) fn choice_rules(
    id: &str,
    picked: &GearSpec,
    ties: &Ties,
    relation: Relation,
    gear_type: Option<&GearType>,
    by_ratio: bool,
    target: &'static str,
) -> Result<(), SpecError> {
    let refuse = |field: &'static str, reason: String| Err(SpecError { field, reason });
    field_rules(relation, gear_type, by_ratio)?;
    match (&picked.gear_type, relation) {
        (GearType::Worm, Relation::Meshes | Relation::Crossed) => return refuse("relation", "a worm meshes only with its wheel: use Worm drive".into()),
        (GearType::Worm, Relation::SameShaft) => {
            return refuse("relation", "a worm meshes only with its wheel, and in this version no other gear shares its shaft: use Worm drive".into())
        }
        (GearType::WormWheel, Relation::Meshes | Relation::Crossed) => {
            return refuse(
                "relation",
                "a worm wheel meshes only with its worm: use Worm drive to give it one, or On the same shaft for a gear beside it".into(),
            )
        }
        (GearType::WormWheel, Relation::SameShaft) if gear_type.is_none() => {
            return refuse("type", "choose the type of the gear on the wheel's shaft".into())
        }
        _ => {}
    }
    let ring_or_rack = matches!(picked.gear_type, GearType::Ring | GearType::Rack);
    match relation {
        Relation::SameShaft => {
            // A ring has no bore and a rack slides: neither is on a shaft (the stacked gear would
            // turn with the ring's axis or slide with the rack).
            if ring_or_rack {
                let kind = if picked.gear_type == GearType::Ring { "a ring gear" } else { "a rack" };
                return refuse(target, format!("gear {id} is {kind}, which cannot carry a second gear on its axis: pick a wheel"));
            }
            Ok(())
        }
        Relation::WormDrive => {
            if picked.gear_type != GearType::Worm {
                if let Some(worm) = &ties.worm {
                    return refuse(target, format!("gear {id} already has its worm {worm}"));
                }
                if ties.driven {
                    return refuse(target, driven_wheel(id));
                }
                // A picked wheel has its teeth: the pair is sized by the worm's starts.
                if by_ratio {
                    return refuse("size_by", "the wheel has its teeth: choose the worm's starts".into());
                }
            }
            if picked.gear_type != GearType::Worm && !takes_a_worm(&picked.gear_type) {
                return refuse("relation", NEEDS_A_WORM.into());
            }
            Ok(())
        }
        Relation::Meshes | Relation::Crossed => {
            if relation == Relation::Crossed && ring_or_rack {
                return refuse("relation", "a ring gear or a rack meshes only on a parallel axis".into());
            }
            // A rack and its pinion are sized by the rack's tooth count or the pinion's.
            if picked.gear_type == GearType::Rack && by_ratio {
                return refuse("ratio", "a rack has no turning ratio: give its tooth count".into());
            }
            let pinion = || gear_type.cloned().unwrap_or_else(|| picked.family());
            match (relation, &picked.gear_type, gear_type) {
                (Relation::Crossed, _, _) => crossed_types(&picked.gear_type),
                (_, GearType::Ring, Some(GearType::Ring)) => {
                    refuse("type", "a ring gear meshes with a pinion inside it: choose its type or same".into())
                }
                (_, GearType::Ring, _) => gear_math::internal::check_types(&pinion(), picked),
                (_, GearType::Rack, _) => gear_math::rack_pair::check_types(&pinion(), picked),
                (_, _, Some(GearType::Ring)) => ring_form_for(&picked.gear_type).map(|_| ()),
                (_, _, Some(GearType::Rack)) => rack_form_for(&picked.gear_type).map(|_| ()),
                _ => mesh_types(picked, gear_type),
            }
        }
    }
}

/// A refusal of a worm drive's partner (`made`: "worm wheel" or "worm") put on a field the
/// dialog shows for Worm drive (the picked gear, the wheel's teeth or ratio, its width and kind,
/// the worm's starts and length, the centre): a value the partner takes from the picked gear (its
/// tooth values, a worm's thread, a wheel's teeth or shift) on the field the gear was picked by,
/// naming whose value it is; a picked worm's backlash, too small for the strong wheel, on
/// `wheel_kind`; a fault of the wheel's default width on `own_face_width`; the rest as
/// [`on_shown_field`] puts it.
fn on_worm_field(e: SpecError, params: &MateParams, picked: &Picked, made: &str) -> SpecError {
    let id = &picked.id;
    let spec = &picked.record.spec;
    let worm_picked = spec.gear_type == GearType::Worm;
    let reason = &e.reason;
    let (field, reason) = match e.field {
        "backlash" if worm_picked => (
            "wheel_kind",
            format!(
                "gear {id}'s backlash of {} mm is too small for the strong wheel ({reason}): choose the plain wheel, or give gear {id} more backlash with Edit Gear",
                spec.print.backlash
            ),
        ),
        "face_width" if worm_picked && params.face_width.is_none() => {
            ("own_face_width", format!("the wheel's default width does not fit ({reason}): give it a width of its own"))
        }
        "gear" => (target_field(&params.target), reason.replace("the picked gear", &format!("gear {id}"))),
        // Taken from the picked gear: a picked wheel's teeth too (a worm's starts are its own).
        "module" | "pressure_angle" | "hand" | "addendum" | "dedendum" | "helix_angle" | "thread_share" | "worm_diameter" | "type"
        | "backlash" | "profile_shift" => {
            (target_field(&params.target), format!("gear {id}'s {} does not suit a {made} ({reason})", e.field.replace('_', " ")))
        }
        "starts" if worm_picked => {
            (target_field(&params.target), format!("gear {id}'s starts do not suit a {made} ({reason})"))
        }
        "teeth" if !worm_picked => (target_field(&params.target), format!("gear {id}'s teeth do not suit a {made} ({reason})")),
        _ => return on_shown_field(e, params, id, spec),
    };
    SpecError { field, reason }
}

/// Worm drive: a crossed pair at right angles, placed as [`crossed_placement`] places a crossed
/// helical partner from the two helical stand-ins (`worm_as_helical` of the worm, `plain_wheel` of
/// the wheel, or the picked helical gear itself), so that the worm's middle lies on the wheel's
/// mid-plane, the centre distance (d1 + d2) / 2 from it. For a picked worm the partner is its wheel
/// of `teeth` teeth (`wheel_for`: the given width, else half the worm's tip diameter; the strong
/// wheel unless the plain one is chosen, or the worm has more starts than the strong wheel is made
/// for and none was chosen); for a picked worm wheel or helical gear (no shift, a helix a worm can
/// take) it is its worm (`worm_for`, of `starts` and `worm_length`; a worm wheel's worm takes the
/// thread the wheel was made for). Either way the worm must cover the length the wheel's tips
/// reach (`length_needed`).
fn plan_worm_drive(picked: &Picked, params: &MateParams, teeth: u32) -> Result<Planned, EntryError> {
    let spec = &picked.record.spec;
    let angle = params.angle_deg.to_radians();
    let short = |worm: &GearSpec, needed: f64| {
        format!(
            "a worm {} mm long does not cover the wheel, whose teeth reach {} mm of it",
            gear_math::worm::mm(worm.face_width),
            gear_math::worm::mm(needed)
        )
    };
    let (partner, worm, wheel_kind, placement) = match spec.gear_type {
        GearType::Worm => {
            let kind = match params.wheel_kind {
                WheelKind::Strong if !params.wheel_kind_given && spec.worm_starts > STRONG_WHEEL_STARTS_MAX => WheelKind::Plain,
                ref kind => kind.clone(),
            };
            let shown = |e| EntryError::Invalid(on_worm_field(e, params, picked, "worm wheel"));
            let wheel = wheel_for(spec, &params.request(spec, teeth), kind.clone()).map_err(shown)?;
            let pair = worm_geometry(spec, &wheel);
            if spec.face_width < pair.length_needed {
                let reason = format!(
                    "{}: make gear {} at least {} mm long with Edit Gear, or give the wheel fewer teeth",
                    short(spec, pair.length_needed),
                    picked.id,
                    gear_math::worm::mm((pair.length_needed * 100.0).ceil() / 100.0)
                );
                return Err(refuse(target_field(&params.target), reason));
            }
            let placement = crossed_placement(picked, &worm_as_helical(spec), &plain_wheel(&wheel), angle);
            (wheel, spec.clone(), kind, placement)
        }
        GearType::WormWheel | GearType::Helical => {
            let shown = |e| EntryError::Invalid(on_worm_field(e, params, picked, "worm"));
            let worm = worm_for(spec, params.starts, params.worm_length, &params.request(spec, spec.teeth)).map_err(shown)?;
            let pair = worm_geometry(&worm, spec);
            if worm.face_width < pair.length_needed {
                let at_least = gear_math::worm::mm((pair.length_needed * 100.0).ceil() / 100.0);
                return Err(refuse("worm_length", format!("{}: make it at least {at_least} mm long", short(&worm, pair.length_needed))));
            }
            let placement = crossed_placement(picked, &plain_wheel(spec), &worm_as_helical(&worm), angle);
            let kind = if spec.gear_type == GearType::WormWheel { spec.wheel_kind.clone() } else { WheelKind::Plain };
            (worm.clone(), worm, kind, placement)
        }
        // refused before by `choice_rules`
        _ => return Err(refuse("relation", NEEDS_A_WORM.into())),
    };
    let wheel = if spec.gear_type == GearType::Worm { &partner } else { spec };
    let pair = worm_geometry(&worm, wheel);
    let (placed, phase, crossed) = placement;
    let numbers = vec![
        ("centre_distance", json!(pair.centre_distance)),
        ("shaft_angle", json!(crossed.shaft_angle.to_degrees().abs())),
        ("ratio", json!(pair.ratio)),
        ("lead_angle", json!(pair.lead_angle.to_degrees())),
        ("wheel_kind", json!(if wheel_kind == WheelKind::Strong { "strong" } else { "plain" })),
    ];
    Ok(Planned { partner, placed, phase: Some(phase), relation: "worm_drive", kind: kinds::WORM, numbers, joining: Joining::Own })
}

/// The specification of a gear on the picked gear's shaft: free (the two do not mesh). Type
/// `same` takes the picked gear's type, helix angle, hand and groove; a type of its own takes
/// them from the fields. Teeth, width and print settings are the fields', the bore the picked
/// gear's unless one is chosen.
fn shaft_spec(picked: &Picked, params: &MateParams, teeth: u32, face_width: f64) -> Result<GearSpec, EntryError> {
    let (picked_id, picked) = (&picked.id, &picked.record.spec);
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
        face_width,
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
        form: Form::Straight,
        ring_rim: 0.0,
        rack_height: 0.0,
        worm_diameter: 0.0,
        thread_share: 0.0,
        worm_starts: 0,
        wheel_kind: WheelKind::Strong,
    };
    spec.validate().map_err(|e| EntryError::Invalid(on_shown_field(e, params, picked_id, picked)))?;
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
    // parse_mate sizes a same-shaft gear by teeth and gives it a face width of its own
    let (Size::Teeth(teeth), Some(face_width)) = (params.size, params.face_width) else {
        return Err(refuse("size_by", "a gear on the same shaft is sized by its teeth and has a face width of its own".into()));
    };
    let spec = &picked.record.spec;
    let partner = shaft_spec(picked, params, teeth, face_width)?;
    let offset = match params.side {
        Side::Above => spec.face_width + hub_height(spec) + params.gap,
        Side::Below => -(params.gap + partner.face_width + hub_height(&partner)),
    };
    let placed = picked.reference.moved(picked.current.z.map(|c| offset * c));

    // Every gear of a shaft is locked to the gear that owns its axis joint, so one broken lock
    // strands no other gear. An unreadable owner is found by its raw placement id, or refused.
    let unread = |base: &str| {
        let reason = format!("the base gear {base} of gear {}'s shaft cannot be read, so nothing can be locked to the shaft", picked.id);
        refuse(target_field(&params.target), reason)
    };
    let base = match store.shaft_base(&picked.id) {
        Some(owner) => match store.gears.get(&owner) {
            Some(r) => r.occurrence_id.map_or_else(|| json!(r.occurrence), |id| json!(id)),
            None => match store.unreadable[&owner].raw["occurrence_id"].as_u64() {
                Some(id) => json!(id),
                None => return Err(unread(&owner)),
            },
        },
        None => {
            let reason = format!(
                "the base gear of gear {}'s shaft, which owned its axis joint {}, is gone or its saved data cannot be read, \
                 so nothing can be locked to the shaft: make a new gear with Create Gear and stack on that",
                picked.id, picked.record.joint
            );
            return Err(refuse(target_field(&params.target), reason));
        }
    };
    let joining = Joining::Locked { base, shared: picked.record.joint.clone() };
    let axis = picked.record.placement.axis;
    let (id, record, built_notes) = build_partner(host, &mut store, &partner, &placed, axis, joining, preview)?;

    let dims = cyl_dims(&partner);
    let mut notes = overlap_warnings(&store, list, &id, &partner, &placed, &[picked.id.as_str()]);
    notes.extend(built_notes);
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
        "dims": reply_dims(&partner),
        "warnings": warnings_reply(&partner, &dims, notes),
    });
    finish(host, store, id, record, link, reply)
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
            (None, None) => return Err(refuse("gear", format!("{body} was not made by Gearwright"))),
        },
        Target::Id(id) if store.unreadable.contains_key(id.as_str()) => return Err(unreadable_gear("gear_id", id)),
        Target::Id(id) => store.gears.get_key_value(id.as_str()).map(|(k, _)| k.as_str()).ok_or_else(|| unknown_gear_id(id))?,
    };
    let record = store.gears[id].clone();
    if !joints.ids.contains_key(&record.joint) {
        let reason = format!("gear {id} has lost its axis joint {}, so nothing can be linked to it", record.joint);
        return Err(refuse(target_field(target), reason));
    }
    // A gear on a shaft turns with the shared axis only through its own rigid joint.
    if let Some(lock) = record.lock.as_ref().filter(|lock| !joints.ids.contains_key(*lock)) {
        return Err(refuse(target_field(target), format!("gear {id} has lost its lock {lock}")));
    }
    let current = component_frame_from(list, id, &record)?;
    let built = Frame::new(record.placement.origin, record.placement.axis);
    let reference = reference_frame(&built, &current);
    let rotation = rotation_in(&reference, &current);
    Ok(Picked { id: id.to_string(), record, current, reference, rotation })
}

/// The field a refusal of the picked gear names: `gear_id` when it was named by id, else `gear`.
fn target_field(target: &Target) -> &'static str {
    if matches!(target, Target::Id(_)) {
        "gear_id"
    } else {
        "gear"
    }
}

/// How a new gear is held: on a revolute joint of its own, locked by a rigid joint to the
/// placement `base` (an id, or a name for a record saved without one) of a gear turning on
/// `shared`, or (a rack) on a slider of its own along its length ([`finish_rack`]).
pub(crate) enum Joining {
    Own,
    Locked { base: Value, shared: String },
    Slide,
}

/// Builds `spec` as a new gear in its own component: a new id and unique component name, the
/// teeth and centre built at `placed`'s origin in the frame of `axis` (as `create` builds a gear
/// at its placement), then moved onto `placed` and joined there as `joining` says. Returns the
/// id, the record, whose stored placement is `placed`'s origin with `axis` (a locked gear's
/// `joint` is the shared one, its `lock` its rigid joint), and the build's notes for the reply's
/// warnings (a preview of a strong worm wheel says the Run builds it).
pub(crate) fn build_partner(
    host: &mut dyn Host,
    store: &mut Store,
    spec: &GearSpec,
    placed: &Frame,
    axis: Axis,
    joining: Joining,
    preview: bool,
) -> Result<(String, GearRecord, Vec<Value>), EntryError> {
    let id = store.new_id();
    let built = Frame::new(placed.origin, axis);
    let (component, occurrence, occurrence_id) = begin_component(host, &id, &unique_component_name(store, spec, &id))?;
    let mut made = build_teeth(host, &id, spec, &built, preview)?;
    build_centre(host, &id, spec, &cyl_dims(spec), &built, &mut made, preview)?;
    let (joint, lock) = match joining {
        Joining::Own => (finish_partner(host, &id, &occurrence, &built, placed)?, None),
        Joining::Locked { base, shared } => (shared, Some(finish_locked(host, &id, &occurrence, &built, placed, base)?)),
        Joining::Slide => (finish_rack(host, &id, &occurrence, &built, placed)?, None),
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
    Ok((id, record, made.notes))
}

/// An `overlaps_gear` warning for each readable gear, other than `new_id` and those in `skip`,
/// whose bounds the new gear's overlap ([`shapes_overlap`]). Where a gear stands is
/// read from `list`; a gear whose placement cannot be read there is left out.
pub(crate) fn overlap_warnings(store: &Store, list: &Value, new_id: &str, spec: &GearSpec, placed: &Frame, skip: &[&str]) -> Vec<Value> {
    store
        .gears
        .iter()
        .filter(|(id, _)| id.as_str() != new_id && !skip.contains(&id.as_str()))
        .filter(|(id, record)| component_frame_from(list, id, record).is_ok_and(|other| shapes_overlap(placed, spec, &other, &record.spec)))
        .map(|(id, _)| json!({"code": "overlaps_gear", "message": format!("the new gear overlaps gear {id}")}))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entries::execute;
    use crate::frame::{dot, placement_matrix, Axis, Frame};
    use crate::host::FakeHost;
    use crate::params::Placement;
    use crate::store::{Link, Store};
    use gear_math::spec::SpecError;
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

    /// The checks judge a pair at rotation 0 and position angle 0 whatever the placement, so the
    /// verdict of a pair at the edge of the external check's work limit does not depend on where
    /// `mate` puts the partner: at the angle 0, and at 123 degrees with the picked gear turned 7
    /// degrees. (Its work does vary with the position angle: one pair needs 146.6 million at 0
    /// and 167.0 at 0.3 rad.) One pair 0.2% under the limit, accepted; one over it, refused for
    /// cost.
    #[test]
    fn a_pair_at_the_work_limit_gets_one_verdict_wherever_it_is_placed() {
        let near = json!({"type": "helical", "module": 0.3, "teeth": 400, "pressure_angle": 20, "helix_angle": 45, "hand": "right",
            "addendum": 1.5, "dedendum": 2, "profile_shift_mode": "none", "backlash": 0, "bore_type": "none"});
        let over = json!({"type": "spur", "module": 0.4, "teeth": 400, "pressure_angle": 25, "addendum": 1.5, "dedendum": 1.6,
            "profile_shift_mode": "manual", "profile_shift": 0.5, "backlash": 0, "bore_type": "none"});
        for (g1, accepted) in [(near, true), (over, false)] {
            let mut verdicts = Vec::new();
            for (angle, turn) in [(0.0, 0.0), (123.0, 7.0f64)] {
                let mut host = with_g1(g1.clone());
                let (s, c) = turn.to_radians().sin_cos();
                host.parts[0].transform = Some([[c, s, 0.0, 0.0], [-s, c, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]);
                let result = execute(&mut host, "mate", &json!({"gear_id": "g1", "relation": "meshes", "size_by": "teeth", "type": "same", "teeth": 400, "bore_type": "none", "angle": angle}));
                let verdict = result.map(|_| "accepted".to_string()).map_err(|e| invalid(Err(e)).reason);
                assert_eq!(verdict.is_ok(), accepted, "{g1} at {angle} turned {turn}: {verdict:?}");
                verdicts.push(verdict);
            }
            assert!(verdicts.windows(2).all(|w| w[0] == w[1]), "{verdicts:?}");
            if !accepted {
                assert!(verdicts[0].as_ref().unwrap_err().contains("takes longer to check than a plugin run may"), "{verdicts:?}");
            }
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

    /// A partner whose root fillet does not fit its tooth space is built without it and the mate
    /// reply warns `fillet_left_out`, as `create` does: spur m0.3 z30 at 30 degrees, addendum 1,
    /// dedendum 1.84, backlash 0 (the gear of case `create-fillet-left-out`), picked without a
    /// fillet; its 30-tooth partner (Auto shift 0 at 30 teeth: the same tooth) asks for one.
    #[test]
    fn a_partner_whose_fillet_does_not_fit_is_warned() {
        let tight = json!({"module": 0.3, "teeth": 30, "pressure_angle": 30, "addendum": 1, "dedendum": 1.84,
            "profile_shift_mode": "none", "backlash": 0, "bore_type": "none"});
        let mut picked = tight.clone();
        picked["root_fillet"] = json!(false);
        let mut host = with_g1(picked);
        let reply = execute(&mut host, "mate", &json!({"gear_id": "g1", "relation": "meshes", "size_by": "teeth", "teeth": 30, "root_fillet": true})).unwrap();
        let codes: Vec<&str> = reply["warnings"].as_array().unwrap().iter().map(|w| w["code"].as_str().unwrap()).collect();
        assert!(codes.contains(&"fillet_left_out"), "{reply}");
        assert_eq!(reply["partner"]["root_fillet"], true);
        // its outline is the one without a fillet: 6 segments a tooth, no fillet splines
        let fitted = find(&host, "sketch.spline.fit_tolerance").len();
        let mut plain = with_g1(tight);
        execute(&mut plain, "create", &json!({"module": 0.3, "teeth": 30, "pressure_angle": 30, "addendum": 1, "dedendum": 1.84,
            "profile_shift_mode": "none", "backlash": 0, "bore_type": "none", "root_fillet": false, "pos_x": 50})).unwrap();
        assert_eq!(fitted, find(&plain, "sketch.spline.fit_tolerance").len());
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
        // Gears' own refusal behind SolidCraft's in the case mate-wrong-family
        let mut host = with_g1(json!({}));
        let e = invalid(execute(&mut host, "mate", &json!({"gear_id": "g1", "type": "helical"})));
        assert_eq!(e.reason, "a spur gear meshes on a parallel axis only with another spur gear");
        assert!(find(&host, "component.create").is_empty() && find(&host, "storage.set").is_empty());
        let mut host = with_g1(json!({}));
        host.joints.retain(|j| j.name != "g1 Axis");
        let e = invalid(execute(&mut host, "mate", &json!({"gear_id": "g1"})));
        assert_eq!((e.field, e.reason.as_str()), ("gear_id", "gear g1 has lost its axis joint g1 Axis, so nothing can be linked to it"));
        assert!(find(&host, "component.create").is_empty() && find(&host, "storage.set").is_empty());
        // the ratio refusal names the neighbouring whole-tooth ratios
        let mut host = with_g1(json!({}));
        let e = invalid(execute(&mut host, "mate", &json!({"gear_id": "g1", "size_by": "ratio", "ratio": 1.53})));
        assert!(e.reason.contains("1.55 (31 teeth)"), "{}", e.reason);
    }

    /// Mate's Worm drive on `g1` with `extra` params.
    fn worm_drive(extra: Value) -> Value {
        let mut p = json!({"gear_id": "g1", "relation": "worm_drive", "size_by": "teeth", "teeth": 40});
        p.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        p
    }

    /// The frame a gear's joint stands in: its `joint.as_built` call's point and z.
    fn joint_at(host: &FakeHost, n: usize) -> ([f64; 3], [f64; 3]) {
        let joint = find(host, "joint.as_built")[n];
        let v = |key: &str| -> [f64; 3] { serde_json::from_value(joint["at"][key].clone()).unwrap() };
        (v("point"), v("z"))
    }

    /// The turntable pair: a wheel of 40 teeth for the default worm (module 2, 1 start, pitch
    /// diameter 20, 40 long, on Z at the origin). Its axis is square to the worm's, its centre 50
    /// (10 + 40) from the worm's axis at angle 0, and its mid-plane through the worm's middle (z
    /// 20): its joint stands half its width (12 / 2) before that centre along its axis. One gear
    /// link, the worm as `a` (1 start, 40 teeth); the stored link keeps the picked worm first.
    #[test]
    fn mate_worm_drive_places_the_wheel() {
        let mut host = with_g1(json!({"type": "worm"}));
        let reply = execute(&mut host, "mate", &worm_drive(json!({}))).unwrap();
        let (point, z) = joint_at(&host, 0);
        assert!(dot(z, [0.0, 0.0, 1.0]).abs() < 1e-12, "{z:?}");
        let centre: [f64; 3] = std::array::from_fn(|i| point[i] + 6.0 * z[i]);
        assert!(close(&json!(centre), &[50.0, 0.0, 20.0]), "{centre:?}");
        assert_eq!(find(&host, "joint.gear"), [&json!({"a": "g1 Axis", "b": "g2 Axis", "ra": 1, "rb": 40})]);
        let store = Store::load(&mut host).unwrap();
        assert_eq!(store.links, [Link { a: "g1".into(), b: "g2".into(), kind: "worm".into() }]);
        let g2 = &store.gears["g2"];
        assert_eq!((g2.spec.gear_type.clone(), g2.spec.teeth, g2.spec.face_width, g2.spec.wheel_kind.clone()), (GearType::WormWheel, 40, 12.0, WheelKind::Strong));
        assert_eq!((&reply["relation"], &reply["link"]), (&json!("worm_drive"), &json!({"a": "g1", "b": "g2", "kind": "worm"})));
        assert!(near(&reply["ratio"], 40.0) && near(&reply["shaft_angle"], 90.0) && near(&reply["centre_distance"], 50.0), "{reply}");
        assert!((reply["lead_angle"].as_f64().unwrap() - 5.710593).abs() < 1e-6, "{reply}");
        assert_eq!((&reply["built"], &reply["wheel_kind"], &reply["component"]), (&json!("strong"), &json!("strong"), &json!("Worm wheel m2 z40 (g2)")));
        // the strong wheel's sections were lofted; nothing warns
        assert_eq!(find(&host, "solid.loft").len(), 1);
        assert_eq!(reply["warnings"], json!([]), "{reply}");
        // the link is made after the wheel is placed, and nothing drives a joint
        let order: Vec<&str> = host.calls.iter().map(|(c, _)| c.as_str()).collect();
        let at = |c: &str| order.iter().position(|o| *o == c).unwrap();
        assert!(at("occurrence.move") < at("joint.gear") && at("joint.as_built") < at("joint.gear"), "{order:?}");
        assert!(!order.contains(&"joint.drive") && !order.contains(&"joint.edit"), "{order:?}");
    }

    /// A worm drive's calls that place and link the partner: its move, joint and link, without
    /// the placement's name (a plain wheel's component says so).
    fn placing(host: &FakeHost) -> Vec<Value> {
        let mut calls: Vec<Value> = ["occurrence.move", "joint.as_built", "joint.gear"].iter().flat_map(|c| find(host, c)).cloned().collect();
        for call in &mut calls {
            if let Some(map) = call.as_object_mut() {
                map.remove("occurrence");
                if map.contains_key("at") {
                    map.remove("b");
                }
            }
        }
        calls
    }

    /// A preview builds the plain wheel in place of the strong one, at the same
    /// placement, phase, joint and link as the Run, and says so.
    #[test]
    fn the_preview_places_the_wheel_as_the_run_does() {
        let mut run = with_g1(json!({"type": "worm"}));
        let ran = execute(&mut run, "mate", &worm_drive(json!({}))).unwrap();
        let mut preview = with_g1(json!({"type": "worm"}));
        preview.preview = true;
        let shown = execute(&mut preview, "mate", &worm_drive(json!({}))).unwrap();
        assert_eq!(placing(&run), placing(&preview));
        assert_eq!(ran["phase"], shown["phase"]);
        assert_eq!((find(&run, "solid.loft").len(), find(&preview, "solid.loft").len()), (1, 0));
        assert_eq!(shown["built"], "plain (preview)");
        let codes: Vec<&str> = shown["warnings"].as_array().unwrap().iter().map(|w| w["code"].as_str().unwrap()).collect();
        assert_eq!(codes, ["strong_wheel_on_run"], "{shown}");
        assert!(shown["warnings"][0]["message"].as_str().unwrap().contains("Run calculates the strong wheel (about"), "{shown}");
        // the plain wheel itself is plain in both, and says nothing of a Run
        let mut plain = with_g1(json!({"type": "worm"}));
        plain.preview = true;
        let reply = execute(&mut plain, "mate", &worm_drive(json!({"wheel_kind": "plain"}))).unwrap();
        assert_eq!(placing(&plain), placing(&preview));
        assert_eq!(reply["built"], "plain");
        assert!(reply["warnings"].as_array().unwrap().iter().all(|w| w["code"] != "strong_wheel_on_run"), "{reply}");
    }

    /// A worm turned on its joint before Mate (37 degrees) gets its wheel phased
    /// to where its thread now is, `external_phase` of the stand-ins with the worm's turn, and
    /// one link, made after the wheel is placed and before anything drives.
    #[test]
    fn a_turned_worm_gets_its_wheel_in_phase() {
        let mut host = with_g1(json!({"type": "worm"}));
        let turn = 37f64.to_radians();
        let (s, c) = turn.sin_cos();
        host.parts[0].transform = Some([[c, s, 0.0, 0.0], [-s, c, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]);
        let reply = execute(&mut host, "mate", &worm_drive(json!({}))).unwrap();
        let store = Store::load(&mut host).unwrap();
        let (worm, wheel) = (&store.gears["g1"].spec, &store.gears["g2"].spec);
        let expected = external_phase(&worm_as_helical(worm), &plain_wheel(wheel), turn, 0.0);
        assert!(near(&reply["phase"], expected.to_degrees()), "{reply} {}", expected.to_degrees());
        let unturned = external_phase(&worm_as_helical(worm), &plain_wheel(wheel), 0.0, 0.0);
        assert!((expected - unturned).abs() > 1e-3);
        assert_eq!(find(&host, "joint.gear").len(), 1);
        let order: Vec<&str> = host.calls.iter().map(|(c, _)| c.as_str()).collect();
        let at = |c: &str| order.iter().position(|o| *o == c).unwrap();
        assert!(at("occurrence.move") < at("joint.gear") && !order.contains(&"joint.drive"), "{order:?}");
    }

    /// A helical gear made with Create whose helix is a worm's lead angle (z40, normal module
    /// 1.990074, helix 5.710593: the turntable wheel's plain stand-in) gets its worm: axial module
    /// 2, pitch diameter 20, thread share 0.5 (as the wheel's standard teeth leave), linked with the
    /// worm as SolidCraft's `a` while the stored link keeps the picked wheel first.
    #[test]
    fn a_worm_for_a_picked_helical() {
        let mut host = with_g1(json!({"type": "helical", "module": 1.990074, "teeth": 40, "helix_angle": 5.710593, "bore_type": "none"}));
        let reply = execute(&mut host, "mate", &json!({"gear_id": "g1", "relation": "worm_drive"})).unwrap();
        let store = Store::load(&mut host).unwrap();
        let worm = &store.gears["g2"].spec;
        assert_eq!((worm.gear_type.clone(), worm.worm_starts, worm.thread_share, worm.face_width), (GearType::Worm, 1, 0.5, 40.0));
        assert!((worm.worm_diameter - 20.0).abs() < 1e-5 && (worm.module - 2.0).abs() < 1e-6, "{worm:?}");
        assert_eq!(find(&host, "joint.gear"), [&json!({"a": "g2 Axis", "b": "g1 Axis", "ra": 1, "rb": 40})]);
        assert_eq!(store.links, [Link { a: "g1".into(), b: "g2".into(), kind: "worm".into() }]);
        assert_eq!(find(&host, "solid.coil").len(), 1);
        assert_eq!(reply["component"], "Worm m2 1 start (g2)");
        assert!(reply.get("built").is_none() && reply["wheel_kind"] == "plain", "{reply}");
        assert!((reply["centre_distance"].as_f64().unwrap() - 50.0).abs() < 1e-5 && near(&reply["shaft_angle"], 90.0), "{reply}");
        // the worm's axis is square to the wheel's; its middle on the wheel's mid-plane (z 5),
        // 50 from the wheel's axis
        let (point, z) = joint_at(&host, 0);
        assert!(dot(z, [0.0, 0.0, 1.0]).abs() < 1e-12, "{z:?}");
        let middle: [f64; 3] = std::array::from_fn(|i| point[i] + 20.0 * z[i]);
        assert!(close_to(&json!(middle), &[50.0, 0.0, 5.0], 1e-5), "{middle:?}");
    }

    /// Both directions of a worm drive, both hands: a picked worm gets its wheel, a picked wheel
    /// its worm; the worm is always SolidCraft's `a` and the link external (the crossed placement
    /// turns a left-hand partner the other way about the line of centres: the wheel's axis
    /// reverses with the hand).
    #[test]
    fn a_worm_drive_links_the_worm_first_for_both_hands() {
        let mut axes = Vec::new();
        for hand in ["right", "left"] {
            let mut host = with_g1(json!({"type": "worm", "hand": hand}));
            let reply = execute(&mut host, "mate", &worm_drive(json!({}))).unwrap();
            assert_eq!(find(&host, "joint.gear"), [&json!({"a": "g1 Axis", "b": "g2 Axis", "ra": 1, "rb": 40})], "{hand}");
            assert_eq!(reply["partner"]["hand"], hand);
            axes.push(joint_at(&host, 0).1);
        }
        assert!(close(&json!(axes[0]), &[0.0, 1.0, 0.0]) && close(&json!(axes[1]), &[0.0, -1.0, 0.0]), "{axes:?}");
    }

    /// A worm wheel whose worm is gone (a stored wheel with no worm link) gets a worm of the thread
    /// it was made for; one that has its worm is refused, as is a helical gear given a worm before.
    #[test]
    fn a_worm_wheel_gets_its_worm_once() {
        let mut host = with_g1(json!({"type": "helical", "bore_type": "none"}));
        let mut store = Store::load(&mut host).unwrap();
        store.gears.get_mut("g1").unwrap().spec = crate::params::read_create(&json!({"type": "worm_wheel", "bore_type": "none"})).unwrap().spec;
        store.save(&mut host).unwrap();
        host.calls.clear();
        execute(&mut host, "mate", &json!({"gear_id": "g1", "relation": "worm_drive"})).unwrap();
        let worm = Store::load(&mut host).unwrap().gears["g2"].spec.clone();
        assert_eq!((worm.worm_diameter, worm.thread_share, worm.worm_starts), (20.0, 0.45, 1));
        assert_eq!(find(&host, "joint.gear"), [&json!({"a": "g2 Axis", "b": "g1 Axis", "ra": 1, "rb": 40})]);
        host.calls.clear();
        let e = invalid(execute(&mut host, "mate", &json!({"gear_id": "g1", "relation": "worm_drive", "angle": 180})));
        assert_eq!((e.field, e.reason.as_str()), ("gear_id", "gear g1 already has its worm g2"));
        assert!(find(&host, "component.create").is_empty());
    }

    /// A worm of more starts than the strong wheel is made for gets the plain wheel when none is
    /// chosen; asking for the strong one is refused on `wheel_kind`.
    #[test]
    fn a_worm_of_two_starts_gets_the_plain_wheel() {
        let mut host = with_g1(json!({"type": "worm", "starts": 2}));
        let mut params = worm_drive(json!({}));
        params.as_object_mut().unwrap().remove("teeth");
        let reply = execute(&mut host, "mate", &params).unwrap();
        assert_eq!((&reply["built"], &reply["wheel_kind"]), (&json!("plain"), &json!("plain")));
        // 40 teeth by default: 40 / 2
        assert!(near(&reply["ratio"], 20.0), "{reply}");
        assert_eq!(find(&host, "joint.gear"), [&json!({"a": "g1 Axis", "b": "g2 Axis", "ra": 2, "rb": 40})]);
        let mut host = with_g1(json!({"type": "worm", "starts": 2}));
        let e = invalid(execute(&mut host, "mate", &worm_drive(json!({"wheel_kind": "strong"}))));
        assert_eq!(e.field, "wheel_kind");
        assert!(e.reason.contains("1-start worms"), "{}", e.reason);
    }

    /// A helical gear that another gear drives (g2, Mate's partner of g1) cannot be given a worm:
    /// its joint already follows a link, and SolidCraft lets a joint follow one only (it fails the
    /// worm's link after the worm is built). Refused on the pick before anything is built; the
    /// gear that drives the train takes one.
    #[test]
    fn a_driven_gear_gets_no_worm() {
        let helical = json!({"type": "helical", "module": 1.990074, "teeth": 40, "helix_angle": 5.710593, "face_width": 12, "bore_type": "none"});
        let mut host = with_g1(helical);
        execute(&mut host, "mate", &json!({"gear_id": "g1", "size_by": "teeth", "teeth": 40})).unwrap();
        host.calls.clear();
        let e = invalid(execute(&mut host, "mate", &json!({"gear_id": "g2", "relation": "worm_drive"})));
        assert_eq!(e.field, "gear_id");
        assert_eq!(
            e.reason,
            "gear g2 is turned by another gear, and a worm must drive its wheel (a joint follows one link only): give the worm to the gear that drives the train, one that nothing else drives"
        );
        assert!(find(&host, "solid.coil").is_empty() && find(&host, "component.create").is_empty());
        // the gear that drives the train takes one
        execute(&mut host, "mate", &json!({"gear_id": "g1", "relation": "worm_drive", "angle": 180})).unwrap();
        // the fake refuses a second link to a joint as SolidCraft does
        assert!(host.run("joint.gear", json!({"a": "g3 Axis", "b": "g2 Axis", "ra": 1, "rb": 40})).is_err());
    }

    /// A picked wheel has its teeth: Worm drive sized by ratio is refused on Size by.
    #[test]
    fn a_picked_wheel_is_not_sized_by_ratio() {
        let mut host = with_g1(json!({"type": "helical", "module": 1.990074, "teeth": 40, "helix_angle": 5.710593, "face_width": 12, "bore_type": "none"}));
        let e = invalid(execute(&mut host, "mate", &json!({"gear_id": "g1", "relation": "worm_drive", "size_by": "ratio", "ratio": 40})));
        assert_eq!((e.field, e.reason.as_str()), ("size_by", "the wheel has its teeth: choose the worm's starts"));
    }

    /// A number field the dialog greys for the pick (a picked wheel's Teeth, its width; a picked
    /// worm's Starts and Length) is not used, so a value left in it, whole or not, in range or
    /// not, refuses nothing: the person cannot change it there.
    #[test]
    fn a_greyed_number_refuses_nothing() {
        let worm = json!({"type": "worm"});
        let wheel_helical = json!({"type": "helical", "module": 1.990074, "teeth": 40, "helix_angle": 5.710593, "bore_type": "none"});
        for leftover in [json!({"teeth": 20.5}), json!({"teeth": -5}), json!({"teeth": 1e12}), json!({"own_face_width": true, "face_width": -3})] {
            let mut host = with_g1(wheel_helical.clone());
            let mut params = worm_drive(json!({}));
            params.as_object_mut().unwrap().extend(leftover.as_object().unwrap().clone());
            assert!(execute(&mut host, "mate", &params).is_ok(), "picked wheel, {leftover}: {:?}", execute(&mut with_g1(wheel_helical.clone()), "mate", &params));
        }
        for leftover in [json!({"starts": 2.5}), json!({"starts": -1}), json!({"starts": 9}), json!({"worm_length": -5}), json!({"worm_length": 1e9})] {
            let mut host = with_g1(worm.clone());
            let mut params = worm_drive(json!({"wheel_kind": "plain"}));
            params.as_object_mut().unwrap().extend(leftover.as_object().unwrap().clone());
            assert!(execute(&mut host, "mate", &params).is_ok(), "picked worm, {leftover}: {:?}", execute(&mut with_g1(worm.clone()), "mate", &params));
        }
        // where they count they are refused
        let e = invalid(execute(&mut with_g1(worm.clone()), "mate", &worm_drive(json!({"teeth": 20.5}))));
        assert_eq!((e.field, e.reason.as_str()), ("teeth", "Teeth must be a whole number, not 20.5."));
        let e = invalid(execute(&mut with_g1(wheel_helical.clone()), "mate", &worm_drive(json!({"starts": 2.5}))));
        assert_eq!((e.field, e.reason.as_str()), ("starts", "Starts must be a whole number, not 2.5."));
    }

    /// Every refusal of a worm drive, or of a worm or worm wheel in another relation, names a field
    /// Mate shows, before anything is built.
    #[test]
    fn worm_drive_refusals() {
        let worm = json!({"type": "worm"});
        let wheel_helical = json!({"type": "helical", "module": 1.990074, "teeth": 40, "helix_angle": 5.710593, "bore_type": "none"});
        let cases = [
            (worm.clone(), json!({"gear_id": "g1"}), "relation", "a worm meshes only with its wheel: use Worm drive"),
            (worm.clone(), json!({"gear_id": "g1", "relation": "crossed", "type": "helical"}), "relation", "use Worm drive"),
            (worm.clone(), json!({"gear_id": "g1", "relation": "same_shaft"}), "relation", "no other gear shares its shaft"),
            (json!({}), worm_drive(json!({})), "relation", "a worm drive needs a worm, or a helical gear or worm wheel to give a worm to"),
            (json!({"type": "ring", "teeth": 60}), worm_drive(json!({})), "relation", "a worm drive needs a worm"),
            (worm.clone(), worm_drive(json!({"teeth": 11})), "teeth", "Teeth 11 is too few for a worm wheel: use 12 to 80 (at a pressure angle of 25°)."),
            (worm.clone(), worm_drive(json!({"size_by": "ratio", "ratio": 11})), "ratio", "Ratio 11 is too small: use 12 to 80 (it gives 11 teeth; a worm wheel for this worm needs 12 to 80 teeth at a pressure angle of 25°)."),
            (worm.clone(), worm_drive(json!({"own_face_width": true, "face_width": 17})), "face_width", "use more than 0 and at most 16.78 mm (0.7 times its worm's tip diameter)"),
            (json!({"type": "worm", "backlash": 0}), worm_drive(json!({})), "wheel_kind", "gear g1's backlash of 0 mm is too small for the strong wheel"),
            (json!({"type": "worm", "worm_length": 30}), worm_drive(json!({})), "gear_id", "make gear g1 at least 35.69 mm long"),
            (json!({"type": "worm", "worm_length": 30}), json!({"gear": [{"type": "body", "name": "g1 Gear"}], "relation": "worm_drive"}), "gear", "35.69 mm"),
            (wheel_helical.clone(), json!({"gear_id": "g1", "relation": "worm_drive", "worm_length": 30}), "worm_length", "make it at least 35.69 mm long"),
            (wheel_helical.clone(), json!({"gear_id": "g1", "relation": "worm_drive", "starts": 5}), "starts", "Starts 5 is too many: use 1 to 4."),
            (json!({"type": "helical", "teeth": 40, "bore_type": "none"}), json!({"gear_id": "g1", "relation": "worm_drive"}), "starts", "use 3 or 4 starts"),
            (json!({"type": "helical", "module": 1.990074, "teeth": 12, "helix_angle": 5.710593, "bore_type": "none"}), json!({"gear_id": "g1", "relation": "worm_drive"}), "gear_id", "shift"),
        ];
        for (g1, params, field, words) in cases {
            let mut host = with_g1(g1.clone());
            let e = invalid(execute(&mut host, "mate", &params));
            assert_eq!(e.field, field, "{g1} {params}: {}", e.reason);
            assert!(e.reason.contains(words), "{g1} {params}: {}", e.reason);
            assert!(find(&host, "component.create").is_empty() && find(&host, "storage.set").is_empty(), "{params}");
        }
    }

    /// A worm wheel meshes only with its worm, and carries a gear of its own type on its shaft.
    #[test]
    fn a_worm_wheel_takes_its_worm_or_a_gear_on_its_shaft() {
        let mut host = with_g1(json!({"type": "worm"}));
        execute(&mut host, "mate", &worm_drive(json!({"wheel_kind": "plain"}))).unwrap();
        host.calls.clear();
        for (params, field, words) in [
            (json!({"gear_id": "g2", "relation": "meshes", "size_by": "teeth", "teeth": 20}), "relation", "a worm wheel meshes only with its worm"),
            (json!({"gear_id": "g2", "relation": "crossed", "size_by": "teeth", "teeth": 20}), "relation", "a worm wheel meshes only with its worm"),
            (json!({"gear_id": "g2", "relation": "same_shaft"}), "type", "choose the type of the gear on the wheel's shaft"),
            (json!({"gear_id": "g2", "relation": "worm_drive"}), "gear_id", "gear g2 already has its worm g1"),
        ] {
            let e = invalid(execute(&mut host, "mate", &params));
            assert_eq!((e.field, e.reason.contains(words)), (field, true), "{params}: {}", e.reason);
        }
        assert!(find(&host, "component.create").is_empty());
        let reply = execute(&mut host, "mate", &json!({"gear_id": "g2", "relation": "same_shaft", "type": "spur", "teeth": 20, "bore_type": "none"})).unwrap();
        assert_eq!((&reply["relation"], &reply["link"]["kind"]), (&json!("same_shaft"), &json!("shaft")));
    }

    /// The figures docs/usage.md quotes for worm drives are the rules' own.
    #[test]
    fn the_usage_quotes_the_worm_drive_figures() {
        use gear_math::limits::*;
        let text = include_str!("../../../docs/usage.md");
        let worm = |pa: f64| GearSpec { pressure_angle_deg: pa, ..crate::params::read_create(&json!({"type": "worm"})).unwrap().spec };
        let request = crate::mate_params::parse_mate(&json!({"gear_id": "g1"})).unwrap().request(&worm(25.0), 40);
        let wheel = wheel_for(&worm(25.0), &request, WheelKind::Strong).unwrap();
        let least_20 = gear_math::wheel_sections::least_wheel_teeth(&worm(20.0));
        let least_25 = gear_math::wheel_sections::least_wheel_teeth(&worm(25.0));
        for quoted in [
            format!("{least_25} to {WORM_WHEEL_TEETH_MAX} ({least_20} at 20°)"),
            format!("a worm of {WORM_STARTS_MIN} to {WORM_STARTS_MAX} starts"),
            format!("{WORM_DIAMETER_MODULES_MIN} to {WORM_DIAMETER_MODULES_MAX} axial modules"),
            format!("{}-start worms only", STRONG_WHEEL_STARTS_MAX),
            format!("{} mm for the turntable pair", gear_math::worm::mm(worm_geometry(&worm(25.0), &wheel).length_needed)),
            format!("{} mm for the turntable worm", gear_math::worm::default_wheel_width(&worm(25.0))),
        ] {
            assert!(text.contains(&quoted), "usage.md does not say {quoted:?}");
        }
    }

    /// The heaviest worm-drive Mate run: a strong wheel of 5 planes and 80 teeth for a worm long
    /// enough to cover it, with every centre feature a wheel takes (round bore with keyway, hub,
    /// set screw, nut trap). Its host calls are pinned, far under the 200-call margin; the worm for
    /// a picked wheel takes fewer.
    #[test]
    fn the_heaviest_worm_drive_takes_few_calls() {
        let mut host = with_g1(json!({"type": "worm", "worm_length": 60}));
        let heavy = worm_drive(json!({"teeth": 80, "own_face_width": true, "face_width": 16, "bore_type": "round", "bore_diameter": 5,
            "keyway": true, "hub": true, "hub_diameter": 30, "hub_height": 8, "set_screw": "M3", "nut_trap": true}));
        let reply = execute(&mut host, "mate", &heavy).unwrap();
        assert_eq!(reply["built"], "strong");
        assert_eq!(host.calls.len(), 64);
        let mut host = with_g1(json!({"type": "helical", "module": 1.990074, "teeth": 40, "helix_angle": 5.710593, "bore_type": "none"}));
        let params = json!({"gear_id": "g1", "relation": "worm_drive", "starts": 1, "bore_type": "round", "bore_diameter": 5, "keyway": true});
        execute(&mut host, "mate", &params).unwrap();
        assert!(host.calls.len() < 64, "{}", host.calls.len());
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
        // above g2 (z 10..20), turning on g1 Axis
        assert_eq!(profile(&host, "g3")["plane"]["origin"], json!([0.0, 0.0, 21.0]));
        // locked to the base of the shaft, g1's placement (3), not chained to g2's
        assert_eq!(find(&host, "joint.as_built"), [&json!({"type": "rigid", "a": 3, "b": "Spur m2 z40 (g3):1", "name": "g3 Shaft"})]);
        assert_eq!((&reply["joint"], &reply["lock"]), (&json!("g1 Axis"), &json!("g3 Shaft")));
        assert_eq!(reply["link"], json!({"a": "g2", "b": "g3", "kind": "shaft"}));
        let store = Store::load(&mut host).unwrap();
        assert_eq!(store.gears["g3"].joint, "g1 Axis");
        let joints = crate::store::read_joints(&mut host).unwrap();
        assert!(store.clone().check_links(&joints).is_empty());
    }

    /// Whether `host` was sent no command that builds or saves.
    fn built_nothing(host: &FakeHost) -> bool {
        host.calls.iter().all(|(c, _)| !c.starts_with("solid.") && !c.starts_with("sketch.") && c != "component.create" && c != "storage.set")
    }

    #[test]
    fn a_shaft_gear_that_lost_its_lock_is_refused() {
        for relation in [json!({}), json!({"relation": "crossed", "helix_angle": 25, "hand": "right", "teeth": 15}), json!({"relation": "same_shaft"})] {
            let mut host = with_g1(json!({"type": "helical", "bore_type": "none"}));
            execute(&mut host, "mate", &shaft("g1", json!({"teeth": 20}))).unwrap();
            // the user deleted g2's rigid joint: g2 floats free of g1 Axis
            host.joints.retain(|j| j.name != "g2 Shaft");
            host.calls.clear();
            let mut by_id = json!({"gear_id": "g2"});
            by_id.as_object_mut().unwrap().extend(relation.as_object().unwrap().clone());
            let e = invalid(execute(&mut host, "mate", &by_id));
            assert_eq!((e.field, e.reason.as_str()), ("gear_id", "gear g2 has lost its lock g2 Shaft"), "{relation}");
            let mut by_pick = relation.clone();
            by_pick["gear"] = json!([{"type": "body", "name": "g2 Gear"}]);
            let e = invalid(execute(&mut host, "mate", &by_pick));
            assert_eq!((e.field, e.reason.as_str()), ("gear", "gear g2 has lost its lock g2 Shaft"), "{relation}");
            assert!(built_nothing(&host), "{relation}: {:?}", host.calls);
        }
    }

    #[test]
    fn a_lost_axis_joint_names_the_field_the_gear_was_picked_by() {
        let mut host = with_g1(json!({}));
        host.joints.retain(|j| j.name != "g1 Axis");
        let e = invalid(execute(&mut host, "mate", &json!({"gear": [{"type": "body", "name": "g1 Gear"}]})));
        assert_eq!(e.field, "gear");
        let e = invalid(execute(&mut host, "mate", &json!({"gear_id": "g1"})));
        assert_eq!(e.field, "gear_id");
    }

    /// g1, g2 on its shaft, then g1's record made unreadable (`occurrence_id` kept or removed).
    fn shaft_with_unreadable_base(keep_id: bool) -> FakeHost {
        let mut host = with_g1(json!({}));
        execute(&mut host, "mate", &shaft("g1", json!({"teeth": 30}))).unwrap();
        host.document["gears"]["g1"]["spec"]["teeth"] = json!("many");
        if !keep_id {
            host.document["gears"]["g1"].as_object_mut().unwrap().remove("occurrence_id");
        }
        host.calls.clear();
        host
    }

    #[test]
    fn stacking_on_a_shaft_whose_base_is_unreadable() {
        // the base's raw placement id (3) is still the lock target
        let mut host = shaft_with_unreadable_base(true);
        execute(&mut host, "mate", &shaft("g2", json!({"teeth": 40}))).unwrap();
        assert_eq!(find(&host, "joint.as_built")[0]["a"], 3);
        // without it, refused: no chain to g2
        let mut host = shaft_with_unreadable_base(false);
        let e = invalid(execute(&mut host, "mate", &shaft("g2", json!({"teeth": 40}))));
        assert_eq!((e.field, e.reason.as_str()), ("gear_id", "the base gear g1 of gear g2's shaft cannot be read, so nothing can be locked to the shaft"));
        assert!(built_nothing(&host));
    }

    #[test]
    fn same_shaft_refuses_a_pick_it_cannot_use() {
        let mut host = with_g1(json!({}));
        let e = invalid(execute(&mut host, "mate", &json!({"gear": [{"type": "body", "name": "Body1"}], "relation": "same_shaft"})));
        assert_eq!((e.field, e.reason.as_str()), ("gear", "Body1 was not made by Gearwright"));
        assert!(built_nothing(&host));
        // an unreadable record
        execute(&mut host, "create", &json!({"pos_x": 50})).unwrap();
        host.document["gears"]["g2"]["spec"]["teeth"] = json!("many");
        host.calls.clear();
        let e = invalid(execute(&mut host, "mate", &shaft("g2", json!({}))));
        assert_eq!((e.field, e.reason.as_str()), ("gear_id", "the saved data of gear g2 cannot be read"));
        assert!(built_nothing(&host));
        // a gear whose axis joint is gone
        host.joints.retain(|j| j.name != "g1 Axis");
        let e = invalid(execute(&mut host, "mate", &shaft("g1", json!({}))));
        assert_eq!((e.field, e.reason.as_str()), ("gear_id", "gear g1 has lost its axis joint g1 Axis, so nothing can be linked to it"));
        assert!(built_nothing(&host));
    }

    #[test]
    fn a_copied_bore_or_keyway_that_does_not_fit_names_bore_type() {
        // g1's round 5 mm bore (5.2 cut) on a module 1, 8-tooth gear on its shaft
        let mut host = with_g1(json!({}));
        let e = invalid(execute(&mut host, "mate", &shaft("g1", json!({"module": 1, "teeth": 8}))));
        assert_eq!(e.field, "bore_type", "{}", e.reason);
        assert!(e.reason.starts_with("gear g1's bore does not fit this gear (Bore size 5 mm is too large for this gear: use more than 0 and at most 4.36 mm"), "{}", e.reason);
        assert!(e.reason.ends_with("choose a bore type of its own"), "{}", e.reason);
        assert!(built_nothing(&host));
        // its own bore: refused on the bore's own field
        let e = invalid(execute(&mut host, "mate", &shaft("g1", json!({"module": 1, "teeth": 8, "bore_type": "round", "bore_diameter": 5}))));
        assert_eq!(e.field, "bore_diameter");
        // a copied keyway
        let mut host = with_g1(json!({"keyway": true}));
        let e = invalid(execute(&mut host, "mate", &shaft("g1", json!({"module": 1, "teeth": 10}))));
        assert_eq!(e.field, "bore_type", "{}", e.reason);
        assert!(e.reason.starts_with("gear g1's keyway does not fit this gear (Keyway depth 1 mm is too large: use more than 0 and at most 0.56 mm"), "{}", e.reason);
        // meshes: a 20.2 mm bore cut in a 13-tooth partner
        let mut host = with_g1(json!({"teeth": 40, "bore_diameter": 20}));
        let e = invalid(execute(&mut host, "mate", &json!({"gear_id": "g1", "size_by": "teeth", "teeth": 13})));
        assert_eq!(e.field, "bore_type", "{}", e.reason);
        assert!(e.reason.starts_with("gear g1's bore does not fit this gear"), "{}", e.reason);
        assert!(built_nothing(&host));
    }

    #[test]
    fn a_copied_groove_that_does_not_fit_names_face_width() {
        let mut host = with_g1(json!({"type": "double_helical"}));
        let e = invalid(execute(&mut host, "mate", &shaft("g1", json!({"face_width": 4}))));
        assert_eq!(e.field, "face_width", "{}", e.reason);
        assert!(e.reason.starts_with("gear g1's 3 mm groove does not fit this gear (Groove width 3 mm is too large for a face width of 4 mm: use 0.5 to 2 mm"), "{}", e.reason);
        assert!(e.reason.ends_with("choose a wider face width, or a type of its own"), "{}", e.reason);
        assert!(built_nothing(&host));
        // a double helical type of its own: its own groove field
        let e = invalid(execute(&mut host, "mate", &shaft("g1", json!({"face_width": 4, "type": "double_helical"}))));
        assert_eq!(e.field, "groove_width");
    }

    #[test]
    fn a_copied_face_width_that_does_not_fit_names_own_face_width() {
        // 100 wide at 45 degrees: g1's teeth turn 1.9 times, a 10-tooth partner's 7.5 times
        let mut host = with_g1(json!({"type": "helical", "module": 0.3, "teeth": 40, "helix_angle": 45, "face_width": 100, "bore_type": "none"}));
        let e = invalid(execute(&mut host, "mate", &json!({"gear_id": "g1", "size_by": "teeth", "teeth": 10})));
        assert_eq!(e.field, "own_face_width", "{}", e.reason);
        assert!(e.reason.starts_with("gear g1's face width does not fit this gear (Face width 100 mm is too large at this helix angle and tooth count"), "{}", e.reason);
        assert!(e.reason.ends_with("give it a face width of its own"), "{}", e.reason);
        assert!(built_nothing(&host));
    }

    #[test]
    fn copied_tooth_values_are_refused_on_the_size_field() {
        let params = |extra: Value| {
            let mut p = json!({"gear_id": "g1"});
            p.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            parse_mate(&p).unwrap()
        };
        let picked = GearSpec::default();
        let e = |field| SpecError { field, reason: "the teeth come to a point".into() };
        for field in ["module", "pressure_angle", "addendum", "dedendum", "backlash", "profile_shift", "helix_angle", "hand", "groove_width"] {
            let shown = on_shown_field(e(field), &params(json!({})), "g1", &picked);
            assert_eq!(shown.field, "teeth", "{field}");
            assert!(shown.reason.starts_with("the teeth come to a point (with gear g1's "), "{}", shown.reason);
            assert!(shown.reason.ends_with("): choose another tooth count"), "{}", shown.reason);
            assert_eq!(on_shown_field(e(field), &params(json!({"size_by": "ratio", "ratio": 2})), "g1", &picked).field, "ratio");
        }
        // advice for a field the dialog does not show is left out
        let shift = SpecError { field: "profile_shift", reason: "these profile shifts are too large to mesh without play: use less shift".into() };
        assert_eq!(
            on_shown_field(shift, &params(json!({})), "g1", &picked).reason,
            "these profile shifts are too large to mesh without play (with gear g1's profile shift): choose another tooth count"
        );
        // crossed: helix angle and hand are the partner's own fields
        for field in ["helix_angle", "hand", "teeth", "type", "gear", "angle"] {
            assert_eq!(on_shown_field(e(field), &params(json!({"relation": "crossed"})), "g1", &picked).field, field);
        }
        // on the same shaft every tooth value is a field of its own
        for field in ["module", "pressure_angle", "addendum", "dedendum", "backlash", "profile_shift", "face_width"] {
            assert_eq!(on_shown_field(e(field), &params(json!({"relation": "same_shaft"})), "g1", &picked).field, field);
        }
        // a face width of its own is shown
        assert_eq!(on_shown_field(e("face_width"), &params(json!({"own_face_width": true})), "g1", &picked).field, "face_width");
    }

    /// A tooth chamfer is cut on spur gears only: a partner of any other type gets 0 whatever is
    /// sent, and a spur partner gets the sent chamfer, never the picked gear's.
    #[test]
    fn only_a_spur_partner_takes_a_tooth_chamfer() {
        let chamfer = |g1: Value, params: Value| {
            let mut host = with_g1(g1);
            execute(&mut host, "mate", &params).unwrap();
            Store::load(&mut host).unwrap().gears["g2"].spec.print.tooth_chamfer
        };
        let sent = |extra: Value| {
            let mut p = json!({"gear_id": "g1", "size_by": "teeth", "teeth": 30, "tooth_chamfer": 0.4});
            p.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            p
        };
        for g1 in ["helical", "herringbone", "double_helical"] {
            // meshes: the partner has the picked gear's type
            assert_eq!(chamfer(json!({"type": g1}), sent(json!({"relation": "meshes"}))), 0.0, "{g1}");
            assert_eq!(chamfer(json!({"type": g1}), sent(json!({"relation": "meshes", "type": g1}))), 0.0, "{g1}");
            // on the same shaft, type same
            assert_eq!(chamfer(json!({"type": g1}), sent(json!({"relation": "same_shaft"}))), 0.0, "{g1}");
        }
        let crossed = sent(json!({"relation": "crossed", "helix_angle": 25, "hand": "right", "teeth": 15}));
        assert_eq!(chamfer(json!({"type": "helical", "bore_type": "none"}), crossed), 0.0);
        // a type of its own on a spur gear's shaft
        for own in ["helical", "herringbone", "double_helical"] {
            assert_eq!(chamfer(json!({}), sent(json!({"relation": "same_shaft", "type": own}))), 0.0, "{own}");
        }
        // a spur partner: the chamfer sent, not the picked gear's 0.5
        assert_eq!(chamfer(json!({"tooth_chamfer": 0.5}), sent(json!({"relation": "meshes", "type": "spur"}))), 0.4);
        let unsent = json!({"gear_id": "g1", "relation": "meshes", "size_by": "teeth", "teeth": 30});
        assert_eq!(chamfer(json!({"tooth_chamfer": 0.5}), unsent), 0.0);
        // SolidCraft removes the hidden `tooth_chamfer` of a `type: "same"` mate before the plugin
        // runs, so a script cannot set it. Were it to arrive on a spur pick, the plugin would use it.
        assert_eq!(chamfer(json!({}), sent(json!({"relation": "meshes"}))), 0.4);
        assert_eq!(chamfer(json!({"type": "helical"}), sent(json!({"relation": "same_shaft", "type": "spur"}))), 0.4);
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
    fn bounding_cylinders_count_the_hub_and_any_axis() {
        let spec = GearSpec::default(); // tip radius 22, 10 wide
        let hub = GearSpec { centre: gear_math::spec::Centre { hub: Some((12.0, 6.0)), ..GearSpec::default().centre }, ..GearSpec::default() };
        let here = Frame::new([0.0; 3], Axis::Z);
        // 40 apart (< 44), above the face: only the hub reaches z 10..16
        let above = Frame::new([40.0, 0.0, 12.0], Axis::Z);
        assert!(!shapes_overlap(&here, &spec, &above, &spec));
        assert!(shapes_overlap(&here, &hub, &above, &spec));
        // side by side, apart across the axis
        assert!(!shapes_overlap(&here, &spec, &Frame::new([44.5, 0.0, 0.0], Axis::Z), &spec));
        // a crossed axis: bounding spheres (radius sqrt(22^2 + 5^2) = 22.56 each, centres at mid-width)
        let tilted = Frame::new([0.0; 3], Axis::X);
        assert!(shapes_overlap(&here, &spec, &tilted.moved([35.0, 0.0, 5.0]), &spec));
        assert!(!shapes_overlap(&here, &spec, &tilted.moved([41.0, 0.0, 5.0]), &spec));
    }

    /// A ring's bound is the annulus from its tooth tips to its rim (z60 rim 5: 58 .. 67.5, 10
    /// wide), not the disc of its tip circle: a gear crossing the rim overlaps it, one wholly in
    /// its hole does not.
    #[test]
    fn a_ring_is_bounded_by_its_annulus() {
        let ring = GearSpec { gear_type: GearType::Ring, teeth: 60, ring_rim: 5.0, ..GearSpec::default() };
        let spur = GearSpec::default(); // tip radius 22
        let here = Frame::new([0.0; 3], Axis::Z);
        let at = |x: f64| Frame::new([x, 0.0, 0.0], Axis::Z);
        // in the hole: 35 + 22 = 57 < 58
        assert!(!shapes_overlap(&here, &ring, &at(35.0), &spur));
        assert!(!shapes_overlap(&at(35.0), &spur, &here, &ring));
        // into the teeth: 37 + 22 > 58
        assert!(shapes_overlap(&here, &ring, &at(37.0), &spur));
        // across the rim, beyond the tip circle's reach (58 + 22 = 80 < 85 < 67.5 + 22)
        assert!(shapes_overlap(&here, &ring, &at(85.0), &spur));
        assert!(shapes_overlap(&at(85.0), &spur, &here, &ring));
        assert!(!shapes_overlap(&here, &ring, &at(90.0), &spur));
        // two rings side by side: 2 x 67.5 = 135
        assert!(shapes_overlap(&here, &ring, &at(134.0), &ring));
        assert!(!shapes_overlap(&here, &ring, &at(136.0), &ring));
        // a crossed axis: bounding spheres of the outside radius (sqrt(67.5^2 + 5^2) = 67.685)
        let tilted = Frame::new([0.0; 3], Axis::X);
        assert!(shapes_overlap(&here, &ring, &tilted.moved([85.0, 0.0, 5.0]), &spur));
        assert!(!shapes_overlap(&here, &ring, &tilted.moved([91.0, 0.0, 5.0]), &spur));
    }

    /// `mate` judges a ring in the design by its annulus: a partner over its rim is warned, one
    /// in its hole is not.
    #[test]
    fn mate_warns_of_a_ring_by_its_annulus() {
        // ring g1 at the origin; spur g2 at x 130 (108 .. 152, clear of the rim at 67.5)
        let mut host = with_g1(json!({"type": "ring", "form": "straight", "teeth": 60, "ring_rim": 5}));
        execute(&mut host, "create", &json!({"pos_x": 130})).unwrap();
        // a 24-tooth partner towards the ring: centre 130 - 44 = 86, tip 26, reaching 60 < 67.5
        let reply = execute(&mut host, "mate", &json!({"gear_id": "g2", "relation": "meshes", "size_by": "teeth", "teeth": 24, "angle": 180})).unwrap();
        assert_eq!(reply["warnings"], json!([{"code": "overlaps_gear", "message": "the new gear overlaps gear g1"}]));

        // spur g2 in the ring's hole at the origin; a 15-tooth partner beside it stays inside the
        // tip circle (about 35.25 + 17.25 = 52.5 < 58)
        let mut host = with_g1(json!({"type": "ring", "form": "straight", "teeth": 60, "ring_rim": 5}));
        execute(&mut host, "create", &json!({})).unwrap();
        let reply = execute(&mut host, "mate", &json!({"gear_id": "g2", "relation": "meshes", "size_by": "teeth", "teeth": 15, "angle": 0})).unwrap();
        assert_eq!(reply["warnings"], json!([]));
    }

    /// A picked rack is refused on crossed axes (on the relation) and on the same shaft (on the
    /// pick field) before any build.
    #[test]
    fn a_picked_rack_is_refused_off_a_parallel_axis() {
        let rack = json!({"type": "rack", "form": "straight", "teeth": 10});
        let cases = [
            (json!({"gear_id": "g1", "relation": "crossed", "size_by": "teeth", "teeth": 20}), "relation"),
            (json!({"gear_id": "g1", "relation": "same_shaft", "teeth": 20, "face_width": 10}), "gear_id"),
        ];
        for (params, field) in cases {
            let mut host = with_g1(rack.clone());
            let e = invalid(execute(&mut host, "mate", &params));
            assert_eq!(e.field, field, "{params}: {e:?}");
            assert!(built_nothing(&host), "{params}");
        }
    }

    /// No gear is stacked on a ring's or a rack's axis, whatever type is asked for (a spur on a
    /// rack's slider would slide with it): the pick is refused before anything is built, on
    /// `gear_id` or `gear` as it was given. Nor is a ring or rack stacked on a wheel (`type`).
    #[test]
    fn nothing_is_stacked_on_a_ring_or_a_rack() {
        let ring = json!({"type": "ring", "form": "straight", "teeth": 60, "ring_rim": 5});
        let rack = json!({"type": "rack", "form": "straight", "teeth": 10});
        for g1 in [ring, rack] {
            for own in [json!({}), json!({"type": "same"}), json!({"type": "spur"}), json!({"type": "helical", "helix_angle": 20, "hand": "right"})] {
                let mut params = json!({"gear_id": "g1", "relation": "same_shaft", "teeth": 20, "face_width": 10});
                params.as_object_mut().unwrap().extend(own.as_object().unwrap().clone());
                let mut host = with_g1(g1.clone());
                let e = invalid(execute(&mut host, "mate", &params));
                assert_eq!(e.field, "gear_id", "{g1} {own}: {e:?}");
                assert!(e.reason.contains("cannot carry a second gear on its axis"), "{}", e.reason);
                assert!(built_nothing(&host), "{g1} {own}");
                params.as_object_mut().unwrap().remove("gear_id");
                params["gear"] = json!([{"type": "body", "name": "g1 Gear"}]);
                assert_eq!(invalid(execute(&mut host, "mate", &params)).field, "gear", "{g1} {own}");
            }
        }
        for own in ["ring", "rack"] {
            let mut host = with_g1(json!({}));
            let e = invalid(execute(&mut host, "mate", &json!({"gear_id": "g1", "relation": "same_shaft", "type": own, "teeth": 20, "face_width": 10})));
            assert_eq!(e.field, "type", "{own}");
            assert!(e.reason.contains("cannot be on a shaft"), "{}", e.reason);
            assert!(built_nothing(&host), "{own}");
        }
    }

    /// A rack's radii are infinite; it is bounded by its strip (stage 2b Task 7), so it is not
    /// taken as overlapping everything: a partner made far from a rack, or an edit beside one,
    /// raises no `overlaps_gear` warning.
    #[test]
    fn a_rack_far_from_other_gears_raises_no_overlap_warning() {
        let mut host = with_g1(json!({"type": "rack", "form": "straight", "teeth": 10}));
        execute(&mut host, "create", &json!({"pos_x": 200})).unwrap();
        let reply = execute(&mut host, "mate", &json!({"gear_id": "g2", "relation": "meshes", "size_by": "teeth", "teeth": 20, "angle": 0})).unwrap();
        assert_eq!(reply["warnings"], json!([]));
        let reply = execute(&mut host, "create", &json!({"gear_id": "g2", "face_width": 12})).unwrap();
        assert_eq!(reply["warnings"], json!([]));
        let reply = execute(&mut host, "create", &json!({"gear_id": "g1", "type": "rack", "form": "straight", "teeth": 12})).unwrap();
        assert_eq!(reply["warnings"], json!([]));
        let rack = GearSpec { gear_type: GearType::Rack, teeth: 10, rack_height: 12.0, ..GearSpec::default() };
        let f = Frame::new([0.0; 3], Axis::Z);
        assert!(!shapes_overlap(&f, &rack, &f.moved([500.0, 0.0, 0.0]), &GearSpec::default()));
        assert!(!shapes_overlap(&f.moved([500.0, 0.0, 0.0]), &GearSpec::default(), &f, &rack));
        assert!(!shapes_overlap(&f, &rack, &f.moved([0.0, 0.0, 500.0]), &rack));
    }

    #[test]
    fn an_undercut_or_shifted_pick_names_the_field_it_was_picked_by() {
        for g1 in [json!({"type": "helical", "teeth": 12}), json!({"type": "helical", "profile_shift_mode": "manual", "profile_shift": 0.2})] {
            let mut host = with_g1(g1.clone());
            let params = json!({"gear": [{"type": "body", "name": "g1 Gear"}], "relation": "crossed", "size_by": "teeth", "helix_angle": 25, "hand": "right", "teeth": 15});
            let e = invalid(execute(&mut host, "mate", &params));
            assert_eq!(e.field, "gear", "{g1}: {}", e.reason);
            assert!(e.reason.contains("gear g1 has "), "{g1}: {}", e.reason);
            assert!(built_nothing(&host));
        }
    }

    /// A refusal gear-math puts on `teeth` is put on `ratio` when the dialog sizes by ratio (and
    /// hides `teeth`), saying which tooth count the ratio gave.
    #[test]
    fn a_teeth_refusal_is_put_on_ratio_when_sized_by_ratio() {
        // crossed: a 12-tooth partner would be undercut
        let mut host = with_g1(json!({"type": "helical", "bore_type": "none"}));
        let params = json!({"gear_id": "g1", "relation": "crossed", "size_by": "ratio", "ratio": 0.6, "helix_angle": 25, "hand": "right"});
        let e = invalid(execute(&mut host, "mate", &params));
        assert_eq!(e.field, "ratio", "{}", e.reason);
        assert!(e.reason.starts_with("Ratio 0.6 is too small: use 0.7 to 20 (it gives 12 teeth; a crossed helical partner"), "{}", e.reason);
        assert!(e.reason.ends_with("use at least 14 teeth)."), "{}", e.reason);
        let params = json!({"gear_id": "g1", "relation": "crossed", "size_by": "teeth", "teeth": 12, "helix_angle": 25, "hand": "right"});
        assert_eq!(invalid(execute(&mut host, "mate", &params)).field, "teeth");
        // meshes: an unshifted 7-tooth pinion collides with its 14-tooth partner
        let mut host = with_g1(json!({"teeth": 7, "profile_shift_mode": "none", "bore_type": "none"}));
        let e = invalid(execute(&mut host, "mate", &json!({"gear_id": "g1", "relation": "meshes", "size_by": "ratio", "ratio": 2})));
        assert_eq!(e.field, "ratio", "{}", e.reason);
        assert!(e.reason.starts_with("Ratio 2 gives 14 teeth: the teeth of this pair would collide"), "{}", e.reason);
        let e = invalid(execute(&mut host, "mate", &json!({"gear_id": "g1", "relation": "meshes", "size_by": "teeth", "teeth": 14})));
        assert_eq!(e.field, "teeth", "{}", e.reason);
        assert!(built_nothing(&host));
    }

    /// The reachable case of a shaft without a base: the base gear's body was deleted by hand,
    /// its axis joint and the shaft gear's lock remain.
    #[test]
    fn stacking_on_a_shaft_whose_base_gear_is_gone() {
        let mut host = with_g1(json!({}));
        execute(&mut host, "mate", &shaft("g1", json!({"teeth": 30}))).unwrap();
        host.parts[0].bodies.clear();
        host.calls.clear();
        let e = invalid(execute(&mut host, "mate", &shaft("g2", json!({"teeth": 40}))));
        assert_eq!(e.field, "gear_id");
        assert_eq!(
            e.reason,
            "the base gear of gear g2's shaft, which owned its axis joint g1 Axis, is gone or its saved data cannot be read, \
             so nothing can be locked to the shaft: make a new gear with Create Gear and stack on that"
        );
        assert!(built_nothing(&host));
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
            // a shift g1 does not need (z20); by id, so the refusal names gear_id
            (json!({"type": "helical", "profile_shift_mode": "manual", "profile_shift": 0.2}), crossed(json!({})), "gear_id", "gear g1 has a shift of 0.200"),
            // z12 needs its Auto shift: shift None would leave it undercut, so the refusal says so
            (json!({"type": "helical", "teeth": 12}), crossed(json!({})), "gear_id", "gear g1 has too few teeth for a crossed mate at helix angle 20°"),
            (json!({"type": "helical", "teeth": 12, "profile_shift_mode": "none"}), crossed(json!({})), "gear_id", "use at least 15 teeth"),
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


    /// A ring partner of the default pinion (z20, 5 mm bore, root fillet): at a = 40 on +x, phase
    /// 0, its rim circle 135 across (root radius 62.5 + rim 5), linked internally.
    #[test]
    fn ring_around_a_pinion() {
        let mut host = with_g1(json!({}));
        let params = json!({"gear_id": "g1", "relation": "meshes", "size_by": "teeth", "type": "ring", "teeth": 60});
        let reply = execute(&mut host, "mate", &params).unwrap();
        assert_eq!(find(&host, "component.create")[0]["name"], "Ring m2 z60 (g2)");
        assert!(close(&profile(&host, "g2")["plane"]["origin"], &[40.0, 0.0, 0.0]), "{}", profile(&host, "g2"));
        assert!(find(&host, "occurrence.move").is_empty(), "{:?}", find(&host, "occurrence.move"));
        let circles = find(&host, "sketch.circle.center");
        assert_eq!(circles.len(), 1, "{circles:?}");
        assert!(near(&circles[0]["diameter"], 135.0), "{circles:?}");
        assert_eq!(find(&host, "joint.gear"), [&json!({"a": "g1 Axis", "b": "g2 Axis", "ra": 20, "rb": 60, "internal": true})]);
        assert!(near(&reply["centre_distance"], 40.0) && near(&reply["ratio"], 3.0) && near(&reply["phase"], 0.0), "{reply}");
        assert!(near(&reply["working_pressure_angle"], 20.0), "{reply}");
        assert!((reply["contact_ratio"].as_f64().unwrap() - 1.9497).abs() < 1e-4, "{reply}");
        assert_eq!((&reply["relation"], &reply["link"]), (&json!("meshes"), &json!({"a": "g1", "b": "g2", "kind": "internal"})));
        assert!(near(&reply["dims"]["outside_diameter"], 135.0), "{reply}");
        assert_eq!((&reply["partner"]["type"], &reply["partner"]["form"], &reply["partner"]["ring_rim"]), (&json!("ring"), &json!("straight"), &json!(5.0)));
        assert_eq!(reply["warnings"], json!([]));
        let store = Store::load(&mut host).unwrap();
        assert_eq!(store.links, [Link { a: "g1".into(), b: "g2".into(), kind: "internal".into() }]);
        assert_eq!((store.gears["g2"].spec.gear_type.clone(), store.gears["g2"].joint.as_str()), (GearType::Ring, "g2 Axis"));
        // the internal link holds while SolidCraft's gear coupling does
        let joints = crate::store::read_joints(&mut host).unwrap();
        assert!(store.clone().check_links(&joints).is_empty());
    }

    /// A ring takes no centre features, whatever `bore_type` says (Decision 12).
    #[test]
    fn a_ring_partner_has_no_centre_features() {
        let mut host = with_g1(json!({"bore_type": "round", "bore_diameter": 5, "hub": true}));
        let params = json!({"gear_id": "g1", "relation": "meshes", "size_by": "teeth", "type": "ring", "teeth": 60, "bore_type": "same"});
        let reply = execute(&mut host, "mate", &params).unwrap();
        let named = |name: &str| host.calls.iter().any(|(_, p)| p["name"] == name);
        assert!(!named("g2 Bore") && !named("g2 Hub"), "{:?}", host.calls);
        assert!(reply["partner"].get("bore_type").is_none(), "{reply}");
        assert_eq!(Store::load(&mut host).unwrap().gears["g2"].spec.centre, GearSpec::default().centre);
    }

    /// A pinion for a picked ring: at a = 40 from the ring's centre, linked ring first. With the
    /// ring turned ψ and the pinion at θ = 70 degrees its phase is θ + (60/20)(ψ − θ) = 3ψ − 2θ,
    /// brought into one 18 degree pinion pitch: 6 − 140 = −134 → 10 for ψ = +2, −146 → 16 for
    /// ψ = −2. (A turn of 3 degrees, half the ring's 6 degree pitch, would give 13 either way and
    /// could not tell the sign.)
    #[test]
    fn pinion_in_a_picked_ring() {
        let ring = json!({"type": "ring", "form": "straight", "teeth": 60});
        let params = json!({"gear_id": "g1", "relation": "meshes", "size_by": "teeth", "teeth": 20});
        let mut host = with_g1(ring.clone());
        let reply = execute(&mut host, "mate", &params).unwrap();
        assert_eq!(find(&host, "component.create")[0]["name"], "Spur m2 z20 (g2)");
        assert!(close(&profile(&host, "g2")["plane"]["origin"], &[40.0, 0.0, 0.0]), "{}", profile(&host, "g2"));
        assert_eq!(find(&host, "joint.gear"), [&json!({"a": "g1 Axis", "b": "g2 Axis", "ra": 60, "rb": 20, "internal": true})]);
        assert!(near(&reply["ratio"], 1.0 / 3.0) && near(&reply["centre_distance"], 40.0), "{reply}");
        assert_eq!(reply["link"], json!({"a": "g1", "b": "g2", "kind": "internal"}));
        assert_eq!((&reply["partner"]["type"], &reply["partner"]["teeth"]), (&json!("spur"), &json!(20)));
        // the ring has no bore, so a pinion with `bore_type` same has none
        assert_eq!(reply["partner"]["bore_type"], "none");

        let mut turned = params.clone();
        turned["angle"] = json!(70);
        for (psi, expected_phase) in [(2.0f64, 10.0), (-2.0, 16.0)] {
            let mut host = with_g1(ring.clone());
            let (s, c) = psi.to_radians().sin_cos();
            host.parts[0].transform = Some([[c, s, 0.0, 0.0], [-s, c, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]);
            let reply = execute(&mut host, "mate", &turned).unwrap();
            assert!((reply["phase"].as_f64().unwrap() - expected_phase).abs() < 1e-6, "ring at {psi}: {reply}");
            let (s, c) = 70f64.to_radians().sin_cos();
            assert!(close(&profile(&host, "g2")["plane"]["origin"], &[40.0 * c, 40.0 * s, 0.0]), "{}", profile(&host, "g2"));
            let built = Frame::new([40.0 * c, 40.0 * s, 0.0], Axis::Z);
            let expected = placement_matrix(&built, &built.turned(expected_phase.to_radians()));
            assert!(close_to(&find(&host, "occurrence.move")[0]["to_matrix"], &expected, 1e-9), "{:?}", find(&host, "occurrence.move"));
        }
    }

    /// Planets in a ring: a second pinion opposite the first overlaps nothing; one 30 degrees
    /// from the first overlaps it (centres 20.7 apart, tip radii 22), and the picked ring is
    /// never named.
    #[test]
    fn a_second_planet_warns_only_about_the_first() {
        let mut host = with_g1(json!({"type": "ring", "form": "straight", "teeth": 60}));
        let planet = |angle: f64| json!({"gear_id": "g1", "relation": "meshes", "size_by": "teeth", "teeth": 20, "angle": angle});
        assert_eq!(execute(&mut host, "mate", &planet(0.0)).unwrap()["warnings"], json!([]));
        assert_eq!(execute(&mut host, "mate", &planet(180.0)).unwrap()["warnings"], json!([]));
        let reply = execute(&mut host, "mate", &planet(30.0)).unwrap();
        assert_eq!(reply["gear"], "g4");
        assert_eq!(reply["warnings"], json!([{"code": "overlaps_gear", "message": "the new gear overlaps gear g2"}]));
    }

    /// A ring mated to a gear on a shaft links the shaft's axis joint, and its mid-plane is that
    /// gear's: g2 (m1.5 z30) above g1, its ring z50 at (50 - 30) 1.5 / 2 = 15 on +x at z 10.
    #[test]
    fn a_ring_on_a_stacked_gear_links_the_shared_axis() {
        let mut host = with_g1(json!({}));
        execute(&mut host, "mate", &json!({"gear_id": "g1", "relation": "same_shaft", "type": "spur", "module": 1.5, "teeth": 30, "bore_type": "none"})).unwrap();
        host.calls.clear();
        let params = json!({"gear_id": "g2", "relation": "meshes", "size_by": "teeth", "type": "ring", "teeth": 50});
        let reply = execute(&mut host, "mate", &params).unwrap();
        assert_eq!(find(&host, "joint.gear"), [&json!({"a": "g1 Axis", "b": "g3 Axis", "ra": 30, "rb": 50, "internal": true})]);
        assert!(close(&profile(&host, "g3")["plane"]["origin"], &[15.0, 0.0, 10.0]), "{}", profile(&host, "g3"));
        assert_eq!(reply["link"], json!({"a": "g2", "b": "g3", "kind": "internal"}));
        let joints = crate::store::read_joints(&mut host).unwrap();
        assert!(Store::load(&mut host).unwrap().check_links(&joints).is_empty());
    }

    /// The partner's mid-plane is the picked gear's whichever was picked (the helical phase is
    /// worked out there): a 16 mm ring on a 10 mm pinion starts 3 mm below it, a 6 mm pinion in a
    /// 10 mm ring 2 mm above it. The phase is the lower face's, so the wider ring's is less by
    /// its twist over the 3 mm more below the mid-plane (3.266052 degrees per 10 mm).
    #[test]
    fn a_ring_pair_of_unequal_widths_aligns_mid_planes() {
        let helical = json!({"type": "helical", "helix_angle": 20, "hand": "right", "bore_type": "none"});
        let ring_of = |extra: Value| {
            let mut p = json!({"gear_id": "g1", "relation": "meshes", "size_by": "teeth", "type": "ring", "teeth": 60});
            p.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            p
        };
        let mut host = with_g1(helical.clone());
        let even = execute(&mut host, "mate", &ring_of(json!({}))).unwrap();
        let mut host = with_g1(helical);
        let wide = execute(&mut host, "mate", &ring_of(json!({"own_face_width": true, "face_width": 16}))).unwrap();
        assert!(near(&profile(&host, "g2")["plane"]["origin"][2], -3.0), "{}", profile(&host, "g2"));
        let less = (even["phase"].as_f64().unwrap() - wide["phase"].as_f64().unwrap()).rem_euclid(6.0);
        assert!((less - 3.0 * 0.3266052).abs() < 1e-6, "{less}: {wide} {even}");
        assert_eq!((&wide["partner"]["face_width"], &wide["partner"]["hand"], &wide["partner"]["form"]), (&json!(16.0), &json!("right"), &json!("helical")));

        let mut host = with_g1(json!({"type": "ring", "form": "helical", "helix_angle": 20, "hand": "right", "teeth": 60}));
        let params = json!({"gear_id": "g1", "relation": "meshes", "size_by": "teeth", "teeth": 20, "own_face_width": true, "face_width": 6});
        let reply = execute(&mut host, "mate", &params).unwrap();
        assert!(near(&profile(&host, "g2")["plane"]["origin"][2], 2.0), "{}", profile(&host, "g2"));
        assert_eq!((&reply["partner"]["type"], &reply["partner"]["hand"]), (&json!("helical"), &json!("right")));
    }

    /// Whether the mate dialog shows `field` for `params`: a field without a condition always,
    /// one with a condition when it holds.
    fn shown_in_mate(params: &Value, field: &str) -> bool {
        let manifest: Value = serde_json::from_str(include_str!("../../../gears/plugin.json")).unwrap();
        let entry = manifest["runtime"]["entries"].as_array().unwrap().iter().find(|e| e["name"] == "mate").unwrap();
        let props = entry["input_schema"]["properties"].as_object().unwrap();
        let Some(schema) = props.get(field) else { return false };
        schema.get("x-solidcraft-visible-when").is_none() || crate::params::tests::shown(props, params.as_object().unwrap()).iter().any(|k| k == field)
    }

    /// Every refusal of a ring row comes before anything is built and names a field the mate
    /// dialog shows for those params, or the field the gear was picked by.
    #[test]
    fn ring_refusals_name_shown_fields() {
        let spur = json!({});
        let ring = json!({"type": "ring", "form": "straight", "teeth": 60});
        let meshes = |extra: Value| {
            let mut p = json!({"gear_id": "g1", "relation": "meshes", "size_by": "teeth"});
            p.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            p
        };
        let cases = [
            (spur.clone(), meshes(json!({"type": "ring", "teeth": 28})), "teeth", "at least 29 teeth"),
            (spur.clone(), meshes(json!({"type": "ring", "size_by": "ratio", "ratio": 1.4})), "ratio", "Ratio 1.4 is too small: use 1.45 to 20 (it gives 28 teeth; the pinion and ring would interfere: this pinion needs a ring of at least 29 teeth)."),
            (spur.clone(), meshes(json!({"type": "ring", "teeth": 9})), "teeth", "Teeth 9 is too few for a ring gear: use 10 to 400."),
            (spur.clone(), meshes(json!({"type": "ring", "teeth": 60, "ring_rim": 1})), "ring_rim", "Rim thickness 1 mm is too small: use 2 to 937.5 mm (at least one module, and the ring at most 2000 mm across)."),
            (json!({"type": "double_helical"}), meshes(json!({"type": "ring", "teeth": 60})), "type", "a double helical gear has no ring partner"),
            (spur.clone(), json!({"gear_id": "g1", "relation": "crossed", "size_by": "teeth", "type": "ring", "teeth": 60}), "relation", "only on a parallel axis"),
            (ring.clone(), json!({"gear_id": "g1", "relation": "crossed", "size_by": "teeth", "teeth": 20}), "relation", "only on a parallel axis"),
            (ring.clone(), json!({"gear_id": "g1", "relation": "same_shaft", "teeth": 20}), "gear_id", "cannot carry a second gear on its axis"),
            (ring.clone(), meshes(json!({"type": "ring", "teeth": 20})), "type", "a ring gear meshes with a pinion inside it: choose its type or same"),
            (ring.clone(), meshes(json!({"type": "helical", "teeth": 20})), "type", "a straight ring gear meshes only with a spur pinion"),
            (ring.clone(), meshes(json!({"teeth": 56})), "teeth", "the pinion and ring would interfere: this pinion needs a ring of at least 64 teeth"),
            (ring.clone(), meshes(json!({"teeth": 60})), "teeth", "the ring needs more teeth than the pinion"),
            (ring.clone(), meshes(json!({"size_by": "ratio", "ratio": 1})), "ratio", "Ratio 1 is too large: use 0.0667 to 0.9833 (it gives 60 teeth; a pinion in this 60-tooth ring needs 4 to 59 teeth)."),
            // backlash 0 on the ring, copied to its pinion: the picked gear is what to change
            (json!({"type": "ring", "form": "straight", "teeth": 60, "backlash": 0}), meshes(json!({"teeth": 20})), "gear_id", "gear g1's backlash"),
            (json!({"backlash": 0}), meshes(json!({"type": "ring", "teeth": 60})), "gear_id", "gear g1's backlash"),
            // module 20, 95 teeth, rim 20 (995 mm out); a 96-tooth pinion cannot go in it
            (json!({"type": "ring", "form": "straight", "module": 20, "teeth": 95, "ring_rim": 20}), meshes(json!({"teeth": 96})), "teeth", "the ring needs more teeth than the pinion"),
        ];
        for (g1, params, field, reason) in cases {
            let mut host = with_g1(g1.clone());
            let e = invalid(execute(&mut host, "mate", &params));
            assert_eq!(e.field, field, "{g1} {params}: {}", e.reason);
            assert!(e.reason.contains(reason), "{g1} {params}: {}", e.reason);
            assert!(built_nothing(&host), "{g1} {params}");
            assert!(field == "gear_id" || shown_in_mate(&params, field), "{field} is not shown for {params}");
        }
    }

    /// A ring too large by its teeth alone (module 20, ring of 99 teeth: root diameter 2030 mm)
    /// is refused on the size field, the module being the picked pinion's.
    #[test]
    fn a_ring_too_large_by_its_teeth_is_refused_on_teeth() {
        let mut host = with_g1(json!({"module": 20, "teeth": 20, "bore_type": "none"}));
        let params = json!({"gear_id": "g1", "relation": "meshes", "size_by": "teeth", "type": "ring", "teeth": 99, "ring_rim": 20});
        let e = invalid(execute(&mut host, "mate", &params));
        assert_eq!(e.field, "teeth", "{}", e.reason);
        assert_eq!(e.reason, "the ring would be 2030 mm across its tooth roots, more than 2000 mm (with gear g1's module): choose another tooth count");
        assert!(built_nothing(&host));
    }

    /// The pinion's pitch radius in a `joint.rack_pinion` call.
    fn rack_pinion_calls(host: &FakeHost) -> Vec<(String, String, f64)> {
        find(host, "joint.rack_pinion")
            .into_iter()
            .map(|p| (p["a"].as_str().unwrap().to_string(), p["b"].as_str().unwrap().to_string(), p["radius"].as_f64().unwrap()))
            .collect()
    }

    fn approx(v: &Value, expected: f64, tol: f64) -> bool {
        v.as_f64().is_some_and(|x| (x - expected).abs() < tol)
    }

    /// A rack beside the default pinion (z20, pitch radius 20) at angle 0: n = +X, d = z × n =
    /// +Y. Its frame is placed with x along d, y along -n (its teeth towards the pinion) and z the
    /// pinion's axis, its reference line 20 from the pinion's centre, its middle space (5 of 10, at
    /// 5p = 31.415927 along it) at the pitch point (rack_shift 0): origin (20, -31.415927, 0). It is
    /// built along +X there and turned +90 degrees about Z; its slider runs along +Y, and
    /// `joint.rack_pinion` takes the pinion first with its pitch radius (a positive pinion turn moves
    /// the slider +d).
    #[test]
    fn rack_beside_a_pinion() {
        let mut host = with_g1(json!({}));
        let params = json!({"gear_id": "g1", "relation": "meshes", "size_by": "teeth", "type": "rack", "teeth": 10});
        let reply = execute(&mut host, "mate", &params).unwrap();
        assert_eq!(find(&host, "component.create")[0]["name"], "Rack m2 z10 (g2)");
        let origin = [20.0, -31.415927, 0.0];
        assert!(close_to(&profile(&host, "g2")["plane"]["origin"], &origin, 1e-6), "{}", profile(&host, "g2"));
        let built = Frame::new([20.0, -10.0 * std::f64::consts::PI, 0.0], Axis::Z);
        let expected = placement_matrix(&built, &built.turned(std::f64::consts::FRAC_PI_2));
        assert!(close_to(&find(&host, "occurrence.move")[0]["to_matrix"], &expected, 1e-9), "{:?}", find(&host, "occurrence.move"));
        let slider = find(&host, "joint.as_built")[0];
        assert_eq!((&slider["type"], &slider["name"]), (&json!("slider"), &json!("g2 Slide")));
        assert!(close_to(&slider["at"]["point"], &origin, 1e-6) && close_to(&slider["at"]["z"], &[0.0, 1.0, 0.0], 1e-12), "{slider}");
        let links = rack_pinion_calls(&host);
        assert_eq!(links.len(), 1, "{links:?}");
        assert_eq!((links[0].0.as_str(), links[0].1.as_str()), ("g1 Axis", "g2 Slide"));
        assert!((links[0].2 - 20.0).abs() < 1e-12, "{links:?}");
        assert!(find(&host, "joint.gear").is_empty());

        assert!(approx(&reply["travel_per_turn"], 125.663706, 1e-6) && approx(&reply["pitch_line_distance"], 20.0, 1e-9), "{reply}");
        assert!(approx(&reply["rack_shift"], 0.0, 1e-9) && approx(&reply["contact_ratio"], 1.7688, 1e-4), "{reply}");
        assert!(reply.get("phase").is_none() && reply.get("centre_distance").is_none(), "{reply}");
        assert_eq!((&reply["relation"], &reply["link"]), (&json!("meshes"), &json!({"a": "g1", "b": "g2", "kind": "rack"})));
        assert_eq!((&reply["joint"], &reply["partner"]["type"], &reply["partner"]["form"]), (&json!("g2 Slide"), &json!("rack"), &json!("straight")));
        assert_eq!((&reply["partner"]["teeth"], &reply["partner"]["rack_height"]), (&json!(10), &json!(12.0)));
        assert!(approx(&reply["dims"]["length"], 62.831853, 1e-6), "{reply}");
        assert_eq!(reply["warnings"], json!([]));
        let store = Store::load(&mut host).unwrap();
        assert_eq!(store.links, [Link { a: "g1".into(), b: "g2".into(), kind: "rack".into() }]);
        let g2 = &store.gears["g2"];
        assert_eq!((g2.spec.gear_type.clone(), g2.joint.as_str(), g2.placement.axis), (GearType::Rack, "g2 Slide", Axis::Z));
        assert!((0..3).all(|i| (g2.placement.origin[i] - origin[i]).abs() < 1e-6), "{:?}", g2.placement);
        // the rack link holds while SolidCraft's rack and pinion coupling does
        let joints = crate::store::read_joints(&mut host).unwrap();
        assert!(store.clone().check_links(&joints).is_empty());
        assert!(store.clone().untracked_links(&joints).is_empty());
    }

    /// A helical pinion (right hand, pitch radius 21.283555) gets a left-hand rack: its sections
    /// lean +x going up by the shear 3.639702 over its 10 mm, so its mid-width spaces lie at k p +
    /// 1.819851; its middle space goes to rack_shift 1.819851 (r1 times the pinion's mid-plane
    /// twist), so its origin is that less 5 p = 33.432131 and half the shear along d = +Y.
    #[test]
    fn helical_rack_takes_the_opposite_hand() {
        let mut host = with_g1(json!({"type": "helical", "bore_type": "none"}));
        let params = json!({"gear_id": "g1", "relation": "meshes", "size_by": "teeth", "type": "rack", "teeth": 10});
        let reply = execute(&mut host, "mate", &params).unwrap();
        assert!(close_to(&profile(&host, "g2")["plane"]["origin"], &[21.283555, -33.432131, 0.0], 1e-6), "{}", profile(&host, "g2"));
        let start = host.calls.iter().position(|(c, p)| c == "sketch.create" && p["name"] == "g2 Path").expect("a g2 Path sketch");
        let path = host.calls[start..].iter().find(|(c, _)| c == "sketch.line").map(|(_, p)| p).unwrap();
        assert!(close_to(&path["points"][0], &[0.0, 0.0], 1e-12) && close_to(&path["points"][1], &[3.639702, 10.0], 1e-6), "{path}");
        assert!(approx(&reply["rack_shift"], 1.819851, 1e-6), "{reply}");
        assert!(approx(&reply["pitch_line_distance"], 21.283555, 1e-6), "{reply}");
        assert_eq!((&reply["partner"]["form"], &reply["partner"]["hand"]), (&json!("helical"), &json!("left")));
        let g2 = &Store::load(&mut host).unwrap().gears["g2"];
        assert_eq!((g2.spec.form.clone(), g2.spec.hand.clone()), (Form::Helical, Hand::Left));
        assert!((rack_pinion_calls(&host)[0].2 - 21.283555).abs() < 1e-6);
    }

    /// The rack follows the pinion's turn ψ (rack_shift r1 (ψ - θ), within half a pitch) at any
    /// position angle θ: at θ = 30, n = (cos 30, sin 30), d = (-sin 30, cos 30), the origin 20 n +
    /// (e0 - 5p) d. ψ = +5 gives e0 = 20 (-25 deg) + p = -2.443461, ψ = -5 gives 20 (-35 deg) + 2p =
    /// 0.349066; a turn the other way would swap them (5 degrees is not a multiple of the 9 degree
    /// half pitch, so the two differ).
    #[test]
    fn a_rack_follows_the_pinion_s_turn() {
        let params = json!({"gear_id": "g1", "relation": "meshes", "size_by": "teeth", "type": "rack", "teeth": 10, "angle": 30});
        for (psi, shift, origin) in [(5.0f64, -2.443461, [34.250202, -19.323090]), (-5.0, 0.349066, [32.853938, -16.904691])] {
            let mut host = with_g1(json!({}));
            let (s, c) = psi.to_radians().sin_cos();
            host.parts[0].transform = Some([[c, s, 0.0, 0.0], [-s, c, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]);
            let reply = execute(&mut host, "mate", &params).unwrap();
            assert!(approx(&reply["rack_shift"], shift, 1e-6), "pinion at {psi}: {reply}");
            let plane = &profile(&host, "g2")["plane"];
            assert!(close_to(&plane["origin"], &[origin[0], origin[1], 0.0], 1e-6), "pinion at {psi}: {plane}");
            // placed with x = d, y = -n
            let (st, ct) = 30f64.to_radians().sin_cos();
            let o = [origin[0], origin[1], 0.0];
            let placed = Frame { origin: o, x: [-st, ct, 0.0], y: [-ct, -st, 0.0], z: [0.0, 0.0, 1.0] };
            let expected = placement_matrix(&Frame::new(o, Axis::Z), &placed);
            assert!(close_to(&find(&host, "occurrence.move")[0]["to_matrix"], &expected, 1e-5), "{:?}", find(&host, "occurrence.move"));
        }
    }

    /// The helical pair of the mesh script `rack-helical`: a right-hand z20 pinion (r1 21.283555,
    /// pitch 6.686426, mid-plane twist 1.819851 / r1) turned ψ, a 12-tooth rack at θ = 200: rack_shift
    /// r1 (ψ + τ1 - θ) within half a pitch, -3.009234 for ψ = +7 and -1.523362 for ψ = -7.
    #[test]
    fn a_helical_rack_follows_the_pinion_s_turn() {
        let params = json!({"gear_id": "g1", "relation": "meshes", "size_by": "teeth", "type": "rack", "teeth": 12, "angle": 200});
        for (psi, shift) in [(7.0f64, -3.009234), (-7.0, -1.523362)] {
            let mut host = with_g1(json!({"type": "helical", "helix_angle": 20, "hand": "right"}));
            let (s, c) = psi.to_radians().sin_cos();
            host.parts[0].transform = Some([[c, s, 0.0, 0.0], [-s, c, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]);
            let reply = execute(&mut host, "mate", &params).unwrap();
            assert!(approx(&reply["rack_shift"], shift, 1e-6), "pinion at {psi}: {reply}");
            assert_eq!(reply["partner"]["hand"], "left");
        }
    }

    /// A rack of its own width on a 10 mm pinion has its mid-width in the pinion's mid-plane: a 16
    /// mm rack starts 3 mm below the pinion's lower face.
    #[test]
    fn a_rack_of_its_own_width_aligns_mid_planes() {
        let mut host = with_g1(json!({"type": "helical", "bore_type": "none"}));
        let params = json!({"gear_id": "g1", "relation": "meshes", "size_by": "teeth", "type": "rack", "teeth": 10, "own_face_width": true, "face_width": 16});
        let reply = execute(&mut host, "mate", &params).unwrap();
        // the shear over 16 mm is 5.823524: the middle space at 5p + 2.911762 along the rack
        let p = 6.686426;
        let along = 1.819851 - 5.0 * p - 16.0 * 20f64.to_radians().tan() / 2.0;
        assert!(close_to(&profile(&host, "g2")["plane"]["origin"], &[21.283555, along, -3.0], 1e-5), "{}", profile(&host, "g2"));
        assert!(approx(&reply["rack_shift"], 1.819851, 1e-6), "{reply}");
        assert_eq!(reply["partner"]["face_width"], 16.0);
    }

    /// A pinion for a rack its slider has moved 7 mm (its placement translated (7, 0, 0)): over
    /// the rack's middle plus `rack_offset` 1, x_F = 31.415927 + 1 along the rack from its origin
    /// (wherever the rack now stands), its centre the pitch line distance 20 above the rack's
    /// reference line, its mid-plane the rack's. n = -y_rack = -Y (n_angle -90 degrees); the space
    /// nearest the foot is the middle one, 1 mm behind it, so the pinion turns by -90 - 1/20 rad,
    /// which is 15.135211 in an 18 degree pitch. Moved -7 instead, it stands 14 mm further back
    /// with the same phase: the phase depends only on where along the rack it stands.
    #[test]
    fn pinion_on_a_moved_rack() {
        let params = json!({"gear_id": "g1", "relation": "meshes", "size_by": "teeth", "type": "same", "teeth": 20, "rack_offset": 1});
        for (moved, x) in [(7.0, 39.415927), (-7.0, 25.415927)] {
            let mut host = with_g1(json!({"type": "rack", "form": "straight", "teeth": 10}));
            host.parts[0].transform = Some([[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [moved, 0.0, 0.0, 1.0]]);
            let reply = execute(&mut host, "mate", &params).unwrap();
            assert_eq!(find(&host, "component.create")[0]["name"], "Spur m2 z20 (g2)");
            assert!(close_to(&profile(&host, "g2")["plane"]["origin"], &[x, 20.0, 0.0], 1e-6), "{}", profile(&host, "g2"));
            assert!(approx(&reply["phase"], 15.135211, 1e-5), "{reply}");
            let built = Frame::new([x, 20.0, 0.0], Axis::Z);
            let expected = placement_matrix(&built, &built.turned(reply["phase"].as_f64().unwrap().to_radians()));
            assert!(close_to(&find(&host, "occurrence.move")[0]["to_matrix"], &expected, 1e-5), "{:?}", find(&host, "occurrence.move"));
            let joint = find(&host, "joint.as_built")[0];
            assert_eq!((&joint["type"], &joint["name"]), (&json!("revolute"), &json!("g2 Axis")));
            let links = rack_pinion_calls(&host);
            assert_eq!((links[0].0.as_str(), links[0].1.as_str()), ("g1 Slide", "g2 Axis"));
            assert!((links[0].2 - 20.0).abs() < 1e-12, "{links:?}");
            assert!(approx(&reply["rack_offset"], 1.0, 1e-12) && approx(&reply["pitch_line_distance"], 20.0, 1e-9), "{reply}");
            assert!(approx(&reply["travel_per_turn"], 125.663706, 1e-6) && reply.get("rack_shift").is_none(), "{reply}");
            assert_eq!(reply["link"], json!({"a": "g1", "b": "g2", "kind": "rack"}));
            // the rack has no bore, so a pinion with `bore_type` same has none
            assert_eq!((&reply["partner"]["type"], &reply["partner"]["bore_type"]), (&json!("spur"), &json!("none")));
            let store = Store::load(&mut host).unwrap();
            let joints = crate::store::read_joints(&mut host).unwrap();
            assert!(store.clone().check_links(&joints).is_empty());
        }
    }

    /// The pinion picked on a rack picked by its body, at the default offset 0, over a right-hand
    /// helical rack: a left-hand pinion.
    #[test]
    fn a_helical_pinion_for_a_picked_rack() {
        let mut host = with_g1(json!({"type": "rack", "form": "helical", "hand": "right", "teeth": 12}));
        let params = json!({"gear": [{"type": "body", "name": "g1 Gear"}], "relation": "meshes", "size_by": "teeth", "teeth": 20});
        let reply = execute(&mut host, "mate", &params).unwrap();
        assert_eq!((&reply["partner"]["type"], &reply["partner"]["hand"]), (&json!("helical"), &json!("left")));
        // over the middle of a 12-tooth rack (6 p = 40.118557), 21.283555 above its reference line
        assert!(close_to(&profile(&host, "g2")["plane"]["origin"], &[40.118557, 21.283555, 0.0], 1e-6), "{}", profile(&host, "g2"));
        assert_eq!(rack_pinion_calls(&host)[0].0, "g1 Slide");
    }

    /// A pinion stands only where the rack keeps its contact on the teeth through one tooth of
    /// travel either way (a rack slides both ways): a z20 pinion's contact runs 5.494955 either way
    /// of the pitch point, so on a 10-tooth rack (5 pitches either side of its middle) rack_offset
    /// may reach 4p - 5.494955 = 19.637786 either way. One way only, +25.92 would pass (the
    /// contact at the end ahead at rest, run off by any backward slide).
    #[test]
    fn a_pinion_stands_only_where_the_rack_holds_it() {
        let offset = |x: f64| json!({"gear_id": "g1", "relation": "meshes", "size_by": "teeth", "type": "same", "teeth": 20, "rack_offset": x});
        for x in [19.63, -19.63, 0.0, 3.0] {
            let mut host = with_g1(json!({"type": "rack", "form": "straight", "teeth": 10}));
            execute(&mut host, "mate", &offset(x)).unwrap();
        }
        for x in [19.64, -19.64, 25.92, 30.0, -40.0] {
            let mut host = with_g1(json!({"type": "rack", "form": "straight", "teeth": 10}));
            let e = invalid(execute(&mut host, "mate", &offset(x)));
            assert_eq!(e.field, "rack_offset", "{x}: {}", e.reason);
            assert_eq!(
                e.reason,
                format!("Offset along the rack {x} mm is {} for this rack and pinion: use -19.63 to 19.63 mm (the pinion stands over the rack, its contact on the teeth through one tooth of travel either way).", if x < 0.0 { "too small" } else { "too large" }),
                "{x}"
            );
            assert!(built_nothing(&host), "{x}");
        }
        // an 11-tooth pinion (Auto shift 0.356622, contact reach 4.93) may stand within ±20.20
        let mut host = with_g1(json!({"type": "rack", "form": "straight", "teeth": 10}));
        let z11 = json!({"gear_id": "g1", "relation": "meshes", "size_by": "teeth", "type": "same", "teeth": 11, "rack_offset": 30});
        assert!(invalid(execute(&mut host, "mate", &z11)).reason.contains("use -20.2 to 20.2 mm"));
    }

    /// A second pinion on a rack already linked to one: allowed, a second `joint.rack_pinion` from
    /// the same slider, both links recorded; a second pinion over the first is warned.
    #[test]
    fn a_second_pinion_on_a_linked_rack() {
        let mut host = with_g1(json!({"type": "rack", "form": "straight", "teeth": 20}));
        let at = |x: f64| json!({"gear_id": "g1", "relation": "meshes", "size_by": "teeth", "type": "same", "teeth": 20, "rack_offset": x});
        assert_eq!(execute(&mut host, "mate", &at(-40.0)).unwrap()["warnings"], json!([]));
        let reply = execute(&mut host, "mate", &at(40.0)).unwrap();
        assert_eq!(reply["warnings"], json!([]));
        let links: Vec<(String, String)> = rack_pinion_calls(&host).into_iter().map(|(a, b, _)| (a, b)).collect();
        assert_eq!(links, [("g1 Slide".to_string(), "g2 Axis".to_string()), ("g1 Slide".to_string(), "g3 Axis".to_string())]);
        let store = Store::load(&mut host).unwrap();
        assert_eq!(store.links, [Link { a: "g1".into(), b: "g2".into(), kind: "rack".into() }, Link { a: "g1".into(), b: "g3".into(), kind: "rack".into() }]);
        let joints = crate::store::read_joints(&mut host).unwrap();
        assert!(store.clone().check_links(&joints).is_empty());
        // a third 20 mm from the first (tip radii 22) and 60 from the second is warned of the first
        let reply = execute(&mut host, "mate", &at(-20.0)).unwrap();
        assert_eq!(reply["warnings"], json!([{"code": "overlaps_gear", "message": "the new gear overlaps gear g2"}]));
    }

    /// The picked-rack helical phase: a right-hand z12 pinion (Auto shift, r1 12.770133, 16 wide like
    /// its rack) over a left-hand z20 rack 16 wide at rack_offset 2. The foot lies at 10p + 2 =
    /// 68.864261; the nearest mid-width space, 10p + shear/2 = 69.776023, is 0.911762 ahead, so the
    /// pinion turns by -90 + 0.911762/r1 rad - its mid-plane twist 8 tan 20 / r1 rad (13.064206 deg)
    /// = -98.973404, which is 21.026596 in its 30 degree pitch. With the twist's sign flipped it
    /// would be 17.155008 (twice the twist on, less a pitch). The fix order's 15.555404 was not
    /// reproduced: on real solids 21.026596 is clear (mesh script `rack-picked-helical-wide`) and
    /// the pinion turned to 15.555404 collides at every sample (depth 1.033 mm).
    #[test]
    fn a_helical_pinion_on_a_picked_rack_takes_its_mid_twist() {
        let mut host = with_g1(json!({"type": "rack", "form": "helical", "helix_angle": 20, "hand": "left", "teeth": 20, "face_width": 16}));
        let params = json!({"gear_id": "g1", "relation": "meshes", "size_by": "teeth", "type": "same", "teeth": 12, "rack_offset": 2});
        let reply = execute(&mut host, "mate", &params).unwrap();
        assert_eq!((&reply["partner"]["hand"], &reply["partner"]["face_width"]), (&json!("right"), &json!(16.0)));
        let phase = reply["phase"].as_f64().unwrap();
        assert!((phase - 21.026596).abs() < 1e-5, "{reply}");
        let g2 = Store::load(&mut host).unwrap().gears["g2"].spec.clone();
        let twist = gear_math::phase::mid_twist(&g2).to_degrees();
        assert!((twist - 13.064206).abs() < 1e-5, "{twist}");
        let flipped = (phase + 2.0 * twist).rem_euclid(30.0);
        assert!((flipped - 17.155008).abs() < 1e-5 && (flipped - phase).abs() > 1.0, "{flipped}");
    }

    /// The offsets an off-rack refusal names hold, and 0.01 mm beyond either does not, for odd
    /// and even racks, straight and helical of either hand (whose middle space at mid-width lies
    /// half a shear, and for an odd rack also half a pitch, from the rack's middle).
    #[test]
    fn the_offsets_an_off_rack_refusal_names_hold() {
        let racks = [
            json!({"type": "rack", "form": "straight", "teeth": 11}),
            json!({"type": "rack", "form": "helical", "helix_angle": 30, "hand": "right", "teeth": 9}),
            json!({"type": "rack", "form": "helical", "helix_angle": 30, "hand": "left", "teeth": 12, "face_width": 20}),
        ];
        let at = |x: f64| json!({"gear_id": "g1", "relation": "meshes", "size_by": "teeth", "type": "same", "teeth": 20, "rack_offset": x});
        for rack in racks {
            let mut host = with_g1(rack.clone());
            let e = invalid(execute(&mut host, "mate", &at(500.0)));
            let range = e.reason.split(": use ").nth(1).unwrap().split(" mm (").next().unwrap();
            let (low, high) = range.split_once(" to ").unwrap();
            let (low, high): (f64, f64) = (low.parse().unwrap(), high.parse().unwrap());
            assert!(low < 0.0 && high > 0.0, "{rack}: {}", e.reason);
            for x in [low, high] {
                assert!(execute(&mut with_g1(rack.clone()), "mate", &at(x)).is_ok(), "{rack}: {x}");
            }
            for x in [low - 0.01, high + 0.01] {
                assert_eq!(invalid(execute(&mut with_g1(rack.clone()), "mate", &at(x))).field, "rack_offset", "{rack}: {x}");
            }
        }
    }

    /// The dialog hook's reply for Mate on `host`'s design with `values`.
    fn hook(host: &FakeHost, values: &Value) -> Value {
        let storage = json!({"document": host.document, "format": 1, "plugin_format": 1, "read_only": false}).to_string();
        let listed = host.clone().run("component.list", json!({"compact": true})).unwrap().to_string();
        let joints = host.clone().run("joint.list", json!({})).unwrap().to_string();
        let reply = crate::dialog::update_fields("mate", values, &storage, Some(&listed), &mut || Some(joints.clone()));
        crate::dialog::check_reply("mate", values, &reply);
        reply
    }

    /// Whether the hook's `reply` offers `value` on `field` (a field it does not narrow offers all).
    fn offers(reply: &Value, field: &str, value: &str) -> bool {
        reply[field]["choices"].as_array().is_none_or(|c| c.iter().any(|v| v == value))
    }

    /// Deletes gear `id`'s component by hand, as SolidCraft does: its placement, its joints and
    /// the links on them go; the gears data still names it until the next run saves it again.
    fn delete_by_hand(host: &mut FakeHost, id: &str) {
        let record = host.document["gears"][id].clone();
        let component = record["component"].as_str().unwrap().to_string();
        host.parts.retain(|p| p.name != component);
        let gone: Vec<u64> = host.joints.iter().filter(|j| j.name.starts_with(&format!("{id} "))).map(|j| j.id).collect();
        host.joints.retain(|j| !gone.contains(&j.id));
        host.motion_links.retain(|l| !gone.contains(&l.a) && !gone.contains(&l.b));
    }

    /// A gear deleted by hand is not a reason to narrow anything (the gears data keeps its links
    /// until the next run saves it): the hook offers what Mate, which reconciles first, takes, as
    /// before the choices were narrowed. A wheel whose worm was deleted takes a new one; a gear
    /// whose driving gear was deleted takes a worm; a gear whose shaft partner was deleted may
    /// become a ring or a worm.
    #[test]
    fn a_gear_deleted_by_hand_narrows_nothing() {
        let lead = json!({"type": "helical", "module": 1.990074, "teeth": 40, "helix_angle": 5.710593, "bore_type": "none"});
        // the worm of wheel g2 deleted
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({"type": "worm", "bore_type": "none"})).unwrap();
        execute(&mut host, "mate", &json!({"gear_id": "g1", "relation": "worm_drive", "wheel_kind": "plain"})).unwrap();
        delete_by_hand(&mut host, "g1");
        let values = json!({"gear_id": "g2", "relation": "worm_drive", "wheel_kind": "plain"});
        let reply = hook(&host, &values);
        assert!(offers(&reply, "relation", "worm_drive"), "{reply}");
        assert!(!reply["starts"]["hint"].as_str().unwrap_or("").contains("already has its worm"), "{reply}");
        let mut run = host.clone();
        assert_eq!(execute(&mut run, "mate", &values).unwrap()["relation"], "worm_drive");
        // the gear driving helical gear g2 deleted
        let mut host = FakeHost::default();
        execute(&mut host, "create", &lead).unwrap();
        execute(&mut host, "mate", &json!({"gear_id": "g1", "teeth": 40, "bore_type": "none"})).unwrap();
        delete_by_hand(&mut host, "g1");
        let values = json!({"gear_id": "g2", "relation": "worm_drive"});
        assert!(offers(&hook(&host, &values), "relation", "worm_drive"));
        let mut run = host.clone();
        assert_eq!(execute(&mut run, "mate", &values).unwrap()["relation"], "worm_drive");
        // the gear on spur g1's shaft deleted: Edit offers each type Edit takes
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({"bore_type": "none"})).unwrap();
        execute(&mut host, "mate", &json!({"gear_id": "g1", "relation": "same_shaft", "teeth": 18, "face_width": 10, "bore_type": "none"})).unwrap();
        delete_by_hand(&mut host, "g2");
        let form = execute(&mut host, "edit", &json!({"gear_id": "g1"})).unwrap()["params"].clone();
        let storage = json!({"document": host.document, "format": 1, "plugin_format": 1, "read_only": false}).to_string();
        let listed = host.clone().run("component.list", json!({"compact": true})).unwrap().to_string();
        let mut values = form.clone();
        values["gear_id"] = json!("g1");
        let joints = host.clone().run("joint.list", json!({})).unwrap().to_string();
        let reply = crate::dialog::update_fields("create", &values, &storage, Some(&listed), &mut || Some(joints.clone()));
        crate::dialog::check_reply("create", &values, &reply);
        for t in ["ring", "worm"] {
            assert!(offers(&reply, "type", t), "{t}: {reply}");
            let mut params = form.clone();
            params["gear_id"] = json!("g1");
            params["type"] = json!(t);
            let mut run = host.clone();
            let result = execute(&mut run, "create", &params);
            assert!(!matches!(&result, Err(EntryError::Invalid(e)) if e.field == "type"), "{t}: {result:?}");
        }
        // with the gears there, as before: no worm for a wheel that has one, none on a shaft
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({"type": "worm", "bore_type": "none"})).unwrap();
        execute(&mut host, "mate", &json!({"gear_id": "g1", "relation": "worm_drive", "wheel_kind": "plain"})).unwrap();
        assert!(!offers(&hook(&host, &json!({"gear_id": "g2", "relation": "same_shaft", "type": "spur"})), "relation", "worm_drive"));
    }

    /// The hook's reply for the Edit form of gear `id` on `host`'s design, and that form.
    fn edit_hook(host: &FakeHost, id: &str) -> (Value, Value) {
        let mut host = host.clone();
        let form = execute(&mut host, "edit", &json!({"gear_id": id})).unwrap()["params"].clone();
        let storage = json!({"document": host.document, "format": 1, "plugin_format": 1, "read_only": false}).to_string();
        let listed = host.run("component.list", json!({"compact": true})).unwrap().to_string();
        let joints = host.run("joint.list", json!({})).unwrap().to_string();
        let mut values = form.clone();
        values["gear_id"] = json!(id);
        let reply = crate::dialog::update_fields("create", &values, &storage, Some(&listed), &mut || Some(joints.clone()));
        crate::dialog::check_reply("create", &values, &reply);
        (reply, form)
    }

    /// A link or lock SolidCraft no longer holds (deleted in SolidCraft, the gears kept) narrows
    /// and greys nothing, as Mate and Edit, which check the links first, take the choice: a
    /// helical gear whose driving link was deleted takes a worm, and its former partner edits its
    /// module freely; a gear whose shaft partner lost its lock may become a ring.
    #[test]
    fn a_link_solidcraft_lost_narrows_nothing() {
        let lead = json!({"type": "helical", "module": 1.990074, "teeth": 40, "helix_angle": 5.710593, "bore_type": "none"});
        let mut host = FakeHost::default();
        execute(&mut host, "create", &lead).unwrap();
        execute(&mut host, "mate", &json!({"gear_id": "g1", "teeth": 40, "bore_type": "none"})).unwrap();
        // the control: held, g2 is driven and g1's module is shared
        assert!(!offers(&hook(&host, &json!({"gear_id": "g2", "relation": "same_shaft", "type": "spur"})), "relation", "worm_drive"));
        assert_eq!(edit_hook(&host, "g1").0["module"]["enabled"], false);
        host.motion_links.clear();
        let values = json!({"gear_id": "g2", "relation": "worm_drive"});
        assert!(offers(&hook(&host, &values), "relation", "worm_drive"));
        let mut run = host.clone();
        assert_eq!(execute(&mut run, "mate", &values).unwrap()["relation"], "worm_drive");
        let (reply, form) = edit_hook(&host, "g1");
        assert!(reply["module"].get("enabled").is_none(), "{reply}");
        let mut params = form.clone();
        params["gear_id"] = json!("g1");
        params["module"] = json!(2.5);
        params["helix_angle"] = json!(10);
        let mut run = host.clone();
        assert!(execute(&mut run, "create", &params).is_ok());
        // a lost lock: g2 on g1's shaft, its rigid joint deleted
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({"bore_type": "none"})).unwrap();
        execute(&mut host, "mate", &json!({"gear_id": "g1", "relation": "same_shaft", "teeth": 18, "face_width": 10, "bore_type": "none"})).unwrap();
        assert!(!offers(&edit_hook(&host, "g1").0, "type", "ring"));
        host.joints.retain(|j| j.name != "g2 Shaft");
        let (reply, form) = edit_hook(&host, "g1");
        assert!(offers(&reply, "type", "ring"), "{reply}");
        let mut params = form.clone();
        params["gear_id"] = json!("g1");
        params["type"] = json!("ring");
        params["form"] = json!("straight");
        params["teeth"] = json!(60);
        let mut run = host.clone();
        let result = execute(&mut run, "create", &params);
        assert!(!matches!(&result, Err(EntryError::Invalid(e)) if e.field == "type"), "{result:?}");
    }

    /// A module-3 worm made with Create's dialog defaults (the hook's pitch diameter and length)
    /// takes Mate's default wheel of 40 teeth: its length covers it.
    #[test]
    fn a_default_module_3_worm_takes_the_default_wheel() {
        let values = json!({"type": "worm", "module": 3, "pressure_angle": 25});
        let patch = crate::dialog::empty_reply("create", &values);
        let mut params = values.clone();
        params["worm_diameter"] = patch["worm_diameter"]["default"].clone();
        params["worm_length"] = patch["worm_length"]["default"].clone();
        params["bore_type"] = json!("none");
        let mut host = FakeHost::default();
        execute(&mut host, "create", &params).unwrap();
        let reply = execute(&mut host, "mate", &json!({"gear_id": "g1", "relation": "worm_drive"})).unwrap();
        assert_eq!((&reply["relation"], &reply["partner"]["teeth"]), (&json!("worm_drive"), &json!(40)));
        // with the schema's 40 mm it would not
        params["worm_length"] = json!(40);
        let mut host = FakeHost::default();
        execute(&mut host, "create", &params).unwrap();
        let e = invalid(execute(&mut host, "mate", &json!({"gear_id": "g1", "relation": "worm_drive"})));
        assert!(e.reason.contains("does not cover the wheel"), "{}", e.reason);
    }

    /// The single source of the choices: for every kind of picked gear (each type and form, a
    /// worm of 1 and 2 starts and one without backlash, a worm wheel with its worm, a helical gear
    /// another gear drives, a gear on a picked wheel's shaft), every relation, partner type and
    /// way of sizing, the dialog hook offers the choice exactly when Mate does not refuse it on a
    /// choice (relation, type, size_by, ratio, or the picked gear for a worm drive): a choice left
    /// out is one Mate refuses before building, and one offered passes that stage.
    #[test]
    fn the_hook_offers_what_mate_takes() {
        let lead = json!({"type": "helical", "module": 1.990074, "teeth": 40, "helix_angle": 5.710593, "bore_type": "none"});
        let mut designs: Vec<(&str, FakeHost, &str)> = Vec::new();
        for g1 in [
            json!({"bore_type": "none"}),
            lead.clone(),
            json!({"type": "herringbone", "bore_type": "none"}),
            json!({"type": "double_helical", "bore_type": "none"}),
            json!({"type": "ring", "form": "straight", "teeth": 60}),
            json!({"type": "ring", "form": "helical", "teeth": 60}),
            json!({"type": "ring", "form": "herringbone", "teeth": 60}),
            json!({"type": "rack", "form": "straight", "teeth": 20}),
            json!({"type": "rack", "form": "helical", "teeth": 20}),
            json!({"type": "worm", "bore_type": "none"}),
            json!({"type": "worm", "starts": 2, "bore_type": "none"}),
            json!({"type": "worm", "backlash": 0, "bore_type": "none"}),
        ] {
            let mut host = FakeHost::default();
            execute(&mut host, "create", &g1).unwrap();
            designs.push(("a gear of its own", host, "g1"));
        }
        // a worm wheel with its worm; a helical gear driven by another; a gear on a picked wheel's shaft
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({"type": "worm", "bore_type": "none"})).unwrap();
        execute(&mut host, "mate", &json!({"gear_id": "g1", "relation": "worm_drive", "wheel_kind": "plain"})).unwrap();
        designs.push(("a wheel with its worm", host, "g2"));
        let mut host = FakeHost::default();
        execute(&mut host, "create", &lead).unwrap();
        execute(&mut host, "mate", &json!({"gear_id": "g1", "teeth": 40, "bore_type": "none"})).unwrap();
        designs.push(("a driven helical gear", host, "g2"));
        let mut host = FakeHost::default();
        execute(&mut host, "create", &lead).unwrap();
        execute(&mut host, "mate", &json!({"gear_id": "g1", "relation": "worm_drive"})).unwrap();
        execute(&mut host, "mate", &json!({"gear_id": "g1", "relation": "same_shaft", "type": "helical", "helix_angle": 5.710593, "teeth": 40, "module": 1.990074, "pressure_angle": 20, "face_width": 10, "bore_type": "none"})).unwrap();
        designs.push(("a gear on a picked wheel's shaft", host, "g3"));
        let choice_fields = ["relation", "type", "size_by", "ratio", "gear_id"];
        let (mut taken, mut left_out) = (0, 0);
        for (what, host, id) in &designs {
            for relation in ["meshes", "crossed", "same_shaft", "worm_drive"] {
                let types: &[&str] = if relation == "worm_drive" { &["same"] } else { &["same", "spur", "helical", "herringbone", "double_helical", "ring", "rack"] };
                for t in types {
                    for size_by in ["teeth", "ratio"] {
                        if relation == "same_shaft" && size_by == "ratio" {
                            continue;
                        }
                        let mut values = json!({"gear_id": id, "relation": relation, "size_by": size_by, "ratio": 2, "bore_type": "none"});
                        if relation != "worm_drive" {
                            values["type"] = json!(t);
                        }
                        if relation == "same_shaft" {
                            values["face_width"] = json!(10);
                        }
                        let reply = hook(host, &values);
                        let offered = offers(&reply, "relation", relation)
                            && (relation == "worm_drive" || offers(&reply, "type", t))
                            && (relation == "same_shaft" || offers(&reply, "size_by", size_by));
                        // the choice rules as the entry applies them, to the gear it picks and its ties
                        let mut run = host.clone();
                        let entry_rules = match parse_mate(&values) {
                            Err(e) => Err(e),
                            Ok(params) => {
                            let mut store = Store::load(&mut run).unwrap();
                            store.reconcile(&mut run).unwrap();
                            let joints = read_joints(&mut run).unwrap();
                            store.check_links(&joints);
                            let list = run.run("component.list", json!({})).unwrap();
                            let picked = pick(&store, &joints, &params.target, &list).unwrap();
                            let ties = picked_ties(&store, &joints, &picked);
                            let by_ratio = matches!(params.size, Size::Ratio(_));
                            choice_rules(&picked.id, &picked.record.spec, &ties, params.relation, params.gear_type.as_ref(), by_ratio, "gear_id")
                            }
                        };
                        assert_eq!(offered, entry_rules.is_ok(), "{what} {values}: offered {offered}, the entry's rules {entry_rules:?}");
                        run.calls.clear();
                        let result = execute(&mut run, "mate", &values);
                        let refused_choice = matches!(&result, Err(EntryError::Invalid(e)) if choice_fields.contains(&e.field) && !run.calls.iter().any(|(c, _)| c == "component.create"));
                        if offered {
                            taken += 1;
                            if let Err(EntryError::Invalid(e)) = &result {
                                assert!(!choice_fields[..3].contains(&e.field), "{what} {values}: offered, but Mate refuses {}: {}", e.field, e.reason);
                            }
                        } else {
                            left_out += 1;
                            assert!(refused_choice, "{what} {values}: not offered, but Mate gives {result:?}");
                        }
                    }
                }
            }
        }
        eprintln!("{taken} choices offered and taken, {left_out} left out and refused");
        assert!(taken > 100 && left_out > 300, "{taken} {left_out}");
    }

    /// The dialog greys Angle for a picked rack (a pinion is placed along it by its offset) and
    /// Offset along the rack for any other gear: a value left in either is not used, and the run
    /// is the one without it but for the warning that says so.
    #[test]
    fn greyed_angle_and_rack_offset_are_not_used() {
        let rack = json!({"type": "rack", "form": "straight", "teeth": 10});
        let ring = json!({"type": "ring", "form": "straight", "teeth": 60});
        for (g1, given, greyed) in [
            (rack.clone(), json!({"teeth": 20}), json!({"angle": 30})),
            (json!({}), json!({"teeth": 20}), json!({"rack_offset": 1})),
            (ring, json!({"teeth": 20}), json!({"rack_offset": 1})),
        ] {
            let params = |extra: &Value| {
                let mut p = json!({"gear_id": "g1", "relation": "meshes", "size_by": "teeth"});
                p.as_object_mut().unwrap().extend(given.as_object().unwrap().clone());
                p.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
                p
            };
            let mut plain = with_g1(g1.clone());
            let without = execute(&mut plain, "mate", &params(&json!({}))).unwrap();
            let mut host = with_g1(g1.clone());
            let mut with = execute(&mut host, "mate", &params(&greyed)).unwrap();
            // said, and nothing else differs
            let all = with["warnings"].as_array().unwrap().clone();
            let (said, rest): (Vec<Value>, Vec<Value>) = all.into_iter().partition(|w| w["code"] == "angle_ignored" || w["code"] == "rack_offset_ignored");
            with["warnings"] = json!(rest);
            let note = said.first().expect("a warning").clone();
            assert!(note["message"].as_str().unwrap().contains(if greyed.get("angle").is_some() { "angle 30 was not applied" } else { "so 1 mm was not applied" }), "{note}");
            assert_eq!(with, without, "{g1} {greyed}");
            assert_eq!(host.calls, plain.calls, "{g1} {greyed}");
        }
    }

    /// Worm drive: the fields the picked gear sets are greyed (crate::dialog) and their values,
    /// sent all the same, are not used: a picked worm's Starts and Length, a picked wheel's Teeth,
    /// Wheel and width. The run is the one without them.
    #[test]
    fn greyed_worm_drive_fields_are_not_used() {
        let worm = json!({"type": "worm", "bore_type": "none"});
        let wheel = json!({"type": "helical", "module": 1.990074, "teeth": 40, "helix_angle": 5.710593, "bore_type": "none"});
        for (g1, greyed) in [
            (worm.clone(), json!({"starts": 3, "worm_length": 5})),
            (wheel.clone(), json!({"teeth": 77, "wheel_kind": "strong", "own_face_width": true, "face_width": 3})),
        ] {
            let params = |extra: &Value| {
                let mut p = json!({"gear_id": "g1", "relation": "worm_drive", "size_by": "teeth", "wheel_kind": "plain"});
                p.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
                p
            };
            let mut plain = with_g1(g1.clone());
            let without = execute(&mut plain, "mate", &params(&json!({}))).unwrap();
            let mut host = with_g1(g1.clone());
            let with = execute(&mut host, "mate", &params(&greyed)).unwrap();
            assert_eq!(with, without, "{g1} {greyed}");
            assert_eq!(host.calls, plain.calls, "{g1} {greyed}");
        }
    }

    /// Every refusal of a rack row comes before anything is built and names a field the mate
    /// dialog shows for those params, or the field the gear was picked by.
    #[test]
    fn rack_refusals_name_shown_fields() {
        let spur = json!({});
        let rack = json!({"type": "rack", "form": "straight", "teeth": 10});
        let meshes = |extra: Value| {
            let mut p = json!({"gear_id": "g1", "relation": "meshes", "size_by": "teeth"});
            p.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            p
        };
        let cases = [
            (spur.clone(), meshes(json!({"type": "rack", "size_by": "ratio", "ratio": 0.5})), "ratio", "a rack has no turning ratio: give its tooth count"),
            (rack.clone(), meshes(json!({"size_by": "ratio", "ratio": 2})), "ratio", "a rack has no turning ratio: give its tooth count"),
            (rack.clone(), meshes(json!({"teeth": 20, "rack_offset": 30})), "rack_offset", "Offset along the rack 30 mm is too large for this rack and pinion: use -19.63 to 19.63 mm"),
            // a contact ratio under 1 is the picked pinion's shape: 0.5 module tips at 30 degrees
            (json!({"pressure_angle": 30, "addendum": 0.5, "dedendum": 0.75, "bore_type": "none"}), meshes(json!({"type": "rack", "teeth": 10})), "gear_id",
             "gear g1 cannot mesh with a rack: this pair would mesh with a contact ratio of"),
            // the 2000 mm rule: a rack of 200 teeth of module 4 (2513 mm) on teeth; a pinion of 200
            // teeth for a module 10 rack (tip diameter 2020 mm) on teeth, the size the dialog shows
            (json!({"module": 4, "bore_type": "none"}), meshes(json!({"type": "rack", "teeth": 200, "rack_height": 30})), "teeth", "Teeth 200 is too many for a rack: use 4 to 159 (a rack at most 2000 mm long at this module)."),
            (json!({"type": "rack", "form": "straight", "module": 10, "teeth": 60, "rack_height": 40}), meshes(json!({"teeth": 200})), "teeth", "choose another tooth count"),
            (json!({"type": "herringbone"}), meshes(json!({"type": "rack", "teeth": 10})), "type", "only spur and helical gears mesh with a rack"),
            (json!({"type": "double_helical"}), meshes(json!({"type": "rack", "teeth": 10})), "type", "only spur and helical gears mesh with a rack"),
            (rack.clone(), json!({"gear_id": "g1", "relation": "crossed", "size_by": "teeth", "teeth": 20}), "relation", "only on a parallel axis"),
            (spur.clone(), json!({"gear_id": "g1", "relation": "crossed", "size_by": "teeth", "type": "rack", "teeth": 10}), "relation", "only on a parallel axis"),
            (rack.clone(), meshes(json!({"type": "rack", "teeth": 20})), "type", "only spur and helical gears mesh with a rack"),
            (rack.clone(), meshes(json!({"type": "ring", "teeth": 20})), "type", "only spur and helical gears mesh with a rack"),
            (rack.clone(), meshes(json!({"type": "helical", "teeth": 20})), "type", "a straight rack meshes only with a spur pinion"),
            (json!({"type": "ring", "form": "straight", "teeth": 60}), meshes(json!({"type": "rack", "teeth": 10})), "type", "a ring gear meshes with a spur, helical or herringbone pinion"),
            (spur.clone(), meshes(json!({"type": "rack", "teeth": 3})), "teeth", "Teeth 3 is too few for a rack: use 4 to 200."),
            (spur.clone(), meshes(json!({"type": "rack", "teeth": 4})), "teeth", "use a rack of at least 6 teeth"),
            (spur.clone(), meshes(json!({"type": "rack", "teeth": 10, "rack_height": 5})), "rack_height", "Height 5 mm is too small for this rack: use at least 5.5 mm (1 mm more than its teeth are deep)."),
            // a picked pinion's own shape decides a collision, whatever the rack's teeth: an
            // unshifted 10-tooth pinion is undercut
            (json!({"teeth": 10, "profile_shift_mode": "none", "bore_type": "none"}), meshes(json!({"type": "rack", "teeth": 10})), "gear_id",
             "gear g1 cannot mesh with a rack: the teeth of the pinion and rack would collide"),
            // a picked rack too short for any pinion of that size
            (json!({"type": "rack", "form": "straight", "teeth": 4}), meshes(json!({"teeth": 20})), "gear_id",
             "gear g1 cannot carry this pinion: the rack is too short to keep this pinion in mesh through one tooth: use a rack of at least 6 teeth"),
            // a rack's spaces copied from a pinion at 30 degrees with dedendum 2 close at the root
            // (2 pi - 3.09 - 8 tan 30 < 0): the picked gear's tooth heights are what to change
            (json!({"pressure_angle": 30, "dedendum": 2, "bore_type": "none"}), meshes(json!({"type": "rack", "teeth": 10})), "gear_id",
             "gear g1's dedendum does not suit a rack (the rack's tooth spaces close at the root: use a smaller dedendum): change it with Edit Gear"),
        ];
        for (g1, params, field, reason) in cases {
            let mut host = with_g1(g1.clone());
            let e = invalid(execute(&mut host, "mate", &params));
            assert_eq!(e.field, field, "{g1} {params}: {}", e.reason);
            assert!(e.reason.contains(reason), "{g1} {params}: {}", e.reason);
            assert!(built_nothing(&host), "{g1} {params}");
            assert!(field == "gear_id" || shown_in_mate(&params, field), "{field} is not shown for {params}");
        }
    }

    /// Rack refusals are put on fields by their cause, not by their text: for a picked pinion a
    /// collision, a contact ratio under 1 and a check too costly (the rack's teeth change none of
    /// them) go on the pick field, a rack too short on `teeth`; for a picked rack a rack too short
    /// for the pinion and a tip clearance its own tooth heights cause go on the pick field, a
    /// collision, a contact ratio and the cost on `teeth` (the pinion's size can change them).
    #[test]
    fn rack_refusals_are_placed_by_their_cause() {
        use gear_math::rack_pair::{RackCause, RackRefusal};
        let params = parse_mate(&json!({"gear_id": "g1", "relation": "meshes", "size_by": "teeth", "teeth": 20})).unwrap();
        let picked = |spec: GearSpec| Picked {
            id: "g1".into(),
            record: GearRecord {
                spec,
                placement: Placement { origin: [0.0; 3], axis: Axis::Z },
                component: "C".into(),
                occurrence: "C:1".into(),
                body: "g1 Gear".into(),
                joint: "g1 Axis".into(),
                features: vec![],
                sketches: vec![],
                occurrence_id: None,
                lock: None,
            },
            current: Frame::new([0.0; 3], Axis::Z),
            reference: Frame::new([0.0; 3], Axis::Z),
            rotation: 0.0,
        };
        let pinion = picked(GearSpec::default());
        let rack = picked(GearSpec { gear_type: GearType::Rack, teeth: 10, rack_height: 12.0, ..GearSpec::default() });
        let refusal = |cause, field: &'static str| RackRefusal { cause, error: SpecError { field, reason: "why".into() } };
        let cases = [
            (&pinion, RackCause::Collision, "teeth", "gear_id"),
            (&pinion, RackCause::ContactRatio, "teeth", "gear_id"),
            (&pinion, RackCause::Cost, "teeth", "gear_id"),
            (&pinion, RackCause::TooShort, "teeth", "teeth"),
            (&pinion, RackCause::TipClearance, "addendum", "gear_id"),
            (&pinion, RackCause::Spec, "dedendum", "gear_id"),
            (&pinion, RackCause::Spec, "rack_height", "rack_height"),
            (&pinion, RackCause::Types, "type", "type"),
            (&rack, RackCause::TooShort, "teeth", "gear_id"),
            (&rack, RackCause::TipClearance, "addendum", "gear_id"),
            (&rack, RackCause::Collision, "teeth", "teeth"),
            (&rack, RackCause::ContactRatio, "teeth", "teeth"),
            (&rack, RackCause::Cost, "teeth", "teeth"),
            (&rack, RackCause::Spec, "module", "teeth"),
        ];
        for (gear, cause, field, shown) in cases {
            let e = on_rack_field(refusal(cause, field), &params, gear);
            assert_eq!(e.field, shown, "{:?} {cause:?} {field}: {}", gear.record.spec.gear_type, e.reason);
        }
        // the cost refusal says what to change, and where
        let cost = |gear: &Picked| on_rack_field(refusal(RackCause::Cost, "teeth"), &params, gear).reason;
        assert_eq!(
            cost(&pinion),
            "gear g1 and a rack take longer to check than a plugin run may: change gear g1 with Edit Gear: give it some backlash or fewer teeth"
        );
        assert_eq!(
            cost(&rack),
            "this pair takes longer to check than a plugin run may: give the rack (gear g1) some backlash with Edit Gear, or use a pinion with fewer teeth"
        );
        // the same text with another cause is placed by the cause
        let e = on_rack_field(RackRefusal { cause: RackCause::TooShort, error: SpecError { field: "teeth", reason: "the teeth of the pinion and rack would collide".into() } }, &params, &pinion);
        assert_eq!(e.field, "teeth");
    }
}
