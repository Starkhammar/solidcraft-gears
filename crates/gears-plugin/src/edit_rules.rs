//! What an edit (a rebuild through `create` with `gear_id`) may change on a gear that is linked to
//! others, so that a mesh or a shaft made by Mate is never silently broken. An edit moves and
//! re-links nothing: a rebuild keeps the gear's links, joints and partners as they are.

use crate::build::assembly::component_frame_from;
use crate::frame::{dot, Frame};
use crate::bounds::shapes_overlap;
use crate::mate::hub_height;
use crate::store::{kinds, Store, Untracked};
use gear_math::dims::cyl_dims;
use gear_math::internal::check_internal;
use gear_math::mesh::check_external;
use gear_math::rack::{rack_length, rack_space_x};
use gear_math::rack_pair::{check_rack, rack_holds_pinion_both_ways};
use gear_math::spec::{GearSpec, GearType, ShiftMode, SpecError};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// The ids of the gears linked to gear `id` by a link of any kind, sorted, each once.
pub fn linked(store: &Store, id: &str) -> Vec<String> {
    let mut ids: Vec<String> = store
        .links
        .iter()
        .filter_map(|l| if l.a == id { Some(l.b.clone()) } else if l.b == id { Some(l.a.clone()) } else { None })
        .collect();
    ids.sort();
    ids.dedup();
    ids
}

/// Where each readable gear of `ids` now stands, from a `component.list` reply. An id that is
/// not a readable gear, or whose placement cannot be found there, is left out.
pub fn gear_frames(list: &Value, store: &Store, ids: &[String]) -> BTreeMap<String, Frame> {
    ids.iter()
        .filter_map(|id| Some((id.clone(), component_frame_from(list, id, store.gears.get(id)?).ok()?)))
        .collect()
}

/// "g2", "g2 and g3", "g2, g3 and g4".
fn joined(ids: &[String]) -> String {
    match ids {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// The first field, in the order of the rules, that `new` changes from `old` and a meshing gear
/// must keep: the tooth shape both gears of a mesh share, and a ring's or rack's form. A rack's
/// tooth count is its length, which it may change (its spaces stay at k p from its start, and the
/// rack and pinion coupling holds the pinion's radius, not the rack's teeth): [`check_edit`]
/// keeps each pinion over it instead.
fn locked_change(old: &GearSpec, new: &GearSpec) -> Option<&'static str> {
    let shift = |s: &GearSpec| cyl_dims(s).x;
    [
        ("type", old.gear_type != new.gear_type),
        ("form", old.form != new.form),
        ("module", old.module != new.module),
        ("teeth", old.teeth != new.teeth && old.gear_type != GearType::Rack),
        ("pressure_angle", old.pressure_angle_deg != new.pressure_angle_deg),
        ("helix_angle", old.helix_angle_deg != new.helix_angle_deg),
        ("hand", old.hand != new.hand),
        ("profile_shift", (shift(old) - shift(new)).abs() > 1e-9),
        ("addendum", old.addendum != new.addendum),
        ("dedendum", old.dedendum != new.dedendum),
        ("backlash", old.print.backlash != new.print.backlash),
        ("groove_width", old.gear_type == GearType::DoubleHelical && old.groove_width != new.groove_width),
    ]
    .into_iter()
    .find(|(_, changed)| *changed)
    .map(|(key, _)| key)
}

/// How far the ranges `[a0, a1]` and `[b0, b1]` overlap (negative: the gap between them).
fn overlap(a: (f64, f64), b: (f64, f64)) -> f64 {
    a.1.min(b.1) - a.0.max(b.0)
}

/// Ok(warnings to add to the reply) or the refusal. Called by create with gear_id after reconcile and
/// check_links, before any build command.
///
/// Only the links in `store` count (those `check_links` kept), either way round. A gear that
/// meshes (a link of any kind but `shaft`), or has a gear link on its axis joint that no stored
/// link explains (`store.untracked`), keeps its tooth shape ([`locked_change`]), and a meshing
/// herringbone or double helical gear (a herringbone ring too) its face width (its apex or rows
/// stay matched to the mate's); a change of its tooth profile (root fillet, tooth chamfer) must
/// still pass the pair check with each parallel mate. A pinion and its ring or rack are re-judged
/// by the check the mate used (`check_internal`, `check_rack`, the pinion first) when the edit
/// changes a value that check reads (root fillet, tooth chamfer, face width, a rack's tooth
/// count); a refusal, a check too costly to finish included, names that field. A rack whose tooth
/// count or width changes must still hold each pinion where it now stands along it
/// ([`rack_holds_pinion_both_ways`]). Nothing is moved or re-linked: what an edit may change
/// leaves the pair's phase as it was (teeth are built up from the lower face, a rack's spaces
/// from its start). A face width change must leave at least 1 mm of axial overlap
/// with a parallel mate (a ring or rack too) and the contact with a crossed mate at least 1 mm inside the teeth. A gear
/// may not grow into another gear on its shaft (the gears naming its axis joint, whatever the
/// links say; neighbours are not moved); a changed gap to the next gear up is warned. Any other
/// gear whose bounds the edited gear's now overlap ([`shapes_overlap`]), and did not before, is warned
/// (`overlaps_gear`), as `mate` warns. Where a gear stands is read from `frames`: a linked gear or
/// shaft neighbour missing there is refused, any other is not checked against.
pub fn check_edit(store: &Store, id: &str, new: &GearSpec, frames: &BTreeMap<String, Frame>) -> Result<Vec<Value>, SpecError> {
    let Some(old) = store.gears.get(id).map(|r| &r.spec) else { return Ok(Vec::new()) };
    let mates = store.mates_of(id);
    let refuse = |field: &'static str, reason: String| Err(SpecError { field, reason });
    // The joint is kept by a rebuild, and a rack slides where every other gear turns.
    let rack = |s: &GearSpec| s.gear_type == GearType::Rack;
    if rack(old) != rack(new) {
        let reason = format!(
            "a rack slides on a slider joint and every other gear turns on a revolute joint, so gear {id} cannot change \
             to or from a rack: create a new gear instead"
        );
        return refuse("type", reason);
    }
    // A ring has no bore, so it is on no shaft.
    let ring = |s: &GearSpec| s.gear_type == GearType::Ring;
    let on_shaft = store.gears[id].lock.is_some()
        || !store.shaft_members(id).is_empty()
        || store.links.iter().any(|l| l.kind == kinds::SHAFT && (l.a == id || l.b == id));
    if ring(old) != ring(new) && on_shaft {
        return refuse("type", format!("gear {id} is on a shaft, and a ring gear cannot be on a shaft, so its type cannot change to or from ring"));
    }
    let keeps = |field: &'static str| {
        format!(
            "gear {id} meshes with {}, so its {} cannot change; face width, centre features, body style and the other print settings can",
            joined(&mates),
            field.replace('_', " ")
        )
    };
    // A gear link SolidCraft holds on this gear's axis joint that no stored link explains (its
    // mate was deleted by hand) is taken as a mesh mate.
    let joint = &store.gears[id].joint;
    let untracked = store.untracked.iter().find(|u| u.joints.contains(joint));
    let untracked_keeps = |u: &Untracked, field: &str| {
        let other = if u.joints[0] == *joint { 1 } else { 0 };
        let kind = if u.coupling == "rack_pinion" { "a rack and pinion link" } else { "a gear link" };
        let own = if old.gear_type == GearType::Rack { "slider joint" } else { "axis joint" };
        format!(
            "gear {id}'s {own} {joint} has {kind} to {} (gear {}) that Gears does not track, so its {} cannot change: \
             delete that link in SolidCraft (joint.delete with its link index from joint.list), or delete the other gear's component and mate again",
            u.joints[other],
            u.gears[other],
            field.replace('_', " ")
        )
    };
    let because = |field: &'static str| match (mates.is_empty(), untracked) {
        (true, Some(u)) => untracked_keeps(u, field),
        _ => keeps(field),
    };
    if !mates.is_empty() || untracked.is_some() {
        if let Some(field) = locked_change(old, new) {
            // The shift's value is shown only for a manual shift.
            let shown = if field == "profile_shift" && !matches!(new.shift, ShiftMode::Manual(_)) { "profile_shift_mode" } else { field };
            return refuse(shown, because(field));
        }
        let paired = matches!(old.family(), GearType::Herringbone | GearType::DoubleHelical);
        if paired && old.face_width != new.face_width {
            return refuse("face_width", because("face_width"));
        }
    }
    let Some(f) = frames.get(id) else { return Ok(Vec::new()) };
    let members = store.shaft_members(id);
    let neighbours = linked(store, id).into_iter().chain(members.iter().cloned());
    if let Some(gone) = neighbours.filter(|g| store.gears.contains_key(g)).find(|g| !frames.contains_key(g)) {
        return refuse("gear_id", format!("the placement of gear {gone}, linked to gear {id}, cannot be found"));
    }
    let profile_changed = old.print.root_fillet != new.print.root_fillet || old.print.tooth_chamfer != new.print.tooth_chamfer;
    let width_changed = old.face_width != new.face_width;
    // The first changed value a ring or rack pair's check reads: a refusal of the check names it.
    let rechecked = [
        ("root_fillet", old.print.root_fillet != new.print.root_fillet),
        ("tooth_chamfer", old.print.tooth_chamfer != new.print.tooth_chamfer),
        ("face_width", width_changed),
        ("teeth", old.teeth != new.teeth),
    ]
    .into_iter()
    .find(|(_, changed)| *changed)
    .map(|(key, _)| key);
    let towards = |m: &Frame| dot(std::array::from_fn(|i| m.origin[i] - f.origin[i]), f.z);
    for link in &store.links {
        let other = if link.a == id { &link.b } else if link.b == id { &link.a } else { continue };
        let (Some(m), Some(mate)) = (frames.get(other), store.gears.get(other)) else { continue };
        let broken = |field: &'static str, e: SpecError| refuse(field, format!("with this change gear {id} no longer meshes with gear {other}: {}", e.reason));
        match link.kind.as_str() {
            kinds::GEAR | kinds::INTERNAL | kinds::RACK => {
                match (link.kind.as_str(), rechecked) {
                    (kinds::GEAR, _) if profile_changed => {
                        if let Err(e) = check_external(new, &mate.spec) {
                            let field = if old.print.root_fillet != new.print.root_fillet { "root_fillet" } else { "tooth_chamfer" };
                            return broken(field, e);
                        }
                    }
                    (kinds::INTERNAL, Some(field)) => {
                        let (pinion, ring) = if new.gear_type == GearType::Ring { (&mate.spec, new) } else { (new, &mate.spec) };
                        if let Err(e) = check_internal(pinion, ring) {
                            return broken(field, e);
                        }
                    }
                    (kinds::RACK, Some(field)) => {
                        let edits_rack = new.gear_type == GearType::Rack;
                        let (pinion, rack) = if edits_rack { (&mate.spec, new) } else { (new, &mate.spec) };
                        // The pinion's foot on the rack's reference line, where both now stand
                        // (the slider's travel included): the rack's own x from its origin.
                        if edits_rack && (old.teeth != new.teeth || width_changed) {
                            let foot = dot(std::array::from_fn(|i| m.origin[i] - f.origin[i]), f.x);
                            let shift = rack_space_x(rack, rack.teeth / 2) - foot;
                            if !rack_holds_pinion_both_ways(pinion, rack, shift) {
                                let reason = format!(
                                    "gear {other} would stand past the end of the rack ({foot:.2} mm along it; the rack would be {:.2} mm long): \
                                     its contact must stay on the teeth through one tooth of travel either way",
                                    rack_length(rack)
                                );
                                return refuse(field, reason);
                            }
                        }
                        if let Err(e) = check_rack(pinion, rack) {
                            return broken(field, e);
                        }
                    }
                    _ => {}
                }
                let s = towards(m);
                let shared = overlap((0.0, new.face_width), (s, s + mate.spec.face_width));
                if width_changed && shared < 1.0 {
                    let reason = format!("gear {id} would overlap gear {other} by only {shared:.2} mm along the axis (at least 1 mm)");
                    return refuse("face_width", reason);
                }
            }
            kinds::CROSSED if width_changed => {
                // The foot of the common perpendicular on this gear's axis.
                let c = dot(f.z, m.z);
                let along: [f64; 3] = std::array::from_fn(|i| f.z[i] - c * m.z[i]);
                let t = dot(std::array::from_fn(|i| m.origin[i] - f.origin[i]), along) / (1.0 - c * c);
                if t < 1.0 || t > new.face_width - 1.0 {
                    return refuse("face_width", format!("the contact with gear {other} would leave the teeth of gear {id}"));
                }
            }
            _ => {}
        }
    }

    let mut warnings = Vec::new();
    let (old_top, new_top) = (old.face_width + hub_height(old), new.face_width + hub_height(new));
    if old_top != new_top {
        // Every gear on the shaft, as a range along this gear's axis.
        let ranges: Vec<(&String, (f64, f64))> = members
            .iter()
            .map(|g| {
                let (s, spec) = (towards(&frames[g]), &store.gears[g].spec);
                (g, (s, s + spec.face_width + hub_height(spec)))
            })
            .collect();
        if let Some((other, _)) = ranges.iter().find(|(_, theirs)| overlap((0.0, new_top), *theirs) > 1e-6) {
            let field = if new.face_width > old.face_width { "face_width" } else { "hub_height" };
            return refuse(field, format!("gear {id} would run into gear {other} on the same shaft"));
        }
        let above = ranges.iter().filter(|(_, (start, _))| *start >= old_top - 1e-9).min_by(|a, b| a.1 .0.total_cmp(&b.1 .0));
        if let Some((other, (start, _))) = above {
            let message = format!("the gap to gear {other} on the same shaft is now {:.2} mm", start - new_top);
            warnings.push(json!({"code": "shaft_gap", "message": message}));
        }
    }
    for (other, record) in &store.gears {
        if other == id || mates.contains(other) || members.contains(other) {
            continue;
        }
        let Some(o) = frames.get(other) else { continue };
        if shapes_overlap(f, new, o, &record.spec) && !shapes_overlap(f, old, o, &record.spec) {
            warnings.push(json!({"code": "overlaps_gear", "message": format!("gear {id} now overlaps gear {other}")}));
        }
    }
    Ok(warnings)
}

#[cfg(test)]
mod tests {
    use crate::entries::{execute, EntryError};
    use crate::host::FakeHost;
    use gear_math::spec::SpecError;
    use serde_json::{json, Value};

    fn with(params: &Value, extra: Value) -> Value {
        let mut p = params.clone();
        p.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        p
    }

    /// g1 made by `create` with `g1`, then g2 by `mate` with `mate` (teeth 40 unless it says).
    fn pair(g1: Value, mate: Value) -> FakeHost {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &g1).unwrap();
        let params = with(&json!({"gear_id": "g1", "size_by": "teeth", "teeth": 40}), mate);
        execute(&mut host, "mate", &params).unwrap();
        host.calls.clear();
        host
    }

    /// `create` with `gear_id` and `params`.
    fn edit(host: &mut FakeHost, gear_id: &str, params: Value) -> Result<Value, EntryError> {
        execute(host, "create", &with(&json!({"gear_id": gear_id}), params))
    }

    fn refused(result: Result<Value, EntryError>) -> SpecError {
        match result {
            Err(EntryError::Invalid(e)) => e,
            other => panic!("expected a refusal, got {other:?}"),
        }
    }

    fn built_nothing(host: &FakeHost) -> bool {
        host.calls.iter().all(|(c, _)| !c.starts_with("sketch.") && !c.starts_with("solid.") && c != "timeline.delete")
    }

    #[test]
    fn a_meshing_gear_refuses_locked_fields() {
        let cases = [
            (json!({"teeth": 21}), "teeth"),
            (json!({"module": 2.5}), "module"),
            (json!({"pressure_angle": 25}), "pressure_angle"),
            (json!({"type": "helical"}), "type"),
            (json!({"profile_shift_mode": "manual", "profile_shift": 0.3}), "profile_shift"),
            (json!({"addendum": 0.9}), "addendum"),
            (json!({"dedendum": 1.3}), "dedendum"),
            (json!({"backlash": 0.2}), "backlash"),
        ];
        for (params, field) in cases {
            let mut host = pair(json!({}), json!({}));
            let e = refused(edit(&mut host, "g1", params.clone()));
            assert_eq!(e.field, field, "{params}: {}", e.reason);
            assert!(e.reason.contains("meshes with g2"), "{params}: {}", e.reason);
            assert!(built_nothing(&host), "{params}: {:?}", host.calls);
        }
        // the whole message, for one key in words
        let mut host = pair(json!({}), json!({}));
        let e = refused(edit(&mut host, "g1", json!({"pressure_angle": 25})));
        assert_eq!(
            e.reason,
            "gear g1 meshes with g2, so its pressure angle cannot change; face width, centre features, body style and the other print settings can"
        );
    }

    #[test]
    fn the_partner_names_the_picked_gear() {
        let mut host = pair(json!({}), json!({}));
        let e = refused(edit(&mut host, "g2", json!({"teeth": 41})));
        assert_eq!(e.field, "teeth");
        assert!(e.reason.contains("gear g2 meshes with g1"), "{}", e.reason);
    }

    #[test]
    fn several_mates_are_named_together() {
        let mut host = pair(json!({}), json!({}));
        execute(&mut host, "mate", &json!({"gear_id": "g1", "size_by": "teeth", "teeth": 30, "angle": 180})).unwrap();
        execute(&mut host, "mate", &json!({"gear_id": "g1", "size_by": "teeth", "teeth": 20, "angle": 90})).unwrap();
        let e = refused(edit(&mut host, "g1", json!({"teeth": 21})));
        assert!(e.reason.contains("meshes with g2, g3 and g4, so"), "{}", e.reason);
    }

    #[test]
    fn a_meshing_gear_may_change_width_centre_and_print() {
        let mut host = pair(json!({}), json!({}));
        let params = json!({"face_width": 12, "hub": true, "bore_type": "d", "root_fillet": false, "bore_oversize": 0.3, "tooth_chamfer": 0.2});
        let reply = edit(&mut host, "g1", params).unwrap();
        assert_eq!(reply["gear"], "g1");
        // the link and the partner are kept
        let store = crate::store::Store::load(&mut host).unwrap();
        assert_eq!(store.links.len(), 1);
        assert_eq!(store.gears["g1"].spec.face_width, 12.0);
        assert!(host.calls.iter().all(|(c, _)| c != "joint.gear" && c != "joint.delete" && c != "occurrence.move"));
    }

    #[test]
    fn shift_none_and_manual_zero_are_the_same() {
        // g1's auto shift is 0 at 20 teeth
        let mut host = pair(json!({}), json!({}));
        edit(&mut host, "g1", json!({"profile_shift_mode": "none"})).unwrap();
        edit(&mut host, "g1", json!({"profile_shift_mode": "manual", "profile_shift": 0})).unwrap();
    }

    #[test]
    fn a_meshing_herringbone_keeps_its_width() {
        let mut host = pair(json!({"type": "herringbone"}), json!({}));
        let e = refused(edit(&mut host, "g1", json!({"type": "herringbone", "face_width": 12})));
        assert_eq!(e.field, "face_width");
        assert!(e.reason.contains("meshes with g2, so its face width cannot change"), "{}", e.reason);
        assert!(built_nothing(&host));
        let mut host = pair(json!({"type": "double_helical"}), json!({}));
        let e = refused(edit(&mut host, "g2", json!({"type": "double_helical", "hand": "left", "teeth": 40, "profile_shift_mode": "none", "face_width": 9})));
        assert_eq!(e.field, "face_width", "{}", e.reason);
        // the groove is locked too
        let e = refused(edit(&mut host, "g1", json!({"type": "double_helical", "groove_width": 4})));
        assert_eq!(e.field, "groove_width", "{}", e.reason);
        // its bore is free
        edit(&mut host, "g1", json!({"type": "double_helical", "bore_type": "none"})).unwrap();
    }

    #[test]
    fn under_1mm_overlap_is_refused() {
        // g2 4 wide, mid-plane to mid-plane: z 3..7
        let mut host = pair(json!({}), json!({"own_face_width": true, "face_width": 4}));
        let e = refused(edit(&mut host, "g1", json!({"face_width": 3.5})));
        assert_eq!(e.field, "face_width");
        assert!(e.reason.contains("would overlap gear g2 by only 0.50 mm along the axis (at least 1 mm)"), "{}", e.reason);
        assert!(built_nothing(&host));
        edit(&mut host, "g1", json!({"face_width": 4.5})).unwrap();
    }

    fn crossed_pair(g2_extra: Value) -> FakeHost {
        let mate = with(&json!({"relation": "crossed", "helix_angle": 25, "hand": "right", "teeth": 15}), g2_extra);
        pair(json!({"type": "helical", "bore_type": "none"}), mate)
    }

    #[test]
    fn crossed_contact_must_stay_on_the_teeth() {
        // the contact is 5 up g1's axis
        let mut host = crossed_pair(json!({}));
        let e = refused(edit(&mut host, "g1", json!({"type": "helical", "bore_type": "none", "face_width": 5.5})));
        assert_eq!(e.field, "face_width");
        assert_eq!(e.reason, "the contact with gear g2 would leave the teeth of gear g1");
        assert!(built_nothing(&host));
        edit(&mut host, "g1", json!({"type": "helical", "bore_type": "none", "face_width": 6.5})).unwrap();
        // the tilted partner: its contact is at its own mid-width
        let g2 = json!({"type": "helical", "helix_angle": 25, "teeth": 15, "profile_shift_mode": "none", "bore_type": "none"});
        let e = refused(edit(&mut host, "g2", with(&g2, json!({"face_width": 5.5}))));
        assert_eq!(e.reason, "the contact with gear g1 would leave the teeth of gear g2");
        edit(&mut host, "g2", with(&g2, json!({"face_width": 10, "bore_type": "round"}))).unwrap();
    }

    #[test]
    fn shaft_growth_is_refused_and_a_gap_warned() {
        // g2 on g1's shaft, above it with no gap: z 10..20
        let mut host = pair(json!({}), json!({"relation": "same_shaft", "side": "above", "gap": 0}));
        let e = refused(edit(&mut host, "g1", json!({"face_width": 12})));
        assert_eq!((e.field, e.reason.as_str()), ("face_width", "gear g1 would run into gear g2 on the same shaft"));
        assert!(built_nothing(&host));
        let e = refused(edit(&mut host, "g1", json!({"hub": true, "hub_height": 2})));
        assert_eq!(e.field, "hub_height");
        let reply = edit(&mut host, "g1", json!({"face_width": 8})).unwrap();
        assert_eq!(
            reply["warnings"],
            json!([{"code": "shaft_gap", "message": "the gap to gear g2 on the same shaft is now 2.00 mm"}])
        );
        // g2 rebuilt from its own side: g1 is below it, so its growth upwards is free; no gap change, no warning
        let reply = edit(&mut host, "g2", json!({"teeth": 40, "face_width": 14})).unwrap();
        assert_eq!(reply["warnings"], json!([]));
        // the neighbour was not moved
        assert!(host.calls.iter().all(|(c, _)| c != "occurrence.move"));
    }

    /// g1 spur m2 z20 (z 0..10, tip radius 22); g2 m1.5 z18 on its shaft below (z -10..0); g3 z40
    /// meshing g2 (tip radius 31.5, 43.5 from the axis, z -10..0). Without `with_g1`, g2 is made
    /// by create at z -10 instead (no g1).
    fn train_below(with_g1: bool) -> FakeHost {
        let mut host = FakeHost::default();
        if with_g1 {
            execute(&mut host, "create", &json!({})).unwrap();
            let below = json!({"gear_id": "g1", "relation": "same_shaft", "side": "below", "gap": 0, "type": "spur", "module": 1.5, "teeth": 18});
            execute(&mut host, "mate", &below).unwrap();
            execute(&mut host, "mate", &json!({"gear_id": "g2", "size_by": "teeth", "teeth": 40})).unwrap();
        } else {
            execute(&mut host, "create", &json!({"module": 1.5, "teeth": 18, "pos_z": -10})).unwrap();
            execute(&mut host, "mate", &json!({"gear_id": "g1", "size_by": "teeth", "teeth": 40})).unwrap();
        }
        host.calls.clear();
        host
    }

    fn g3_wider() -> Value {
        json!({"module": 1.5, "teeth": 40, "profile_shift_mode": "none", "face_width": 14})
    }

    #[test]
    fn an_edit_that_grows_into_a_gear_one_link_away_warns() {
        let mut host = train_below(true);
        // 10 mm overlap with g2 is kept, but g3 (z -10..4) now reaches g1 (z 0..10): 22 + 31.5 > 43.5
        let reply = edit(&mut host, "g3", g3_wider()).unwrap();
        assert_eq!(reply["warnings"], json!([{"code": "overlaps_gear", "message": "gear g3 now overlaps gear g1"}]));
        // the same edit with no g1 in the design
        let mut host = train_below(false);
        let reply = edit(&mut host, "g2", g3_wider()).unwrap();
        assert_eq!(reply["warnings"], json!([]));
        // a hub growing upwards does it too
        let mut host = train_below(true);
        let hub = json!({"module": 1.5, "teeth": 40, "profile_shift_mode": "none", "hub": true, "hub_height": 3});
        let reply = edit(&mut host, "g3", hub).unwrap();
        assert_eq!(reply["warnings"][0]["code"], "overlaps_gear");
    }

    #[test]
    fn an_overlap_that_was_there_before_is_not_reported_again() {
        // g2 and g3 both on +x of g1: they overlap each other from the start
        let mut host = pair(json!({}), json!({"teeth": 20}));
        execute(&mut host, "mate", &json!({"gear_id": "g1", "size_by": "teeth", "teeth": 20})).unwrap();
        let reply = edit(&mut host, "g3", json!({"profile_shift_mode": "none", "face_width": 12})).unwrap();
        assert_eq!(reply["warnings"], json!([]));
    }

    #[test]
    fn a_shaft_gear_whose_middle_neighbour_was_deleted_still_counts() {
        // g2 on g1's shaft (z 10..20), g3 on g2's (z 20..30), both locked to g1; then g2 is deleted
        let mut host = pair(json!({}), json!({"relation": "same_shaft", "side": "above", "gap": 0}));
        execute(&mut host, "mate", &json!({"gear_id": "g2", "relation": "same_shaft", "side": "above", "gap": 0, "teeth": 30})).unwrap();
        host.parts.retain(|p| p.name != "Spur m2 z40 (g2)");
        host.joints.retain(|j| j.name != "g2 Shaft");
        let e = refused(edit(&mut host, "g1", json!({"face_width": 25})));
        assert_eq!((e.field, e.reason.as_str()), ("face_width", "gear g1 would run into gear g3 on the same shaft"));
        let reply = edit(&mut host, "g1", json!({"face_width": 8})).unwrap();
        assert_eq!(reply["warnings"][0]["message"], "the gap to gear g3 on the same shaft is now 12.00 mm");
        let listed = execute(&mut host, "list", &json!({})).unwrap();
        let g3 = listed["gears"].as_array().unwrap().iter().find(|g| g["gear"] == "g3").unwrap().clone();
        assert_eq!(g3["shaft_of"], "g1");
    }

    #[test]
    fn a_shift_refusal_names_the_mode_unless_it_is_manual() {
        // 12 teeth: the auto shift is above 0
        let mut host = pair(json!({"teeth": 12}), json!({}));
        let e = refused(edit(&mut host, "g1", json!({"teeth": 12, "profile_shift_mode": "none"})));
        assert_eq!(e.field, "profile_shift_mode", "{}", e.reason);
        assert!(e.reason.contains("so its profile shift cannot change"), "{}", e.reason);
        let e = refused(edit(&mut host, "g1", json!({"teeth": 12, "profile_shift_mode": "manual", "profile_shift": 0.9})));
        assert_eq!(e.field, "profile_shift");
    }

    #[test]
    fn a_profile_change_that_breaks_the_pair_is_refused() {
        let mut host = pair(json!({}), json!({}));
        // a mate whose stored spec no longer meshes with g1 (saved specs are read unvalidated)
        // (g2's tips, 1.5 module, would reach into g1's root)
        host.document["gears"]["g2"]["spec"]["addendum"] = json!(1.5);
        host.document["gears"]["g2"]["spec"]["dedendum"] = json!(2.0);
        let e = refused(edit(&mut host, "g1", json!({"root_fillet": false})));
        assert_eq!(e.field, "root_fillet", "{}", e.reason);
        assert!(e.reason.starts_with("with this change gear g1 no longer meshes with gear g2: "), "{}", e.reason);
        assert!(built_nothing(&host));
        // a change that leaves the tooth profile alone does not re-run the pair check
        edit(&mut host, "g1", json!({"bore_type": "none"})).unwrap();
    }

    #[test]
    fn a_mate_whose_placement_is_gone_is_a_refusal() {
        let mut host = pair(json!({}), json!({}));
        host.document["gears"]["g2"]["occurrence"] = json!("Elsewhere:1");
        let e = refused(edit(&mut host, "g1", json!({"face_width": 12})));
        assert_eq!((e.field, e.reason.as_str()), ("gear_id", "the placement of gear g2, linked to gear g1, cannot be found"));
        assert!(built_nothing(&host));
    }

    #[test]
    fn a_link_of_an_unknown_kind_locks_the_teeth() {
        // g2 made by create, then a link of a later version's kind saved between g1 and g2
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        execute(&mut host, "create", &json!({"pos_x": 100})).unwrap();
        host.document["links"] = json!([{"a": "g1", "b": "g2", "kind": "worm"}]);
        host.calls.clear();
        let e = refused(edit(&mut host, "g2", json!({"teeth": 21})));
        assert_eq!(e.field, "teeth", "{}", e.reason);
        assert!(e.reason.starts_with("gear g2 meshes with g1, so its teeth cannot change"), "{}", e.reason);
        assert!(built_nothing(&host));
        edit(&mut host, "g2", json!({"bore_type": "none"})).unwrap();
    }

    /// A gear with a gear link on its axis joint that no stored link explains (its mate was
    /// deleted by hand) keeps its teeth, as if it had a mesh mate.
    #[test]
    fn an_untracked_link_locks_the_teeth() {
        let mut host = crate::entries::tests::compound_train();
        host.parts[1].bodies.clear();
        let e = refused(edit(&mut host, "g3", json!({"module": 1.5, "teeth": 41})));
        assert_eq!(e.field, "teeth", "{}", e.reason);
        assert_eq!(
            e.reason,
            "gear g3's axis joint g3 Axis has a gear link to g1 Axis (gear g1) that Gears does not track, so its teeth cannot \
             change: delete that link in SolidCraft (joint.delete with its link index from joint.list), or delete the other gear's component and mate again"
        );
        assert!(built_nothing(&host));
        let e = refused(edit(&mut host, "g1", json!({"teeth": 21})));
        assert!(e.reason.starts_with("gear g1's axis joint g1 Axis has a gear link to g3 Axis (gear g3)"), "{}", e.reason);
        // what a mesh mate may change, it may
        edit(&mut host, "g3", json!({"module": 1.5, "teeth": 40, "profile_shift_mode": "none", "bore_type": "none"})).unwrap();
        // the link deleted: free
        host.motion_links.clear();
        edit(&mut host, "g3", json!({"module": 1.5, "teeth": 41})).unwrap();
    }

    /// A pinion whose rack was deleted by hand keeps its teeth while SolidCraft's rack and pinion
    /// coupling still joins its axis to the rack's slider.
    #[test]
    fn an_untracked_rack_link_locks_the_teeth() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        execute(&mut host, "mate", &json!({"gear_id": "g1", "relation": "meshes", "size_by": "teeth", "type": "rack", "teeth": 10})).unwrap();
        host.parts[1].bodies.clear();
        host.calls.clear();
        let e = refused(edit(&mut host, "g1", json!({"teeth": 21})));
        assert_eq!(e.field, "teeth", "{}", e.reason);
        assert_eq!(
            e.reason,
            "gear g1's axis joint g1 Axis has a rack and pinion link to g2 Slide (gear g2) that Gears does not track, so its teeth \
             cannot change: delete that link in SolidCraft (joint.delete with its link index from joint.list), or delete the other gear's component and mate again"
        );
        assert!(built_nothing(&host));
        host.motion_links.clear();
        edit(&mut host, "g1", json!({"teeth": 21})).unwrap();
    }

    /// A rack whose pinion was deleted by hand: its joint is named as the slider it is.
    #[test]
    fn an_untracked_rack_link_names_the_rack_s_slider() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        execute(&mut host, "mate", &json!({"gear_id": "g1", "relation": "meshes", "size_by": "teeth", "type": "rack", "teeth": 10})).unwrap();
        host.parts[0].bodies.clear();
        host.calls.clear();
        let e = refused(edit(&mut host, "g2", json!({"type": "rack", "form": "straight", "teeth": 10, "module": 2.5})));
        assert_eq!(e.field, "module", "{}", e.reason);
        assert!(
            e.reason.starts_with("gear g2's slider joint g2 Slide has a rack and pinion link to g1 Axis (gear g1) that Gears does not track"),
            "{}",
            e.reason
        );
    }

    fn ring_g2() -> Value {
        json!({"type": "ring", "form": "straight", "teeth": 60, "ring_rim": 5})
    }

    fn rack_g2() -> Value {
        json!({"type": "rack", "form": "straight", "teeth": 10, "rack_height": 12})
    }

    /// Spur g1 (z20) and its ring g2 (z60, rim 5) made by mate: g2 keeps its tooth shape and its
    /// form; its rim is free; a change of g1's root fillet re-runs the ring check (the pair still
    /// fits with the fillet, Appendix B).
    #[test]
    fn a_meshing_ring_keeps_its_teeth_and_form() {
        let mut host = pair(json!({"root_fillet": false}), json!({"type": "ring", "teeth": 60, "ring_rim": 5}));
        let e = refused(edit(&mut host, "g2", with(&ring_g2(), json!({"teeth": 61}))));
        assert_eq!(e.field, "teeth", "{}", e.reason);
        assert!(e.reason.contains("meshes with g1"), "{}", e.reason);
        let e = refused(edit(&mut host, "g2", with(&ring_g2(), json!({"form": "helical", "helix_angle": 20, "hand": "right"}))));
        assert_eq!(e.field, "form", "{}", e.reason);
        assert!(e.reason.contains("meshes with g1, so its form cannot change"), "{}", e.reason);
        let e = refused(edit(&mut host, "g1", json!({"teeth": 21, "root_fillet": false})));
        assert_eq!(e.field, "teeth", "{}", e.reason);
        assert!(built_nothing(&host));
        edit(&mut host, "g2", with(&ring_g2(), json!({"ring_rim": 8}))).unwrap();
        edit(&mut host, "g1", json!({"root_fillet": true})).unwrap();
        edit(&mut host, "g1", json!({"root_fillet": false, "face_width": 12})).unwrap();
    }

    /// A pinion whose ring no longer takes it with the new root fillet is refused on that field,
    /// naming the ring (its saved spec made unfit by hand: specs are read unvalidated).
    #[test]
    fn a_profile_change_that_breaks_a_ring_pair_is_refused() {
        let mut host = pair(json!({"root_fillet": false}), json!({"type": "ring", "teeth": 60, "ring_rim": 5}));
        host.document["gears"]["g2"]["spec"]["addendum"] = json!(1.5);
        host.document["gears"]["g2"]["spec"]["dedendum"] = json!(1.6);
        let e = refused(edit(&mut host, "g1", json!({"root_fillet": true})));
        assert_eq!(e.field, "root_fillet", "{}", e.reason);
        assert!(e.reason.starts_with("with this change gear g1 no longer meshes with gear g2: "), "{}", e.reason);
        assert!(built_nothing(&host));
        // a change the ring check does not read does not re-run it
        edit(&mut host, "g1", json!({"root_fillet": false, "bore_type": "none"})).unwrap();
    }

    /// A ring pair whose re-check needs more work than a run may spend is refused on the edited
    /// field, never accepted: the saved specs made m1 z398 helical in z400 at 25 degrees with
    /// short teeth by hand (the check gives up past its work limit, gear-math's
    /// `a_pair_too_long_to_check_is_refused`), then g1 rebuilt wider.
    #[test]
    fn a_ring_pair_too_long_to_check_is_refused_on_the_edited_field() {
        let mut host = pair(json!({"type": "helical", "hand": "right"}), json!({"type": "ring", "teeth": 60, "ring_rim": 5}));
        let short = json!({"module": 1, "pressure_angle": 25, "addendum": 0.5, "dedendum": 0.75});
        for (id, teeth) in [("g1", 398), ("g2", 400)] {
            let spec = host.document["gears"][id]["spec"].as_object_mut().unwrap();
            spec.extend(short.as_object().unwrap().clone());
            spec.insert("teeth".into(), json!(teeth));
        }
        let g1 = with(&short, json!({"type": "helical", "hand": "right", "teeth": 398, "profile_shift_mode": "none"}));
        let e = refused(edit(&mut host, "g1", with(&g1, json!({"face_width": 12}))));
        assert_eq!(e.field, "face_width", "{}", e.reason);
        assert!(e.reason.contains("no longer meshes with gear g2") && e.reason.contains("takes longer to check than a plugin run may"), "{}", e.reason);
        assert!(built_nothing(&host));
    }

    /// Spur g1 and a rack g2 of 10 teeth beside it (along +y from (20, -31.415927), the pinion's
    /// foot 5 p = 31.415927 along it, its middle space under it). The rack may change its tooth
    /// count while its pinion stays over it, its contact on the teeth through one pitch of travel
    /// either way: with 12 teeth (75.40 mm) it does; with 5 (31.42 mm) the foot is the rack's end.
    #[test]
    fn a_rack_may_grow_but_not_leave_its_pinion() {
        let mut host = pair(json!({"root_fillet": false}), json!({"type": "rack", "teeth": 10, "rack_height": 12}));
        edit(&mut host, "g2", with(&rack_g2(), json!({"teeth": 12}))).unwrap();
        host.calls.clear();
        let e = refused(edit(&mut host, "g2", with(&rack_g2(), json!({"teeth": 5}))));
        assert_eq!(e.field, "teeth", "{}", e.reason);
        assert_eq!(
            e.reason,
            "gear g1 would stand past the end of the rack (31.42 mm along it; the rack would be 31.42 mm long): \
             its contact must stay on the teeth through one tooth of travel either way"
        );
        assert!(built_nothing(&host));
        edit(&mut host, "g2", with(&rack_g2(), json!({"rack_height": 15}))).unwrap();
        let e = refused(edit(&mut host, "g2", with(&rack_g2(), json!({"module": 2.5}))));
        assert_eq!(e.field, "module", "{}", e.reason);
        let e = refused(edit(&mut host, "g2", with(&rack_g2(), json!({"form": "helical", "helix_angle": 20, "hand": "left"}))));
        assert_eq!(e.field, "form", "{}", e.reason);
        // the pinion keeps its teeth (the coupling holds its radius)
        let e = refused(edit(&mut host, "g1", json!({"teeth": 21, "root_fillet": false})));
        assert_eq!(e.field, "teeth", "{}", e.reason);
        assert!(e.reason.contains("meshes with g2"), "{}", e.reason);
    }

    /// Where the pinion stands along the rack is read where both now stand: a rack slid 25 mm
    /// (+y, its frame's x) leaves the pinion 31.415927 - 25 = 6.415927 along it, too near the start
    /// for one pitch of travel (the contact reaches 2 / tan 20 = 5.49 either way of the pitch
    /// point), whatever its length; slid 30 mm the other way (foot 61.415927), 11 teeth (69.12 mm)
    /// leave 1.42 mm past the contact's reach after a pitch of travel, 12 hold it.
    #[test]
    fn a_rack_edit_reads_where_the_pinion_now_stands() {
        let slid = |dy: f64| {
            let mut host = pair(json!({"root_fillet": false}), json!({"type": "rack", "teeth": 10, "rack_height": 12}));
            // the slider's travel: the placement's translation moved along the rack's x (+y)
            host.parts[1].transform.as_mut().expect("a mated rack is placed by its transform")[3][1] += dy;
            host
        };
        let mut host = slid(25.0);
        let e = refused(edit(&mut host, "g2", with(&rack_g2(), json!({"teeth": 14}))));
        assert!(e.reason.contains("(6.42 mm along it; the rack would be 87.96 mm long)"), "{}", e.reason);
        let mut host = slid(-30.0);
        let e = refused(edit(&mut host, "g2", with(&rack_g2(), json!({"teeth": 11}))));
        assert!(e.reason.contains("(61.42 mm along it; the rack would be 69.12 mm long)"), "{}", e.reason);
        edit(&mut host, "g2", with(&rack_g2(), json!({"teeth": 12}))).unwrap();
    }

    /// A pinion beside a rack and a pinion in a ring keep at least 1 mm of axial overlap with it,
    /// as with a wheel.
    #[test]
    fn a_ring_or_rack_pair_keeps_1mm_of_overlap() {
        for mate in [json!({"type": "ring", "teeth": 60, "ring_rim": 5, "own_face_width": true, "face_width": 4}), json!({"type": "rack", "teeth": 10, "rack_height": 12, "own_face_width": true, "face_width": 4})] {
            // g2 4 wide, mid-plane to mid-plane: z 3..7
            let mut host = pair(json!({"root_fillet": false}), mate.clone());
            let e = refused(edit(&mut host, "g1", json!({"face_width": 3.5, "root_fillet": false})));
            assert_eq!(e.field, "face_width", "{mate}");
            assert!(e.reason.contains("would overlap gear g2 by only 0.50 mm along the axis (at least 1 mm)"), "{}", e.reason);
            assert!(built_nothing(&host));
            edit(&mut host, "g1", json!({"face_width": 4.5, "root_fillet": false})).unwrap();
        }
        // the ring or rack edited: g1 z 0..10, the ring 2 wide from z 4.. would be 4..4.5
        let mut host = pair(json!({"root_fillet": false}), json!({"type": "ring", "teeth": 60, "ring_rim": 5}));
        let e = refused(edit(&mut host, "g2", with(&ring_g2(), json!({"face_width": 0.5}))));
        assert_eq!(e.field, "face_width", "{}", e.reason);
    }

    /// A herringbone ring keeps its face width while it meshes, as a herringbone wheel does.
    #[test]
    fn a_herringbone_ring_keeps_its_width() {
        let mut host = pair(json!({"type": "herringbone"}), json!({"type": "ring", "teeth": 60, "ring_rim": 5}));
        let ring = json!({"type": "ring", "form": "herringbone", "teeth": 60, "ring_rim": 5});
        let e = refused(edit(&mut host, "g2", with(&ring, json!({"face_width": 12}))));
        assert_eq!(e.field, "face_width", "{}", e.reason);
        assert!(e.reason.contains("meshes with g1, so its face width cannot change"), "{}", e.reason);
        edit(&mut host, "g2", with(&ring, json!({"ring_rim": 8}))).unwrap();
    }

    /// A ring (g2, around g1 at the origin, its centre at (40, 0)) with a second planet g3 at 0
    /// degrees from its centre, (80, 0): g1 grown wider is not warned about its ring (a mate) and
    /// the other planet is clear (80 apart, tips 22 + 22).
    #[test]
    fn a_planet_edited_wider_does_not_warn_about_its_ring() {
        let mut host = pair(json!({"root_fillet": false}), json!({"type": "ring", "teeth": 60, "ring_rim": 5}));
        execute(&mut host, "mate", &json!({"gear_id": "g2", "relation": "meshes", "size_by": "teeth", "teeth": 20, "angle": 0})).unwrap();
        let reply = edit(&mut host, "g1", json!({"face_width": 12, "root_fillet": false})).unwrap();
        assert_eq!(reply["warnings"], json!([]));
    }

    #[test]
    fn a_lost_link_no_longer_locks() {
        let mut host = pair(json!({}), json!({}));
        host.motion_links.clear();
        edit(&mut host, "g1", json!({"teeth": 21})).unwrap();
    }
}
