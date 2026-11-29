//! A 2D check that two placed gears mesh: their mid-plane sections as polygons, turned through
//! one pitch of the picked gear. Lengths in mm, angles in radians.

use crate::dims::cyl_dims;
use crate::outline::{tooth_segments, Seg};
use crate::phase::mid_twist;
use crate::spec::GearSpec;
use std::f64::consts::PI;
use std::ops::Range;

/// Samples through one pitch of the picked gear.
pub const MESH_SAMPLES: usize = 48;

/// Points per arc of the outline polygon.
const ARC_POINTS: usize = 17;

/// How far beyond the other gear's tip circle segments still take part, mm.
const REACH_MARGIN: f64 = 0.5;

type P = [f64; 2];

/// A closed polygon of the whole gear in its own frame, tooth 0 on +x. Its vertices lie on the
/// true outline, so it is a hair inside the gear.
#[derive(Clone, Debug, PartialEq)]
pub struct Outline {
    pub points: Vec<[f64; 2]>,
}

/// The points of one segment in order: a spline as its points, an arc sampled, a line as its ends.
fn segment_points(seg: &Seg) -> Vec<P> {
    match seg {
        Seg::Line { from, to } => vec![*from, *to],
        Seg::Arc { centre: c, from, to } => {
            let r = (from[0] - c[0]).hypot(from[1] - c[1]);
            let a0 = (from[1] - c[1]).atan2(from[0] - c[0]);
            let a1 = (to[1] - c[1]).atan2(to[0] - c[0]);
            let sweep = (a1 - a0).rem_euclid(2.0 * PI);
            let n = ARC_POINTS - 1;
            let mut pts: Vec<P> = (0..=n)
                .map(|i| {
                    let a = a0 + sweep * i as f64 / n as f64;
                    [c[0] + r * a.cos(), c[1] + r * a.sin()]
                })
                .collect();
            pts[0] = *from;
            pts[n] = *to;
            pts
        }
        Seg::Spline { points } => points.clone(),
    }
}

/// The gear's transverse outline (its section at any height, turned by that height's twist).
pub fn gear_outline(spec: &GearSpec) -> Outline {
    let segs = tooth_segments(&cyl_dims(spec), spec.teeth, spec.print.root_fillet);
    let mut tooth: Vec<P> = Vec::new();
    for seg in &segs {
        let pts = segment_points(seg);
        // Consecutive segments share their end points: keep each once.
        let skip = usize::from(!tooth.is_empty());
        tooth.extend(pts.into_iter().skip(skip));
    }
    // The last point is the next tooth's first.
    tooth.pop();
    let pitch = 2.0 * PI / spec.teeth as f64;
    let points = (0..spec.teeth)
        .flat_map(|k| {
            let (s, c) = (pitch * k as f64).sin_cos();
            tooth.iter().map(move |p| [p[0] * c - p[1] * s, p[0] * s + p[1] * c])
        })
        .collect();
    Outline { points }
}

/// A segment with its bounding box.
struct Piece {
    from: P,
    to: P,
    min: P,
    max: P,
}

fn piece(from: P, to: P) -> Piece {
    Piece { from, to, min: [from[0].min(to[0]), from[1].min(to[1])], max: [from[0].max(to[0]), from[1].max(to[1])] }
}

fn pieces(pts: &[P], closed: bool, keep: &dyn Fn(P) -> bool) -> Vec<Piece> {
    let n = pts.len();
    let count = if closed && n > 1 { n } else { n.saturating_sub(1) };
    let kept: Vec<bool> = pts.iter().map(|p| keep(*p)).collect();
    (0..count)
        .filter(|&i| kept[i] || kept[(i + 1) % n])
        .map(|i| piece(pts[i], pts[(i + 1) % n]))
        .collect()
}

/// The distance from `p` to the segment `a`-`b`, or infinity when it is plainly above `bound`.
fn point_to_segment(p: P, a: P, b: P, bound: f64) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
    let (ex, ey) = (p[0] - a[0] - t * dx, p[1] - a[1] - t * dy);
    // The squared distance is cheaper than hypot; the slack is far above its rounding.
    if ex * ex + ey * ey > bound * bound * (1.0 + 1e-6) {
        return f64::INFINITY;
    }
    ex.hypot(ey)
}

/// Twice the signed area of the triangle o, a, b.
fn orient(o: P, a: P, b: P) -> f64 {
    (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
}

/// Whether the segments cross at a point inside both (touching does not count).
fn properly_cross(a: P, b: P, c: P, d: P) -> bool {
    orient(c, d, a) * orient(c, d, b) < 0.0 && orient(a, b, c) * orient(a, b, d) < 0.0
}

/// Smallest distance between two placed polylines, and whether any of their segments cross
/// (the distance is then 0). Only segments with an end point that `keep_a` / `keep_b` accepts
/// take part; with none, the distance is infinite.
pub fn polyline_gap(
    a: &[[f64; 2]],
    a_closed: bool,
    b: &[[f64; 2]],
    b_closed: bool,
    keep_a: &dyn Fn([f64; 2]) -> bool,
    keep_b: &dyn Fn([f64; 2]) -> bool,
) -> (f64, bool) {
    pieces_gap(&pieces(a, a_closed, keep_a), &pieces(b, b_closed, keep_b))
}

/// Smallest distance between two sets of pieces, and whether any of them cross.
fn pieces_gap(sa: &[Piece], sb: &[Piece]) -> (f64, bool) {
    // Sorted by the low end of their boxes along the axis on which they spread more, the pieces of
    // `sb` near a piece of `sa` form a short run: those before it end too early, those after it
    // start too late to be within the best gap so far.
    let spread = |ax: usize| {
        let (lo, hi) = sb.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), t| (lo.min(t.min[ax]), hi.max(t.max[ax])));
        hi - lo
    };
    let ax = if spread(0) >= spread(1) { 0 } else { 1 };
    let by_low_end = |p: &&Piece, q: &&Piece| p.min[ax].total_cmp(&q.min[ax]);
    let mut sorted_a: Vec<&Piece> = sa.iter().collect();
    let mut sorted_b: Vec<&Piece> = sb.iter().collect();
    sorted_a.sort_unstable_by(by_low_end);
    sorted_b.sort_unstable_by(by_low_end);
    let longest = sb.iter().map(|t| t.max[ax] - t.min[ax]).fold(0.0, f64::max);
    let mut best = f64::INFINITY;
    let mut crossed = false;
    // The first piece of `sorted_b` that does not end before the current piece of `sa` starts,
    // less the best gap; it only moves on, as the pieces of `sa` start later and the best shrinks.
    let mut first = 0;
    for s in sorted_a {
        while first < sorted_b.len() && sorted_b[first].min[ax] < s.min[ax] - best - longest {
            first += 1;
        }
        for t in &sorted_b[first..] {
            if t.min[ax] - s.max[ax] > best {
                break;
            }
            // Boxes further apart than the best gap so far can neither be nearer nor cross.
            let apart_x = (t.min[0] - s.max[0]).max(s.min[0] - t.max[0]);
            let apart_y = (t.min[1] - s.max[1]).max(s.min[1] - t.max[1]);
            if apart_x > best || apart_y > best {
                continue;
            }
            if properly_cross(s.from, s.to, t.from, t.to) {
                crossed = true;
                best = 0.0;
                continue;
            }
            best = best.min(point_to_segment(s.from, t.from, t.to, best));
            best = best.min(point_to_segment(s.to, t.from, t.to, best));
            best = best.min(point_to_segment(t.from, s.from, s.to, best));
            best = best.min(point_to_segment(t.to, s.from, s.to, best));
        }
    }
    (best, crossed)
}

#[derive(Clone, Debug, PartialEq)]
pub struct MeshGap {
    /// The smallest gap between the two sections over the samples, mm.
    pub min_gap: f64,
    /// The largest of the samples' smallest gaps, mm.
    pub max_gap: f64,
    /// Whether the sections cross in any sample.
    pub overlap: bool,
}

/// The gap between the mid-plane sections of two external gears on parallel axes, the partner at
/// `centre_distance` and `position_angle` from the picked gear's centre, the gears' faces turned by
/// `picked_rotation` and `partner_rotation`, then both turned together through one pitch of the
/// picked gear in `samples` steps.
pub fn external_mesh_gap(
    picked: &GearSpec,
    partner: &GearSpec,
    centre_distance: f64,
    picked_rotation: f64,
    partner_rotation: f64,
    position_angle: f64,
    samples: usize,
) -> MeshGap {
    let (tip1, tip2) = (cyl_dims(picked).tip_r, cyl_dims(partner).tip_r);
    let (z1, z2) = (picked.teeth as f64, partner.teeth as f64);
    let (s, c) = position_angle.sin_cos();
    let centre = [centre_distance * c, centre_distance * s];
    // A point takes part only within its reach of the other gear's centre.
    let (reach1, reach2) = (tip2 + REACH_MARGIN, tip1 + REACH_MARGIN);
    let side1 = Side::new(gear_outline(picked), picked.teeth, centre_distance, reach1);
    let side2 = Side::new(gear_outline(partner), partner.teeth, centre_distance, reach2);
    let near_partner = |p: P| {
        let (dx, dy) = (p[0] - centre[0], p[1] - centre[1]);
        dx * dx + dy * dy < reach1 * reach1
    };
    let near_picked = |p: P| p[0] * p[0] + p[1] * p[1] < reach2 * reach2;
    let (base1, base2) = (picked_rotation + mid_twist(picked), partner_rotation + mid_twist(partner));
    let mut result = MeshGap { min_gap: f64::INFINITY, max_gap: f64::NEG_INFINITY, overlap: false };
    for i in 0..samples {
        let e = 2.0 * PI / z1 * i as f64 / samples as f64;
        let a = side1.placed_pieces(base1 + e, [0.0, 0.0], position_angle, &near_partner);
        let b = side2.placed_pieces(base2 - e * z1 / z2, centre, position_angle + PI, &near_picked);
        let (g, crossed) = pieces_gap(&a, &b);
        result.min_gap = result.min_gap.min(g);
        result.max_gap = result.max_gap.max(g);
        result.overlap |= crossed;
    }
    result
}

/// One gear's outline as the mesh check uses it: which of its segments can reach the other gear
/// at all, and the angular window about the line of centres outside which none can.
struct Side {
    /// The closed outline; segment `j` runs from point `j` to point `j + 1`.
    points: Vec<P>,
    /// Per segment: whether an end point lies far enough out to reach the other gear.
    far: Vec<bool>,
    teeth: usize,
    /// `None`: every tooth takes part on every sample.
    window: Option<Window>,
}

/// The teeth that can take part, as angles in the gear's own frame.
#[derive(Debug)]
struct Window {
    /// How far a kept point's direction may lie from the line of centres, with one pitch of margin.
    half: f64,
    /// The extent of tooth 0's segments (its points and the next tooth's first point) about +x.
    lo: f64,
    hi: f64,
}

impl Side {
    /// `outline` of a gear with `teeth` teeth whose points take part only within `reach` of the
    /// other gear's centre, `centre_distance` away.
    fn new(outline: Outline, teeth: u32, centre_distance: f64, reach: f64) -> Side {
        let points = outline.points;
        let teeth = teeth as usize;
        let n = points.len();
        // A point's own radius does not change as it turns, so the points that can never reach are
        // left out once, here; a hair of slack so that rounding cannot drop a point the exact test
        // would keep.
        let limit = centre_distance - reach - 1e-9;
        let out: Vec<bool> = points.iter().map(|p| limit <= 0.0 || p[0] * p[0] + p[1] * p[1] >= limit * limit).collect();
        let far = (0..n).map(|j| out[j] || out[(j + 1) % n]).collect();
        let window = tooth_window(&points, teeth, centre_distance, reach);
        Side { points, far, teeth, window }
    }

    /// The ranges of segment indices that can take part when the other gear's centre lies in
    /// direction `towards` in this gear's own frame.
    // `!(x < y)` is meant: it also takes NaN to every tooth.
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    fn candidates(&self, towards: f64) -> Vec<Range<usize>> {
        let n = self.points.len();
        let all = std::iter::once(0..n).collect();
        let Some(w) = &self.window else { return all };
        let per_tooth = n / self.teeth;
        let pitch = 2.0 * PI / self.teeth as f64;
        // Tooth k's segments lie between k pitch + lo and k pitch + hi.
        let first = ((towards - w.half - w.hi) / pitch).ceil();
        let last = ((towards + w.half - w.lo) / pitch).floor();
        if !(last - first + 1.0 < self.teeth as f64) {
            return all;
        }
        let teeth = self.teeth as i64;
        (first as i64..=last as i64)
            .map(|k| {
                let t = k.rem_euclid(teeth) as usize;
                t * per_tooth..(t + 1) * per_tooth
            })
            .collect()
    }

    /// The segments that can take part, turned by `angle` and moved by `offset`, as pieces, those
    /// with an end point `keep` accepts; the other gear's centre lies in direction `towards`.
    fn placed_pieces(&self, angle: f64, offset: P, towards: f64, keep: &dyn Fn(P) -> bool) -> Vec<Piece> {
        let n = self.points.len();
        let (s, c) = angle.sin_cos();
        let place = |p: P| [p[0] * c - p[1] * s + offset[0], p[0] * s + p[1] * c + offset[1]];
        let mut out = Vec::new();
        for range in self.candidates(towards - angle) {
            for j in range.filter(|&j| self.far[j]) {
                let (from, to) = (place(self.points[j]), place(self.points[(j + 1) % n]));
                if keep(from) || keep(to) {
                    out.push(piece(from, to));
                }
            }
        }
        out
    }
}

/// The window of `points` (a closed outline of `teeth` copies of one tooth, tooth 0 about +x)
/// outside which no point lies within `reach` of a centre `centre_distance` away; `None` (every
/// tooth takes part) when the reach covers the gear's centre, the circles do not meet, or the
/// window is half a turn or more.
// `!(x < y)` and the like are meant: NaN gives no window, so every tooth takes part.
#[allow(clippy::neg_cmp_op_on_partial_ord)]
fn tooth_window(points: &[P], teeth: usize, centre_distance: f64, reach: f64) -> Option<Window> {
    let a = centre_distance;
    let per_tooth = points.len() / teeth.max(1);
    if teeth < 2 || per_tooth == 0 || !(a > reach) {
        return None;
    }
    // A point at radius r and angle psi from the line of centres is within reach when
    // r^2 + a^2 - 2 r a cos psi < reach^2, i.e. cos psi > f(r) = (r^2 + a^2 - reach^2) / (2 r a).
    // Such a point has r > a - reach, and no point is beyond the outline's largest radius; f falls
    // to its least value at sqrt(a^2 - reach^2) and rises on either side. Every tooth is tooth 0
    // turned; a hair of slack on the largest radius covers the rounding of the turn.
    let r_max = points[..per_tooth].iter().map(|p| p[0] * p[0] + p[1] * p[1]).fold(0.0, f64::max).sqrt() * (1.0 + 1e-12);
    let r = (a * a - reach * reach).sqrt().clamp(a - reach, r_max.max(a - reach));
    let cos = (r * r + a * a - reach * reach) / (2.0 * r * a);
    if !(cos.abs() < 1.0) {
        return None;
    }
    let pitch = 2.0 * PI / teeth as f64;
    let half = cos.acos() + pitch;
    let angle = |p: &P| p[1].atan2(p[0]);
    let next_first = angle(&points[0]) + pitch;
    let (lo, hi) = points[..per_tooth]
        .iter()
        .map(angle)
        .chain([next_first])
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), t| (lo.min(t), hi.max(t)));
    // Past half a turn the window saves little and the tooth extent may wrap: every tooth instead.
    if !(2.0 * half < PI && hi - lo < PI) {
        return None;
    }
    Some(Window { half, lo, hi })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::{mesh_partner, parallel_geometry, PartnerRequest};
    use crate::phase::external_phase;
    use crate::spec::{GearSpec, GearType, Hand, ShiftMode};
    use std::f64::consts::PI;

    fn spur(teeth: u32, shift: ShiftMode) -> GearSpec {
        let mut s = GearSpec { teeth, shift, ..GearSpec::default() };
        s.print.backlash = 0.1;
        s.print.root_fillet = false;
        s
    }

    fn helical(teeth: u32, hand: Hand, shift: ShiftMode, width: f64) -> GearSpec {
        GearSpec { gear_type: GearType::Helical, helix_angle_deg: 20.0, hand, face_width: width, ..spur(teeth, shift) }
    }

    fn with_fillet(s: &GearSpec, root_fillet: bool) -> GearSpec {
        let mut s = s.clone();
        s.print.root_fillet = root_fillet;
        s
    }

    /// The pair placed as `mate` places it: at its working centre distance, in phase.
    fn gap(picked: &GearSpec, partner: &GearSpec, theta_deg: f64, psi_deg: f64) -> MeshGap {
        let (theta, psi) = (theta_deg.to_radians(), psi_deg.to_radians());
        let a_w = parallel_geometry(picked, partner).centre_distance;
        let phi = external_phase(picked, partner, psi, theta);
        external_mesh_gap(picked, partner, a_w, psi, phi, theta, MESH_SAMPLES)
    }

    #[test]
    fn reference_pairs_have_half_the_backlash_on_each_flank() {
        let spur_half = 0.1 * 20f64.to_radians().cos() / 2.0;
        let helical_half = 0.1 * 21.172832f64.to_radians().cos() / 2.0;
        assert!((spur_half - 0.046985).abs() < 1e-6);
        assert!((helical_half - 0.046625).abs() < 1e-6);
        // (picked, partner, theta, psi in degrees, expected gap)
        let cases = [
            (spur(20, ShiftMode::None), spur(40, ShiftMode::None), 0.0, 0.0, spur_half),
            (spur(20, ShiftMode::None), spur(40, ShiftMode::None), 37.0, 11.0, spur_half),
            (spur(10, ShiftMode::Auto), spur(20, ShiftMode::Auto), 0.0, 0.0, spur_half),
            (spur(10, ShiftMode::Auto), spur(10, ShiftMode::Auto), 0.0, 0.0, spur_half),
            (spur(20, ShiftMode::Manual(0.5)), spur(20, ShiftMode::None), 0.0, 0.0, spur_half),
            (
                helical(12, Hand::Right, ShiftMode::Auto, 10.0),
                helical(30, Hand::Left, ShiftMode::Auto, 10.0),
                0.0,
                0.0,
                helical_half,
            ),
            (
                helical(20, Hand::Right, ShiftMode::None, 10.0),
                helical(30, Hand::Left, ShiftMode::None, 6.0),
                30.0,
                7.0,
                helical_half,
            ),
        ];
        for (picked, partner, theta, psi, expected) in cases {
            for root_fillet in [false, true] {
                let (a, b) = (with_fillet(&picked, root_fillet), with_fillet(&partner, root_fillet));
                let g = gap(&a, &b, theta, psi);
                let what = format!("z{} + z{} theta {theta} psi {psi} fillet {root_fillet}: {g:?}", a.teeth, b.teeth);
                assert!(!g.overlap, "{what}");
                assert!((g.min_gap - expected).abs() < 0.001, "{what}");
                assert!((g.max_gap - expected).abs() < 0.001, "{what}");
            }
        }
    }

    fn rotate(p: P, a: f64) -> P {
        let (s, c) = a.sin_cos();
        [p[0] * c - p[1] * s, p[0] * s + p[1] * c]
    }

    /// `external_mesh_gap` the plain way: every point turned on every sample, then every reachable
    /// segment of one gear against every reachable segment of the other.
    fn reference_mesh_gap(
        picked: &GearSpec,
        partner: &GearSpec,
        centre_distance: f64,
        picked_rotation: f64,
        partner_rotation: f64,
        position_angle: f64,
        samples: usize,
    ) -> MeshGap {
        let (p1, p2) = (gear_outline(picked), gear_outline(partner));
        let (tip1, tip2) = (cyl_dims(picked).tip_r, cyl_dims(partner).tip_r);
        let (z1, z2) = (picked.teeth as f64, partner.teeth as f64);
        let (s, c) = position_angle.sin_cos();
        let centre = [centre_distance * c, centre_distance * s];
        let near_partner = |p: P| (p[0] - centre[0]).hypot(p[1] - centre[1]) < tip2 + REACH_MARGIN;
        let near_picked = |p: P| p[0].hypot(p[1]) < tip1 + REACH_MARGIN;
        let (base1, base2) = (picked_rotation + mid_twist(picked), partner_rotation + mid_twist(partner));
        let mut result = MeshGap { min_gap: f64::INFINITY, max_gap: f64::NEG_INFINITY, overlap: false };
        for i in 0..samples {
            let e = 2.0 * PI / z1 * i as f64 / samples as f64;
            let a: Vec<P> = p1.points.iter().map(|p| rotate(*p, base1 + e)).collect();
            let b: Vec<P> = p2
                .points
                .iter()
                .map(|p| {
                    let q = rotate(*p, base2 - e * z1 / z2);
                    [q[0] + centre[0], q[1] + centre[1]]
                })
                .collect();
            let (g, crossed) = reference_gap(&a, &b, &near_partner, &near_picked);
            result.min_gap = result.min_gap.min(g);
            result.max_gap = result.max_gap.max(g);
            result.overlap |= crossed;
        }
        result
    }

    /// The smallest distance between two closed polygons and whether they cross, every segment of
    /// one against every segment of the other: nothing sorted, pruned or shared with the fast path.
    /// Only segments with an end point that `keep_a` / `keep_b` accepts take part, as there.
    fn reference_gap(a: &[P], b: &[P], keep_a: &dyn Fn(P) -> bool, keep_b: &dyn Fn(P) -> bool) -> (f64, bool) {
        let segments = |pts: &[P], keep: &dyn Fn(P) -> bool| -> Vec<(P, P)> {
            let n = pts.len();
            (0..n).map(|i| (pts[i], pts[(i + 1) % n])).filter(|&(p, q)| keep(p) || keep(q)).collect()
        };
        let to_segment = |p: P, (a, b): (P, P)| {
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let len2 = dx * dx + dy * dy;
            let t = if len2 > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
            (p[0] - a[0] - t * dx).hypot(p[1] - a[1] - t * dy)
        };
        let side = |o: P, p: P, q: P| (p[0] - o[0]) * (q[1] - o[1]) - (p[1] - o[1]) * (q[0] - o[0]);
        let (sa, sb) = (segments(a, keep_a), segments(b, keep_b));
        let (mut best, mut crossed) = (f64::INFINITY, false);
        for &(p, q) in &sa {
            for &(u, v) in &sb {
                if side(u, v, p) * side(u, v, q) < 0.0 && side(p, q, u) * side(p, q, v) < 0.0 {
                    crossed = true;
                    best = 0.0;
                } else {
                    let d = to_segment(p, (u, v)).min(to_segment(q, (u, v))).min(to_segment(u, (p, q))).min(to_segment(v, (p, q)));
                    best = best.min(d);
                }
            }
        }
        (best, crossed)
    }

    /// A gear of each family the guard checks, module 2, face width 10.
    fn of_family(family: usize, teeth: u32, hand: Hand, shift: ShiftMode) -> GearSpec {
        let s = helical(teeth, hand, shift, 10.0);
        match family {
            0 => GearSpec { gear_type: GearType::Spur, hand: Hand::Right, ..s },
            1 => s,
            2 => GearSpec { helix_angle_deg: 35.0, ..s },
            3 => GearSpec { gear_type: GearType::Herringbone, ..s },
            _ => GearSpec { gear_type: GearType::DoubleHelical, groove_width: 3.0, ..s },
        }
    }

    /// (picked, partner, position angle theta and picked rotation psi in degrees, extra turn of
    /// the partner in its pitches beyond the phase)
    type Case = (GearSpec, GearSpec, f64, f64, f64);

    /// Compares the windowed check with the reference on each case and fillet setting, at
    /// `samples` samples; gives the counts of comparisons, collisions and clear meshes.
    fn compare_with_reference(cases: &[Case], fillets: &[bool], samples: usize) -> (usize, usize, usize) {
        let (mut compared, mut overlapping, mut clear) = (0, 0, 0);
        for (picked, partner, theta_deg, psi_deg, turn) in cases {
            for &root_fillet in fillets {
                let (a, b) = (with_fillet(picked, root_fillet), with_fillet(partner, root_fillet));
                let (theta, psi) = (theta_deg.to_radians(), psi_deg.to_radians());
                let a_w = parallel_geometry(&a, &b).centre_distance;
                let what = format!(
                    "{:?} z{} + z{} theta {theta_deg} psi {psi_deg} turn {turn} fillet {root_fillet} samples {samples}",
                    a.gear_type, a.teeth, b.teeth
                );
                assert!(a_w.is_finite(), "{what}");
                let phi = external_phase(&a, &b, psi, theta) + turn * 2.0 * PI / b.teeth as f64;
                let new = external_mesh_gap(&a, &b, a_w, psi, phi, theta, samples);
                let old = reference_mesh_gap(&a, &b, a_w, psi, phi, theta, samples);
                let what = format!("{what}: {new:?} != {old:?}");
                assert!(old.min_gap.is_finite() && old.max_gap.is_finite(), "{what}");
                assert_eq!(new.overlap, old.overlap, "{what}");
                assert!((new.min_gap - old.min_gap).abs() < 1e-12, "{what}");
                assert!((new.max_gap - old.max_gap).abs() < 1e-12, "{what}");
                compared += 1;
                overlapping += usize::from(old.overlap);
                clear += usize::from(!old.overlap && old.min_gap > 0.0);
            }
        }
        (compared, overlapping, clear)
    }

    /// Fewer samples than the guard's keep the reference's cost down; both checks see the same
    /// samples. `the_windowed_check_at_the_guard_sample_count` runs the guard's own count.
    const BROAD_SAMPLES: usize = 12;

    /// One family's broad set (`of_family`): very unequal pairs, equal small ones, the extremes,
    /// shifted pairs and undercut pinions the guard refuses, at position angles round the whole
    /// turn, picked rotations within a few pitches, and partner turns of 0, 1/4 and 1/2 pitch (1/2
    /// puts its teeth on the picked gear's, so collisions are among the cases too).
    fn broad_cases(family: usize) -> Vec<Case> {
        let (auto, none) = (ShiftMode::Auto, ShiftMode::None);
        let pairs = [
            (4, 40, auto.clone(), auto.clone()),
            (4, 4, auto.clone(), auto.clone()),
            (5, 400, auto.clone(), auto.clone()),
            (400, 5, auto.clone(), auto.clone()),
            (6, 6, auto.clone(), auto.clone()),
            (7, 20, none.clone(), none.clone()),
            (8, 40, none.clone(), none.clone()),
            (10, 10, auto.clone(), auto.clone()),
            (12, 30, ShiftMode::Manual(0.4), ShiftMode::Manual(0.1)),
            (17, 100, auto.clone(), none.clone()),
            (20, 40, none.clone(), none.clone()),
            (25, 25, ShiftMode::Manual(-0.2), ShiftMode::Manual(0.3)),
            (41, 100, auto.clone(), auto.clone()),
            (100, 400, none.clone(), none.clone()),
            (250, 400, none.clone(), none.clone()),
            (400, 400, auto, none),
        ];
        let turns = [0.0, 0.25, 0.5];
        pairs
            .iter()
            .enumerate()
            .map(|(i, (z1, z2, shift1, shift2))| {
                let k = family * pairs.len() + i;
                let (hand1, hand2) = if k.is_multiple_of(2) { (Hand::Right, Hand::Left) } else { (Hand::Left, Hand::Right) };
                let picked = of_family(family, *z1, hand1, shift1.clone());
                let partner = of_family(family, *z2, hand2, shift2.clone());
                (picked, partner, (k * 37 % 360) as f64 - 180.0, (k * 11 % 23) as f64, turns[k % turns.len()])
            })
            .collect()
    }

    fn check_family(family: usize) {
        let (compared, overlapping, clear) = compare_with_reference(&broad_cases(family), &[false, true], BROAD_SAMPLES);
        assert_eq!(compared, 32);
        // Collisions, not only clean meshes, and clean meshes, not only collisions.
        assert!(overlapping >= 4 && clear >= 4, "family {family}: {overlapping} overlapping, {clear} clear");
    }

    // One test per family, so that they run in parallel.
    #[test]
    fn the_windowed_check_matches_the_reference_spur() {
        check_family(0);
    }

    #[test]
    fn the_windowed_check_matches_the_reference_helical_20() {
        check_family(1);
    }

    #[test]
    fn the_windowed_check_matches_the_reference_helical_35() {
        check_family(2);
    }

    #[test]
    fn the_windowed_check_matches_the_reference_herringbone() {
        check_family(3);
    }

    #[test]
    fn the_windowed_check_matches_the_reference_double_helical() {
        check_family(4);
    }

    #[test]
    fn the_windowed_check_matches_the_reference_unequal_widths_and_angles() {
        let (auto, none) = (ShiftMode::Auto, ShiftMode::None);
        // Unequal face widths change the mid-plane twist, so the rotations.
        let cases = [
            (helical(20, Hand::Right, none.clone(), 10.0), helical(30, Hand::Left, none.clone(), 6.0), 30.0, 7.0, 0.0),
            (helical(20, Hand::Left, auto.clone(), 6.0), helical(30, Hand::Right, auto.clone(), 10.0), -45.0, 3.0, 0.5),
            (helical(6, Hand::Left, auto.clone(), 8.0), helical(60, Hand::Right, auto.clone(), 8.0), 90.0, 0.0, 0.0),
            (helical(6, Hand::Right, auto.clone(), 4.0), helical(60, Hand::Left, auto.clone(), 8.0), 120.0, 2.0, 0.25),
            (spur(20, none.clone()), spur(40, none.clone()), 37.0, 11.0, 0.0),
            (spur(5, auto.clone()), spur(400, auto.clone()), 120.0, 3.0, 0.0),
            (spur(10, auto.clone()), spur(20, auto.clone()), -45.0, 2.0, 0.0),
            (spur(30, ShiftMode::Manual(-0.3)), spur(50, ShiftMode::Manual(0.3)), 200.0, 0.0, 0.0),
            (spur(400, auto.clone()), spur(400, auto), 90.0, 0.0, 0.25),
        ];
        let (compared, overlapping, _) = compare_with_reference(&cases, &[false, true], BROAD_SAMPLES);
        assert_eq!(compared, 18);
        assert!(overlapping >= 2, "{overlapping}");
    }

    #[test]
    fn the_windowed_check_at_the_guard_sample_count() {
        let (auto, none) = (ShiftMode::Auto, ShiftMode::None);
        let dh = |z, hand| of_family(4, z, hand, ShiftMode::Auto);
        // Small pinions, very unequal pairs, shifted pairs and colliding ones (an undercut pinion,
        // half a pitch out of phase).
        let cases = [
            (spur(4, auto.clone()), spur(40, auto.clone()), 0.0, 0.0, 0.0),
            (spur(5, auto.clone()), spur(400, auto.clone()), 120.0, 3.0, 0.0),
            (spur(8, none.clone()), spur(40, none.clone()), 0.0, 0.0, 0.0),
            (spur(12, ShiftMode::Manual(0.4)), spur(30, ShiftMode::Manual(0.1)), -45.0, 2.0, 0.0),
            (spur(25, ShiftMode::Manual(-0.2)), spur(25, ShiftMode::Manual(0.3)), 200.0, 0.0, 0.5),
            (spur(20, none.clone()), spur(40, none.clone()), 37.0, 11.0, 0.5),
            (helical(6, Hand::Left, auto.clone(), 8.0), helical(60, Hand::Right, auto.clone(), 8.0), 90.0, 0.0, 0.0),
            (helical(20, Hand::Right, none.clone(), 10.0), helical(30, Hand::Left, none, 6.0), 30.0, 7.0, 0.0),
            (of_family(3, 10, Hand::Right, auto.clone()), of_family(3, 10, Hand::Left, auto), 0.0, 5.0, 0.25),
            (dh(17, Hand::Left), dh(100, Hand::Right), -120.0, 1.0, 0.0),
        ];
        let (compared, overlapping, clear) = compare_with_reference(&cases, &[false, true], MESH_SAMPLES);
        assert_eq!(compared, 20);
        assert!(overlapping >= 4 && clear >= 4, "{overlapping} overlapping, {clear} clear");
    }

    #[test]
    fn the_window_keeps_few_teeth_of_a_large_gear() {
        let (picked, partner) = (spur(400, ShiftMode::None), spur(400, ShiftMode::None));
        let a_w = parallel_geometry(&picked, &partner).centre_distance;
        let reach = cyl_dims(&partner).tip_r + REACH_MARGIN;
        let side = Side::new(gear_outline(&picked), picked.teeth, a_w, reach);
        let per_tooth = side.points.len() / 400;
        let window = side.window.as_ref().expect("a window");
        // The tip circle meets the partner's reach 6.1 degrees from the line of centres, 6.8 teeth;
        // with a pitch of margin on each side and whole teeth, at most 17 of the 400 take part.
        for towards in [0.0, 1.0, -2.5, 100.0] {
            let kept: usize = side.candidates(towards).iter().map(|r| r.len()).sum();
            assert!(kept > 0 && kept <= 17 * per_tooth, "towards {towards}: {kept} of {}, {window:?}", side.points.len());
        }
        // A 5 tooth pinion with the 400 tooth gear: its window is more than half a turn, so every
        // tooth takes part; the big gear's window for the pinion's reach is narrow.
        let small = spur(5, ShiftMode::Auto);
        let a_w = parallel_geometry(&small, &partner).centre_distance;
        let side = Side::new(gear_outline(&small), small.teeth, a_w, reach);
        assert!(side.window.is_none(), "{:?}", side.window);
        let side = Side::new(gear_outline(&partner), partner.teeth, a_w, cyl_dims(&small).tip_r + REACH_MARGIN);
        let kept: usize = side.candidates(0.0).iter().map(|r| r.len()).sum();
        assert!(kept > 0 && kept <= 5 * per_tooth, "{kept}, {:?}", side.window);
        // A reach beyond the centre distance leaves every tooth in.
        let side = Side::new(gear_outline(&small), small.teeth, 10.0, 11.0);
        assert!(side.window.is_none());
        assert_eq!(side.candidates(0.3).iter().map(|r| r.len()).sum::<usize>(), side.points.len());
    }

    #[test]
    fn pairs_at_the_tooth_count_extremes_pass_the_guard() {
        // A 4 tooth gear is valid with Auto shift at a 45 degree helix (at 20 it comes to a point).
        let z4 = GearSpec { helix_angle_deg: 45.0, ..helical(4, Hand::Right, ShiftMode::Auto, 10.0) };
        let z20 = GearSpec { helix_angle_deg: 45.0, ..helical(20, Hand::Left, ShiftMode::Auto, 10.0) };
        let cases = [(z4, z20), (spur(400, ShiftMode::Auto), spur(400, ShiftMode::Auto))];
        for (picked, partner) in cases {
            for root_fillet in [false, true] {
                let (a, b) = (with_fillet(&picked, root_fillet), with_fillet(&partner, root_fillet));
                let what = format!("z{} + z{} fillet {root_fillet}", a.teeth, b.teeth);
                assert_eq!(a.validate(), Ok(()), "{what}");
                assert_eq!(b.validate(), Ok(()), "{what}");
                let pair = crate::mesh::check_external(&a, &b);
                assert!(pair.is_ok(), "{what}: {pair:?}");
                // Half the transverse backlash, times cos alpha_t, on each flank.
                let expected = a.print.backlash / 2.0 * cyl_dims(&a).alpha_t.cos();
                let g = gap(&a, &b, 0.0, 0.0);
                assert!(!g.overlap, "{what}: {g:?}");
                assert!((g.min_gap - expected).abs() < 0.001, "{what}: {g:?}, expected {expected}");
                assert!((g.max_gap - expected).abs() < 0.001, "{what}: {g:?}, expected {expected}");
            }
        }
    }

    #[test]
    fn half_a_pitch_out_of_phase_collides() {
        let (picked, partner) = (spur(20, ShiftMode::None), spur(40, ShiftMode::None));
        let a_w = parallel_geometry(&picked, &partner).centre_distance;
        let phi = external_phase(&picked, &partner, 0.0, 0.0) + PI / 40.0;
        let g = external_mesh_gap(&picked, &partner, a_w, 0.0, phi, 0.0, MESH_SAMPLES);
        assert!(g.overlap, "{g:?}");
    }

    #[test]
    fn no_backlash_touches_without_overlap() {
        let mut picked = spur(20, ShiftMode::None);
        picked.print.backlash = 0.0;
        let partner = GearSpec { teeth: 40, ..picked.clone() };
        let g = gap(&picked, &partner, 0.0, 0.0);
        assert!(!g.overlap, "{g:?}");
        assert!(g.min_gap > 0.0 && g.min_gap < 0.0005, "{g:?}");
    }

    #[test]
    fn ordinary_pairs_pass_the_guard() {
        for (gear_type, helix) in [(GearType::Spur, 20.0), (GearType::Helical, 20.0), (GearType::Helical, 35.0)] {
            for z1 in [10, 17, 41] {
                for z2 in [20, 100] {
                    for backlash in [0.1, 0.0] {
                        let mut picked = GearSpec {
                            gear_type: gear_type.clone(),
                            helix_angle_deg: helix,
                            hand: Hand::Right,
                            ..spur(z1, ShiftMode::Auto)
                        };
                        picked.print.backlash = backlash;
                        picked.print.root_fillet = true;
                        let req = PartnerRequest {
                            gear_type: None,
                            teeth: z2,
                            face_width: None,
                            centre: picked.centre.clone(),
                            bore_oversize: 0.2,
                            tooth_chamfer: 0.0,
                            root_fillet: true,
                        };
                        let result = mesh_partner(&picked, &req);
                        assert!(
                            result.is_ok(),
                            "{gear_type:?} {helix} z{z1} + z{z2} backlash {backlash}: {:?}",
                            result.unwrap_err()
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_guard_refuses_a_collision_the_rules_miss() {
        // An unshifted 8 tooth pinion: the partner's tips reach below the pinion's base circle,
        // where its flank is a radial line, not the undercut a cutter would leave.
        let (picked, partner) = (spur(8, ShiftMode::None), spur(40, ShiftMode::None));
        let pair = parallel_geometry(&picked, &partner);
        assert!(pair.tip_clearance > 0.0 && pair.contact_ratio >= 1.0, "{pair:?}");
        assert!(gap(&picked, &partner, 0.0, 0.0).overlap);
        let e = crate::mesh::check_external(&picked, &partner).unwrap_err();
        assert_eq!(e.field, "teeth");
        assert_eq!(
            e.reason,
            "the teeth of this pair would collide: the 8-tooth gear has too little profile shift and is undercut; \
             use automatic profile shift on the 8-tooth gear"
        );
    }

    /// Shoelace area of a closed polygon.
    fn polygon_area(p: &[[f64; 2]]) -> f64 {
        let n = p.len();
        0.5 * (0..n).map(|i| p[i][0] * p[(i + 1) % n][1] - p[(i + 1) % n][0] * p[i][1]).sum::<f64>()
    }

    #[test]
    fn gear_outline_area_matches_outline_area() {
        let s = spur(20, ShiftMode::None);
        let area = polygon_area(&gear_outline(&s).points);
        assert!((area - 1221.6615).abs() < 0.5, "{area}");
    }

    #[test]
    fn polyline_gap_of_open_and_closed_polylines() {
        let all = |_: [f64; 2]| true;
        let square = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        // An open line right of the square, 0.5 away; its last point is the nearest.
        let line = [[3.0, 2.0], [2.0, 0.5], [1.5, 0.5]];
        assert_eq!(polyline_gap(&square, true, &line, false, &all, &all), (0.5, false));
        // The square's closing edge (x = 0) is 0.25 from this point pair.
        let left = [[-0.25, 0.5], [-2.0, 0.5]];
        assert_eq!(polyline_gap(&square, true, &left, false, &all, &all), (0.25, false));
        // Open, the square has no edge at x = 0: the nearest are its corners on that side.
        let (g, _) = polyline_gap(&square, false, &left, false, &all, &all);
        assert!((g - 0.25f64.hypot(0.5)).abs() < 1e-12, "{g}");
        // A line through the square crosses it.
        let through = [[0.5, -1.0], [0.5, 2.0]];
        assert_eq!(polyline_gap(&square, true, &through, false, &all, &all), (0.0, true));
        // Only the square's edges with an end point at y = 1 take part: the top and both sides.
        // The line still crosses the top; a shorter one crosses only the bottom, which is left out.
        let top_only = |p: [f64; 2]| p[1] > 0.5;
        assert_eq!(polyline_gap(&square, true, &through, false, &top_only, &all), (0.0, true));
        let low = [[0.5, -1.0], [0.5, 0.25]];
        let (g, crossed) = polyline_gap(&square, true, &low, false, &top_only, &all);
        assert!(!crossed);
        assert!((g - 0.5).abs() < 1e-12, "{g}");
    }
}
