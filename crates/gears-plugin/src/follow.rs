//! An edit that changes the teeth (or the effective profile shift) of a gear that meshes moves
//! the train to fit, so that it is still a working train afterwards (Rule I).
//!
//! Each meshing link has a direction: `a` is the gear that was picked in Mate (the parent), `b`
//! the partner Mate built. The gears that turn on one axis joint (a gear and those stacked on its
//! shaft, locked to it) move as one: a *node*, named by that joint. When gear X changes:
//!
//! - the parent of X stays; X's node moves along the present line of centres (or, on a rack, at
//!   right angles to it) to the new centre distance (pitch line distance) and is turned to mesh;
//! - each child of X moves along its present line of centres from X's new place to the new
//!   distance and is turned to mesh with X;
//! - every node further down moves by its parent node's translation and turns as its link would
//!   drive it from its parent's turn (the ratio of the link), so every pair below keeps its mesh;
//! - nothing else moves.
//!
//! A node is moved by editing its joint where it meets the design's origin (`joint.edit` of side
//! `a`: the point, and for a revolute joint the `angle`), which moves the placement and every gear
//! locked to it, keeps the joint's value and its motion links (docs/reference/commands.md, "Moving
//! a built gear"). The links of X are then made again at the new ratio, at the pose the gears are
//! in (`joint.gear` / `joint.rack_pinion` with `link`). One host call per node moved, one to read
//! the joints, one per link of X.

use crate::bounds::shapes_overlap;
use crate::frame::{cross, dot, reference_frame, rotation_in, Frame};
use crate::entries::EntryError;
use crate::host::{Host, HostError};
use crate::store::{kinds, Joints, Link, Store};
use gear_math::dims::cyl_dims;
use gear_math::internal::{internal_geometry, internal_phase, pinion_phase_in_ring};
use gear_math::mesh::parallel_geometry;
use gear_math::phase::{external_phase, mid_twist};
use gear_math::rack::{rack_pitch, rack_shear};
use gear_math::rack_pair::{pinion_on_rack_phase, rack_geometry, rack_shift, wrap_half};
use gear_math::spec::{GearSpec, GearType, SpecError};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::PI;

/// The most SolidCraft calls one edit may spend on following: one per axis joint moved or turned,
/// and one per link of the edited gear made again (one more reads the joints). The rest of the
/// edit's calls (reading the design, the rebuild of the busiest gear the dialog makes with its
/// component renamed, removing a manual page, the save) are about 60, so the worst shape (a star of
/// partners round a busy gear, each moved and relinked, or a long chain) stays under the 200 calls
/// the project keeps as its margin below the 256 a plugin run may make
/// (`the_worst_shapes_stay_within_the_host_call_margin`).
pub const MAX_FOLLOW_CALLS: usize = 130;

/// The host calls the project allows one run, below the manifest's 256.
#[cfg(test)]
const HOST_CALL_MARGIN: usize = 200;

/// How one axis joint (a rack's slider) is moved: by `translation` (world, mm; a rack's slide
/// along its length included) and, for a revolute joint, turned by `turn` (radians, counter-
/// clockwise about its axis; a rack's `turn` is its slide along its length, mm, already in
/// `translation`). `gears` are the gears that turn on it.
#[derive(Clone, Debug, PartialEq)]
pub struct JointMove {
    pub joint: String,
    pub translation: [f64; 3],
    pub turn: f64,
    pub slider: bool,
    pub gears: Vec<String>,
}

/// What an edit of a meshing gear's teeth moves: the joints, the gear's own meshing links (made
/// again at the new ratio), and where every gear stands afterwards.
#[derive(Clone, Debug, PartialEq)]
pub struct Follow {
    pub moves: Vec<JointMove>,
    pub links: Vec<Link>,
    /// Every gear of `frames` where it stands after the edit (the moved ones changed).
    pub after: BTreeMap<String, Frame>,
    /// The field a refusal of the follow names (`teeth`, `profile_shift` or `profile_shift_mode`).
    pub field: &'static str,
}

fn refuse(field: &'static str, reason: String) -> SpecError {
    SpecError { field, reason }
}

/// The profile shift a gear is built with (an automatic one resolved).
fn shift(s: &GearSpec) -> f64 {
    cyl_dims(s).x
}

/// Whether an edit from `old` to `new` changes what sets a meshing gear's centre distance: its
/// tooth count or its effective profile shift (a rack's tooth count is its length, which does not).
pub fn moves_partners(old: &GearSpec, new: &GearSpec) -> bool {
    old.gear_type != GearType::Rack && (old.teeth != new.teeth || (shift(old) - shift(new)).abs() > 1e-9)
}

/// The node gear `g` turns on: its axis joint (shared by the gears of a shaft), or, for a gear
/// whose lock is lost, one of its own that cannot be moved.
fn node_of(store: &Store, g: &str) -> String {
    if store.lost_locks.contains(g) {
        return format!("#{g}");
    }
    match store.gears.get(g) {
        Some(r) => r.joint.clone(),
        None => store.unreadable.get(g).and_then(|u| u.raw["joint"].as_str()).map_or_else(|| format!("#{g}"), String::from),
    }
}

/// `v` with its part along `z` removed.
fn square(v: [f64; 3], z: [f64; 3]) -> [f64; 3] {
    let d = dot(v, z);
    std::array::from_fn(|i| v[i] - d * z[i])
}

fn length(v: [f64; 3]) -> f64 {
    dot(v, v).sqrt()
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|i| a[i] - b[i])
}

fn add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|i| a[i] + b[i])
}

fn scaled(v: [f64; 3], s: f64) -> [f64; 3] {
    v.map(|c| c * s)
}

/// The twist of `spec`'s section `h` above its lower face, relative to the lower face: linear in
/// a helical gear (ring or rack form too); a herringbone or double helical gear's mid-plane twist,
/// since such a pair keeps its mid-planes together (its face width is locked while it meshes and a
/// follow moves no gear along its axis).
fn twist_at(spec: &GearSpec, h: f64) -> f64 {
    if spec.gear_type == GearType::Rack {
        return 0.0;
    }
    match spec.family() {
        GearType::Helical => cyl_dims(spec).twist_rad * h / spec.face_width,
        GearType::Herringbone | GearType::DoubleHelical => mid_twist(spec),
        _ => 0.0,
    }
}

/// The two ends of a meshing link as the follow reads them.
struct End<'a> {
    spec: &'a GearSpec,
    /// Where it stands (the parent: after the edit; the child: moved, not yet turned).
    frame: Frame,
    /// The frame it was built in (only its x matters: the reference direction).
    built: Frame,
}

/// The distance a link of `kind` keeps between parent `a` and child `b` (the centre distance, or
/// the pitch line distance of a rack pair).
fn distance(kind: &str, a: &GearSpec, b: &GearSpec) -> f64 {
    match kind {
        kinds::GEAR => parallel_geometry(a, b).centre_distance,
        kinds::INTERNAL => {
            let (pinion, ring) = if a.gear_type == GearType::Ring { (b, a) } else { (a, b) };
            internal_geometry(pinion, ring).centre_distance
        }
        kinds::RACK => {
            let (pinion, rack) = if a.gear_type == GearType::Rack { (b, a) } else { (a, b) };
            rack_geometry(pinion, rack).pitch_line_distance
        }
        _ => f64::NAN,
    }
}

/// How far child `b` now stands from parent `a` on a link of `kind`, and the direction it moves
/// in when that distance grows: from the parent's axis to the child's, square to the parent's
/// axis (a rack pair: at right angles to the rack, away from the other).
fn now_apart(kind: &str, a: &End, b: &End) -> ([f64; 3], f64) {
    if kind == kinds::RACK {
        let (pinion, rack, rack_is_parent) =
            if a.spec.gear_type == GearType::Rack { (&b.frame, &a.frame, true) } else { (&a.frame, &b.frame, false) };
        let now = dot(sub(pinion.origin, rack.origin), rack.y);
        let away = if rack_is_parent { rack.y } else { rack.y.map(|c| -c) };
        return (away, now);
    }
    let apart = square(sub(b.frame.origin, a.frame.origin), a.frame.z);
    let now = length(apart);
    (scaled(apart, 1.0 / now), now)
}

/// The turn (radians, counter-clockwise about its axis) child `b` of a link of `kind` needs to
/// mesh with parent `a` where both now stand; for a rack child, the slide (mm along its x)
/// instead. The phase is worked out as Mate works it out for a new partner, at the parent's
/// mid-plane (a rack's mid-width), each gear's section there taken at its own height, in the
/// parent's reference; the result is the least turn (within half a pitch either way).
fn rephase(kind: &str, a: &End, b: &End) -> f64 {
    let reference = reference_frame(&a.built, &a.frame);
    let z = a.frame.z;
    let rot_a = rotation_in(&reference, &a.frame);
    let in_reference = |v: [f64; 3]| dot(v, reference.y).atan2(dot(v, reference.x));
    // the height of the parent's mid-plane above the child's lower face
    let mid = add(a.frame.origin, scaled(z, a.spec.face_width / 2.0));
    let h_b = dot(sub(mid, b.frame.origin), z);
    let own = mid_twist(b.spec) - twist_at(b.spec, h_b);
    let turn = |phase: f64| wrap_half(phase + own - rotation_in(&reference, &b.frame), 2.0 * PI / b.spec.teeth as f64);
    let theta = in_reference(sub(b.frame.origin, a.frame.origin));
    match (kind, &a.spec.gear_type, &b.spec.gear_type) {
        (kinds::GEAR, _, _) => turn(external_phase(a.spec, b.spec, rot_a, theta)),
        (kinds::INTERNAL, GearType::Ring, _) => turn(pinion_phase_in_ring(a.spec, b.spec, rot_a, theta)),
        (kinds::INTERNAL, _, _) => turn(internal_phase(a.spec, b.spec, rot_a, theta)),
        (kinds::RACK, GearType::Rack, _) => {
            // a pinion over the rack: the space nearest its foot, at the rack's mid-width
            let foot = dot(sub(b.frame.origin, a.frame.origin), a.frame.x);
            let n = a.frame.y.map(|c| -c);
            let mid = add(a.frame.origin, scaled(z, a.spec.face_width / 2.0));
            let own = mid_twist(b.spec) - twist_at(b.spec, dot(sub(mid, b.frame.origin), z));
            let phase = pinion_on_rack_phase(a.spec, b.spec, foot, in_reference(n));
            wrap_half(phase + own - rotation_in(&reference, &b.frame), 2.0 * PI / b.spec.teeth as f64)
        }
        _ => {
            // a rack beside the pinion: its space k* (at the height of the pinion's mid-plane)
            // where Mate would put it, `rack_shift` along d from the pitch point
            let rack = b.spec;
            let n = b.frame.y.map(|c| -c);
            let d = cross(z, n);
            let k = (rack.teeth / 2) as f64;
            let h_rack = dot(sub(mid, b.frame.origin), z);
            let space = k * rack_pitch(rack) + rack_shear(rack) * h_rack / rack.face_width;
            let wanted = rack_shift(a.spec, rot_a, in_reference(n)) - space;
            let now = dot(sub(b.frame.origin, a.frame.origin), d);
            wrap_half(wanted - now, rack_pitch(rack)) * dot(d, b.frame.x)
        }
    }
}

/// How a link of `kind` drives child `b` when parent `a` turns by `turn` (a rack parent: slides
/// by it, mm): the link's own ratio, so a pair that meshed meshes still.
fn driven(kind: &str, a: &GearSpec, b: &GearSpec, turn: f64) -> f64 {
    let (za, zb) = (a.teeth as f64, b.teeth as f64);
    match kind {
        kinds::INTERNAL => za / zb * turn,
        kinds::RACK if a.gear_type == GearType::Rack => turn / cyl_dims(b).pitch_r,
        kinds::RACK => cyl_dims(a).pitch_r * turn,
        // gear, crossed
        _ => -za / zb * turn,
    }
}

/// What gear `id`'s edit to `new` moves, or None when nothing moves (its teeth and shift stay, it
/// is a rack, or it meshes with nothing). `frames` are where the gears now stand. Refused: a
/// loop (a node reachable from the edited gear's by two paths, or one meshed from two parents), a
/// gear that must move but cannot (its lock is lost, its saved data cannot be read, its placement
/// cannot be found, or its link is of a kind this version does not know), and more joints to move
/// than [`MAX_FOLLOW_CALLS`] joints to move and links to make again.
pub fn plan(store: &Store, id: &str, new: &GearSpec, frames: &BTreeMap<String, Frame>) -> Result<Option<Follow>, SpecError> {
    let Some(old) = store.gears.get(id).map(|r| &r.spec) else { return Ok(None) };
    let meshing = |l: &&Link| l.kind != kinds::SHAFT;
    let own: Vec<Link> = store.links.iter().filter(meshing).filter(|l| l.a == id || l.b == id).cloned().collect();
    if !moves_partners(old, new) || own.is_empty() {
        return Ok(None);
    }
    let node = |g: &str| node_of(store, g);
    let parents = |n: &str| -> Vec<&Link> { store.links.iter().filter(meshing).filter(|l| node(&l.b) == n).collect() };
    let children = |n: &str| -> Vec<&Link> { store.links.iter().filter(meshing).filter(|l| node(&l.a) == n).collect() };
    // the gears that turn on node `n`, readable or not, sorted
    let gears_on = |n: &str| -> Vec<String> {
        let mut gears: Vec<String> = store.gears.keys().chain(store.unreadable.keys()).filter(|g| node(g) == n).cloned().collect();
        gears.sort();
        gears
    };
    // a refusal names the field that changed
    let field = match (old.teeth != new.teeth, &new.shift) {
        (true, _) => "teeth",
        (false, gear_math::spec::ShiftMode::Manual(_)) => "profile_shift",
        (false, _) => "profile_shift_mode",
    };
    let looped = |g: &str| {
        refuse(
            field,
            format!(
                "the gears meshing on from gear {id} lead back to gear {g} (a loop of meshing gears), so they cannot move to fit a change of gear {id}'s teeth: \
                 delete one gear of the loop first"
            ),
        )
    };

    // the edited gear's node and every node below it, each reached once from its one parent
    let two_parents = |n: &str, links: &[&Link]| {
        let gears = gears_on(n);
        refuse(
            field,
            format!(
                "gear {} is driven from two gears, {} and {}, so two chains of meshing gears reach it (a loop) and it cannot move to fit a change \
                 of gear {id}'s teeth: delete one of them first",
                gears.join(" and "),
                links[0].a,
                links[1].a
            ),
        )
    };
    let start = node(id);
    let up = parents(&start);
    if up.len() > 1 {
        return Err(two_parents(&start, &up));
    }
    let mut order = vec![start.clone()];
    let mut seen: BTreeSet<String> = BTreeSet::from([start.clone()]);
    let mut i = 0;
    while i < order.len() {
        for link in children(&order[i]) {
            let child = node(&link.b);
            if !seen.insert(child.clone()) {
                return Err(looped(&link.b));
            }
            let up = parents(&child);
            if up.len() > 1 {
                return Err(two_parents(&child, &up));
            }
            order.push(child);
        }
        i += 1;
    }
    if let Some(link) = up.first().filter(|l| seen.contains(&node(&l.a))) {
        return Err(looped(&link.a));
    }

    // what every gear that may move needs: a readable spec, a place and a joint that can move
    let cannot = |g: &str, why: String| refuse(field, format!("gear {g} would have to move to fit this change of gear {id}, but {why}"));
    let end = |g: &str| -> Result<(&GearSpec, Frame), SpecError> {
        let Some(record) = store.gears.get(g) else { return Err(cannot(g, "its saved data cannot be read".into())) };
        let Some(frame) = frames.get(g) else { return Err(cannot(g, "its placement cannot be found".into())) };
        Ok((&record.spec, *frame))
    };
    let spec_of = |g: &str| -> &GearSpec { if g == id { new } else { &store.gears[g].spec } };
    let built = |g: &str| {
        let p = &store.gears[g].placement;
        Frame::new(p.origin, p.axis)
    };

    // each node's translation and turn (a rack's: its slide along its x), top down
    let mut state: BTreeMap<String, ([f64; 3], f64)> = BTreeMap::new();
    let frame_after = |state: &BTreeMap<String, ([f64; 3], f64)>, g: &str| -> Frame {
        let f = frames[g];
        let (t, turn) = state[&node(g)];
        if spec_of(g).gear_type == GearType::Rack {
            f.moved(add(t, scaled(f.x, turn)))
        } else {
            f.moved(t).turned(turn)
        }
    };
    for n in &order {
        let link = if *n == start { up.first().copied().filter(|l| l.b == id) } else { parents(n).first().copied() };
        let entry = match link {
            None => ([0.0; 3], 0.0),
            Some(link) => {
                if ![kinds::GEAR, kinds::INTERNAL, kinds::RACK, kinds::CROSSED].contains(&link.kind.as_str()) {
                    return Err(cannot(&link.b, format!("its link to gear {} is of a kind this version does not know", link.a)));
                }
                let (a_spec, a_frame) = end(&link.a)?;
                let (b_spec, b_frame) = end(&link.b)?;
                let (a_spec, b_spec) = (if link.a == id { new } else { a_spec }, if link.b == id { new } else { b_spec });
                let parent_node = node(&link.a);
                let (t_parent, turn_parent) = state.get(&parent_node).copied().unwrap_or(([0.0; 3], 0.0));
                if link.a == id || link.b == id {
                    // a link of the edited gear: the child moves to the new distance and is turned to mesh
                    if link.kind == kinds::CROSSED {
                        return Err(cannot(&link.b, format!("it meshes with gear {} on a crossed axis", link.a)));
                    }
                    let a = End { spec: a_spec, frame: if link.a == id { frame_after(&state, &link.a) } else { a_frame }, built: built(&link.a) };
                    // the child as its parent's move carries it, then on to the new distance
                    let carried = End { spec: b_spec, frame: b_frame.moved(t_parent), built: built(&link.b) };
                    let (away, now) = now_apart(&link.kind, &a, &carried);
                    let wanted = distance(&link.kind, a_spec, b_spec);
                    let t = add(t_parent, scaled(away, wanted - now));
                    let moved = End { spec: b_spec, frame: b_frame.moved(t), built: built(&link.b) };
                    (t, rephase(&link.kind, &a, &moved))
                } else {
                    // below: moved with its parent, driven by its link as it would turn it
                    (t_parent, driven(&link.kind, a_spec, b_spec, turn_parent))
                }
            }
        };
        state.insert(n.clone(), entry);
    }

    let mut moves = Vec::new();
    for n in &order {
        let (t, turn) = state[n];
        if length(t) < 1e-12 && turn.abs() < 1e-12 {
            continue;
        }
        let gears = gears_on(n);
        if let Some(g) = gears.iter().find(|g| store.lost_locks.contains(*g) || n.starts_with('#')) {
            return Err(cannot(g, "it has lost its lock to its shaft".into()));
        }
        // a rack's slide is a move along its length (a rack is on no shaft: alone on its slider)
        let rack = gears.iter().find(|g| store.gears.get(*g).is_some_and(|r| r.spec.gear_type == GearType::Rack));
        let slider = rack.is_some();
        let translation = match rack {
            Some(rack) => add(t, scaled(end(rack)?.1.x, turn)),
            None => t,
        };
        moves.push(JointMove { joint: n.clone(), translation, turn, slider, gears });
    }
    if moves.len() + own.len() > MAX_FOLLOW_CALLS {
        let axes = if moves.len() == 1 { "1 gear's axis".to_string() } else { format!("{} gears' axes", moves.len()) };
        let links = if own.len() == 1 { "1 link".to_string() } else { format!("{} links", own.len()) };
        let reason = format!(
            "this change of gear {id} would move or turn {axes} and make its {links} again, more than the {MAX_FOLLOW_CALLS} \
             one edit may (each is a SolidCraft call): delete some of the gears beyond it (they can be mated again), or leave its teeth as they were"
        );
        return Err(refuse(field, reason));
    }
    let mut after = frames.clone();
    for m in &moves {
        for g in &m.gears {
            if frames.contains_key(g) {
                after.insert(g.clone(), frame_after(&state, g));
            }
        }
    }
    Ok(Some(Follow { moves, links: own, after, field }))
}

impl Follow {
    /// The gears that move (their place changes; a turn alone does not count), sorted.
    pub fn moved(&self, before: &BTreeMap<String, Frame>) -> Vec<String> {
        let mut moved: Vec<String> = self
            .after
            .iter()
            .filter(|(g, f)| before.get(*g).is_some_and(|b| length(sub(f.origin, b.origin)) > 1e-9))
            .map(|(g, _)| g.clone())
            .collect();
        moved.sort();
        moved
    }

    /// An `overlaps_gear` warning for each moved gear other than `id` (whose own warnings the
    /// edit rules give) that now reaches into a gear it does not mesh with and is not on its shaft,
    /// and did not before; each pair once.
    pub fn overlap_warnings(&self, store: &Store, id: &str, before: &BTreeMap<String, Frame>) -> Vec<Value> {
        let moved = self.moved(before);
        let mut warnings = Vec::new();
        for m in moved.iter().filter(|m| m.as_str() != id) {
            let mates = store.mates_of(m);
            let members = store.shaft_members(m);
            for (other, record) in &store.gears {
                if other == m || other == id || mates.contains(other) || members.contains(other) || (moved.contains(other) && other < m) {
                    continue;
                }
                let (Some(a0), Some(a1), Some(o0), Some(o1)) = (before.get(m), self.after.get(m), before.get(other), self.after.get(other)) else {
                    continue;
                };
                let spec = &store.gears[m].spec;
                if shapes_overlap(a1, spec, o1, &record.spec) && !shapes_overlap(a0, spec, o0, &record.spec) {
                    warnings.push(json!({"code": "overlaps_gear", "message": format!("gear {m} now overlaps gear {other}")}));
                }
            }
        }
        warnings
    }

    /// The SolidCraft calls that make the move, worked out before any is made: every joint read
    /// once (`joint.inspect`) and checked, then a `joint.edit` of side `a` per joint (the point
    /// where it meets the design's origin, and a revolute joint's angle), then each link of gear
    /// `id` made again at its new ratio where the gears will stand (`joint.gear` or
    /// `joint.rack_pinion` with the link's index in `joints`). `new` is gear `id`'s new spec. A
    /// joint not held at a point of the design's origin as Gears made it (changed by hand), or a
    /// link SolidCraft does not hold, is refused here, so that nothing has moved.
    pub fn prepare(&self, host: &mut dyn Host, store: &Store, joints: &Joints, id: &str, new: &GearSpec) -> Result<Vec<(&'static str, Value)>, EntryError> {
        let refuse = |reason: String| EntryError::Invalid(SpecError { field: self.field, reason });
        let mut calls = Vec::new();
        if !self.moves.is_empty() {
            let inspect = host.run("joint.inspect", json!({}))?;
            let listed = inspect["joints"].as_array().cloned().unwrap_or_default();
            for m in &self.moves {
                let joint = listed.iter().find(|j| j["name"] == m.joint.as_str());
                let side = joint.map(|j| &j["a"]);
                let snap = side.map(|a| &a["snap"]).filter(|s| s["type"] == "frame" || s["type"] == "point");
                // `joint.as_built` keeps the placement's pose as a frame (origin, x, z); a point
                // takes its x from z
                let read = |key: &str| -> Option<[f64; 3]> { snap.and_then(|s| serde_json::from_value(s[key].clone()).ok()) };
                let point = read("origin").or_else(|| read("point"));
                let at_origin = side.is_some_and(|a| a["occurrence"] == 0);
                let (Some(point), Some(axis), true) = (point, read("z"), at_origin) else {
                    let gears = m.gears.join(" and ");
                    return Err(refuse(format!(
                        "gear {gears} would have to move to fit this change of gear {id}, but its joint {} is not held at a point of the design's origin \
                         as Gears made it (it was changed by hand): put the joint back, or delete gear {gears}'s component and mate again, \
                         or leave gear {id}'s teeth as they were",
                        m.joint
                    )));
                };
                let mut at = json!({"occurrence": 0, "point": add(point, m.translation), "z": axis});
                if let Some(x) = read("x") {
                    at["x"] = json!(x);
                }
                let mut params = json!({"joint": m.joint, "a": at, "quiet": true});
                if !m.slider {
                    let angle = joint.and_then(|j| j["angle"].as_f64()).unwrap_or(0.0);
                    params["angle"] = json!(angle + m.turn.to_degrees());
                }
                calls.push(("joint.edit", params));
            }
        }
        for link in &self.links {
            let spec = |g: &str| if g == id { new } else { &store.gears[g].spec };
            let (a, b) = (&store.gears[&link.a].joint, &store.gears[&link.b].joint);
            let (ia, ib) = (joints.ids.get(a), joints.ids.get(b));
            let found = joints.links.iter().position(|(x, y, _)| (Some(x), Some(y)) == (ia, ib) || (Some(x), Some(y)) == (ib, ia));
            let Some(index) = found else {
                return Err(refuse(format!("the link of gear {} and gear {} is not among the design's joints, so it cannot take the new ratio", link.a, link.b)));
            };
            // SolidCraft's link keeps its own order of the two joints
            let swapped = (Some(&joints.links[index].0), Some(&joints.links[index].1)) == (ib, ia);
            let ((ja, ga), (jb, gb)) = if swapped { ((b, &link.b), (a, &link.a)) } else { ((a, &link.a), (b, &link.b)) };
            if link.kind == kinds::RACK {
                let pinion = if spec(ga).gear_type == GearType::Rack { spec(gb) } else { spec(ga) };
                calls.push(("joint.rack_pinion", json!({"a": ja, "b": jb, "radius": cyl_dims(pinion).pitch_r, "link": index})));
            } else {
                let mut params = json!({"a": ja, "b": jb, "ra": spec(ga).teeth, "rb": spec(gb).teeth, "link": index});
                if link.kind == kinds::INTERNAL {
                    params["internal"] = json!(true);
                }
                calls.push(("joint.gear", params));
            }
        }
        Ok(calls)
    }
}

/// Makes the calls [`Follow::prepare`] worked out, in order.
pub fn apply(host: &mut dyn Host, calls: Vec<(&'static str, Value)>) -> Result<(), HostError> {
    for (command, params) in calls {
        host.run(command, params)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit_rules::gear_frames;
    use crate::entries::{execute, EntryError};
    use crate::host::FakeHost;
    use gear_math::mesh_check::{external_mesh_gap, internal_mesh_gap, MESH_SAMPLES};

    /// The owner's train: g1 spur m2 z20 at the origin, g2 z20 mated to it (at x 40), g3 z38
    /// mated to g2 (at x 98), each with the dialog's defaults.
    fn owner_train() -> FakeHost {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        execute(&mut host, "mate", &json!({"gear_id": "g1", "size_by": "teeth", "teeth": 20})).unwrap();
        execute(&mut host, "mate", &json!({"gear_id": "g2", "size_by": "teeth", "teeth": 38})).unwrap();
        host.calls.clear();
        host
    }

    fn edit(host: &mut FakeHost, id: &str, params: Value) -> Result<Value, EntryError> {
        let mut p = params;
        p["gear_id"] = json!(id);
        execute(host, "create", &p)
    }

    /// Where each gear stands, and the store.
    fn read(host: &mut FakeHost) -> (Store, BTreeMap<String, Frame>) {
        let store = Store::load(host).unwrap();
        let list = host.run("component.list", json!({})).unwrap();
        let ids: Vec<String> = store.gears.keys().cloned().collect();
        let frames = gear_frames(&list, &store, &ids);
        (store, frames)
    }

    fn near(a: [f64; 3], b: [f64; 3]) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-9)
    }

    /// The 2D check of a rack pair where its gears stand: the rack's middle space at its mid-width,
    /// along d from the pinion's pitch point.
    fn rack_gap(pinion: (&GearSpec, Frame, Frame), rack: (&GearSpec, Frame)) -> gear_math::mesh_check::MeshGap {
        let (p, fp, built) = pinion;
        let (r, fr) = rack;
        let reference = reference_frame(&built, &fp);
        let n = fr.y.map(|c| -c);
        let d = cross(fp.z, n);
        let space = add(fr.point([gear_math::rack::rack_space_x(r, r.teeth / 2), 0.0, 0.0]), scaled(fr.z, r.face_width / 2.0));
        let shift = dot(sub(space, fp.origin), d);
        let pld = dot(sub(fp.origin, fr.origin), fr.y);
        assert!((pld - rack_geometry(p, r).pitch_line_distance).abs() < 1e-9, "{pld}");
        let theta = dot(n, reference.y).atan2(dot(n, reference.x));
        gear_math::mesh_check::rack_mesh_gap(p, r, rotation_in(&reference, &fp), theta, shift, MESH_SAMPLES)
    }

    /// Every meshing link of the design checked in 2D where its gears now stand, read from the
    /// placements alone (not from how the follow worked the phases out): the distance, and no
    /// overlap through one pitch with a gap left (the mid-planes coincide in these designs).
    fn meshes(host: &mut FakeHost) {
        let (store, frames) = read(host);
        for link in &store.links {
            let (a, b) = (&store.gears[&link.a], &store.gears[&link.b]);
            let (fa, fb) = (frames[&link.a], frames[&link.b]);
            let built = |r: &crate::store::GearRecord| Frame::new(r.placement.origin, r.placement.axis);
            let reference = reference_frame(&built(a), &fa);
            let apart = sub(fb.origin, fa.origin);
            let theta = dot(apart, reference.y).atan2(dot(apart, reference.x));
            let (ra, rb) = (rotation_in(&reference, &fa), rotation_in(&reference, &fb));
            let distance = length(square(apart, fa.z));
            let gap = match (link.kind.as_str(), &a.spec.gear_type, &b.spec.gear_type) {
                (kinds::GEAR, _, _) => {
                    assert!((distance - parallel_geometry(&a.spec, &b.spec).centre_distance).abs() < 1e-9, "{link:?}");
                    external_mesh_gap(&a.spec, &b.spec, distance, ra, rb, theta, MESH_SAMPLES)
                }
                (kinds::INTERNAL, GearType::Ring, _) => {
                    assert!((distance - internal_geometry(&b.spec, &a.spec).centre_distance).abs() < 1e-9, "{link:?}");
                    internal_mesh_gap(&b.spec, &a.spec, distance, rb, ra, theta + PI, MESH_SAMPLES)
                }
                (kinds::INTERNAL, _, _) => {
                    assert!((distance - internal_geometry(&a.spec, &b.spec).centre_distance).abs() < 1e-9, "{link:?}");
                    internal_mesh_gap(&a.spec, &b.spec, distance, ra, rb, theta, MESH_SAMPLES)
                }
                (kinds::RACK, GearType::Rack, _) => rack_gap((&b.spec, fb, built(b)), (&a.spec, fa)),
                (kinds::RACK, _, _) => rack_gap((&a.spec, fa, built(a)), (&b.spec, fb)),
                _ => continue,
            };
            assert!(!gap.overlap && gap.min_gap > 0.0, "{link:?}: {gap:?}");
        }
    }

    /// The ratio SolidCraft's link between gears `a` and `b` holds (b's turn per a's).
    fn link_ratio(host: &mut FakeHost, a: &str, b: &str) -> f64 {
        let (store, _) = read(host);
        let joints = crate::store::read_joints(host).unwrap();
        let (ia, ib) = (joints.ids[&store.gears[a].joint], joints.ids[&store.gears[b].joint]);
        let i = joints.links.iter().position(|(x, y, _)| (*x, *y) == (ia, ib)).unwrap();
        joints.ratios[i].unwrap()
    }

    #[test]
    fn the_owner_train_meshes_as_mated() {
        let mut host = owner_train();
        let (_, frames) = read(&mut host);
        assert!(near(frames["g2"].origin, [40.0, 0.0, 0.0]) && near(frames["g3"].origin, [98.0, 0.0, 0.0]));
        meshes(&mut host);
    }

    /// The last gear changes: its parent stays, it moves along the line of centres to the new
    /// distance, 40 + (20 + 30) = 90, and meshes; its link takes the new ratio.
    #[test]
    fn the_last_gear_moves_to_its_parent() {
        let mut host = owner_train();
        let reply = edit(&mut host, "g3", json!({"teeth": 30})).unwrap();
        assert_eq!(reply["moved"], json!([{"gear": "g3", "origin_now": [90.0, 0.0, 0.0]}]), "{reply}");
        assert_eq!(reply["links"], json!([{"a": "g2", "b": "g3", "kind": "gear", "ratio": 1.5, "centre_distance": 50.0}]));
        let (_, frames) = read(&mut host);
        assert!(near(frames["g1"].origin, [0.0; 3]) && near(frames["g2"].origin, [40.0, 0.0, 0.0]));
        meshes(&mut host);
        assert!((link_ratio(&mut host, "g2", "g3") + 20.0 / 30.0).abs() < 1e-12);
        assert!((link_ratio(&mut host, "g1", "g2") + 1.0).abs() < 1e-12);
        // its saved spec has the new teeth and the place it was built at (its geometry's origin in its component)
        let listed = execute(&mut host, "list", &json!({})).unwrap();
        let g3 = listed["gears"].as_array().unwrap().iter().find(|g| g["gear"] == "g3").unwrap().clone();
        assert_eq!((g3["spec"]["teeth"].clone(), g3["spec"]["pos_x"].clone(), g3["origin_now"].clone()), (json!(30), json!(98.0), json!([90.0, 0.0, 0.0])));
    }

    /// The middle gear changes: g1 stays, g2 moves to 20 + 30 = 50 from it, g3 moves with g2 and on
    /// to the new distance 30 + 38 = 68 from it: 118.
    #[test]
    fn the_middle_gear_moves_and_carries_its_child() {
        let mut host = owner_train();
        let reply = edit(&mut host, "g2", json!({"teeth": 30})).unwrap();
        assert_eq!(reply["moved"], json!([{"gear": "g2", "origin_now": [50.0, 0.0, 0.0]}, {"gear": "g3", "origin_now": [118.0, 0.0, 0.0]}]));
        // one joint read, one edit per joint moved, one per link made again
        let calls: Vec<&str> = host.calls.iter().map(|(c, _)| c.as_str()).filter(|c| c.starts_with("joint.")).collect();
        assert_eq!(calls, ["joint.list", "joint.inspect", "joint.edit", "joint.edit", "joint.gear", "joint.gear"]);
        meshes(&mut host);
        assert!((link_ratio(&mut host, "g1", "g2") + 20.0 / 30.0).abs() < 1e-12);
        assert!((link_ratio(&mut host, "g2", "g3") + 30.0 / 38.0).abs() < 1e-12);
    }

    /// The first gear changes to 12 teeth with Auto shift: it stays (it has no parent), g2 moves to
    /// the working centre distance of the shifted pair, g3 with it by the same move.
    #[test]
    fn the_first_gear_takes_its_auto_shift_and_its_children_follow() {
        let mut host = owner_train();
        let reply = edit(&mut host, "g1", json!({"teeth": 12})).unwrap();
        let mut probe = GearSpec { teeth: 12, shift: gear_math::spec::ShiftMode::Auto, ..GearSpec::default() };
        let a_w = parallel_geometry(&probe, &GearSpec::default()).centre_distance;
        probe.shift = gear_math::spec::ShiftMode::None;
        assert!(a_w > parallel_geometry(&probe, &GearSpec::default()).centre_distance + 0.5, "{a_w}");
        assert_eq!(reply["moved"], json!([{"gear": "g2", "origin_now": [a_w, 0.0, 0.0]}, {"gear": "g3", "origin_now": [a_w + 58.0, 0.0, 0.0]}]));
        meshes(&mut host);
    }

    /// A train whose first gear stood turned when it was mated: every phase is read in the
    /// parent's reference, so the pairs mesh after the edit too.
    #[test]
    fn a_turned_train_meshes_after_the_edit() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        let (s, c) = 7f64.to_radians().sin_cos();
        host.parts[0].transform = Some([[c, s, 0.0, 0.0], [-s, c, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]);
        execute(&mut host, "mate", &json!({"gear_id": "g1", "size_by": "teeth", "teeth": 17, "angle": 35})).unwrap();
        execute(&mut host, "mate", &json!({"gear_id": "g2", "size_by": "teeth", "teeth": 29, "angle": -50})).unwrap();
        execute(&mut host, "mate", &json!({"gear_id": "g2", "size_by": "teeth", "teeth": 23, "angle": 120})).unwrap();
        meshes(&mut host);
        edit(&mut host, "g2", json!({"teeth": 25})).unwrap();
        meshes(&mut host);
        edit(&mut host, "g3", json!({"teeth": 19})).unwrap();
        meshes(&mut host);
        edit(&mut host, "g1", json!({"teeth": 31})).unwrap();
        meshes(&mut host);
    }

    /// A compound train: g2 meshes g1, g3 is on g2's shaft, g4 meshes g3. A change of g2's teeth
    /// moves g2's shaft (g3 with it, by the rigid lock), and g4 by the same move, turned as its link
    /// drives it from g3's turn.
    #[test]
    fn a_shaft_moves_as_one_and_the_gears_beyond_are_driven() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        execute(&mut host, "mate", &json!({"gear_id": "g1", "size_by": "teeth", "teeth": 30})).unwrap();
        let shaft = json!({"gear_id": "g2", "relation": "same_shaft", "side": "above", "gap": 2, "type": "spur", "module": 1.5, "teeth": 18});
        execute(&mut host, "mate", &shaft).unwrap();
        execute(&mut host, "mate", &json!({"gear_id": "g3", "size_by": "teeth", "teeth": 40, "angle": 60})).unwrap();
        let (_, before) = read(&mut host);
        host.calls.clear();
        let reply = edit(&mut host, "g2", json!({"teeth": 36})).unwrap();
        let (_, after) = read(&mut host);
        let t = sub(after["g2"].origin, before["g2"].origin);
        assert!(near(t, [6.0, 0.0, 0.0]), "{t:?}");
        for g in ["g3", "g4"] {
            assert!(near(sub(after[g].origin, before[g].origin), t), "{g}");
        }
        assert_eq!(reply["moved"].as_array().unwrap().len(), 3, "{reply}");
        // g3 turned with g2 (one joint), so the angle between them is kept
        assert!((rotation_in(&after["g2"], &after["g3"]) - rotation_in(&before["g2"], &before["g3"])).abs() < 1e-9);
        meshes(&mut host);
        // only g2's own link is made again; the shaft's lock and g3's link stay as they were
        let gear_links: Vec<&Value> = host.calls.iter().filter(|(c, _)| c == "joint.gear").map(|(_, p)| p).collect();
        assert_eq!(gear_links.len(), 1);
        assert_eq!((gear_links[0]["a"].clone(), gear_links[0]["b"].clone()), (json!("g1 Axis"), json!("g2 Axis")));
    }

    /// A gear on a shaft whose base meshes changes its teeth: the shaft does not move (its parent's
    /// link is the base's), the gear's own partner does.
    #[test]
    fn a_stacked_gear_moves_only_its_own_partners() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        execute(&mut host, "mate", &json!({"gear_id": "g1", "size_by": "teeth", "teeth": 30})).unwrap();
        execute(&mut host, "mate", &json!({"gear_id": "g2", "relation": "same_shaft", "side": "above", "gap": 2, "type": "spur", "module": 1.5, "teeth": 18})).unwrap();
        execute(&mut host, "mate", &json!({"gear_id": "g3", "size_by": "teeth", "teeth": 40, "angle": 60})).unwrap();
        let reply = edit(&mut host, "g3", json!({"module": 1.5, "teeth": 22, "face_width": 10})).unwrap();
        assert_eq!(reply["moved"].as_array().unwrap().iter().map(|m| m["gear"].clone()).collect::<Vec<_>>(), [json!("g4")], "{reply}");
        meshes(&mut host);
    }

    /// A pinion in a ring gear, either one picked: the child moves to the new centre distance and
    /// meshes; the link stays internal at the new ratio.
    #[test]
    fn a_ring_pair_follows_either_way() {
        let ring = json!({"type": "ring", "form": "straight", "teeth": 60, "ring_rim": 5});
        // the pinion picked, the ring its child
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        execute(&mut host, "mate", &json!({"gear_id": "g1", "type": "ring", "size_by": "teeth", "teeth": 60, "ring_rim": 5, "angle": 30})).unwrap();
        meshes(&mut host);
        let reply = edit(&mut host, "g1", json!({"teeth": 24})).unwrap();
        assert_eq!(reply["moved"][0]["gear"], "g2", "{reply}");
        meshes(&mut host);
        assert!((link_ratio(&mut host, "g1", "g2") - 24.0 / 60.0).abs() < 1e-12);
        let reply = edit(&mut host, "g2", with(&ring, json!({"teeth": 56}))).unwrap();
        assert_eq!(reply["moved"][0]["gear"], "g2", "{reply}");
        meshes(&mut host);
        // the ring picked, the pinion its child
        let mut host = FakeHost::default();
        execute(&mut host, "create", &ring).unwrap();
        execute(&mut host, "mate", &json!({"gear_id": "g1", "type": "same", "size_by": "teeth", "teeth": 18, "angle": 200})).unwrap();
        meshes(&mut host);
        for change in [(json!("g1"), with(&ring, json!({"teeth": 64}))), (json!("g2"), json!({"teeth": 21}))] {
            let reply = edit(&mut host, change.0.as_str().unwrap(), change.1).unwrap();
            assert_eq!(reply["moved"][0]["gear"], "g2", "{reply}");
            meshes(&mut host);
        }
    }

    /// A pinion and a rack, either one picked: the pinion of other teeth and the rack move apart
    /// to the new pitch line distance (the child moves), the rack slid or the pinion turned to mesh;
    /// the link takes the pinion's new radius.
    #[test]
    fn a_rack_pair_follows_either_way() {
        let rack = json!({"type": "rack", "form": "straight", "teeth": 12, "rack_height": 12});
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({"root_fillet": false})).unwrap();
        execute(&mut host, "mate", &json!({"gear_id": "g1", "type": "rack", "size_by": "teeth", "teeth": 12, "rack_height": 12, "angle": 40})).unwrap();
        meshes(&mut host);
        let reply = edit(&mut host, "g1", json!({"teeth": 23, "root_fillet": false})).unwrap();
        assert_eq!(reply["moved"][0]["gear"], "g2", "{reply}");
        meshes(&mut host);
        let radius = host.motion_links[0].coupling["radius"].as_f64().unwrap();
        assert!((radius - 23.0).abs() < 1e-12, "{radius}");
        // the rack picked, the pinion its child
        let mut host = FakeHost::default();
        execute(&mut host, "create", &rack).unwrap();
        execute(&mut host, "mate", &json!({"gear_id": "g1", "type": "spur", "size_by": "teeth", "teeth": 15, "rack_offset": 3})).unwrap();
        meshes(&mut host);
        let reply = edit(&mut host, "g2", json!({"teeth": 17})).unwrap();
        assert_eq!(reply["moved"][0]["gear"], "g2", "{reply}");
        meshes(&mut host);
    }

    /// The owner's train with one more stored link and SolidCraft's coupling to match (Mate never
    /// makes one; a design can hold one only if its data were changed).
    fn with_extra_link(a: &str, b: &str) -> FakeHost {
        let mut host = owner_train();
        let joint = |g: &str| format!("{g} Axis");
        host.run("joint.gear", json!({"a": joint(a), "b": joint(b), "ra": 20, "rb": 38})).unwrap();
        host.document["links"].as_array_mut().unwrap().push(json!({"a": a, "b": b, "kind": "gear"}));
        host.calls.clear();
        host
    }

    fn refusal(result: Result<Value, EntryError>) -> SpecError {
        match result {
            Err(EntryError::Invalid(e)) => e,
            other => panic!("{other:?}"),
        }
    }

    fn built_or_moved_nothing(host: &FakeHost) -> bool {
        host.calls.iter().all(|(c, _)| !c.starts_with("joint.e") && !c.starts_with("joint.g") && !c.starts_with("sketch.") && !c.starts_with("solid."))
    }

    /// A loop of meshing gears cannot follow: refused before anything is built or moved, naming
    /// the gear reached twice. g1 -> g2 -> g3 -> g1: a change of g2 reaches g1 again; g3 driven
    /// from g2 and from g1: two chains reach it.
    #[test]
    fn a_loop_is_refused() {
        let mut host = with_extra_link("g3", "g1");
        let e = refusal(edit(&mut host, "g2", json!({"teeth": 30})));
        assert_eq!(e.field, "teeth");
        assert_eq!(
            e.reason,
            "the gears meshing on from gear g2 lead back to gear g2 (a loop of meshing gears), so they cannot move to fit a change of gear g2's teeth: \
             delete one gear of the loop first"
        );
        assert!(built_or_moved_nothing(&host));
        let mut host = with_extra_link("g1", "g3");
        let e = refusal(edit(&mut host, "g2", json!({"teeth": 30})));
        assert_eq!(
            e.reason,
            "gear g3 is driven from two gears, g2 and g1, so two chains of meshing gears reach it (a loop) and it cannot move to fit a change \
             of gear g2's teeth: delete one of them first"
        );
        assert!(built_or_moved_nothing(&host));
        // a change of shift names the mode
        let e = refusal(edit(&mut host, "g2", json!({"profile_shift_mode": "manual", "profile_shift": 0.2})));
        assert_eq!(e.field, "profile_shift");
    }

    /// A gear with a crossed partner below the edited one is carried and driven like any other
    /// (the move is checked here; the turn on real solids, `mesh/edit-follow-crossed-below.json`).
    #[test]
    fn a_crossed_partner_below_is_carried() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({"type": "helical"})).unwrap();
        execute(&mut host, "mate", &json!({"gear_id": "g1", "size_by": "teeth", "teeth": 20})).unwrap();
        execute(&mut host, "mate", &json!({"gear_id": "g2", "relation": "crossed", "helix_angle": 25, "hand": "left", "teeth": 15, "angle": 90})).unwrap();
        let (_, before) = read(&mut host);
        let reply = edit(&mut host, "g2", json!({"type": "helical", "hand": "left", "teeth": 26, "profile_shift_mode": "none"}));
        // g2 has a crossed mate itself: its teeth stay
        assert!(matches!(reply, Err(EntryError::Invalid(ref e)) if e.reason.contains("on a crossed axis")), "{reply:?}");
        let reply = edit(&mut host, "g1", json!({"type": "helical", "teeth": 24})).unwrap();
        let (_, after) = read(&mut host);
        let t = sub(after["g2"].origin, before["g2"].origin);
        assert!(length(t) > 1.0 && near(sub(after["g3"].origin, before["g3"].origin), t), "{reply}");
        assert!(near(after["g3"].z, before["g3"].z));
    }

    /// The preview moves the train as Run does.
    #[test]
    fn the_preview_moves_as_the_run_does() {
        let mut run = owner_train();
        edit(&mut run, "g2", json!({"teeth": 30})).unwrap();
        let mut preview = owner_train();
        preview.preview = true;
        edit(&mut preview, "g2", json!({"teeth": 30})).unwrap();
        let (_, a) = read(&mut run);
        let (_, b) = read(&mut preview);
        for g in ["g1", "g2", "g3"] {
            assert!(a[g].approx_eq(&b[g], 1e-12), "{g}");
        }
    }

    /// A gear moved to fit keeps its saved position (where its teeth sit in its component), but
    /// Edit shows where it stands: the form of g3 after g2 took 30 teeth says x 118, run unchanged
    /// it moves nothing and warns nothing, and the place typed as shown is no `placement_ignored`;
    /// the stale saved x 98 sent by a script is (the gear stays at 118).
    #[test]
    fn edit_shows_a_moved_gear_where_it_stands() {
        let mut host = owner_train();
        edit(&mut host, "g2", json!({"teeth": 30})).unwrap();
        let reply = execute(&mut host, "edit", &json!({"gear_id": "g3"})).unwrap();
        let form = reply["params"].clone();
        assert_eq!((form["pos_x"].clone(), form["pos_y"].clone(), form["pos_z"].clone()), (json!(118.0), json!(0.0), json!(0.0)), "{form}");
        let (_, before) = read(&mut host);
        host.calls.clear();
        let rebuilt = execute(&mut host, "create", &form).unwrap();
        assert_eq!(rebuilt["warnings"], json!([]), "{rebuilt}");
        assert!(rebuilt.get("moved").is_none(), "{rebuilt}");
        assert!(host.calls.iter().all(|(c, _)| !c.starts_with("joint.e") && c != "joint.gear"));
        let (_, after) = read(&mut host);
        for (g, f) in &before {
            assert!(f.approx_eq(&after[g], 1e-9), "{g}");
        }
        let stale = with(&form, json!({"pos_x": 98.0}));
        let reply = execute(&mut host, "create", &stale).unwrap();
        assert_eq!(reply["warnings"][0]["code"], "placement_ignored", "{reply}");
        let (_, again) = read(&mut host);
        assert!(near(again["g3"].origin, [118.0, 0.0, 0.0]));
    }

    /// The busiest gear the dialog makes: hub, set screw, nut trap, keyway, spokes, tooth chamfer.
    fn busy(teeth: u32) -> Value {
        json!({"teeth": teeth, "hub": true, "hub_diameter": 16, "hub_height": 8, "set_screw": "M3", "nut_trap": true, "keyway": true, "body_style": "spokes", "tooth_chamfer": 0.3})
    }

    /// A design with a manual page shown (the edit removes it) and a busy g1 with `n` partners:
    /// a chain (each mated to the last, at angle 0) or a star (all mated to g1, round it).
    fn shape(n: usize, star: bool) -> FakeHost {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &busy(40)).unwrap();
        for k in 1..=n {
            let (picked, angle) = if star { ("g1".to_string(), 360.0 * k as f64 / n as f64) } else { (format!("g{k}"), 0.0) };
            execute(&mut host, "mate", &json!({"gear_id": picked, "size_by": "teeth", "teeth": 20, "bore_type": "none", "angle": angle})).unwrap();
        }
        execute(&mut host, "manual", &json!({"topic": "teeth"})).unwrap();
        host.calls.clear();
        host
    }

    /// The worst shapes an edit may follow, the edited gear the busiest the dialog makes (renamed,
    /// a manual page removed first): a chain whose 129 followers move (and one link is made again)
    /// and a star of 65 partners each moved and relinked, both at the limit of 130 follow calls,
    /// stay under the project's margin of 200 host calls; one more of either is refused, saying what
    /// to do. (Before the links were counted, a star of 100 took 256 calls on the fake.)
    #[test]
    fn the_worst_shapes_stay_within_the_host_call_margin() {
        for (n, star) in [(MAX_FOLLOW_CALLS - 1, false), (MAX_FOLLOW_CALLS / 2, true)] {
            let mut host = shape(n, star);
            let reply = edit(&mut host, "g1", busy(41)).unwrap();
            assert_eq!(reply["moved"].as_array().unwrap().len(), n, "{n} {star}");
            assert!(host.calls.len() < HOST_CALL_MARGIN, "{n} {star}: {} host calls", host.calls.len());
        }
        let mut host = shape(MAX_FOLLOW_CALLS, false);
        let e = refusal(edit(&mut host, "g1", busy(41)));
        assert_eq!(e.field, "teeth");
        assert_eq!(
            e.reason,
            format!(
                "this change of gear g1 would move or turn 130 gears' axes and make its 1 link again, more than the {MAX_FOLLOW_CALLS} \
                 one edit may (each is a SolidCraft call): delete some of the gears beyond it (they can be mated again), or leave its teeth as they were"
            )
        );
        let mut host = shape(MAX_FOLLOW_CALLS / 2 + 1, true);
        let e = refusal(edit(&mut host, "g1", busy(41)));
        assert!(e.reason.starts_with("this change of gear g1 would move or turn 66 gears' axes and make its 66 links again"), "{}", e.reason);
        assert!(built_or_moved_nothing(&host));
    }

    /// A joint deep in the train changed by hand (g4's axis held by g1's placement, not the
    /// design's origin): the edit of g2 is refused on teeth, naming g4 and what to do, before any
    /// joint is moved or anything built; every gear stands where it stood.
    #[test]
    fn a_joint_changed_by_hand_is_refused_before_anything_moves() {
        let mut host = owner_train();
        execute(&mut host, "mate", &json!({"gear_id": "g3", "size_by": "teeth", "teeth": 20, "angle": 60})).unwrap();
        execute(&mut host, "mate", &json!({"gear_id": "g4", "size_by": "teeth", "teeth": 20, "angle": -60})).unwrap();
        let g1 = host.parts[0].occurrence_id;
        host.joints.iter_mut().find(|j| j.name == "g4 Axis").unwrap().a = json!(g1);
        let (_, before) = read(&mut host);
        host.calls.clear();
        let e = refusal(edit(&mut host, "g2", json!({"teeth": 30})));
        assert_eq!(e.field, "teeth");
        assert_eq!(
            e.reason,
            "gear g4 would have to move to fit this change of gear g2, but its joint g4 Axis is not held at a point of the design's origin \
             as Gears made it (it was changed by hand): put the joint back, or delete gear g4's component and mate again, \
             or leave gear g2's teeth as they were"
        );
        assert!(built_or_moved_nothing(&host), "{:?}", host.calls);
        let (_, after) = read(&mut host);
        for (g, f) in &before {
            assert!(f.approx_eq(&after[g], 1e-12), "{g}");
        }
    }

    /// The limit the documents quote is the one the follow applies.
    #[test]
    fn the_documents_quote_the_limit() {
        let (max, margin) = (MAX_FOLLOW_CALLS, HOST_CALL_MARGIN);
        for (doc, text, quoted) in [
            ("README.md", include_str!("../../../README.md"), vec![format!("at most {max} moved axes and remade links per edit"), format!("not more than {max} moved axes and remade links in one edit")]),
            ("docs/usage.md", include_str!("../../../docs/usage.md"), vec![format!("more than {max} SolidCraft calls"), format!("more than the {max} one edit may"), format!("under {margin} calls")]),
            ("docs/limits.md", include_str!("../../../docs/limits.md"), vec![format!("more than {max} axis joints and links in one edit")]),
        ] {
            for q in quoted {
                assert!(text.contains(&q), "{doc} does not say {q:?}");
            }
        }
    }

    fn with(a: &Value, b: Value) -> Value {
        let mut p = a.clone();
        p.as_object_mut().unwrap().extend(b.as_object().unwrap().clone());
        p
    }
}
