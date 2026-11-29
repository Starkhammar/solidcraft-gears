//! What an edit (a rebuild through `create` with `gear_id`) may change on a gear that is linked to
//! others, so that a mesh or a shaft made by Mate is never silently broken. An edit moves and
//! re-links nothing: a rebuild keeps the gear's links, joints and partners as they are.

use crate::build::assembly::component_frame_from;
use crate::frame::{dot, Frame};
use crate::host::HostError;
use crate::mate::hub_height;
use crate::store::{kinds, Store};
use gear_math::dims::cyl_dims;
use gear_math::spec::{GearSpec, GearType, SpecError};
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

/// Where each readable gear of `ids` now stands, from a `component.list` reply (an id that is
/// not a readable gear is left out).
pub fn gear_frames(list: &Value, store: &Store, ids: &[String]) -> Result<BTreeMap<String, Frame>, HostError> {
    ids.iter()
        .filter_map(|id| store.gears.get(id).map(|record| (id, record)))
        .map(|(id, record)| component_frame_from(list, id, record).map(|frame| (id.clone(), frame)))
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
/// must keep: the tooth shape both gears of a mesh share.
fn locked_change(old: &GearSpec, new: &GearSpec) -> Option<&'static str> {
    let shift = |s: &GearSpec| cyl_dims(s).x;
    [
        ("type", old.gear_type != new.gear_type),
        ("module", old.module != new.module),
        ("teeth", old.teeth != new.teeth),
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
/// meshes (`gear` or `crossed` links) keeps its tooth shape ([`locked_change`]), and a meshing
/// herringbone or double helical gear its face width (its apex or rows stay matched to the
/// mate's). A face width change must leave at least 1 mm of axial overlap with a parallel mate
/// and the contact with a crossed mate at least 1 mm inside the teeth. A gear on a shaft may not
/// grow into a neighbour on it (neighbours are not moved); a gap that changes is warned. Where a
/// gear stands is read from `frames`; a gear missing there is not checked against.
pub fn check_edit(store: &Store, id: &str, new: &GearSpec, frames: &BTreeMap<String, Frame>) -> Result<Vec<Value>, SpecError> {
    let Some(old) = store.gears.get(id).map(|r| &r.spec) else { return Ok(Vec::new()) };
    let mates = store.mates_of(id);
    let refuse = |field: &'static str, reason: String| Err(SpecError { field, reason });
    let keeps = |field: &'static str| {
        format!(
            "gear {id} meshes with {}, so its {} cannot change; face width, centre features, body style and the other print settings can",
            joined(&mates),
            field.replace('_', " ")
        )
    };
    if !mates.is_empty() {
        if let Some(field) = locked_change(old, new) {
            return refuse(field, keeps(field));
        }
        let paired = matches!(old.gear_type, GearType::Herringbone | GearType::DoubleHelical);
        if paired && old.face_width != new.face_width {
            return refuse("face_width", keeps("face_width"));
        }
    }
    let Some(f) = frames.get(id) else { return Ok(Vec::new()) };
    let width_changed = old.face_width != new.face_width;
    let (old_top, new_top) = (old.face_width + hub_height(old), new.face_width + hub_height(new));
    let mut warnings = Vec::new();
    for link in &store.links {
        let other = if link.a == id { &link.b } else if link.b == id { &link.a } else { continue };
        let (Some(m), Some(mate)) = (frames.get(other), store.gears.get(other)) else { continue };
        let towards = |m: &Frame| dot(std::array::from_fn(|i| m.origin[i] - f.origin[i]), f.z);
        match link.kind.as_str() {
            kinds::GEAR if width_changed => {
                let s = towards(m);
                let shared = overlap((0.0, new.face_width), (s, s + mate.spec.face_width));
                if shared < 1.0 {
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
            kinds::SHAFT if old_top != new_top => {
                let s = towards(m);
                let theirs = (s, s + mate.spec.face_width + hub_height(&mate.spec));
                let (before, after) = (overlap((0.0, old_top), theirs), overlap((0.0, new_top), theirs));
                if after > 1e-6 {
                    let field = if new.face_width > old.face_width { "face_width" } else { "hub_height" };
                    return refuse(field, format!("gear {id} would run into gear {other} on the same shaft"));
                }
                if (after - before).abs() > 1e-9 {
                    let message = format!("the gap to gear {other} on the same shaft is now {:.2} mm", -after);
                    warnings.push(json!({"code": "shaft_gap", "message": message}));
                }
            }
            _ => {}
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

    #[test]
    fn a_lost_link_no_longer_locks() {
        let mut host = pair(json!({}), json!({}));
        host.motion_links.clear();
        edit(&mut host, "g1", json!({"teeth": 21})).unwrap();
    }
}
