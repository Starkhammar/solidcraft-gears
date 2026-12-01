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
//!
//! A worm and its wheel (a `worm` link) mesh on crossed axes, the worm's middle on the wheel's
//! mid-plane. When either changes what sets where the pair stands (the wheel's teeth or width,
//! the worm's starts, pitch diameter or length), the child of the link moves along the common
//! perpendicular of the two axes ([`axes_apart`]) so that the pair stands as Mate places it (the
//! centre distance between the worm's middle and the wheel's mid-plane centre) and is turned to
//! mesh, the phase worked out as Mate works it out from the two helical stand-ins. A new thread
//! (the worm's starts or pitch diameter) gives its wheel another helix: the wheel is rebuilt for
//! it in the same run ([`Follow::rebuilt`]). Below the edited gear a worm link is carried and
//! driven like any other.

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
use gear_math::crossed::crossed_geometry;
use gear_math::rack_pair::{pinion_on_rack_phase, rack_geometry, rack_shift, wrap_half};
use gear_math::spec::{GearSpec, GearType, SpecError};
use gear_math::worm::{plain_wheel, worm_as_helical, worm_geometry};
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

/// What the rebuild of a wheel under a new thread counts against [`MAX_FOLLOW_CALLS`]: at least
/// the host calls of the rebuild of the busiest wheel (`a_wheel_rebuild_takes_at_most_its_share`).
pub const WHEEL_REBUILD_CALLS: usize = 60;

/// What the edited gear's own rebuild counts against [`MAX_FOLLOW_CALLS`] when it is a strong worm
/// wheel: its rebuild takes about 45 calls more than the other gears' (56 for the busiest), so an
/// edit of the busiest strong wheel whose teeth move the most gears the limit allows, with a
/// manual page shown, stays at least 10 calls under the margin (190 of 200;
/// `the_worst_worm_edits_stay_within_the_host_call_margin`).
pub const EDITED_WHEEL_CALLS: usize = 10;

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
    /// The field a refusal of the follow names (`teeth`, `profile_shift` or `profile_shift_mode`;
    /// a worm pair's `starts`, `worm_diameter`, `worm_length` or `face_width`).
    pub field: &'static str,
    /// The partners rebuilt in the same run, with their new specs: each wheel of an edited worm
    /// whose thread changes (`crate::edit_rules::rethreaded_wheels`).
    pub rebuilt: Vec<(String, GearSpec)>,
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

/// Whether an edit from `old` to `new` of a gear with a worm link changes where the pair must
/// stand: its teeth (a worm's starts), a worm's pitch diameter, its width (a worm's length) or
/// its effective profile shift.
pub fn moves_worm_pair(old: &GearSpec, new: &GearSpec) -> bool {
    old.teeth != new.teeth || old.worm_diameter != new.worm_diameter || old.face_width != new.face_width || moves_partners(old, new)
}

/// The field the follow's refusals name for an edit from `old` to `new`: the first change that
/// moves partners, as the dialog shows it.
fn moving_field(old: &GearSpec, new: &GearSpec) -> &'static str {
    let worm = old.gear_type == GearType::Worm;
    let shift_changed = (shift(old) - shift(new)).abs() > 1e-9;
    match () {
        _ if old.teeth != new.teeth && worm => "starts",
        _ if old.teeth != new.teeth => "teeth",
        _ if worm && old.worm_diameter != new.worm_diameter => "worm_diameter",
        _ if !shift_changed && old.face_width != new.face_width && worm => "worm_length",
        _ if !shift_changed && old.face_width != new.face_width => "face_width",
        _ => match new.shift {
            gear_math::spec::ShiftMode::Manual(_) => "profile_shift",
            _ => "profile_shift_mode",
        },
    }
}

/// The words a refusal uses for what changed (the field named by [`moving_field`]).
fn changed_words(field: &str) -> &'static str {
    match field {
        "starts" => "starts",
        "worm_diameter" => "pitch diameter",
        "worm_length" => "length",
        "face_width" => "width",
        _ => "teeth",
    }
}

/// The common perpendicular from a's axis to b's: (unit direction from a towards b, length).
/// For parallel axes, the part of b's origin square to a's axis.
fn axes_apart(a: &Frame, b: &Frame) -> ([f64; 3], f64) {
    let d = sub(b.origin, a.origin);
    let c = cross(a.z, b.z);
    let n = length(c);
    if n < 1e-9 {
        let apart = square(d, a.z);
        let l = length(apart);
        return (scaled(apart, 1.0 / l), l);
    }
    let u = scaled(c, 1.0 / n);
    let l = dot(d, u);
    if l < 0.0 {
        (scaled(u, -1.0), -l)
    } else {
        (u, l)
    }
}

/// A worm pair's helical stand-in of `spec`: a worm's `worm_as_helical`, a wheel's `plain_wheel`
/// (a helical gear made with Create as it is).
fn stand_in(spec: &GearSpec) -> GearSpec {
    if spec.gear_type == GearType::Worm {
        worm_as_helical(spec)
    } else {
        plain_wheel(spec)
    }
}

/// Where child `b` of a worm link must stand to mesh with parent `a` where `a` now stands, as
/// Mate places it (`crate::mate`'s crossed placement): its mid-plane centre (a worm's middle) the
/// centre distance from the parent's along the common perpendicular of the two axes, its axis
/// kept; turned by `external_phase` of the two stand-ins in the parent's reference, its frame
/// tilted by the pair's shaft angle about the common perpendicular. Returns b's translation from
/// `b.frame` and its turn (radians about its axis, within half a pitch either way: a worm's pitch
/// is a turn over its starts). None when b's axis no longer lies as Mate placed it.
fn worm_place(a: &End, b: &End) -> Option<([f64; 3], f64)> {
    let (n, _) = axes_apart(&a.frame, &b.frame);
    let (worm, wheel) = if a.spec.gear_type == GearType::Worm { (a.spec, b.spec) } else { (b.spec, a.spec) };
    let distance = worm_geometry(worm, wheel).centre_distance;
    let centre = add(add(a.frame.origin, scaled(a.frame.z, a.spec.face_width / 2.0)), scaled(n, distance));
    let t = sub(sub(centre, scaled(b.frame.z, b.spec.face_width / 2.0)), b.frame.origin);
    let (p, q) = (stand_in(a.spec), stand_in(b.spec));
    let reference = reference_frame(&a.built, &a.frame);
    let theta = dot(n, reference.y).atan2(dot(n, reference.x));
    let phase = external_phase(&p, &q, rotation_in(&reference, &a.frame), theta);
    let x = add(scaled(reference.x, phase.cos()), scaled(reference.y, phase.sin()));
    let flat = Frame { origin: centre, x, y: cross(a.frame.z, x), z: a.frame.z };
    let wanted = flat.rotated_about(centre, n, crossed_geometry(&p, &q).shaft_angle);
    if dot(wanted.z, b.frame.z) < 1.0 - 1e-6 {
        return None;
    }
    let turn = dot(cross(b.frame.x, wanted.x), b.frame.z).atan2(dot(b.frame.x, wanted.x));
    Some((t, wrap_half(turn, 2.0 * PI / q.teeth as f64)))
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
/// is a rack, or it meshes with nothing; for a gear with a worm link, nothing of what
/// [`moves_worm_pair`] reads changes). `frames` are where the gears now stand. Refused: a loop (a
/// node reachable from the edited gear's by two paths, or one meshed from two parents), a gear
/// that must move but cannot (its lock is lost, its saved data cannot be read, its placement cannot
/// be found, its link is of a kind this version does not know, or a worm pair's axes no longer lie
/// as Mate placed them), a wheel that cannot take an edited worm's new thread
/// (`crate::edit_rules::rethreaded_wheels`), and more joints to move, links to make again and
/// wheels to rebuild than [`MAX_FOLLOW_CALLS`] allows (a wheel rebuilt counting
/// [`WHEEL_REBUILD_CALLS`]).
pub fn plan(store: &Store, id: &str, new: &GearSpec, frames: &BTreeMap<String, Frame>) -> Result<Option<Follow>, SpecError> {
    let Some(old) = store.gears.get(id).map(|r| &r.spec) else { return Ok(None) };
    let meshing = |l: &&Link| l.kind != kinds::SHAFT;
    let own: Vec<Link> = store.links.iter().filter(meshing).filter(|l| l.a == id || l.b == id).cloned().collect();
    // a change of teeth or shift moves the partners on parallel axes; a worm pair moves for more
    let teeth_move = moves_partners(old, new);
    let worm_move = own.iter().any(|l| l.kind == kinds::WORM) && moves_worm_pair(old, new);
    if !(teeth_move || worm_move) || own.is_empty() {
        return Ok(None);
    }
    // the wheels an edited worm's new thread rebuilds, with their new specs
    let rebuilt: BTreeMap<String, GearSpec> =
        crate::edit_rules::rethreaded_wheels(store, id, new)?.into_iter().map(|r| (r.gear, r.spec)).collect();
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
    let field = moving_field(old, new);
    let what = changed_words(field);
    let looped = |g: &str| {
        refuse(
            field,
            format!(
                "the gears meshing on from gear {id} lead back to gear {g} (a loop of meshing gears), so they cannot move to fit a change of gear {id}'s {what}: \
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
                 of gear {id}'s {what}: delete one of them first",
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
    let spec_of = |g: &str| -> &GearSpec {
        if g == id {
            new
        } else {
            rebuilt.get(g).unwrap_or(&store.gears[g].spec)
        }
    };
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
                if ![kinds::GEAR, kinds::INTERNAL, kinds::RACK, kinds::CROSSED, kinds::WORM].contains(&link.kind.as_str()) {
                    return Err(cannot(&link.b, format!("its link to gear {} is of a kind this version does not know", link.a)));
                }
                let (_, a_frame) = end(&link.a)?;
                let (_, b_frame) = end(&link.b)?;
                let (a_spec, b_spec) = (spec_of(&link.a), spec_of(&link.b));
                let parent_node = node(&link.a);
                let (t_parent, turn_parent) = state.get(&parent_node).copied().unwrap_or(([0.0; 3], 0.0));
                let own_link = link.a == id || link.b == id;
                let a = End { spec: a_spec, frame: if link.a == id { frame_after(&state, &link.a) } else { a_frame }, built: built(&link.a) };
                // the child as its parent's move carries it
                let carried = End { spec: b_spec, frame: b_frame.moved(t_parent), built: built(&link.b) };
                if own_link && link.kind == kinds::WORM {
                    // a worm pair of the edited gear: the child stands as Mate would place it
                    let Some((t, turn)) = worm_place(&a, &carried) else {
                        return Err(cannot(&link.b, format!("its axis no longer lies square to gear {}'s as Mate placed it", link.a)));
                    };
                    (add(t_parent, t), turn)
                } else if own_link && teeth_move {
                    // a link of the edited gear: the child moves to the new distance and is turned to mesh
                    if link.kind == kinds::CROSSED {
                        return Err(cannot(&link.b, format!("it meshes with gear {} on a crossed axis", link.a)));
                    }
                    let (away, now) = now_apart(&link.kind, &a, &carried);
                    let wanted = distance(&link.kind, a_spec, b_spec);
                    let t = add(t_parent, scaled(away, wanted - now));
                    let moved = End { spec: b_spec, frame: b_frame.moved(t), built: built(&link.b) };
                    (t, rephase(&link.kind, &a, &moved))
                } else {
                    // below (or a mesh the edit leaves as it is): moved with its parent, driven by
                    // its link as it would turn it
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
    // the links made again: on parallel axes every one of the gear's, for new teeth or shift; a
    // worm pair's when its ratio changes or its wheel is rebuilt
    let links: Vec<Link> = own
        .into_iter()
        .filter(|l| match l.kind.as_str() {
            kinds::WORM => old.teeth != new.teeth || rebuilt.contains_key(&l.a) || rebuilt.contains_key(&l.b),
            _ => teeth_move,
        })
        .collect();
    let strong = new.gear_type == GearType::WormWheel && new.wheel_kind == gear_math::spec::WheelKind::Strong;
    let edited = if strong { EDITED_WHEEL_CALLS } else { 0 };
    let calls = moves.len() + links.len() + rebuilt.len() * WHEEL_REBUILD_CALLS + edited;
    if calls > MAX_FOLLOW_CALLS {
        let axes = if moves.len() == 1 { "1 gear's axis".to_string() } else { format!("{} gears' axes", moves.len()) };
        let links = if links.len() == 1 { "1 link".to_string() } else { format!("{} links", links.len()) };
        let own = if strong { format!(", rebuild its strong wheel ({EDITED_WHEEL_CALLS} calls more than another gear's)") } else { String::new() };
        let wheels = own + &match rebuilt.len() {
            0 => String::new(),
            1 => format!(", rebuild 1 wheel ({WHEEL_REBUILD_CALLS} calls)"),
            k => format!(", rebuild {k} wheels ({WHEEL_REBUILD_CALLS} calls each)"),
        };
        let reason = format!(
            "this change of gear {id} would move or turn {axes} and make its {links} again{wheels}, more than the {MAX_FOLLOW_CALLS} \
             one edit may (each is a SolidCraft call): delete some of the gears beyond it (they can be mated again), or leave its {what} as {}",
            if what == "teeth" || what == "starts" { "they were" } else { "it was" }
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
    Ok(Some(Follow { moves, links, after, field, rebuilt: rebuilt.into_iter().collect() }))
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
    /// joint not held at a point of the design's origin as Gearwright made it (changed by hand), or a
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
                         as Gearwright made it (it was changed by hand): put the joint back, or delete gear {gears}'s component and mate again, \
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
        host.loose_links = true;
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
             as Gearwright made it (it was changed by hand): put the joint back, or delete gear g4's component and mate again, \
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

    /// The turntable worm as Create makes it (`worm`: more of its params), and Mate's Worm drive
    /// on it (`mate`: more params; the wheel of 40 teeth, strong unless it says).
    fn worm_pair(worm: Value, mate: Value) -> FakeHost {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &with(&json!({"type": "worm", "bore_type": "none"}), worm)).unwrap();
        let params = with(&json!({"gear_id": "g1", "relation": "worm_drive", "size_by": "teeth", "teeth": 40}), mate);
        execute(&mut host, "mate", &params).unwrap();
        host.calls.clear();
        host
    }

    /// The turntable wheel's edit params (`more` added).
    fn wheel(more: Value) -> Value {
        with(&json!({"type": "worm_wheel", "teeth": 40, "face_width": 12, "bore_type": "none"}), more)
    }

    /// The turntable worm's edit params (`more` added).
    fn worm(more: Value) -> Value {
        with(&json!({"type": "worm", "bore_type": "none"}), more)
    }

    /// Edit Gear's form of gear `id` (its saved values) with `more`.
    fn form(host: &mut FakeHost, id: &str, more: Value) -> Value {
        let reply = execute(host, "edit", &json!({"gear_id": id})).unwrap();
        with(&reply["params"], more)
    }

    /// The parent's and the child's ends of the stored link between `a` and `b`, where they stand.
    fn ends<'a>(store: &'a Store, frames: &BTreeMap<String, Frame>, a: &str, b: &str) -> (End<'a>, End<'a>) {
        let end = |g: &str| {
            let r = &store.gears[g];
            End { spec: &r.spec, frame: frames[g], built: Frame::new(r.placement.origin, r.placement.axis) }
        };
        (end(a), end(b))
    }

    /// Every worm pair of the design stands as Mate would place its child where its parent now
    /// stands: no move and no turn left (within a pitch), read from the placements alone.
    fn worm_pairs_mesh(host: &mut FakeHost) {
        let (store, frames) = read(host);
        for link in store.links.iter().filter(|l| l.kind == kinds::WORM) {
            let (a, b) = ends(&store, &frames, &link.a, &link.b);
            let (t, turn) = worm_place(&a, &b).unwrap();
            assert!(length(t) < 1e-9 && turn.abs() < 1e-9, "{link:?}: {t:?} {turn}");
        }
    }

    /// Whether gear `g` stands in `a` as in `b`: the same origin and axis, its x the same within
    /// a whole number of `pitch` (radians) about its axis.
    fn same_place(a: &Frame, b: &Frame, pitch: f64) -> bool {
        let turn = dot(cross(a.x, b.x), a.z).atan2(dot(a.x, b.x));
        near(a.origin, b.origin) && near(a.z, b.z) && wrap_half(turn, pitch).abs() < 1e-9
    }

    #[test]
    fn axes_apart_of_crossed_axes() {
        let worm = Frame::new([0.0; 3], crate::frame::Axis::Z);
        let wheel = Frame::new([0.0, 50.0, 20.0], crate::frame::Axis::X);
        let (n, l) = axes_apart(&worm, &wheel);
        assert!(near(n, [0.0, 1.0, 0.0]) && (l - 50.0).abs() < 1e-12, "{n:?} {l}");
        // from the wheel's axis back to the worm's
        let (n, l) = axes_apart(&wheel, &worm);
        assert!(near(n, [0.0, -1.0, 0.0]) && (l - 50.0).abs() < 1e-12, "{n:?} {l}");
        // parallel axes: the part of the offset square to them
        let (n, l) = axes_apart(&worm, &Frame::new([30.0, 40.0, 7.0], crate::frame::Axis::Z));
        assert!(near(n, [0.6, 0.8, 0.0]) && (l - 50.0).abs() < 1e-12, "{n:?} {l}");
    }

    /// A worm pair as Mate makes it is where the follow would put it, whichever gear was picked,
    /// for both hands, and for a worm turned on its joint before Mate (37 degrees): the follow's
    /// placement of a worm pair is Mate's.
    #[test]
    fn a_mated_worm_pair_stands_where_the_follow_puts_it() {
        for hand in ["right", "left"] {
            for kind in ["plain", "strong"] {
                let mut host = worm_pair(json!({"hand": hand}), json!({"wheel_kind": kind, "angle": 30}));
                worm_pairs_mesh(&mut host);
            }
            let mut host = FakeHost::default();
            execute(&mut host, "create", &json!({"type": "worm", "hand": hand, "bore_type": "none"})).unwrap();
            let (s, c) = 37f64.to_radians().sin_cos();
            host.parts[0].transform = Some([[c, s, 0.0, 0.0], [-s, c, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]);
            execute(&mut host, "mate", &json!({"gear_id": "g1", "relation": "worm_drive", "size_by": "teeth", "teeth": 40, "wheel_kind": "plain"})).unwrap();
            worm_pairs_mesh(&mut host);
            // a picked helical gear, its worm the child
            let mut host = FakeHost::default();
            let helical = json!({"type": "helical", "module": 1.990074, "teeth": 40, "helix_angle": 5.710593, "hand": hand, "face_width": 12, "bore_type": "none"});
            execute(&mut host, "create", &helical).unwrap();
            execute(&mut host, "mate", &json!({"gear_id": "g1", "relation": "worm_drive", "angle": 30})).unwrap();
            worm_pairs_mesh(&mut host);
        }
    }

    /// The wheel of 40 teeth takes 50: it moves 10 further along the line of centres (its axis
    /// stays), r1 + r2 = 10 + 50 = 60 from the worm's, is turned to mesh, and the link is made
    /// again worm first at 1 : 50; it stands exactly where Mate puts a wheel of 50 teeth.
    #[test]
    fn a_wheel_of_other_teeth_moves_along_the_common_perpendicular() {
        let mut host = worm_pair(json!({}), json!({"wheel_kind": "plain"}));
        let (_, before) = read(&mut host);
        let reply = edit(&mut host, "g2", wheel(json!({"teeth": 50, "wheel_kind": "plain"}))).unwrap();
        let edits: Vec<&Value> = host.calls.iter().filter(|(c, _)| c == "joint.edit").map(|(_, p)| p).collect();
        assert_eq!(edits.len(), 1);
        assert_eq!(edits[0]["joint"], "g2 Axis");
        let (_, after) = read(&mut host);
        assert!(near(sub(after["g2"].origin, before["g2"].origin), [10.0, 0.0, 0.0]), "{:?}", after["g2"].origin);
        assert!(near(after["g2"].z, before["g2"].z));
        let links: Vec<&Value> = host.calls.iter().filter(|(c, _)| c == "joint.gear").map(|(_, p)| p).collect();
        assert_eq!(links, [&json!({"a": "g1 Axis", "b": "g2 Axis", "ra": 1, "rb": 50, "link": 0})]);
        assert_eq!(reply["moved"], json!([{"gear": "g2", "origin_now": after["g2"].origin}]), "{reply}");
        assert_eq!((reply["links"][0]["ratio"].clone(), reply["links"][0]["centre_distance"].clone()), (json!(50.0), json!(60.0)));
        worm_pairs_mesh(&mut host);
        let mut fresh = worm_pair(json!({}), json!({"wheel_kind": "plain", "teeth": 50}));
        let (_, mated) = read(&mut fresh);
        assert!(same_place(&after["g2"], &mated["g2"], 2.0 * PI / 50.0), "{:?} {:?}", after["g2"], mated["g2"]);
        assert!((link_ratio(&mut host, "g1", "g2") + 1.0 / 50.0).abs() < 1e-12);
    }

    /// The worm's pitch diameter 20 -> 24 gives the wheel another helix, atan(2 /
    /// 24): the strong wheel moves 2 further (r1 12 + r2 40 = 52), its features are removed and it
    /// is calculated again where it now stands, on its own joint, and the link is made again at
    /// 1 : 40. It stands where Mate puts the wheel of the new worm; the run stays well under the
    /// project's 200 host calls.
    #[test]
    fn a_new_worm_diameter_recalculates_the_wheel() {
        let mut host = worm_pair(json!({}), json!({}));
        let (_, before) = read(&mut host);
        let reply = edit(&mut host, "g1", worm(json!({"worm_diameter": 24}))).unwrap();
        let (store, after) = read(&mut host);
        assert!(near(sub(after["g2"].origin, before["g2"].origin), [2.0, 0.0, 0.0]), "{:?}", after["g2"].origin);
        let g2 = &store.gears["g2"];
        assert!((g2.spec.helix_angle_deg - (2.0f64 / 24.0).atan().to_degrees()).abs() < 1e-12, "{}", g2.spec.helix_angle_deg);
        assert_eq!((g2.spec.worm_diameter, g2.spec.wheel_kind.clone(), g2.joint.as_str()), (24.0, gear_math::spec::WheelKind::Strong, "g2 Axis"));
        let deleted: Vec<&Value> = host.calls.iter().filter(|(c, _)| c == "timeline.delete").map(|(_, p)| p).collect();
        assert!(deleted.iter().any(|p| p["features"].as_array().unwrap().iter().any(|f| f == "g2 Blank")), "{deleted:?}");
        assert!(host.calls.iter().any(|(c, p)| c == "solid.loft" && p.to_string().contains("g2")));
        let links: Vec<&Value> = host.calls.iter().filter(|(c, _)| c == "joint.gear").map(|(_, p)| p).collect();
        assert_eq!(links, [&json!({"a": "g1 Axis", "b": "g2 Axis", "ra": 1, "rb": 40, "link": 0})]);
        assert_eq!(reply["rebuilt"], json!(["g2"]), "{reply}");
        assert_eq!(reply["links"][0]["centre_distance"], json!(52.0));
        assert!(reply["warnings"].as_array().unwrap().iter().any(|w| w["code"] == "wheel_rebuilt"), "{reply}");
        assert!(host.calls.len() < HOST_CALL_MARGIN, "{} host calls", host.calls.len());
        worm_pairs_mesh(&mut host);
        let mut fresh = worm_pair(json!({"worm_diameter": 24}), json!({"own_face_width": true, "face_width": 12}));
        let (mated_store, mated) = read(&mut fresh);
        assert!(same_place(&after["g2"], &mated["g2"], 2.0 * PI / 40.0), "{:?} {:?}", after["g2"], mated["g2"]);
        assert_eq!(g2.spec, mated_store.gears["g2"].spec);
    }

    /// A helical gear that a worm meshes with and that also meshes with another
    /// gear (g3) cannot take a new thread (g3's helix would no longer match): refused on the
    /// field that changed, before anything is built or moved.
    #[test]
    fn a_thread_change_under_a_wheel_that_meshes_on_is_refused() {
        let mut host = FakeHost::default();
        let helical = json!({"type": "helical", "module": 1.990074, "teeth": 40, "helix_angle": 5.710593, "face_width": 12, "bore_type": "none"});
        execute(&mut host, "create", &helical).unwrap();
        execute(&mut host, "mate", &json!({"gear_id": "g1", "relation": "worm_drive"})).unwrap();
        execute(&mut host, "mate", &json!({"gear_id": "g1", "size_by": "teeth", "teeth": 20, "angle": 180})).unwrap();
        let worm = form(&mut host, "g2", json!({}));
        host.calls.clear();
        let e = refusal(edit(&mut host, "g2", with(&worm, json!({"worm_diameter": 24}))));
        assert_eq!(e.field, "worm_diameter");
        assert_eq!(
            e.reason,
            "wheel g1 also meshes with g3, whose helix angle must match the wheel's: a new pitch diameter gives the wheel another helix angle, \
             so it cannot change while wheel g1 meshes with another gear; delete gear g3's component first, or leave the pitch diameter as it was"
        );
        assert!(built_or_moved_nothing(&host), "{:?}", host.calls);
        let e = refusal(edit(&mut host, "g2", with(&worm, json!({"starts": 2}))));
        assert_eq!(e.field, "starts", "{}", e.reason);
        // its length may change: the worm moves along its axis to keep its middle on the wheel's mid-plane
        edit(&mut host, "g2", with(&worm, json!({"worm_length": 50}))).unwrap();
        worm_pairs_mesh(&mut host);
        meshes(&mut host);
    }

    /// What a worm and its wheel share cannot change on either: refused naming the field, before
    /// anything is built; a wheel's starts are its worm's.
    #[test]
    fn worm_locked_fields() {
        let mut host = worm_pair(json!({}), json!({"wheel_kind": "plain"}));
        let cases = [
            ("g1", worm(json!({"module": 2.5})), "module"),
            ("g1", worm(json!({"pressure_angle": 20})), "pressure_angle"),
            ("g1", worm(json!({"hand": "left"})), "hand"),
            ("g1", worm(json!({"thread_share": 0.5})), "thread_share"),
            ("g1", worm(json!({"backlash": 0.2})), "backlash"),
            ("g2", wheel(json!({"wheel_kind": "plain", "module": 2.5})), "module"),
            ("g2", wheel(json!({"wheel_kind": "plain", "pressure_angle": 20})), "pressure_angle"),
            ("g2", wheel(json!({"wheel_kind": "plain", "hand": "left"})), "hand"),
            ("g2", wheel(json!({"wheel_kind": "plain", "thread_share": 0.5})), "thread_share"),
            ("g2", wheel(json!({"wheel_kind": "plain", "backlash": 0.2})), "backlash"),
            ("g2", wheel(json!({"wheel_kind": "plain", "starts": 2})), "starts"),
            ("g2", wheel(json!({"wheel_kind": "plain", "worm_diameter": 24})), "worm_diameter"),
        ];
        for (id, params, field) in cases {
            let e = refusal(edit(&mut host, id, params.clone()));
            assert_eq!(e.field, field, "{id} {params}: {}", e.reason);
            assert!(built_or_moved_nothing(&host), "{id} {params}");
        }
        let e = refusal(edit(&mut host, "g1", worm(json!({"backlash": 0.2}))));
        assert_eq!(
            e.reason,
            "gear g1 is the worm of wheel g2, which is made for it, so its backlash cannot change; its starts, pitch diameter, length and centre features can"
        );
        let e = refusal(edit(&mut host, "g2", wheel(json!({"wheel_kind": "plain", "hand": "left"}))));
        assert_eq!(e.reason, "gear g2 is the wheel of worm g1, made for it, so its hand cannot change; its teeth, width, kind and centre features can");
        let e = refusal(edit(&mut host, "g2", wheel(json!({"wheel_kind": "plain", "starts": 2}))));
        assert_eq!(e.reason, "the starts and pitch diameter of wheel g2 are its worm's: edit worm g1 and the wheel is made for it again");
    }

    /// The worm must still cover its wheel: 30 mm is shorter than the 35.6882 mm its teeth reach
    /// (refused on the length, quoting what it needs); so is a wheel grown past what the worm
    /// covers (on the wheel's teeth).
    #[test]
    fn a_worm_too_short_is_refused() {
        let mut host = worm_pair(json!({}), json!({"wheel_kind": "plain"}));
        let e = refusal(edit(&mut host, "g1", worm(json!({"worm_length": 30}))));
        assert_eq!(e.field, "worm_length");
        assert_eq!(e.reason, "a worm 30 mm long does not cover wheel g2, whose teeth reach 35.69 mm of it: make it at least 35.69 mm long");
        assert!(built_or_moved_nothing(&host));
        // a shorter worm that still covers it: the wheel moves along the worm's axis with its middle
        let (_, before) = read(&mut host);
        edit(&mut host, "g1", worm(json!({"worm_length": 36}))).unwrap();
        let (_, after) = read(&mut host);
        assert!(near(sub(after["g2"].origin, before["g2"].origin), [0.0, 0.0, -2.0]), "{:?}", after["g2"].origin);
        worm_pairs_mesh(&mut host);
        let e = refusal(edit(&mut host, "g2", wheel(json!({"wheel_kind": "plain", "teeth": 60}))));
        assert_eq!(e.field, "teeth");
        assert!(e.reason.starts_with("worm g1, 36 mm long, would not cover a wheel of 60 teeth"), "{}", e.reason);
    }

    /// The worm's starts 1 -> 2 under the strong wheel: the strong wheel is made for 1-start
    /// worms, so the wheel is rebuilt as the plain wheel for the new thread, saying so; the ratio
    /// is 40 : 2 and the centre distance stays 50 (the wheel's pitch radius is z m_x / 2).
    #[test]
    fn new_starts_make_the_strong_wheel_plain() {
        let mut host = worm_pair(json!({}), json!({}));
        let (_, before) = read(&mut host);
        let reply = edit(&mut host, "g1", worm(json!({"starts": 2}))).unwrap();
        let (store, after) = read(&mut host);
        assert_eq!((store.gears["g2"].spec.wheel_kind.clone(), store.gears["g2"].spec.worm_starts), (gear_math::spec::WheelKind::Plain, 2));
        assert!(near(after["g2"].origin, before["g2"].origin));
        let codes: Vec<&Value> = reply["warnings"].as_array().unwrap().iter().map(|w| &w["code"]).collect();
        assert!(codes.contains(&&json!("wheel_made_plain")) && codes.contains(&&json!("wheel_rebuilt")), "{reply}");
        assert_eq!((reply["links"][0]["ratio"].clone(), reply["links"][0]["centre_distance"].clone()), (json!(20.0), json!(50.0)), "{reply}");
        assert!((link_ratio(&mut host, "g1", "g2") + 2.0 / 40.0).abs() < 1e-12);
        worm_pairs_mesh(&mut host);
        let mut fresh = worm_pair(json!({"starts": 2}), json!({"own_face_width": true, "face_width": 12, "wheel_kind": "plain"}));
        let (_, mated) = read(&mut fresh);
        assert!(same_place(&after["g2"], &mated["g2"], 2.0 * PI / 40.0));
    }

    /// A worm made for a picked helical gear stores the module and pitch diameter derived from the
    /// gear's (19.99999665679075 for 20): an edit giving them rounded to 1e-6 is no change (not a
    /// new thread, not a locked module), and the worm keeps the stored values.
    #[test]
    fn rounded_derived_values_are_no_change() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({"type": "helical", "module": 1.990074, "teeth": 40, "helix_angle": 5.710593, "bore_type": "none"})).unwrap();
        execute(&mut host, "mate", &json!({"gear_id": "g1", "relation": "worm_drive", "worm_length": 40})).unwrap();
        let stored = form(&mut host, "g2", json!({}));
        let (d, m) = (stored["worm_diameter"].as_f64().unwrap(), stored["module"].as_f64().unwrap());
        assert!(d != 20.0 && (d - 20.0).abs() < 1e-5, "{stored}");
        let rounded = |v: f64| (v * 1e6).round() / 1e6;
        let given = with(&stored, json!({"worm_diameter": rounded(d), "module": rounded(m), "worm_length": 44}));
        let reply = edit(&mut host, "g2", given).unwrap();
        assert!(reply.get("rebuilt").is_none(), "{reply}");
        let after = form(&mut host, "g2", json!({}));
        assert_eq!((&after["worm_diameter"], &after["module"], &after["worm_length"]), (&stored["worm_diameter"], &stored["module"], &json!(44.0)));
        // a change beyond it is a change: a new thread, refused for the helical gear
        let e = refusal(edit(&mut host, "g2", with(&stored, json!({"worm_diameter": d + 1e-3}))));
        assert_eq!(e.field, "worm_diameter");
    }

    /// What an edit that moves, turns or rebuilds a strong wheel says of its time (SolidCraft takes
    /// `STRONG_WHEEL_MOVE_SECONDS` to move one, besides its build): a new pitch diameter calculates
    /// the wheel again and moves it (105 s for the turntable wheel); a longer worm moves it (55 s);
    /// 2 starts rebuild it plain where it moves (55 s); the wheel's own teeth calculate it again
    /// where it moves to (its build alone: built after the move); and a worm brought back to 1 start leaves its plain wheel plain, saying how to have
    /// it calculated.
    #[test]
    fn an_edit_that_moves_a_strong_wheel_says_how_long_it_takes() {
        let says = |reply: &Value, code: &str| -> String {
            reply["warnings"].as_array().unwrap().iter().find(|w| w["code"] == code).map(|w| w["message"].as_str().unwrap().to_string()).unwrap_or_default()
        };
        let mut host = worm_pair(json!({}), json!({}));
        let reply = edit(&mut host, "g1", worm(json!({"worm_diameter": 24}))).unwrap();
        assert!(says(&reply, "wheel_rebuilt").ends_with("the strong wheel is calculated again and moved (about 105 s)"), "{reply}");
        let mut host = worm_pair(json!({}), json!({}));
        let reply = edit(&mut host, "g1", worm(json!({"worm_length": 50}))).unwrap();
        assert_eq!(says(&reply, "strong_wheel_moved"), "strong wheel g2 is moved to fit, which takes SolidCraft about 55 s", "{reply}");
        let mut host = worm_pair(json!({}), json!({}));
        let reply = edit(&mut host, "g1", worm(json!({"starts": 2}))).unwrap();
        assert!(says(&reply, "wheel_rebuilt").ends_with("(about 55 s)"), "{reply}");
        let reply = edit(&mut host, "g1", worm(json!({"starts": 1}))).unwrap();
        assert_eq!(
            says(&reply, "wheel_stays_plain"),
            "wheel g2 stays plain: choose Strong on wheel g2 with Edit Gear to have it calculated again",
            "{reply}"
        );
        let mut host = worm_pair(json!({}), json!({}));
        let reply = edit(&mut host, "g2", wheel(json!({"teeth": 44}))).unwrap();
        assert!(says(&reply, "strong_wheel_rebuilt").starts_with("the strong wheel is calculated again where it moves to (about 55 s)"), "{reply}");
        let reply = edit(&mut host, "g2", wheel(json!({"teeth": 44, "bore_type": "round", "bore_diameter": 5}))).unwrap();
        assert!(says(&reply, "strong_wheel_rebuilt").starts_with("the strong wheel is calculated again (about "), "{reply}");
    }

    /// The strong wheel 12 -> 15 wide: its mid-plane would rise 1.5 above the worm's middle, so it
    /// moves 1.5 back along its own axis and is turned to mesh: where Mate puts a wheel 15 wide.
    #[test]
    fn a_wider_wheel_keeps_its_mid_plane_on_the_worm() {
        let mut host = worm_pair(json!({}), json!({}));
        let (_, before) = read(&mut host);
        edit(&mut host, "g2", wheel(json!({"face_width": 15}))).unwrap();
        let (_, after) = read(&mut host);
        let along = scaled(before["g2"].z, -1.5);
        assert!(near(sub(after["g2"].origin, before["g2"].origin), along), "{:?}", after["g2"].origin);
        worm_pairs_mesh(&mut host);
        let mut fresh = worm_pair(json!({}), json!({"own_face_width": true, "face_width": 15}));
        let (_, mated) = read(&mut fresh);
        assert!(same_place(&after["g2"], &mated["g2"], 2.0 * PI / 40.0));
        // its kind may change in place: the plain wheel stands where the strong one did
        host.calls.clear();
        let reply = edit(&mut host, "g2", wheel(json!({"face_width": 15, "wheel_kind": "plain"}))).unwrap();
        assert!(reply.get("moved").is_none() && host.calls.iter().all(|(c, _)| c != "joint.edit"), "{reply}");
        assert_eq!(reply["warnings"][0]["code"], "plain_wheel_play", "{reply}");
    }

    /// A train beyond a worm pair: worm g1 drives the plain wheel g2, spur g3 on the wheel's
    /// shaft drives g4. Ordinary gears there are edited with the follow (g3 given 24 teeth moves
    /// g4); the wheel given 50 teeth moves 10 along the line of centres and carries its shaft's
    /// train with it (g3 and g4 by the same move, g4 turned as its link drives it), the pair kept
    /// in mesh. SolidCraft's links all start at the worm (a worm's joint follows no link), so
    /// no worm pair can lie below an ordinary gear.
    #[test]
    fn a_train_beyond_a_worm_pair_follows() {
        let mut host = worm_pair(json!({}), json!({"wheel_kind": "plain"}));
        execute(&mut host, "mate", &json!({"gear_id": "g2", "relation": "same_shaft", "side": "above", "gap": 2, "type": "spur", "teeth": 20, "bore_type": "none"})).unwrap();
        let reply = execute(&mut host, "mate", &json!({"gear_id": "g3", "size_by": "teeth", "teeth": 20, "angle": 0, "bore_type": "none"})).unwrap();
        assert_eq!(reply["warnings"], json!([]), "{reply}");
        host.calls.clear();
        let reply = edit(&mut host, "g3", json!({"teeth": 24, "bore_type": "none"})).unwrap();
        assert_eq!(reply["moved"].as_array().unwrap().len(), 1, "{reply}");
        meshes(&mut host);
        worm_pairs_mesh(&mut host);
        let (_, before) = read(&mut host);
        let reply = edit(&mut host, "g2", wheel(json!({"teeth": 50, "wheel_kind": "plain"}))).unwrap();
        let (_, after) = read(&mut host);
        let t = sub(after["g2"].origin, before["g2"].origin);
        assert!(near(t, [10.0, 0.0, 0.0]), "{t:?}");
        for g in ["g3", "g4"] {
            assert!(near(sub(after[g].origin, before[g].origin), t), "{g} {reply}");
        }
        meshes(&mut host);
        worm_pairs_mesh(&mut host);
    }

    /// A picked helical wheel whose worm is its child: the wheel's teeth 40 -> 44 move the worm
    /// to the new centre distance, and the worm's length moves it along its own axis.
    #[test]
    fn a_worm_child_follows_its_wheel() {
        let mut host = FakeHost::default();
        let helical = json!({"type": "helical", "module": 1.990074, "teeth": 40, "helix_angle": 5.710593, "face_width": 12, "bore_type": "none"});
        execute(&mut host, "create", &helical).unwrap();
        execute(&mut host, "mate", &json!({"gear_id": "g1", "relation": "worm_drive", "angle": 30})).unwrap();
        let (_, before) = read(&mut host);
        edit(&mut host, "g1", with(&helical, json!({"teeth": 44, "profile_shift_mode": "none"}))).unwrap();
        let (_, after) = read(&mut host);
        let (n, _) = axes_apart(&before["g1"], &before["g2"]);
        assert!(near(sub(after["g2"].origin, before["g2"].origin), scaled(n, 2.0 * 1.990074 / 5.710593f64.to_radians().cos())), "{:?}", after["g2"].origin);
        worm_pairs_mesh(&mut host);
        let worm = form(&mut host, "g2", json!({"worm_length": 46}));
        edit(&mut host, "g2", worm).unwrap();
        let (_, again) = read(&mut host);
        assert!(near(sub(again["g2"].origin, after["g2"].origin), scaled(after["g2"].z, -3.0)), "{:?}", again["g2"].origin);
        worm_pairs_mesh(&mut host);
    }

    /// A worm wheel picked for its worm (the worm its child) under a new thread: the wheel is
    /// rebuilt where it stands and the worm moves to it, 2 further for a pitch diameter of 24.
    #[test]
    fn a_wheel_that_was_picked_is_rebuilt_in_place() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({"type": "helical", "bore_type": "none"})).unwrap();
        let mut store = Store::load(&mut host).unwrap();
        store.gears.get_mut("g1").unwrap().spec = crate::params::read_create(&json!({"type": "worm_wheel", "wheel_kind": "plain", "bore_type": "none"})).unwrap().spec;
        store.save(&mut host).unwrap();
        execute(&mut host, "mate", &json!({"gear_id": "g1", "relation": "worm_drive", "angle": 45})).unwrap();
        worm_pairs_mesh(&mut host);
        let (_, before) = read(&mut host);
        let worm = form(&mut host, "g2", json!({"worm_diameter": 24}));
        let reply = edit(&mut host, "g2", worm).unwrap();
        let (store, after) = read(&mut host);
        assert_eq!(reply["rebuilt"], json!(["g1"]), "{reply}");
        assert!(near(after["g1"].origin, before["g1"].origin));
        let (n, _) = axes_apart(&before["g1"], &before["g2"]);
        assert!(near(sub(after["g2"].origin, before["g2"].origin), scaled(n, 2.0)), "{:?}", after["g2"].origin);
        assert_eq!(store.gears["g1"].spec.worm_diameter, 24.0);
        worm_pairs_mesh(&mut host);
    }

    /// The preview of a worm pair's edit moves as the Run does; a strong wheel rebuilt is the plain
    /// one there, saying the Run calculates it.
    #[test]
    fn the_preview_moves_a_worm_pair_as_the_run_does() {
        for (id, params) in [("g2", wheel(json!({"teeth": 50}))), ("g1", worm(json!({"worm_diameter": 24})))] {
            let mut run = worm_pair(json!({}), json!({}));
            edit(&mut run, id, params.clone()).unwrap();
            let mut preview = worm_pair(json!({}), json!({}));
            preview.preview = true;
            let reply = edit(&mut preview, id, params.clone()).unwrap();
            let (_, a) = read(&mut run);
            let (_, b) = read(&mut preview);
            for g in ["g1", "g2"] {
                assert!(a[g].approx_eq(&b[g], 1e-12), "{id} {g}");
            }
            assert!(reply["warnings"].as_array().unwrap().iter().any(|w| w["code"] == "strong_wheel_on_run"), "{reply}");
            assert!(preview.calls.iter().all(|(c, _)| c != "solid.loft"), "{id}");
        }
    }

    /// The rebuild of the busiest wheel (strong, 80 teeth, 16 wide, 5 planes, keyway, hub, set
    /// screw and nut trap) under a worm's new thread costs at most [`WHEEL_REBUILD_CALLS`], and
    /// that edit stays well under the project's 200 host calls. A new thread is refused when a
    /// gear on the wheel's shaft meshes on (the move would carry that train), or when the worm
    /// drives a second wheel. The busiest wheel given other teeth, its shaft carrying a chain at
    /// the limit of [`MAX_FOLLOW_CALLS`], stays under the margin too; one gear more is refused.
    #[test]
    fn the_worst_worm_edits_stay_within_the_host_call_margin() {
        let centre = json!({"bore_type": "round", "bore_diameter": 5, "keyway": true, "hub": true, "hub_diameter": 16, "hub_height": 8, "set_screw": "M3", "nut_trap": true});
        let worm_params = json!({"type": "worm", "worm_length": 60, "bore_type": "round", "bore_diameter": 5, "keyway": true});
        let wheel_params = with(&centre, json!({"type": "worm_wheel", "teeth": 79, "face_width": 16}));
        // the worm, its wheel, a spur on the wheel's shaft and `n` gears meshing on from it
        let shape = |n: usize| {
            let mut host = FakeHost::default();
            execute(&mut host, "create", &worm_params).unwrap();
            execute(&mut host, "mate", &with(&centre, json!({"gear_id": "g1", "relation": "worm_drive", "size_by": "teeth", "teeth": 80, "own_face_width": true, "face_width": 16}))).unwrap();
            execute(&mut host, "mate", &json!({"gear_id": "g2", "relation": "same_shaft", "side": "above", "gap": 2, "type": "spur", "teeth": 20, "bore_type": "none"})).unwrap();
            for k in 0..n {
                execute(&mut host, "mate", &json!({"gear_id": format!("g{}", k + 3), "size_by": "teeth", "teeth": 20, "bore_type": "none"})).unwrap();
            }
            // a manual page shown, which the edit removes first (its busiest: Hub's)
            execute(&mut host, "manual", &json!({"topic": "hub"})).unwrap();
            host.calls.clear();
            host
        };
        let new_thread = with(&worm_params, json!({"worm_diameter": 22}));
        let mut host = shape(0);
        let reply = edit(&mut host, "g1", new_thread.clone()).unwrap();
        assert_eq!(reply["rebuilt"], json!(["g2"]), "{reply}");
        let first = host.calls.iter().position(|(c, p)| c == "component.activate" && p.to_string().contains("g2")).unwrap();
        let wheel_calls = host.calls[first - 1..].iter().take_while(|(c, _)| c != "storage.set").count();
        assert!(wheel_calls <= WHEEL_REBUILD_CALLS, "{wheel_calls}");
        assert!(host.calls.len() < HOST_CALL_MARGIN, "{} host calls", host.calls.len());
        eprintln!("a new thread under the busiest wheel: {} host calls, {wheel_calls} for the wheel", host.calls.len());
        // a train on the wheel's shaft: refused before anything is built
        let mut host = shape(1);
        let e = refusal(edit(&mut host, "g1", new_thread.clone()));
        assert_eq!(e.field, "worm_diameter");
        assert_eq!(
            e.reason,
            "gear g3 on wheel g2's shaft meshes with g4, and a new pitch diameter moves the wheel's shaft to a new centre distance, \
             which would carry that train with it: delete gear g4's component first, or leave the pitch diameter as it was"
        );
        assert!(built_or_moved_nothing(&host));
        // the wheel's teeth: the chain moves with it, up to the limit
        let n = MAX_FOLLOW_CALLS - 2 - EDITED_WHEEL_CALLS;
        let mut host = shape(n);
        let reply = edit(&mut host, "g2", wheel_params.clone()).unwrap();
        assert_eq!(reply["moved"].as_array().unwrap().len(), n + 2, "{reply}");
        assert!(host.calls.len() + 10 <= HOST_CALL_MARGIN, "{} host calls", host.calls.len());
        eprintln!("the busiest wheel given other teeth, {n} gears beyond: {} host calls", host.calls.len());
        let mut host = shape(n + 1);
        let e = refusal(edit(&mut host, "g2", wheel_params));
        assert_eq!(e.field, "teeth");
        assert!(built_or_moved_nothing(&host));
    }

    /// A worm that drives two wheels keeps its thread: each wheel would be rebuilt.
    #[test]
    fn a_worm_of_two_wheels_keeps_its_thread() {
        let mut host = worm_pair(json!({}), json!({"wheel_kind": "plain"}));
        execute(&mut host, "mate", &json!({"gear_id": "g1", "relation": "worm_drive", "size_by": "teeth", "teeth": 30, "wheel_kind": "plain", "angle": 180})).unwrap();
        host.calls.clear();
        let e = refusal(edit(&mut host, "g1", worm(json!({"starts": 2}))));
        assert_eq!(e.field, "starts");
        assert_eq!(e.reason, "gear g1 drives the wheels g2 and g3, and a new number of starts would rebuild each of them: delete all but one wheel, or leave the starts as they were");
        assert!(built_or_moved_nothing(&host));
        // its length may change: both wheels follow its middle
        edit(&mut host, "g1", worm(json!({"worm_length": 44}))).unwrap();
        worm_pairs_mesh(&mut host);
    }
}
