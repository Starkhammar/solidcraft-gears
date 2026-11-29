//! A 2D check that two placed gears mesh: their mid-plane sections as polygons, turned through
//! one pitch of the picked gear. Lengths in mm, angles in radians.

use crate::dims::{cyl_dims, ring_virtual};
use crate::outline::{tooth_segments, Seg};
use crate::phase::mid_twist;
use crate::rack::{rack_points, rack_shear, rack_space_x};
use crate::spec::{GearSpec, GearType};
use std::cell::Cell;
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

/// The gear's transverse outline (its section at any height, turned by that height's twist). A
/// ring gear's is its virtual gear's: the boundary of its hole, space 0 on +x.
pub fn gear_outline(spec: &GearSpec) -> Outline {
    let segs = match spec.gear_type {
        GearType::Ring => tooth_segments(&cyl_dims(&ring_virtual(spec)), spec.teeth, false),
        _ => tooth_segments(&cyl_dims(spec), spec.teeth, spec.print.root_fillet),
    };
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

/// How close two outlines may come, or how far across each other, and still only touch, mm:
/// rounding, far below anything a printer makes. Two flanks without backlash meet at a point,
/// and whether the numbers then put them a hair apart or a hair across is chance.
pub(crate) const TOUCH: f64 = 1e-9;

/// Whether two placed sections interfere, by the one rule every pair check uses: the sections'
/// crossing flag, which [`pieces_gap_counted`] sets when two segments cross by more than
/// [`TOUCH`] ([`crossing`]) or when a vertex of either outline lies inside the other by more than
/// [`TOUCH`] (found where the boundaries only touch: [`vertex_inside`]). Anything less is
/// touching, which is clear: a pair without backlash touches. The least gap is a distance and
/// never negative, so `min_gap < -TOUCH` cannot fire; it is kept so that a gap that ever became
/// signed would be judged by the same tolerance.
pub(crate) fn sections_interfere(min_gap: f64, crossed: bool) -> bool {
    crossed || min_gap < -TOUCH
}

/// How two segments meet.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Crossing {
    /// They do not cross (they may touch end to segment, which the distances see as 0).
    Apart,
    /// Each one's ends lie on opposite sides of the other's line, but an end lies within
    /// [`TOUCH`] of the other's line: rounding decides whether they cross, so they touch.
    Touch,
    /// They cross at a point inside both, each one's ends more than [`TOUCH`] from the other's
    /// line.
    Across,
}

/// How the segments a-b and c-d meet.
fn crossing(a: P, b: P, c: P, d: P) -> Crossing {
    let (o1, o2) = (orient(c, d, a), orient(c, d, b));
    let (o3, o4) = (orient(a, b, c), orient(a, b, d));
    if !(o1 * o2 < 0.0 && o3 * o4 < 0.0) {
        return Crossing::Apart;
    }
    // orient is the distance from the line times the segment's length.
    let (cd, ab) = ((d[0] - c[0]).hypot(d[1] - c[1]), (b[0] - a[0]).hypot(b[1] - a[1]));
    if o1.abs().min(o2.abs()) > TOUCH * cd && o3.abs().min(o4.abs()) > TOUCH * ab {
        Crossing::Across
    } else {
        Crossing::Touch
    }
}

/// +1 when a closed outline runs counter-clockwise (its inside on the left of each segment), -1
/// when clockwise: twice its signed area's sign.
fn orientation(points: &[P]) -> f64 {
    let n = points.len();
    let area: f64 = (0..n).map(|i| points[i][0] * points[(i + 1) % n][1] - points[(i + 1) % n][0] * points[i][1]).sum();
    if area >= 0.0 {
        1.0
    } else {
        -1.0
    }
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

/// Whether two closed polygons (each point once, either orientation; each the inside of its
/// material) interfere by the rule every pair check uses ([`sections_interfere`]): every
/// segment of each takes part.
#[cfg(test)]
pub(crate) fn closed_polygons_interfere(a: &[P], b: &[P]) -> bool {
    let all = |_: P| true;
    let materials = Some((orientation(a), orientation(b)));
    let (gap, crossed, _) = pieces_gap_counted(&pieces(a, true, &all), &pieces(b, true, &all), materials);
    sections_interfere(gap, crossed)
}

/// Smallest distance between two sets of pieces, and whether any of them cross (by more than
/// [`TOUCH`]). No vertex test: the pieces' material sides are not known here.
fn pieces_gap(sa: &[Piece], sb: &[Piece]) -> (f64, bool) {
    let (gap, crossed, _) = pieces_gap_counted(sa, sb, None);
    (gap, crossed)
}

/// [`pieces_gap`], and how many pairs of pieces it compared (its work beyond sorting).
///
/// With `materials` (+1 when a side's material lies left of its pieces, from -> to, -1 when
/// right), the sections also interfere when a vertex of either lies inside the other by more
/// than [`TOUCH`]. Two outlines that overlap without any crossing counted have boundaries that
/// meet only where a crossing is a [`Crossing::Touch`] or where a vertex lies on the other's
/// segment (a distance of 0); and an overlap whose boundaries meet so has a vertex of one outline
/// strictly inside the other (an edge of one running between two such meeting points through
/// the other's inside makes the other's boundary on that side pass through the first's inside,
/// with a vertex there, or the two edges are the same and nothing overlaps). So the vertices
/// are tested only on a sample whose boundaries touch: one with a `Touch` or a least gap within
/// [`TOUCH`]. That costs nothing at ordinary backlash, where the least gap is far above it.
fn pieces_gap_counted(sa: &[Piece], sb: &[Piece], materials: Option<(f64, f64)>) -> (f64, bool, usize) {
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
    let longest = |set: &[Piece]| set.iter().map(|t| t.max[ax] - t.min[ax]).fold(0.0, f64::max);
    let longest_b = longest(sb);
    let mut best = f64::INFINITY;
    let mut crossed = false;
    let mut touched = false;
    let mut compared = 0;
    // The first piece of `sorted_b` that does not end before the current piece of `sa` starts,
    // less the best gap; it only moves on, as the pieces of `sa` start later and the best shrinks.
    let mut first = 0;
    for s in &sorted_a {
        while first < sorted_b.len() && sorted_b[first].min[ax] < s.min[ax] - best - longest_b {
            first += 1;
        }
        for t in &sorted_b[first..] {
            if t.min[ax] - s.max[ax] > best {
                break;
            }
            compared += 1;
            // Boxes further apart than the best gap so far can neither be nearer nor cross.
            let apart_x = (t.min[0] - s.max[0]).max(s.min[0] - t.max[0]);
            let apart_y = (t.min[1] - s.max[1]).max(s.min[1] - t.max[1]);
            if apart_x > best || apart_y > best {
                continue;
            }
            match crossing(s.from, s.to, t.from, t.to) {
                Crossing::Across => {
                    crossed = true;
                    best = 0.0;
                    continue;
                }
                Crossing::Touch => touched = true,
                Crossing::Apart => {}
            }
            best = best.min(point_to_segment(s.from, t.from, t.to, best));
            best = best.min(point_to_segment(s.to, t.from, t.to, best));
            best = best.min(point_to_segment(t.from, s.from, s.to, best));
            best = best.min(point_to_segment(t.to, s.from, s.to, best));
        }
    }
    if let (false, Some((material_a, material_b))) = (crossed, materials) {
        if touched || best <= TOUCH {
            let (inside_b, looked_b) = vertex_inside(sa, &Sorted { pieces: &sorted_b, ax, longest: longest_b }, material_b);
            let (inside_a, looked_a) =
                if inside_b { (false, 0) } else { vertex_inside(sb, &Sorted { pieces: &sorted_a, ax, longest: longest(sa) }, material_a) };
            compared += looked_a + looked_b;
            if inside_a || inside_b {
                crossed = true;
                best = 0.0;
            }
        }
    }
    (best, crossed, compared)
}

/// Whether an end point of `points_of`'s pieces lies inside the material of `other` (on the side
/// `material` names of its pieces) by more than [`TOUCH`], and how many pieces it looked at.
///
/// A point's depth inside or outside an outline is its distance to the nearest point of the
/// outline's boundary, its sign the side of that nearest feature: of the segments nearest to the
/// point (several share a vertex), the one whose line lies farthest from the point gives the
/// side. At a vertex where two segments meet, the point lies in the region where the vertex is
/// nearest, and the farther line's side is the outline's (at a convex corner both lines may not
/// agree; the farther one is right). Only `other`'s kept pieces are at hand, so only depths below
/// [`REACH_MARGIN`] are judged: a segment of the other outline that comes within the margin of a
/// point of this one is a kept piece (the keep and window rules keep every segment that can come
/// within the margin of the other gear: a point beyond a ring's or a rack's reach line has a kept
/// end, the farthest point of a segment being an end, and a point within a gear's reach has one,
/// its nearest point to that gear's centre being an end for the outlines' short segments), so
/// below the margin the nearest kept piece is the nearest piece. A vertex deeper than the margin
/// with no shallower one and no counted crossing is not seen.
///
/// Each vertex is tested once (consecutive pieces share an end), only when it lies within the
/// margin of the other side's pieces' box, against those pieces as [`pieces_gap_counted`] sorted
/// them; the count is of vertices tested and pieces looked at.
fn vertex_inside(points_of: &[Piece], other: &Sorted, material: f64) -> (bool, usize) {
    let sorted = other.pieces;
    if sorted.is_empty() {
        return (false, 0);
    }
    let (ax, cross_ax) = (other.ax, 1 - other.ax);
    let reach = REACH_MARGIN;
    // The other side's pieces' box, grown by the margin: no vertex outside it can be within it.
    let (lo, hi) = sorted.iter().fold(([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]), |(lo, hi), t| {
        ([lo[0].min(t.min[0]), lo[1].min(t.min[1])], [hi[0].max(t.max[0]), hi[1].max(t.max[1])])
    });
    let within = |p: P| (0..2).all(|i| p[i] > lo[i] - reach && p[i] < hi[i] + reach);
    // Each vertex once: a piece's start, and its end where the next piece does not start there.
    let vertices = points_of.iter().enumerate().flat_map(|(i, s)| {
        let shared = points_of.get(i + 1).is_some_and(|next| next.from == s.to);
        std::iter::once(s.from).chain((!shared).then_some(s.to))
    });
    let mut looked = 0;
    for p in vertices.filter(|&p| within(p)) {
        looked += 1;
        let start = sorted.partition_point(|t| t.min[ax] < p[ax] - reach - other.longest);
        // The nearest distance so far and the farthest line among the pieces at it.
        let (mut nearest, mut side) = (reach, 0.0_f64);
        for t in &sorted[start..] {
            if t.min[ax] > p[ax] + nearest {
                break;
            }
            looked += 1;
            if t.min[cross_ax] > p[cross_ax] + nearest || t.max[cross_ax] < p[cross_ax] - nearest || t.max[ax] < p[ax] - nearest {
                continue;
            }
            let (dx, dy) = (t.to[0] - t.from[0], t.to[1] - t.from[1]);
            let len = dx.hypot(dy);
            if len == 0.0 {
                continue;
            }
            let along = (((p[0] - t.from[0]) * dx + (p[1] - t.from[1]) * dy) / (len * len)).clamp(0.0, 1.0);
            let d = (p[0] - t.from[0] - along * dx).hypot(p[1] - t.from[1] - along * dy);
            let off = orient(t.from, t.to, p) / len;
            let tie = 1e-12 * d.max(1.0);
            if d < nearest - tie {
                (nearest, side) = (d, off);
            } else if d <= nearest + tie && off.abs() > side.abs() {
                side = off;
            }
        }
        if nearest > TOUCH && nearest < reach && material * side > 0.0 {
            return (true, looked);
        }
    }
    (false, looked)
}

/// Pieces sorted by the low end of their boxes along axis `ax`, and the longest extent of a piece
/// along it.
struct Sorted<'a> {
    pieces: &'a [&'a Piece],
    ax: usize,
    longest: f64,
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
    let how = Sampling { samples, refine_below: None, periodic: true, stop_at_interference: false };
    external_gap(picked, partner, centre_distance, picked_rotation, partner_rotation, position_angle, how, &Work::unlimited())
}

/// Whether [`external_mesh_gap`]'s sections interfere ([`sections_interfere`]) on any of
/// `samples` samples, or, about each sample whose gap is small, on any position the refinement
/// down to 1/1440 of a pitch visits ([`sample_pitch`]); stops at the first that does (m2 pa25
/// z35 with z8, backlash 0.03: 48 samples find a least gap of 0.0000009 mm, 1440 a crossing).
#[cfg(test)]
pub(crate) fn external_interferes(
    picked: &GearSpec,
    partner: &GearSpec,
    centre_distance: f64,
    picked_rotation: f64,
    partner_rotation: f64,
    position_angle: f64,
    samples: usize,
) -> bool {
    let verdict =
        external_interferes_within(picked, partner, centre_distance, picked_rotation, partner_rotation, position_angle, samples, &Work::unlimited());
    verdict.unwrap_or(true)
}

/// [`external_interferes`], counting its work into `work`: None when `work` passes its limit
/// before the check is done (also when the check began with it passed).
#[allow(clippy::too_many_arguments)]
pub(crate) fn external_interferes_within(
    picked: &GearSpec,
    partner: &GearSpec,
    centre_distance: f64,
    picked_rotation: f64,
    partner_rotation: f64,
    position_angle: f64,
    samples: usize,
    work: &Work,
) -> Option<bool> {
    let how = Sampling { samples, refine_below: Some(refine_threshold(picked, partner)), periodic: true, stop_at_interference: true };
    let g = external_gap(picked, partner, centre_distance, picked_rotation, partner_rotation, position_angle, how, work);
    (!work.exhausted()).then_some(sections_interfere(g.min_gap, g.overlap))
}

/// [`external_mesh_gap`], sampled as `how` says, its work counted into `work` as
/// [`internal_gap`] counts it (once `work` has passed its limit every further position counts as
/// crossing, which ends a check that stops at the first; the caller asks `work`).
#[allow(clippy::too_many_arguments)]
fn external_gap(
    picked: &GearSpec,
    partner: &GearSpec,
    centre_distance: f64,
    picked_rotation: f64,
    partner_rotation: f64,
    position_angle: f64,
    how: Sampling,
    work: &Work,
) -> MeshGap {
    if work.exhausted() {
        return MeshGap { min_gap: f64::NEG_INFINITY, max_gap: f64::NEG_INFINITY, overlap: true };
    }
    let (tip1, tip2) = (cyl_dims(picked).tip_r, cyl_dims(partner).tip_r);
    let (z1, z2) = (picked.teeth as f64, partner.teeth as f64);
    let (s, c) = position_angle.sin_cos();
    let centre = [centre_distance * c, centre_distance * s];
    // A point takes part only within its reach of the other gear's centre.
    let (reach1, reach2) = (tip2 + REACH_MARGIN, tip1 + REACH_MARGIN);
    let side1 = Side::new(gear_outline(picked), picked.teeth, centre_distance, reach1);
    let side2 = Side::new(gear_outline(partner), partner.teeth, centre_distance, reach2);
    work.spend(side1.points.len() + side2.points.len());
    let near_partner = |p: P| {
        let (dx, dy) = (p[0] - centre[0], p[1] - centre[1]);
        dx * dx + dy * dy < reach1 * reach1
    };
    let near_picked = |p: P| p[0] * p[0] + p[1] * p[1] < reach2 * reach2;
    let (base1, base2) = (picked_rotation + mid_twist(picked), partner_rotation + mid_twist(partner));
    sample_pitch(how, &mut |t| {
        if work.exhausted() {
            return (f64::NEG_INFINITY, true);
        }
        let e = 2.0 * PI / z1 * t;
        let (a, looked_a) = side1.placed_pieces_counted(base1 + e, [0.0, 0.0], position_angle, &near_partner);
        let (b, looked_b) = side2.placed_pieces_counted(base2 - e * z1 / z2, centre, position_angle + PI, &near_picked);
        let (gap, crossed, compared) = pieces_gap_counted(&a, &b, Some((side1.material, side2.material)));
        // The external check also counts the sorts of its pieces, so that its work follows its time
        // whatever the gears (EXTERNAL_CHECK_WORK's calibration).
        work.spend(looked_a + looked_b + a.len() + b.len() + compared + sort_work(a.len()) + sort_work(b.len()));
        (gap, crossed)
    })
}

/// The mid-plane sections of a pinion inside a ring: the pinion at the origin turned
/// `pinion_rotation` + its mid-plane twist + e, the ring (its virtual outline, the boundary of its
/// hole) at `centre_distance` (cos θ, sin θ), θ = `position_angle`, turned `ring_rotation` + its
/// mid-plane twist + e z1 / z2, e through one pinion pitch in `samples` steps.
///
/// A ring segment takes part when an end lies within the pinion's tip circle (plus the margin), a
/// pinion segment when an end lies outside the ring's tip circle, its inner one (less the margin):
/// a pinion point inside that circle is at least the margin from every ring point.
pub fn internal_mesh_gap(
    pinion: &GearSpec,
    ring: &GearSpec,
    centre_distance: f64,
    pinion_rotation: f64,
    ring_rotation: f64,
    position_angle: f64,
    samples: usize,
) -> MeshGap {
    let how = Sampling { samples, refine_below: None, periodic: true, stop_at_interference: false };
    internal_gap(pinion, ring, centre_distance, pinion_rotation, ring_rotation, position_angle, how, &Work::unlimited())
}

/// The work checks may do, counted in outline points made, segments looked at and placed and
/// pairs of segments compared: one count for several checks (a search), which give up once it passes
/// `limit`. A count stands for about the same time whatever the gears (each is a few distance
/// tests or a step of a sort).
#[derive(Debug)]
pub(crate) struct Work {
    spent: Cell<u64>,
    limit: u64,
}

impl Work {
    pub(crate) fn unlimited() -> Work {
        Work::limited(u64::MAX)
    }

    pub(crate) fn limited(limit: u64) -> Work {
        Work { spent: Cell::new(0), limit }
    }

    /// The work done so far.
    pub(crate) fn spent(&self) -> u64 {
        self.spent.get()
    }

    /// Whether the work done has passed the limit.
    pub(crate) fn exhausted(&self) -> bool {
        self.spent.get() > self.limit
    }

    fn spend(&self, amount: usize) {
        self.spent.set(self.spent.get().saturating_add(amount as u64));
    }
}

/// The work every pair check of one plugin run may spend together, counted in half units of the
/// external check's work: an external unit weighs [`EXTERNAL_UNIT`], an internal one
/// [`INTERNAL_UNIT`], a rack one [`RACK_UNIT`]. It is the limit of one external check
/// ([`crate::mesh::EXTERNAL_CHECK_WORK`], 104 million) and of one internal check
/// ([`crate::internal::CHECK_WORK`], 52 million) at their weights, so a run that makes one check
/// (`mate`) is bounded exactly as that check is, and a run that makes several (an edit re-checks
/// every link of the edited gear) spends no more fuel on them than one check at its limit may.
///
/// The weights follow the fuel a unit costs through the plugin (`plugin test` with the fuel
/// lowered until the run runs out; docs/reference/commands.md, "The fuel of a run"): an external
/// unit 78 fuel at the calibration pair, 87 at the pair of case `edit-too-many-large-partners`
/// and, by a unit's time, up to 1.40 times the calibration pair's at others; an internal unit
/// 219 at the limit case and 240 at the m1 z395 pair; a rack unit 374. So a run's checks cost
/// about what one check at its limit may, whatever their kinds: 104 million external units at
/// the dearest 1.14e10, 52 million internal units 1.16e10 as measured at the limit (1.25e10 at
/// 240 a unit), 29.7 million rack units 1.11e10. The rebuild that follows an accepted edit adds
/// under 3e7. The dearest run measured needs 1.156e10, a margin of 1.73 under the plugin's
/// 2e10; `just fuel-check` runs the pinned worst cases with two thirds of the fuel, the margin
/// of 1.5 a run must keep.
pub const RUN_WORK: u64 = 208_000_000;

/// What a unit of the external check's work weighs in a run's budget ([`RUN_WORK`]).
pub const EXTERNAL_UNIT: u64 = 2;

/// What a unit of the internal check's work weighs in a run's budget ([`RUN_WORK`]): twice an
/// external unit (2.8 times its fuel at the calibration pairs, 2 times an external unit at the
/// dearest by time).
pub const INTERNAL_UNIT: u64 = 4;

/// What a unit of the rack check's work weighs in a run's budget ([`RUN_WORK`]): 3.5 times an
/// external unit. A rack unit costs the most fuel of the three (the check places the rack's
/// points anew on every position).
pub const RACK_UNIT: u64 = 7;

/// The work budget of one plugin run, shared by every pair check the run makes (the `_within`
/// forms of the checks: `check_external_within`, `check_internal_within`, `check_rack_within`).
/// Each check may spend its own limit or what is left of the run's, whichever is less; a check
/// that gives up because the run's budget, not its own limit, was the less leaves the budget
/// [`exhausted`](RunWork::exhausted), and every later check of the run gives up at once. A check
/// that gives up refuses its pair for cost; it never accepts.
#[derive(Debug)]
pub struct RunWork {
    spent: Cell<u64>,
    limit: u64,
    out: Cell<bool>,
}

impl Default for RunWork {
    fn default() -> RunWork {
        RunWork::new()
    }
}

impl RunWork {
    /// The budget of a plugin run: [`RUN_WORK`].
    pub fn new() -> RunWork {
        RunWork::limited(RUN_WORK)
    }

    /// A budget of `limit`, counted as [`RUN_WORK`] is (half external units).
    pub fn limited(limit: u64) -> RunWork {
        RunWork { spent: Cell::new(0), limit, out: Cell::new(false) }
    }

    /// The work the run's checks have spent, each kind's units at its weight (as [`RUN_WORK`]).
    pub fn spent(&self) -> u64 {
        self.spent.get()
    }

    /// Whether a check of this run gave up for want of the run's budget (not at its own limit).
    pub fn exhausted(&self) -> bool {
        self.out.get()
    }

    /// The work one check may spend, in its own units, each weighing `weight` here:
    /// `check_limit`, or what is left of the run's budget when that is less (nothing once the
    /// budget is exhausted).
    pub(crate) fn for_check(&self, check_limit: u64, weight: u64) -> Work {
        if self.out.get() {
            return Work { spent: Cell::new(1), limit: 0 };
        }
        let left = self.limit.saturating_sub(self.spent.get()) / weight;
        Work::limited(check_limit.min(left))
    }

    /// Books what a check spent of `work` (from [`RunWork::for_check`] with the same
    /// `check_limit` and `weight`); when it gave up short of its own limit, the run's budget is
    /// what ran out. An exhausted budget books nothing more (its checks give up at once).
    pub(crate) fn settle(&self, work: &Work, check_limit: u64, weight: u64) {
        if self.out.get() {
            return;
        }
        self.spent.set(self.spent.get().saturating_add(work.spent().saturating_mul(weight)));
        if work.exhausted() && work.limit < check_limit {
            self.out.set(true);
        }
    }
}

/// Whether the sections cross or touch (overlap, or a least gap of 0 or less) on any of `samples`
/// samples through one pinion pitch, or, about each sample whose gap is small, on any position
/// the refinement down to 1/1440 of a pitch visits ([`sample_pitch`]); stops at the first that
/// does. A collision can last less than 1/48 of a pitch (z25 in z33: 48 samples find a least gap
/// of 0.00108 mm, 4800 an overlap).
#[cfg(test)]
pub(crate) fn internal_interferes(
    pinion: &GearSpec,
    ring: &GearSpec,
    centre_distance: f64,
    pinion_rotation: f64,
    ring_rotation: f64,
    position_angle: f64,
    samples: usize,
) -> bool {
    let verdict = internal_interferes_within(pinion, ring, centre_distance, pinion_rotation, ring_rotation, position_angle, samples, &Work::unlimited());
    verdict.unwrap_or(true)
}

/// [`internal_interferes`], counting its work into `work`: None when `work` passes its limit
/// before the check is done (also when the check began with it passed).
#[allow(clippy::too_many_arguments)]
pub(crate) fn internal_interferes_within(
    pinion: &GearSpec,
    ring: &GearSpec,
    centre_distance: f64,
    pinion_rotation: f64,
    ring_rotation: f64,
    position_angle: f64,
    samples: usize,
    work: &Work,
) -> Option<bool> {
    let how = Sampling { samples, refine_below: Some(refine_threshold(pinion, ring)), periodic: true, stop_at_interference: true };
    let g = internal_gap(pinion, ring, centre_distance, pinion_rotation, ring_rotation, position_angle, how, work);
    (!work.exhausted()).then_some(sections_interfere(g.min_gap, g.overlap))
}

/// [`internal_mesh_gap`], sampled as `how` says, its work counted into `work`; once `work` has
/// passed its limit every further position counts as crossing, which ends a check that stops at
/// the first (its result then means nothing: the caller asks `work`).
#[allow(clippy::too_many_arguments)]
fn internal_gap(
    pinion: &GearSpec,
    ring: &GearSpec,
    centre_distance: f64,
    pinion_rotation: f64,
    ring_rotation: f64,
    position_angle: f64,
    how: Sampling,
    work: &Work,
) -> MeshGap {
    if work.exhausted() {
        return MeshGap { min_gap: f64::NEG_INFINITY, max_gap: f64::NEG_INFINITY, overlap: true };
    }
    let (reach, inside) = internal_reaches(pinion, ring);
    let (z1, z2) = (pinion.teeth as f64, ring.teeth as f64);
    let (s, c) = position_angle.sin_cos();
    let centre = [centre_distance * c, centre_distance * s];
    let (pinion_side, ring_side) = internal_sides(pinion, ring, centre_distance);
    work.spend(pinion_side.points.len() + ring_side.points.len());
    let beyond_ring_tips = |p: P| {
        let (dx, dy) = (p[0] - centre[0], p[1] - centre[1]);
        dx * dx + dy * dy > inside * inside
    };
    let near_pinion = |p: P| p[0] * p[0] + p[1] * p[1] < reach * reach;
    let (base1, base2) = (pinion_rotation + mid_twist(pinion), ring_rotation + mid_twist(ring));
    // Both windows are about the direction from the ring's centre through the pinion's.
    let away = position_angle + PI;
    sample_pitch(how, &mut |t| {
        if work.exhausted() {
            return (f64::NEG_INFINITY, true);
        }
        let e = 2.0 * PI / z1 * t;
        let (a, looked_a) = pinion_side.placed_pieces_counted(base1 + e, [0.0, 0.0], away, &beyond_ring_tips);
        let (b, looked_b) = ring_side.placed_pieces_counted(base2 + e * z1 / z2, centre, away, &near_pinion);
        let (gap, crossed, compared) = pieces_gap_counted(&a, &b, Some((pinion_side.material, ring_side.material)));
        work.spend(looked_a + looked_b + a.len() + b.len() + compared);
        (gap, crossed)
    })
}

/// The work of sorting `n` pieces: n log2 n comparisons, about.
fn sort_work(n: usize) -> usize {
    n * (usize::BITS - n.leading_zeros()) as usize
}

/// The finest step of the refinement: this many positions per pitch.
const FINE_PER_PITCH: usize = 1440;

/// Below this gap a sample's neighbourhood is refined whatever the backlash, mm.
const REFINE_FLOOR: f64 = 0.002;

/// How a check samples one pitch of travel.
#[derive(Clone, Copy, Debug)]
struct Sampling {
    /// Regular samples through the pitch, at fractions i / samples.
    samples: usize,
    /// Refine about every regular sample whose gap is below this (or that crosses), mm; None:
    /// the regular samples only.
    refine_below: Option<f64>,
    /// Whether the position one pitch on is the position at 0 (a pair of wheels); a rack is not
    /// periodic, and its travel is refined up to one whole pitch.
    periodic: bool,
    /// Stop at the first position whose sections cross or touch.
    stop_at_interference: bool,
}

/// Half the gap a pair's flanks have by its backlash, (b1 + b2) / 4 cos alpha_t, or
/// [`REFINE_FLOOR`] when that is smaller: a sample below it is refined.
fn refine_threshold(pinion: &GearSpec, partner: &GearSpec) -> f64 {
    let nominal = (pinion.print.backlash + partner.print.backlash) / 4.0 * cyl_dims(pinion).alpha_t.cos();
    (nominal / 2.0).max(REFINE_FLOOR)
}

/// The gaps of one pitch of travel: `gap_at(t)` gives the least gap of the sections and whether
/// they cross at the fraction t of a pitch. First the regular samples; then, with `refine_below`,
/// about each regular sample whose gap is below it (or that crosses), the steps to its neighbours
/// halved down to 1/1440 of a pitch, going on into each half that has an end below
/// `refine_below` times the half's share of a regular step: a collision that lasts less than a
/// regular step shows as a small gap at the samples beside it, falling towards it, and is
/// followed down; a stretch of small but steady gaps stops after a level or two. A pair whose
/// samples all lie near its nominal gap costs nothing more.
///
/// The trigger is empirical, not a proof: it finds a collision between two regular samples only
/// when a sample beside it has a gap below the threshold. In every sweep it held with room to
/// spare: in a 5,000-pair rack sweep (stage 2b review) the collisions found between samples had
/// a neighbouring regular gap of at most 3.6e-5 mm, against a threshold of at least 0.002 mm;
/// the external, internal and rack sweeps of stage 2b found no collision at 1440 samples that
/// the refinement missed. Dense-reference tests at backlash 0.1, 0.02 and 0.005 hold it to that
/// (`the_refined_checks_match_a_dense_reference_at_low_backlash`).
/// `max_gap` is over the regular samples; `min_gap` and `overlap` over every position visited.
fn sample_pitch(how: Sampling, gap_at: &mut dyn FnMut(f64) -> (f64, bool)) -> MeshGap {
    let per = if how.refine_below.is_some() { FINE_PER_PITCH.div_ceil(how.samples.max(1)) } else { 1 };
    let n = how.samples * per;
    let mut known: Vec<Option<(f64, bool)>> = vec![None; n + 1];
    let mut result = MeshGap { min_gap: f64::INFINITY, max_gap: f64::NEG_INFINITY, overlap: false };
    let interferes = |v: (f64, bool)| sections_interfere(v.0, v.1);
    // The gap at fine position k, worked out once and counted into the result.
    let mut at = |k: usize, result: &mut MeshGap| -> (f64, bool) {
        if let Some(v) = known[k] {
            return v;
        }
        let v = gap_at(k as f64 / n as f64);
        known[k] = Some(v);
        result.min_gap = result.min_gap.min(v.0);
        result.overlap |= v.1;
        v
    };
    for i in 0..how.samples {
        let v = at(i * per, &mut result);
        result.max_gap = result.max_gap.max(v.0);
        if how.stop_at_interference && interferes(v) {
            return result;
        }
    }
    let Some(below) = how.refine_below else { return result };
    // Below the threshold for an interval `width` fine steps wide.
    let low = |v: (f64, bool), width: usize| v.1 || v.0 < below * width as f64 / per as f64;
    let mut stack: Vec<(usize, usize)> = Vec::new();
    for i in 0..how.samples {
        let k = i * per;
        if !low(at(k, &mut result), per) {
            continue;
        }
        stack.push((k, k + per));
        if i > 0 {
            stack.push((k - per, k));
        } else if how.periodic {
            stack.push((n - per, n));
        }
        while let Some((a, b)) = stack.pop() {
            if b - a <= 1 {
                continue;
            }
            let m = (a + b) / 2;
            let (va, vm, vb) = (at(a, &mut result), at(m, &mut result), at(b, &mut result));
            if how.stop_at_interference && [va, vm, vb].into_iter().any(interferes) {
                return result;
            }
            if low(va, m - a) || low(vm, m - a) {
                stack.push((a, m));
            }
            if low(vm, b - m) || low(vb, b - m) {
                stack.push((m, b));
            }
        }
    }
    result
}

/// The mid-width sections of a pinion and a rack: the pinion at the origin turned
/// `pinion_rotation` + its mid-plane twist + e; the rack's mid-width section ([`rack_points`] with
/// x measured from its middle space k* = floor(z / 2)) with its x along d = (-sin θ, cos θ), its y
/// along -n, n = (cos θ, sin θ), θ = `position_angle`, its middle space's centre at
/// pitch_line_distance n + (`shift` + r1 e) d; e through one pinion pitch in `samples` steps (the
/// rack moving one rack pitch along d).
///
/// The rack is the one given, with its ends: a tooth it does not have collides with nothing. A
/// rack segment takes part when an end lies within the pinion's tip circle (plus the margin), a
/// pinion segment when an end lies beyond the rack's tip line (less the margin) along n. The
/// rack's at most 805 points are all placed on every sample; the pinion's are windowed.
pub fn rack_mesh_gap(
    pinion: &GearSpec,
    rack: &GearSpec,
    pinion_rotation: f64,
    position_angle: f64,
    shift: f64,
    samples: usize,
) -> MeshGap {
    let how = Sampling { samples, refine_below: None, periodic: false, stop_at_interference: false };
    rack_gap(pinion, rack, pinion_rotation, position_angle, shift, how, &Work::unlimited())
}

/// Whether [`rack_mesh_gap`]'s sections cross or touch (overlap, or a least gap of 0 or less) on
/// any of `samples` samples, or, about each sample whose gap is small, on any position the
/// refinement down to 1/1440 of a pitch visits ([`sample_pitch`]); stops at the first that does.
///
/// `endless`: the rack stands for an endless one (its ends beyond the pinion's reach), so the
/// position one pitch on is the position at 0, and the refinement wraps round as for wheels.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn rack_interferes(
    pinion: &GearSpec,
    rack: &GearSpec,
    pinion_rotation: f64,
    position_angle: f64,
    shift: f64,
    samples: usize,
    endless: bool,
) -> bool {
    rack_interferes_within(pinion, rack, pinion_rotation, position_angle, shift, samples, endless, &Work::unlimited()).unwrap_or(true)
}

/// [`rack_interferes`], counting its work into `work`: None when `work` passes its limit before
/// the check is done (also when the check began with it passed).
#[allow(clippy::too_many_arguments)]
pub(crate) fn rack_interferes_within(
    pinion: &GearSpec,
    rack: &GearSpec,
    pinion_rotation: f64,
    position_angle: f64,
    shift: f64,
    samples: usize,
    endless: bool,
    work: &Work,
) -> Option<bool> {
    let how = Sampling { samples, refine_below: Some(refine_threshold(pinion, rack)), periodic: endless, stop_at_interference: true };
    let g = rack_gap(pinion, rack, pinion_rotation, position_angle, shift, how, work);
    (!work.exhausted()).then_some(sections_interfere(g.min_gap, g.overlap))
}

/// [`rack_mesh_gap`], sampled as `how` says, its work counted into `work` as [`internal_gap`]
/// counts it (the rack's points placed on each position count too).
fn rack_gap(pinion: &GearSpec, rack: &GearSpec, pinion_rotation: f64, position_angle: f64, shift: f64, how: Sampling, work: &Work) -> MeshGap {
    if work.exhausted() {
        return MeshGap { min_gap: f64::NEG_INFINITY, max_gap: f64::NEG_INFINITY, overlap: true };
    }
    let d1 = cyl_dims(pinion);
    let r1 = d1.pitch_r;
    let pitch_line = r1 + d1.x * d1.m_n;
    let reach = d1.tip_r + REACH_MARGIN;
    let line = rack_reach_line(pinion, rack);
    let (s, c) = position_angle.sin_cos();
    let (n, d) = ([c, s], [-s, c]);
    // In the mid-width section the points and the spaces move alike by half the shear.
    let from_middle = rack_shear(rack) / 2.0 - rack_space_x(rack, rack.teeth / 2);
    // Each rack point placed for e = 0.
    let rack_base: Vec<P> = rack_points(rack)
        .iter()
        .map(|&[x, y]| {
            let (along, out) = (x + from_middle + shift, pitch_line - y);
            [out * n[0] + along * d[0], out * n[1] + along * d[1]]
        })
        .collect();
    let pinion_side = rack_pinion_side(pinion, rack);
    // The rack's outline runs clockwise (along its teeth to +x, back along its back), so its
    // material lies right of its segments; the placement turns it without mirroring.
    let rack_material = orientation(&rack_base);
    work.spend(pinion_side.points.len() + rack_base.len());
    let near_pinion = |p: P| p[0] * p[0] + p[1] * p[1] < reach * reach;
    let beyond_line = |p: P| p[0] * n[0] + p[1] * n[1] > line;
    let base = pinion_rotation + mid_twist(pinion);
    let mut placed = Vec::with_capacity(rack_base.len());
    sample_pitch(how, &mut |t| {
        if work.exhausted() {
            return (f64::NEG_INFINITY, true);
        }
        let e = 2.0 * PI / pinion.teeth as f64 * t;
        let moved = r1 * e;
        placed.clear();
        placed.extend(rack_base.iter().map(|p| [p[0] + moved * d[0], p[1] + moved * d[1]]));
        let (a, looked_a) = pinion_side.placed_pieces_counted(base + e, [0.0, 0.0], position_angle, &beyond_line);
        // The outline repeats its first point last: open, it is closed.
        let b = pieces(&placed, false, &near_pinion);
        let (gap, crossed, compared) = pieces_gap_counted(&a, &b, Some((pinion_side.material, rack_material)));
        work.spend(looked_a + placed.len() + a.len() + b.len() + compared);
        (gap, crossed)
    })
}

/// The distance along n from the pinion's centre beyond which a pinion point takes part: the
/// rack's tip line less the margin.
fn rack_reach_line(pinion: &GearSpec, rack: &GearSpec) -> f64 {
    let d1 = cyl_dims(pinion);
    d1.pitch_r + d1.x * d1.m_n - rack.addendum * rack.module - REACH_MARGIN
}

/// The pinion's side of a rack pair: its points take part only beyond the rack's reach line.
fn rack_pinion_side(pinion: &GearSpec, rack: &GearSpec) -> Side {
    let line = rack_reach_line(pinion, rack);
    let points = gear_outline(pinion).points;
    let teeth = pinion.teeth as usize;
    let n = points.len();
    // A point at radius r has a component of at most r along n: one with r <= line never takes
    // part. A hair of slack, as in `Side::new`.
    let limit = line - 1e-9;
    let out: Vec<bool> = points.iter().map(|p| limit <= 0.0 || p[0] * p[0] + p[1] * p[1] >= limit * limit).collect();
    let far = (0..n).map(|j| out[j] || out[(j + 1) % n]).collect();
    let window = line_window(&points, teeth, line);
    let material = orientation(&points);
    Side { points, far, teeth, window, material }
}

/// The window of a pinion's `points` (as for [`tooth_window`]) outside which no point lies beyond
/// `line` along the direction to the rack: a point at radius r and angle psi from it does when
/// r cos psi > line, i.e. cos psi > line / r, which is least at one end of [r_min, r_max] (at
/// r_max for a line in front of the centre).
fn line_window(points: &[P], teeth: usize, line: f64) -> Option<Window> {
    let (r_min, r_max) = radius_range(points, teeth)?;
    window_from(points, teeth, (line / r_min).min(line / r_max))
}

/// The radius about the pinion's centre within which ring points take part, and the radius about
/// the ring's centre outside which pinion points take part.
fn internal_reaches(pinion: &GearSpec, ring: &GearSpec) -> (f64, f64) {
    (cyl_dims(pinion).tip_r + REACH_MARGIN, cyl_dims(ring).tip_r - REACH_MARGIN)
}

/// The pinion's and the ring's sides of an internal pair `centre_distance` apart.
fn internal_sides(pinion: &GearSpec, ring: &GearSpec, centre_distance: f64) -> (Side, Side) {
    let (reach, inside) = internal_reaches(pinion, ring);
    let pinion_side = Side::beyond(gear_outline(pinion), pinion.teeth, centre_distance, inside);
    let mut ring_side = Side::new(gear_outline(ring), ring.teeth, centre_distance, reach);
    // A ring's material lies outside its outline, the boundary of its hole.
    ring_side.material = -ring_side.material;
    (pinion_side, ring_side)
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
    /// +1 when the gear's material lies left of its outline's segments (a gear: inside its
    /// outline, which runs counter-clockwise), -1 when right (a ring: outside its virtual gear's).
    material: f64,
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
        let material = orientation(&points);
        Side { points, far, teeth, window, material }
    }

    /// `outline` of a pinion with `teeth` teeth whose points take part only beyond `inside` of a
    /// ring's centre, `centre_distance` away.
    fn beyond(outline: Outline, teeth: u32, centre_distance: f64, inside: f64) -> Side {
        let points = outline.points;
        let teeth = teeth as usize;
        let n = points.len();
        // A point at radius r is never farther than r + a from the ring's centre: one with
        // r + a <= inside never takes part. A hair of slack, as in `new`.
        let limit = inside - centre_distance - 1e-9;
        let out: Vec<bool> = points.iter().map(|p| limit <= 0.0 || p[0] * p[0] + p[1] * p[1] >= limit * limit).collect();
        let far = (0..n).map(|j| out[j] || out[(j + 1) % n]).collect();
        let window = beyond_window(&points, teeth, centre_distance, inside);
        let material = orientation(&points);
        Side { points, far, teeth, window, material }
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
    /// with an end point `keep` accepts (the other gear's centre lies in direction `towards`), and
    /// how many segments it looked at.
    fn placed_pieces_counted(&self, angle: f64, offset: P, towards: f64, keep: &dyn Fn(P) -> bool) -> (Vec<Piece>, usize) {
        let n = self.points.len();
        let mut looked = 0;
        let (s, c) = angle.sin_cos();
        let place = |p: P| [p[0] * c - p[1] * s + offset[0], p[0] * s + p[1] * c + offset[1]];
        let mut out = Vec::new();
        for range in self.candidates(towards - angle) {
            looked += range.len();
            for j in range.filter(|&j| self.far[j]) {
                let (from, to) = (place(self.points[j]), place(self.points[(j + 1) % n]));
                if keep(from) || keep(to) {
                    out.push(piece(from, to));
                }
            }
        }
        (out, looked)
    }
}

/// The window of `points` (a closed outline of `teeth` copies of one tooth, tooth 0 about +x)
/// outside which no point lies within `reach` of a centre `centre_distance` away; `None` (every
/// tooth takes part) when the circles do not meet, the reach takes in the whole outline, or the
/// window is half a turn or more.
// `!(x < y)` and the like are meant: NaN gives no window, so every tooth takes part.
#[allow(clippy::neg_cmp_op_on_partial_ord)]
fn tooth_window(points: &[P], teeth: usize, centre_distance: f64, reach: f64) -> Option<Window> {
    let a = centre_distance;
    let (r_min, r_max) = radius_range(points, teeth)?;
    // A point at radius r and angle psi from the line of centres is within reach when
    // r^2 + a^2 - 2 r a cos psi < reach^2, i.e. cos psi > f(r) = (r^2 + a^2 - reach^2) / (2 r a).
    // Such a point has r > a - reach, and no point lies outside [r_min, r_max]. For a > reach, f
    // falls to its least value at sqrt(a^2 - reach^2) and rises on either side; for a <= reach (a
    // pinion within a ring's reach) it rises with r, so its least value is at r_min.
    let lowest = r_min.max(a - reach);
    let r = (a * a - reach * reach).max(0.0).sqrt().clamp(lowest, r_max.max(lowest));
    let cos = (r * r + a * a - reach * reach) / (2.0 * r * a);
    window_from(points, teeth, cos)
}

/// The window of a pinion's `points` (as for [`tooth_window`]) outside which no point lies beyond
/// `inside` of a ring's centre `centre_distance` away, about the direction away from that centre.
// `!(x < y)` and the like are meant: NaN gives no window, so every tooth takes part.
#[allow(clippy::neg_cmp_op_on_partial_ord)]
fn beyond_window(points: &[P], teeth: usize, centre_distance: f64, inside: f64) -> Option<Window> {
    let a = centre_distance;
    let (r_min, r_max) = radius_range(points, teeth)?;
    // A point at radius r and angle psi from the direction away from the ring's centre lies
    // beyond `inside` when r^2 + a^2 + 2 r a cos psi > inside^2, i.e. cos psi > g(r) =
    // (inside^2 - r^2 - a^2) / (2 r a). With c = inside^2 - a^2, g = (c - r^2) / (2 r a) falls with
    // r when c > 0 and is -(r + |c| / r) / (2a), largest inside and least at the ends, when c <= 0:
    // either way its least value on [r_min, r_max] is at one of the ends (at r_max for a ring).
    let g = |r: f64| (inside * inside - r * r - a * a) / (2.0 * r * a);
    window_from(points, teeth, g(r_min).min(g(r_max)))
}

/// Tooth 0's least and largest radius with a hair of slack outwards, covering the rounding of the
/// turn that makes every other tooth; `None` for an outline that is not `teeth` whole teeth.
fn radius_range(points: &[P], teeth: usize) -> Option<(f64, f64)> {
    let per_tooth = points.len() / teeth.max(1);
    if teeth < 2 || per_tooth == 0 {
        return None;
    }
    let (lo, hi) = points[..per_tooth]
        .iter()
        .map(|p| p[0] * p[0] + p[1] * p[1])
        .fold((f64::INFINITY, 0.0_f64), |(lo, hi), r2| (lo.min(r2), hi.max(r2)));
    Some((lo.sqrt() * (1.0 - 1e-12), hi.sqrt() * (1.0 + 1e-12)))
}

/// The window of teeth whose points' directions lie within acos(`cos`) of the line of centres,
/// with one pitch of margin; `None` when `cos` is not in (-1, 1) or the window is half a turn or
/// more.
// `!(x < y)` and the like are meant: NaN gives no window, so every tooth takes part.
#[allow(clippy::neg_cmp_op_on_partial_ord)]
fn window_from(points: &[P], teeth: usize, cos: f64) -> Option<Window> {
    if !(cos.abs() < 1.0) {
        return None;
    }
    let per_tooth = points.len() / teeth;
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
    use crate::spec::{Form, GearSpec, GearType, Hand, ShiftMode};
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

    /// Whether one of `vertices` lies in the material of the closed `polygon` (its inside, or its
    /// outside with `material_inside` false) by more than [`TOUCH`]: the polygon's crossing
    /// number for a ray to +x, and the distance to every one of its segments. The reference's own
    /// form of the vertex half of the touching rule, on the whole outline, not the kept pieces.
    fn reference_vertex_in_material(vertices: &[P], polygon: &[P], material_inside: bool) -> bool {
        let n = polygon.len();
        vertices.iter().any(|&p| {
            let mut inside = false;
            let mut depth = f64::INFINITY;
            for i in 0..n {
                let (a, b) = (polygon[i], polygon[(i + 1) % n]);
                if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]) {
                    inside = !inside;
                }
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let len2 = dx * dx + dy * dy;
                let t = if len2 > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
                depth = depth.min((p[0] - a[0] - t * dx).hypot(p[1] - a[1] - t * dy));
            }
            inside == material_inside && depth > TOUCH
        })
    }

    /// The end points of segments.
    fn ends(segments: &[(P, P)]) -> Vec<P> {
        segments.iter().flat_map(|&(p, q)| [p, q]).collect()
    }

    /// The smallest distance between two closed polygons and whether they interfere, every segment
    /// of one against every segment of the other: nothing sorted, pruned or shared with the fast
    /// path. Only segments with an end point that `keep_a` / `keep_b` accepts take part, as there.
    /// The touching rule in the reference's own form: a crossing counts only with every end more
    /// than [`TOUCH`] from the other's line, and where the boundaries touch a kept vertex inside
    /// the other outline (`reference_vertex_in_material`, both outlines the insides of their
    /// material) interferes.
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
        let length = |p: P, q: P| (q[0] - p[0]).hypot(q[1] - p[1]);
        let (sa, sb) = (segments(a, keep_a), segments(b, keep_b));
        let (mut best, mut crossed, mut touched) = (f64::INFINITY, false, false);
        for &(p, q) in &sa {
            for &(u, v) in &sb {
                if side(u, v, p) * side(u, v, q) < 0.0 && side(p, q, u) * side(p, q, v) < 0.0 {
                    // Across only with every end more than TOUCH from the other's line.
                    let off_uv = side(u, v, p).abs().min(side(u, v, q).abs()) / length(u, v);
                    let off_pq = side(p, q, u).abs().min(side(p, q, v).abs()) / length(p, q);
                    if off_uv > TOUCH && off_pq > TOUCH {
                        crossed = true;
                        best = 0.0;
                        continue;
                    }
                    touched = true;
                }
                let d = to_segment(p, (u, v)).min(to_segment(q, (u, v))).min(to_segment(u, (p, q))).min(to_segment(v, (p, q)));
                best = best.min(d);
            }
        }
        // Where the boundaries touch, a vertex of either inside the other's material (both
        // outlines here are the insides of their material) is an overlap.
        if !crossed && (touched || best <= TOUCH) && (reference_vertex_in_material(&ends(&sa), b, true) || reference_vertex_in_material(&ends(&sb), a, true)) {
            crossed = true;
            best = 0.0;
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

    /// A ring gear of `pinion`'s family, module, angles, hand and backlash, rim 5, no fillet.
    fn ring_for(pinion: &GearSpec, teeth: u32) -> GearSpec {
        let form = match pinion.gear_type {
            GearType::Spur => Form::Straight,
            GearType::Helical => Form::Helical,
            GearType::Herringbone => Form::Herringbone,
            _ => panic!("no ring for {:?}", pinion.gear_type),
        };
        let mut ring = GearSpec {
            gear_type: GearType::Ring,
            form,
            teeth,
            ring_rim: 5.0,
            shift: ShiftMode::None,
            centre: GearSpec::default().centre,
            ..pinion.clone()
        };
        ring.print.root_fillet = false;
        ring
    }

    /// How the reference pairs the kept segments of a sample.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Search {
        /// Every kept pinion segment against every kept ring segment.
        AllPairs,
        /// Through a grid of `GRID_CELL` squares: each pinion segment against the ring segments
        /// in the cells its box, grown by a cell, covers. Exact whenever the sample's least gap is
        /// at most a cell (a ring segment within a cell of a pinion segment has a point in that
        /// grown box, and lies in that point's cell; crossing segments share the crossing's cell);
        /// a sample with no gap that small is done again by all pairs. For the near-equal large
        /// pairs, whose kept segments run to tens of thousands, where all pairs take seconds a
        /// sample: an algorithm unlike the fast path's sorted sweep, checked against all pairs by
        /// `the_grid_reference_matches_all_pairs`.
        Grid,
    }

    const GRID_CELL: f64 = 1.0;

    /// The internal and rack references keep segments within 3 mm of the other gear's tips, six
    /// times the fast path's [`REACH_MARGIN`], so that a segment the fast path leaves out is seen.
    const REFERENCE_MARGIN: f64 = 3.0;

    /// Whether a fast gap agrees with a reference gap taken with the wider margin: equal below
    /// the fast path's margin (a segment it leaves out is at least that far from the other gear),
    /// both at least that margin above it.
    fn gaps_agree(fast: f64, reference: f64) -> bool {
        if fast < REACH_MARGIN {
            (fast - reference).abs() < 1e-12
        } else {
            reference >= REACH_MARGIN - 1e-9
        }
    }

    /// `internal_mesh_gap` the plain way: every point of both outlines turned and placed on every
    /// sample, then the kept segments of the ring against the kept segments of the pinion (all
    /// pairs, or through a grid), with its own distance and crossing code. Nothing windowed,
    /// filtered by radius, sorted or swept.
    #[allow(clippy::too_many_arguments)]
    fn reference_internal_gap(
        pinion: &GearSpec,
        ring: &GearSpec,
        centre_distance: f64,
        pinion_rotation: f64,
        ring_rotation: f64,
        position_angle: f64,
        samples: usize,
        search: Search,
    ) -> MeshGap {
        let (outline1, outline2) = (gear_outline(pinion), gear_outline(ring));
        // The pinion's tip circle and the ring's (its inner circle), with a wider margin than the
        // fast path's: what the fast path leaves out must not matter (`gaps_agree`).
        let pinion_reach = cyl_dims(pinion).tip_r + REFERENCE_MARGIN;
        let ring_inside = cyl_dims(ring).tip_r - REFERENCE_MARGIN;
        let (z1, z2) = (pinion.teeth as f64, ring.teeth as f64);
        let centre = [centre_distance * position_angle.cos(), centre_distance * position_angle.sin()];
        let (base1, base2) = (pinion_rotation + mid_twist(pinion), ring_rotation + mid_twist(ring));
        let length = |v: P| (v[0] * v[0] + v[1] * v[1]).sqrt();
        let sub = |p: P, q: P| [p[0] - q[0], p[1] - q[1]];
        let dot = |p: P, q: P| p[0] * q[0] + p[1] * q[1];
        let cross = |p: P, q: P| p[0] * q[1] - p[1] * q[0];
        // A ring segment takes part with an end within the pinion's reach, a pinion segment with an
        // end outside the ring's inner circle.
        let ring_keeps = |p: P| length(p) < pinion_reach;
        let pinion_keeps = |p: P| length(sub(p, centre)) > ring_inside;
        let distance = |p: P, a: P, b: P| {
            let (ab, ap) = (sub(b, a), sub(p, a));
            if dot(ap, ab) <= 0.0 {
                length(ap)
            } else if dot(sub(p, b), sub(a, b)) <= 0.0 {
                length(sub(p, b))
            } else {
                cross(ab, ap).abs() / length(ab)
            }
        };
        // Whether a-b and c-d meet at a point inside both, by solving for the two parameters.
        let meet = |a: P, b: P, c: P, d: P| {
            let (r, s) = (sub(b, a), sub(d, c));
            let den = cross(r, s);
            if den == 0.0 {
                return false;
            }
            let t = cross(sub(c, a), s) / den;
            let u = cross(sub(c, a), r) / den;
            t > 0.0 && t < 1.0 && u > 0.0 && u < 1.0
        };
        // How far a point lies from the line through a and b.
        let off_line = |p: P, a: P, b: P| cross(sub(b, a), sub(p, a)).abs() / length(sub(b, a));
        // Set when two segments meet with an end within TOUCH of the other's line: they touch.
        let touched = std::cell::Cell::new(false);
        // The gap of two segments: 0 and true when they cross by more than TOUCH.
        let pair = |(a, b): (P, P), (c, d): (P, P)| -> (f64, bool) {
            if meet(a, b, c, d) {
                if off_line(a, c, d).min(off_line(b, c, d)) > TOUCH && off_line(c, a, b).min(off_line(d, a, b)) > TOUCH {
                    return (0.0, true);
                }
                touched.set(true);
            }
            (distance(a, c, d).min(distance(b, c, d)).min(distance(c, a, b)).min(distance(d, a, b)), false)
        };
        let all_pairs = |s1: &[(P, P)], s2: &[(P, P)]| {
            let (mut best, mut crossed) = (f64::INFINITY, false);
            for &u in s1 {
                for &v in s2 {
                    let (g, c) = pair(u, v);
                    best = best.min(g);
                    crossed |= c;
                }
            }
            (best, crossed)
        };
        let cell = |x: f64| (x / GRID_CELL).floor() as i64;
        let by_grid = |s1: &[(P, P)], s2: &[(P, P)]| {
            let mut grid: std::collections::HashMap<(i64, i64), Vec<usize>> = std::collections::HashMap::new();
            for (k, &(c, d)) in s2.iter().enumerate() {
                for i in cell(c[0].min(d[0]))..=cell(c[0].max(d[0])) {
                    for j in cell(c[1].min(d[1]))..=cell(c[1].max(d[1])) {
                        grid.entry((i, j)).or_default().push(k);
                    }
                }
            }
            let (mut best, mut crossed) = (f64::INFINITY, false);
            for &(a, b) in s1 {
                let (x0, x1) = (a[0].min(b[0]) - GRID_CELL, a[0].max(b[0]) + GRID_CELL);
                let (y0, y1) = (a[1].min(b[1]) - GRID_CELL, a[1].max(b[1]) + GRID_CELL);
                for i in cell(x0)..=cell(x1) {
                    for j in cell(y0)..=cell(y1) {
                        for &k in grid.get(&(i, j)).map(Vec::as_slice).unwrap_or(&[]) {
                            let (g, c) = pair((a, b), s2[k]);
                            best = best.min(g);
                            crossed |= c;
                        }
                    }
                }
            }
            if best > GRID_CELL {
                return all_pairs(s1, s2);
            }
            (best, crossed)
        };
        let segments = |pts: &[P], keep: &dyn Fn(P) -> bool| -> Vec<(P, P)> {
            (0..pts.len()).map(|i| (pts[i], pts[(i + 1) % pts.len()])).filter(|&(p, q)| keep(p) || keep(q)).collect()
        };
        let mut result = MeshGap { min_gap: f64::INFINITY, max_gap: f64::NEG_INFINITY, overlap: false };
        for i in 0..samples {
            let e = 2.0 * PI / z1 * i as f64 / samples as f64;
            let p1: Vec<P> = outline1.points.iter().map(|p| rotate(*p, base1 + e)).collect();
            let p2: Vec<P> = outline2
                .points
                .iter()
                .map(|p| {
                    let q = rotate(*p, base2 + e * z1 / z2);
                    [q[0] + centre[0], q[1] + centre[1]]
                })
                .collect();
            let (s1, s2) = (segments(&p1, &pinion_keeps), segments(&p2, &ring_keeps));
            touched.set(false);
            let (mut best, mut crossed) = match search {
                Search::AllPairs => all_pairs(&s1, &s2),
                Search::Grid => by_grid(&s1, &s2),
            };
            // Where the boundaries touch, a vertex inside the other's material is an overlap: the
            // pinion's material is inside its outline, the ring's outside its virtual outline.
            if !crossed
                && (touched.get() || best <= TOUCH)
                && (reference_vertex_in_material(&ends(&s1), &p2, false) || reference_vertex_in_material(&ends(&s2), &p1, true))
            {
                crossed = true;
                best = 0.0;
            }
            result.min_gap = result.min_gap.min(best);
            result.max_gap = result.max_gap.max(best);
            result.overlap |= crossed;
        }
        result
    }

    /// All pairs, except for a pinion of 300 teeth or more, nearly as large as its 400 tooth ring.
    fn reference_search(pinion: &GearSpec, ring: &GearSpec) -> Search {
        if pinion.teeth >= 300 && ring.teeth - pinion.teeth <= 100 {
            Search::Grid
        } else {
            Search::AllPairs
        }
    }

    #[test]
    fn the_grid_reference_matches_all_pairs() {
        // Every case the all-pairs reference takes, at the ring's phase and half a pitch off.
        let (mut compared, mut overlapping) = (0, 0);
        for (pinion, ring, theta_deg, psi_deg) in internal_cases().iter().filter(|(p, r, _, _)| reference_search(p, r) == Search::AllPairs) {
            for turn in [0.0, 0.5] {
                let (theta, psi) = (theta_deg.to_radians(), psi_deg.to_radians());
                let (a, phi) = internal_placement(pinion, ring, theta, psi);
                let phi = phi + turn * 2.0 * PI / ring.teeth as f64;
                let all = reference_internal_gap(pinion, ring, a, psi, phi, theta, 4, Search::AllPairs);
                let grid = reference_internal_gap(pinion, ring, a, psi, phi, theta, 4, Search::Grid);
                assert_eq!(all, grid, "z{} in z{} turn {turn}", pinion.teeth, ring.teeth);
                compared += 1;
                overlapping += usize::from(all.overlap);
            }
        }
        assert_eq!(compared, 16);
        assert!(overlapping >= 4, "{overlapping}");
    }

    /// (pinion, ring, position angle theta and pinion rotation psi in degrees)
    type InternalCase = (GearSpec, GearSpec, f64, f64);

    /// The internal pair placed at its working centre distance (at the nominal one, the pitch
    /// radii's difference, when the pinion's shift leaves no working pressure angle) and in phase.
    fn internal_placement(pinion: &GearSpec, ring: &GearSpec, theta: f64, psi: f64) -> (f64, f64) {
        let a_w = crate::internal::internal_geometry(pinion, ring).centre_distance;
        let a = if a_w.is_finite() { a_w } else { cyl_dims(ring).pitch_r - cyl_dims(pinion).pitch_r };
        (a, crate::internal::internal_phase(pinion, ring, psi, theta))
    }

    /// Compares the windowed internal check with the reference on each case, with the ring at its
    /// phase and half a ring pitch beyond it, the pinion with and without its fillet, at `samples`
    /// samples; gives the counts of comparisons, collisions and clear meshes.
    fn compare_internal(cases: &[InternalCase], samples: usize) -> (usize, usize, usize) {
        let (mut compared, mut overlapping, mut clear) = (0, 0, 0);
        for (pinion, ring, theta_deg, psi_deg) in cases {
            for turn in [0.0, 0.5] {
                for root_fillet in [false, true] {
                    let p = with_fillet(pinion, root_fillet);
                    let what = format!(
                        "{:?} z{} in z{} theta {theta_deg} psi {psi_deg} turn {turn} fillet {root_fillet} samples {samples}",
                        p.gear_type, p.teeth, ring.teeth
                    );
                    assert_eq!(p.validate(), Ok(()), "{what}");
                    assert_eq!(ring.validate(), Ok(()), "{what}");
                    let (theta, psi) = (theta_deg.to_radians(), psi_deg.to_radians());
                    let (a, phi) = internal_placement(&p, ring, theta, psi);
                    let phi = phi + turn * 2.0 * PI / ring.teeth as f64;
                    let new = internal_mesh_gap(&p, ring, a, psi, phi, theta, samples);
                    let old = reference_internal_gap(&p, ring, a, psi, phi, theta, samples, reference_search(&p, ring));
                    let what = format!("{what}: {new:?} != {old:?}");
                    assert!(old.min_gap.is_finite() && old.max_gap.is_finite(), "{what}");
                    assert_eq!(new.overlap, old.overlap, "{what}");
                    assert!(gaps_agree(new.min_gap, old.min_gap) && gaps_agree(new.max_gap, old.max_gap), "{what}");
                    compared += 1;
                    overlapping += usize::from(old.overlap);
                    clear += usize::from(!old.overlap && old.min_gap > 0.0);
                }
            }
        }
        (compared, overlapping, clear)
    }

    /// Small pinions, very unequal pairs, a pinion nearly as large as its ring, shifted pinions,
    /// helical and herringbone pairs, colliding and clear ones, at position angles round the turn.
    fn internal_cases() -> Vec<InternalCase> {
        let (auto, none) = (ShiftMode::Auto, ShiftMode::None);
        let z4 = GearSpec { helix_angle_deg: 45.0, ..helical(4, Hand::Right, auto.clone(), 10.0) };
        let z10 = spur(10, auto.clone());
        let z20 = spur(20, none.clone());
        let z17 = helical(17, Hand::Left, auto.clone(), 10.0);
        let z25 = GearSpec { gear_type: GearType::Herringbone, ..helical(25, Hand::Right, none.clone(), 12.0) };
        let m1 = |s: GearSpec| GearSpec { module: 1.0, ..s };
        let (z300, z392) = (m1(spur(300, none.clone())), m1(spur(392, none)));
        vec![
            (z4.clone(), ring_for(&z4, 12), 0.0, 0.0),
            (z10.clone(), ring_for(&z10, 31), -45.0, 2.0),
            // No working pressure angle: placed at the nominal distance, the teeth collide.
            (z10.clone(), ring_for(&z10, 30), 120.0, 0.0),
            // A contact ratio of 2.4 and clearance at the tips, yet the flanks collide.
            (z20.clone(), ring_for(&z20, 28), 200.0, 5.0),
            (z20.clone(), ring_for(&z20, 60), 37.0, 11.0),
            (z17.clone(), ring_for(&z17, 45), 90.0, 3.0),
            (z25.clone(), ring_for(&z25, 61), -150.0, 7.0),
            (z300.clone(), ring_for(&z300, 400), 30.0, 0.5),
            (z392.clone(), ring_for(&z392, 400), -90.0, 0.0),
            (z20.clone(), ring_for(&z20, 400), 270.0, 1.0),
        ]
    }

    fn check_internal_cases(range: Range<usize>) -> (usize, usize, usize) {
        compare_internal(&internal_cases()[range], BROAD_SAMPLES)
    }

    // Split so that they run in parallel.
    #[test]
    fn the_internal_check_matches_the_reference_small_pinions() {
        let (compared, overlapping, clear) = check_internal_cases(0..4);
        assert_eq!(compared, 16);
        assert!(overlapping >= 4 && clear >= 2, "{overlapping} overlapping, {clear} clear");
    }

    #[test]
    fn the_internal_check_matches_the_reference_ordinary_and_helical() {
        let (compared, overlapping, clear) = check_internal_cases(4..7);
        assert_eq!(compared, 12);
        assert!(overlapping >= 3 && clear >= 6, "{overlapping} overlapping, {clear} clear");
    }

    #[test]
    fn the_internal_check_matches_the_reference_large_rings() {
        let (compared, overlapping, clear) = check_internal_cases(7..10);
        assert_eq!(compared, 12);
        assert!(overlapping >= 3 && clear >= 6, "{overlapping} overlapping, {clear} clear");
    }

    // Split so that they run in parallel.
    #[test]
    fn the_internal_check_at_the_guard_sample_count() {
        let cases = internal_cases();
        let subset = [cases[1].clone(), cases[3].clone(), cases[5].clone()];
        let (compared, overlapping, clear) = compare_internal(&subset, MESH_SAMPLES);
        assert_eq!(compared, 12);
        assert!(overlapping >= 3 && clear >= 3, "{overlapping} overlapping, {clear} clear");
    }

    #[test]
    fn the_internal_check_at_the_guard_sample_count_large_ring() {
        let (compared, overlapping, clear) = compare_internal(&internal_cases()[7..8], MESH_SAMPLES);
        assert_eq!(compared, 4);
        assert!(overlapping >= 1 && clear >= 1, "{overlapping} overlapping, {clear} clear");
    }

    /// Compares the refined internal check with a reference that takes every 1/1440 of a pitch
    /// on pairs whose least gap is a few micrometres: the reviewer's collisions the 48 regular
    /// samples step over, and the reference pairs that clear by 0.0084 and 0.0021 mm.
    fn dense_internal_case(case: usize) {
        let fillet = |s: GearSpec| with_fillet(&s, true);
        let at_14_5 = |s: GearSpec| GearSpec { pressure_angle_deg: 14.5, ..s };
        let cases = [
            (fillet(spur(25, ShiftMode::None)), 33, true),
            (fillet(helical(18, Hand::Right, ShiftMode::None, 10.0)), 25, true),
            (fillet(at_14_5(spur(30, ShiftMode::Auto))), 53, true),
            (fillet(spur(20, ShiftMode::None)), 29, false),
            (fillet(spur(12, ShiftMode::Auto)), 30, false),
        ];
        let (pinion, z2, collides) = cases[case].clone();
        {
            let ring = ring_for(&pinion, z2);
            let what = format!("{:?} z{} {:?} in z{z2}", pinion.gear_type, pinion.teeth, pinion.shift);
            assert_eq!((pinion.validate(), ring.validate()), (Ok(()), Ok(())), "{what}");
            let (a, phi) = internal_placement(&pinion, &ring, 0.0, 0.0);
            let dense = reference_internal_gap(&pinion, &ring, a, 0.0, phi, 0.0, FINE_PER_PITCH, Search::Grid);
            assert_eq!(sections_interfere(dense.min_gap, dense.overlap), collides, "{what}: {dense:?}");
            let regular = internal_mesh_gap(&pinion, &ring, a, 0.0, phi, 0.0, MESH_SAMPLES);
            assert!(!regular.overlap && regular.min_gap > 0.0, "{what}: {regular:?}");
            assert_eq!(internal_interferes(&pinion, &ring, a, 0.0, phi, 0.0, MESH_SAMPLES), collides, "{what}");
        }
    }

    // One test per pair, so that they run in parallel.
    #[test]
    fn the_refined_internal_check_matches_a_dense_reference_z25_in_z33() {
        dense_internal_case(0);
    }

    #[test]
    fn the_refined_internal_check_matches_a_dense_reference_helical_z18_in_z25() {
        dense_internal_case(1);
    }

    #[test]
    fn the_refined_internal_check_matches_a_dense_reference_z30_auto_in_z53() {
        dense_internal_case(2);
    }

    #[test]
    fn the_refined_internal_check_matches_a_dense_reference_z20_in_z29() {
        dense_internal_case(3);
    }

    #[test]
    fn the_refined_internal_check_matches_a_dense_reference_z12_auto_in_z30() {
        dense_internal_case(4);
    }

    /// The early stop and the refinement keep the regular samples' verdict: every interference
    /// they find is found, and on these cases (each least gap far from 0, or a collision the
    /// regular samples see) no other.
    #[test]
    fn the_early_stop_agrees_with_the_whole_check() {
        for (pinion, ring, theta_deg, psi_deg) in internal_cases() {
            for turn in [0.0, 0.5] {
                let (theta, psi) = (theta_deg.to_radians(), psi_deg.to_radians());
                let (a, phi) = internal_placement(&pinion, &ring, theta, psi);
                let phi = phi + turn * 2.0 * PI / ring.teeth as f64;
                let g = internal_mesh_gap(&pinion, &ring, a, psi, phi, theta, BROAD_SAMPLES);
                let stops = internal_interferes(&pinion, &ring, a, psi, phi, theta, BROAD_SAMPLES);
                assert_eq!(stops, sections_interfere(g.min_gap, g.overlap), "z{} in z{} turn {turn}: {g:?}", pinion.teeth, ring.teeth);
            }
        }
    }

    /// How many whole teeth of `side` take part, at most, over a few directions of the other centre.
    fn most_teeth_kept(side: &Side) -> usize {
        let per_tooth = side.points.len() / side.teeth;
        [0.0, 0.7, -2.5, 3.0, 100.0]
            .iter()
            .map(|&towards| side.candidates(towards).iter().map(|r| r.len()).sum::<usize>() / per_tooth)
            .max()
            .unwrap()
    }

    #[test]
    fn the_internal_windows_keep_few_teeth() {
        let z20 = spur(20, ShiftMode::None);
        let ring = ring_for(&z20, 400);
        let a = crate::internal::internal_geometry(&z20, &ring).centre_distance;
        let (pinion_side, ring_side) = internal_sides(&z20, &ring, a);
        let (p, r) = (most_teeth_kept(&pinion_side), most_teeth_kept(&ring_side));
        assert!(r > 0 && r <= 10, "ring: {r} of 400, {:?}", ring_side.window);
        assert!(p > 0 && p <= 8, "pinion: {p} of 20, {:?}", pinion_side.window);

        let z300 = GearSpec { module: 1.0, ..spur(300, ShiftMode::None) };
        let ring = ring_for(&z300, 400);
        let a = crate::internal::internal_geometry(&z300, &ring).centre_distance;
        let (pinion_side, ring_side) = internal_sides(&z300, &ring, a);
        let (p, r) = (most_teeth_kept(&pinion_side), most_teeth_kept(&ring_side));
        assert!(r > 0 && r <= 45, "ring: {r} of 400, {:?}", ring_side.window);
        assert!(p > 0 && p <= 45, "pinion: {p} of 300, {:?}", pinion_side.window);
    }

    #[test]
    fn a_ring_outline_is_its_virtual_gear_outline() {
        let ring = ring_for(&spur(20, ShiftMode::None), 60);
        assert_eq!(gear_outline(&ring), gear_outline(&crate::dims::ring_virtual(&ring)));
        // 11357.4818 mm2: the virtual z60's area (Appendix B).
        assert!((polygon_area(&gear_outline(&ring).points) - 11357.4818).abs() < 0.5);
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

    /// A rack for `pinion`: its family's form, the opposite hand (a straight rack is right-handed),
    /// its module, angles, addendum, dedendum and backlash, height 12, no fillet.
    fn rack_for(pinion: &GearSpec, teeth: u32) -> GearSpec {
        let (form, hand) = match (&pinion.gear_type, &pinion.hand) {
            (GearType::Spur, _) => (Form::Straight, Hand::Right),
            (GearType::Helical, Hand::Right) => (Form::Helical, Hand::Left),
            (GearType::Helical, Hand::Left) => (Form::Helical, Hand::Right),
            (other, _) => panic!("no rack for {other:?}"),
        };
        let mut rack = GearSpec {
            gear_type: GearType::Rack,
            form,
            hand,
            teeth,
            rack_height: 12.0,
            shift: ShiftMode::None,
            centre: GearSpec::default().centre,
            ..pinion.clone()
        };
        rack.print.root_fillet = false;
        rack
    }

    /// `rack_mesh_gap` the plain way: on every sample every point of the pinion's outline turned
    /// and every point of the rack's placed, the kept segments of each against all the kept
    /// segments of the other (`reference_gap`). Nothing windowed, filtered by radius or sorted;
    /// its own placement of the rack.
    fn reference_rack_gap(
        pinion: &GearSpec,
        rack: &GearSpec,
        pinion_rotation: f64,
        position_angle: f64,
        shift: f64,
        samples: usize,
    ) -> MeshGap {
        let outline = gear_outline(pinion).points;
        let d1 = cyl_dims(pinion);
        let r1 = d1.pitch_r;
        let line_distance = r1 + d1.x * d1.m_n;
        // The pinion's tip circle and the rack's tip line, with the reference's wider margin.
        let pinion_reach = d1.tip_r + REFERENCE_MARGIN;
        let rack_tips = line_distance - rack.addendum * rack.module - REFERENCE_MARGIN;
        let n = [position_angle.cos(), position_angle.sin()];
        let d = [-n[1], n[0]];
        // The middle space's x at the lower face; the mid-width section moves the points and the
        // spaces alike, so x less this is the distance from the middle space in any section.
        let pitch = PI * cyl_dims(rack).m_t;
        let middle = (rack.teeth / 2) as f64 * pitch;
        // The outline repeats its first point last: drop it to have a closed polygon.
        let mut rack_outline = crate::rack::rack_points(rack);
        rack_outline.pop();
        let pinion_keeps = |p: P| p[0] * n[0] + p[1] * n[1] > rack_tips;
        let rack_keeps = |p: P| p[0].hypot(p[1]) < pinion_reach;
        let base = pinion_rotation + mid_twist(pinion);
        let mut result = MeshGap { min_gap: f64::INFINITY, max_gap: f64::NEG_INFINITY, overlap: false };
        for i in 0..samples {
            let e = 2.0 * PI / pinion.teeth as f64 * i as f64 / samples as f64;
            let a: Vec<P> = outline.iter().map(|p| rotate(*p, base + e)).collect();
            let b: Vec<P> = rack_outline
                .iter()
                .map(|&[x, y]| {
                    let along = x - middle + shift + r1 * e;
                    let out = line_distance - y;
                    [out * n[0] + along * d[0], out * n[1] + along * d[1]]
                })
                .collect();
            let (g, crossed) = reference_gap(&a, &b, &pinion_keeps, &rack_keeps);
            result.min_gap = result.min_gap.min(g);
            result.max_gap = result.max_gap.max(g);
            result.overlap |= crossed;
        }
        result
    }

    /// (pinion, rack, position angle theta and pinion rotation psi in degrees)
    type RackCase = (GearSpec, GearSpec, f64, f64);

    /// Where along the rack the pinion sits, as the shift of the rack's middle space: in phase
    /// over the middle, half and a quarter of a pitch off, over the first and the last space
    /// (straddling an end), with each end a pitch on past the pitch point (its end segments and
    /// a few teeth within reach), and clear of the rack.
    fn rack_positions(pinion: &GearSpec, rack: &GearSpec, theta: f64, psi: f64) -> Vec<(&'static str, f64)> {
        let s0 = crate::rack_pair::rack_shift(pinion, psi, theta);
        let p = PI * cyl_dims(rack).m_t;
        let (z, k) = (rack.teeth as f64, (rack.teeth / 2) as f64);
        let clear = k * p + cyl_dims(pinion).tip_r + 5.0 * p;
        vec![
            ("middle", s0),
            ("half a pitch off", s0 + p / 2.0),
            ("a quarter pitch off", s0 + p / 4.0),
            ("over the first space", s0 + k * p),
            ("over the last space", s0 - (z - k) * p),
            ("past the first space", s0 + (k + 1.0) * p),
            ("past the last space", s0 - (z - k + 1.0) * p),
            ("clear of the rack", s0 + clear),
        ]
    }

    /// Compares `rack_mesh_gap` with the reference on each case, position and fillet setting at
    /// `samples` samples; gives the counts of comparisons, collisions and clear meshes.
    fn compare_rack(cases: &[RackCase], samples: usize, positions: &[&str]) -> (usize, usize, usize) {
        let (mut compared, mut overlapping, mut clear, mut ends_in_reach) = (0, 0, 0, 0);
        for (pinion, rack, theta_deg, psi_deg) in cases {
            let (theta, psi) = (theta_deg.to_radians(), psi_deg.to_radians());
            for (place, shift) in rack_positions(pinion, rack, theta, psi) {
                if !positions.is_empty() && !positions.contains(&place) {
                    continue;
                }
                for root_fillet in [false, true] {
                    let p = with_fillet(pinion, root_fillet);
                    let what = format!(
                        "{:?} z{} {:?} on rack z{} theta {theta_deg} psi {psi_deg} {place} fillet {root_fillet} samples {samples}",
                        p.gear_type, p.teeth, p.shift, rack.teeth
                    );
                    assert_eq!(p.validate(), Ok(()), "{what}");
                    assert_eq!(rack.validate(), Ok(()), "{what}");
                    let new = rack_mesh_gap(&p, rack, psi, theta, shift, samples);
                    let old = reference_rack_gap(&p, rack, psi, theta, shift, samples);
                    let what = format!("{what}: {new:?} != {old:?}");
                    assert_eq!(new.overlap, old.overlap, "{what}");
                    assert!(gaps_agree(new.min_gap, old.min_gap) && gaps_agree(new.max_gap, old.max_gap), "{what}");
                    if place == "clear of the rack" {
                        assert!(new.min_gap.is_infinite() && !old.overlap, "{what}");
                    } else {
                        ends_in_reach += usize::from(place.starts_with("past") && new.min_gap.is_finite());
                    }
                    compared += 1;
                    overlapping += usize::from(old.overlap);
                    clear += usize::from(!old.overlap && old.min_gap > 0.0 && old.min_gap.is_finite());
                }
            }
        }
        // The positions past an end reach the end's segments for all but the smallest pinions.
        if positions.is_empty() {
            assert!(2 * ends_in_reach >= 4 * cases.len(), "{ends_in_reach} of {} past an end in reach", 4 * cases.len());
        }
        (compared, overlapping, clear)
    }

    /// Small pinions (profile shifted, undercut, helical at 45 degrees), ordinary and large ones,
    /// short and long racks, straight and helical, a pair whose least gap is at the tips and
    /// roots, at position angles round the turn.
    fn rack_cases() -> Vec<RackCase> {
        let (auto, none) = (ShiftMode::Auto, ShiftMode::None);
        let z4 = GearSpec { helix_angle_deg: 45.0, ..helical(4, Hand::Right, auto.clone(), 10.0) };
        let z10 = spur(10, auto.clone());
        let z10_undercut = spur(10, none.clone());
        let z20 = spur(20, none.clone());
        let hz20 = helical(20, Hand::Right, none.clone(), 10.0);
        let m1 = |s: GearSpec| GearSpec { module: 1.0, ..s };
        let z300 = m1(spur(300, none.clone()));
        let z8 = spur(8, auto.clone());
        let z12 = spur(12, ShiftMode::Manual(0.4));
        let z25 = spur(25, ShiftMode::Manual(-0.2));
        let z17 = helical(17, Hand::Left, auto, 8.0);
        let z400 = m1(spur(400, none.clone()));
        let z400_m2 = spur(400, none.clone());
        // A tip clearance of 0.03 mm, less than the flanks' 0.047: the least gap is at the roots.
        let tight = GearSpec { module: 0.3, dedendum: 1.1, ..spur(20, none) };
        vec![
            // The brief's six.
            (z4.clone(), rack_for(&z4, 10), 0.0, 0.0),
            (z10.clone(), rack_for(&z10, 10), 0.0, 0.0),
            (z10_undercut.clone(), rack_for(&z10_undercut, 10), -90.0, 0.0),
            (z20.clone(), rack_for(&z20, 10), 37.0, 11.0),
            (hz20.clone(), rack_for(&hz20, 10), 200.0, 7.0),
            (z300.clone(), rack_for(&z300, 200), 0.0, 0.0),
            // Short racks, shifted small pinions, a left-hand pinion, the largest pinions.
            (z4.clone(), rack_for(&z4, 4), 150.0, 3.0),
            (z8.clone(), rack_for(&z8, 6), -45.0, 2.0),
            (z12.clone(), rack_for(&z12, 4), 90.0, 0.0),
            (z25.clone(), rack_for(&z25, 30), 120.0, 3.0),
            (z17.clone(), rack_for(&z17, 12), -120.0, 1.0),
            (tight.clone(), rack_for(&tight, 30), 60.0, 1.0),
            (z400.clone(), rack_for(&z400, 200), 30.0, 0.5),
            (z400_m2.clone(), rack_for(&z400_m2, 200), 270.0, 0.0),
        ]
    }

    fn check_rack_cases(range: Range<usize>) -> (usize, usize, usize) {
        compare_rack(&rack_cases()[range], BROAD_SAMPLES, &[])
    }

    // Split so that they run in parallel.
    #[test]
    fn the_rack_check_matches_the_reference_small_pinions() {
        let (compared, overlapping, clear) = check_rack_cases(0..3);
        assert_eq!(compared, 48);
        assert!(overlapping >= 6 && clear >= 6, "{overlapping} overlapping, {clear} clear");
    }

    #[test]
    fn the_rack_check_matches_the_reference_ordinary_and_helical() {
        let (compared, overlapping, clear) = check_rack_cases(3..6);
        assert_eq!(compared, 48);
        assert!(overlapping >= 6 && clear >= 12, "{overlapping} overlapping, {clear} clear");
    }

    #[test]
    fn the_rack_check_matches_the_reference_short_racks_and_shifted_pinions() {
        let (compared, overlapping, clear) = check_rack_cases(6..12);
        assert_eq!(compared, 96);
        assert!(overlapping >= 10 && clear >= 20, "{overlapping} overlapping, {clear} clear");
    }

    #[test]
    fn the_rack_check_matches_the_reference_large_pinions() {
        let (compared, overlapping, clear) = check_rack_cases(12..14);
        assert_eq!(compared, 32);
        assert!(overlapping >= 4 && clear >= 8, "{overlapping} overlapping, {clear} clear");
    }

    #[test]
    fn the_rack_check_at_the_guard_sample_count() {
        let cases = rack_cases();
        let subset = [cases[2].clone(), cases[4].clone(), cases[5].clone(), cases[8].clone(), cases[11].clone()];
        let places = ["middle", "half a pitch off", "over the first space", "over the last space"];
        let (compared, overlapping, clear) = compare_rack(&subset, MESH_SAMPLES, &places);
        assert_eq!(compared, 40);
        assert!(overlapping >= 8 && clear >= 8, "{overlapping} overlapping, {clear} clear");
    }

    #[test]
    fn the_rack_window_keeps_few_teeth() {
        // The pinion's teeth that can reach past the rack's tip line, with a pitch of margin.
        for (pinion, most) in [(spur(20, ShiftMode::None), 9), (GearSpec { module: 1.0, ..spur(400, ShiftMode::None) }, 26)] {
            let rack = rack_for(&pinion, 10);
            let side = rack_pinion_side(&pinion, &rack);
            let kept = most_teeth_kept(&side);
            assert!(kept > 0 && kept <= most, "z{}: {kept} of {}, {:?}", pinion.teeth, pinion.teeth, side.window);
        }
    }

    /// A gap of 0.047 everywhere but a dip at `t0` that falls below 0 over 0.43 of a regular step
    /// (of 48 per pitch) and lies between two samples, where it is still 0.017: the
    /// gaps of a collision the regular samples step over. Counts its calls.
    fn dip(t0: f64, calls: &mut usize) -> impl FnMut(f64) -> (f64, bool) + '_ {
        let w = 1.0 / 48.0;
        move |t| {
            *calls += 1;
            let g = 0.047 - 0.06 * (1.0 - (t - t0).abs() / w).max(0.0);
            (g, g < 0.0)
        }
    }

    #[test]
    fn the_refinement_finds_a_collision_between_samples() {
        let plain = Sampling { samples: 48, refine_below: None, periodic: true, stop_at_interference: false };
        let refined = Sampling { refine_below: Some(0.0235), ..plain };
        for t0 in [10.5 / 48.0, 0.5 / 48.0, 47.5 / 48.0] {
            let mut calls = 0;
            let g = sample_pitch(plain, &mut dip(t0, &mut calls));
            assert!(!g.overlap && g.min_gap > 0.016, "t0 {t0}: {g:?}");
            assert_eq!(calls, 48);
            let mut calls = 0;
            let g = sample_pitch(refined, &mut dip(t0, &mut calls));
            assert!(g.overlap && g.min_gap < 0.0, "t0 {t0}: {g:?}");
            // Only the neighbourhood of the dip is refined.
            assert!(calls > 48 && calls < 48 + 60, "t0 {t0}: {calls} calls");
            let mut calls = 0;
            let stops = sample_pitch(Sampling { stop_at_interference: true, ..refined }, &mut dip(t0, &mut calls));
            assert!(stops.overlap, "t0 {t0}");
        }
        // A rack is not periodic: a dip just before the first sample is not one it travels to,
        // one just before the end of the pitch is.
        let rack = Sampling { periodic: false, ..refined };
        let mut calls = 0;
        assert!(!sample_pitch(rack, &mut dip(-0.4 / 48.0, &mut calls)).overlap);
        let mut calls = 0;
        assert!(sample_pitch(rack, &mut dip(47.6 / 48.0, &mut calls)).overlap);
    }

    #[test]
    fn the_refinement_wraps_round_a_periodic_pitch() {
        // A notch just before the end of the pitch (at 1 - 0.2 / 48), steep on its left and
        // shallow on its right, which runs on past the end: sample 0 lies in its shallow side
        // (gap 0.004), sample 47 outside its steep one (0.047). Only a periodic pitch (wheels, the
        // endless rack) refines from sample 0 back to the end, and finds it.
        let step = 1.0 / 48.0;
        let notch = |t: f64| {
            let c = 1.0 - 0.2 * step;
            // the distance before (negative) or after the notch, round the pitch
            let u = (t - c + 0.5).rem_euclid(1.0) - 0.5;
            let depth = if u < 0.0 { 1.0 + u / (0.05 * step) } else { 1.0 - u / (0.7 * step) };
            let g = 0.047 - 0.06 * depth.max(0.0);
            (g, g < 0.0)
        };
        let refined = Sampling { samples: 48, refine_below: Some(0.0235), periodic: true, stop_at_interference: false };
        assert!(notch(0.0).0 < 0.0235 && notch(47.0 * step).0 > 0.0235);
        assert!(sample_pitch(refined, &mut |t| notch(t)).overlap);
        assert!(!sample_pitch(Sampling { periodic: false, ..refined }, &mut |t| notch(t)).overlap);
    }

    #[test]
    fn the_refinement_costs_nothing_near_the_nominal_gap() {
        let refined = Sampling { samples: 48, refine_below: Some(0.0235), periodic: false, stop_at_interference: false };
        let mut calls = 0;
        let g = sample_pitch(refined, &mut |t| {
            calls += 1;
            (0.047 + 0.0001 * (40.0 * t).sin(), false)
        });
        assert_eq!(calls, 48);
        assert!(g.min_gap > 0.046 && g.max_gap < 0.048, "{g:?}");
        // Steady gaps a third of the threshold (a pair near its fit) stop after two halvings.
        let mut calls = 0;
        sample_pitch(refined, &mut |_| {
            calls += 1;
            (0.0235 / 3.0, false)
        });
        assert!(calls <= 48 * 4 + 1, "{calls}");
        // Gaps far below it everywhere (no backlash) are followed down to 1/1440 of the pitch,
        // each position once.
        let mut calls = 0;
        let g = sample_pitch(refined, &mut |_| {
            calls += 1;
            (0.000001, false)
        });
        assert_eq!(calls, 1441);
        assert_eq!(g.min_gap, 0.000001);
        // The threshold: half the flanks' nominal gap, at least the floor.
        let z20 = spur(20, ShiftMode::None);
        assert!((refine_threshold(&z20, &rack_for(&z20, 10)) - 0.046985 / 2.0).abs() < 1e-6);
        let mut tight = z20.clone();
        tight.print.backlash = 0.0;
        assert_eq!(refine_threshold(&tight, &rack_for(&tight, 10)), REFINE_FLOOR);
    }

    #[test]
    fn the_refined_rack_check_matches_a_dense_reference() {
        // Pairs whose least gap is a few micrometres or less (the rack's tip corner passing a
        // pinion flank near its base circle; found by a sweep of 20,490 pairs) and their
        // neighbours that just collide, at pressure angle 14.5.
        let at_14_5 = |s: GearSpec| GearSpec { pressure_angle_deg: 14.5, ..s };
        let helical_30 = |teeth, shift| GearSpec { helix_angle_deg: 30.0, ..helical(teeth, Hand::Right, shift, 10.0) };
        let pinions = [
            at_14_5(spur(15, ShiftMode::Manual(0.1))),
            at_14_5(spur(15, ShiftMode::Manual(0.09))),
            at_14_5(spur(29, ShiftMode::Manual(-0.5))),
            at_14_5(spur(29, ShiftMode::Manual(-0.51))),
            at_14_5(helical_30(12, ShiftMode::None)),
            at_14_5(helical_30(12, ShiftMode::Manual(-0.005))),
        ];
        let dense = FINE_PER_PITCH;
        let (mut colliding, mut clear) = (0, 0);
        for pinion in &pinions {
            let rack = rack_for(pinion, 20);
            assert_eq!(pinion.validate(), Ok(()), "{pinion:?}");
            assert_eq!(rack.validate(), Ok(()), "{rack:?}");
            let shift = crate::rack_pair::rack_shift(pinion, 0.0, 0.0);
            let reference = reference_rack_gap(pinion, &rack, 0.0, 0.0, shift, dense);
            let collides = sections_interfere(reference.min_gap, reference.overlap);
            let what = format!("z{} {:?}: dense {reference:?}", pinion.teeth, pinion.shift);
            assert_eq!(rack_interferes(pinion, &rack, 0.0, 0.0, shift, MESH_SAMPLES, false), collides, "{what}");
            assert!(reference.min_gap < 0.004, "{what}");
            colliding += usize::from(collides);
            clear += usize::from(!collides);
        }
        assert!(colliding >= 2 && clear >= 2, "{colliding} colliding, {clear} clear");
    }

    /// Both members' backlash set to `b`.
    fn backlash(s: &GearSpec, b: f64) -> GearSpec {
        let mut s = s.clone();
        s.print.backlash = b;
        s
    }

    #[test]
    fn an_external_collision_between_samples_is_found() {
        // Module 2, pressure angle 25, z35 and z8 unshifted, backlash 0.03, fillet: the 48
        // regular samples find a least gap of 0.0000009 mm; 1440 and 4800 a crossing.
        let at_25 = |s: GearSpec| GearSpec { pressure_angle_deg: 25.0, ..backlash(&with_fillet(&s, true), 0.03) };
        let (a, b) = (at_25(spur(35, ShiftMode::None)), at_25(spur(8, ShiftMode::None)));
        let a_w = parallel_geometry(&a, &b).centre_distance;
        let phi = external_phase(&a, &b, 0.0, 0.0);
        let regular = external_mesh_gap(&a, &b, a_w, 0.0, phi, 0.0, MESH_SAMPLES);
        assert!(!sections_interfere(regular.min_gap, regular.overlap), "{regular:?}");
        let dense = reference_mesh_gap(&a, &b, a_w, 0.0, phi, 0.0, 4800);
        assert!(sections_interfere(dense.min_gap, dense.overlap), "{dense:?}");
        assert!(external_interferes(&a, &b, a_w, 0.0, phi, 0.0, MESH_SAMPLES));
        let e = crate::mesh::check_external(&a, &b).unwrap_err();
        assert_eq!(e.field, "teeth");
        assert!(e.reason.starts_with("the teeth of this pair would collide"), "{}", e.reason);
    }

    /// The refined verdict of each check against a reference at every 1/1440 of a pitch, at
    /// backlash `b` (0.02 and 0.005; 0.1 is in the dense tests above): pairs near their limits,
    /// colliding and clear.
    fn dense_verdicts_agree(check: usize, b: f64) -> (usize, usize) {
        let dense = FINE_PER_PITCH;
        let (mut colliding, mut clear) = (0, 0);
        {
            match check {
                0 => {
                    let at_25 = |s: GearSpec| GearSpec { pressure_angle_deg: 25.0, ..backlash(&with_fillet(&s, true), b) };
                    for (p, q) in [
                        (at_25(spur(35, ShiftMode::None)), at_25(spur(8, ShiftMode::None))),
                        (backlash(&spur(20, ShiftMode::None), b), backlash(&spur(40, ShiftMode::None), b)),
                        (backlash(&spur(9, ShiftMode::None), b), backlash(&spur(30, ShiftMode::None), b)),
                        (backlash(&helical(12, Hand::Right, ShiftMode::Auto, 10.0), b), backlash(&helical(30, Hand::Left, ShiftMode::Auto, 10.0), b)),
                    ] {
                        let a_w = parallel_geometry(&p, &q).centre_distance;
                        let phi = external_phase(&p, &q, 0.0, 0.0);
                        let r = reference_mesh_gap(&p, &q, a_w, 0.0, phi, 0.0, dense);
                        let collides = sections_interfere(r.min_gap, r.overlap);
                        assert_eq!(external_interferes(&p, &q, a_w, 0.0, phi, 0.0, MESH_SAMPLES), collides, "z{} + z{} backlash {b}: {r:?}", p.teeth, q.teeth);
                        colliding += usize::from(collides);
                        clear += usize::from(!collides);
                    }
                }
                1 => {
                    let fillet = |s: GearSpec| backlash(&with_fillet(&s, true), b);
                    for (p, z2) in [(fillet(spur(25, ShiftMode::None)), 33), (fillet(spur(20, ShiftMode::None)), 29), (fillet(spur(20, ShiftMode::None)), 60), (fillet(spur(12, ShiftMode::Auto)), 30)] {
                        let ring = backlash(&ring_for(&p, z2), b);
                        let (a, phi) = internal_placement(&p, &ring, 0.0, 0.0);
                        let r = reference_internal_gap(&p, &ring, a, 0.0, phi, 0.0, dense, Search::Grid);
                        let collides = sections_interfere(r.min_gap, r.overlap);
                        assert_eq!(internal_interferes(&p, &ring, a, 0.0, phi, 0.0, MESH_SAMPLES), collides, "z{} in z{z2} backlash {b}: {r:?}", p.teeth);
                        colliding += usize::from(collides);
                        clear += usize::from(!collides);
                    }
                }
                _ => {
                    let at_14_5 = |s: GearSpec| GearSpec { pressure_angle_deg: 14.5, ..backlash(&s, b) };
                    for p in [at_14_5(spur(15, ShiftMode::Manual(0.1))), at_14_5(spur(20, ShiftMode::None)), backlash(&spur(14, ShiftMode::None), b), backlash(&spur(20, ShiftMode::None), b)] {
                        let rack = rack_for(&p, 20);
                        let shift = crate::rack_pair::rack_shift(&p, 0.0, 0.0);
                        let r = reference_rack_gap(&p, &rack, 0.0, 0.0, shift, dense);
                        let collides = sections_interfere(r.min_gap, r.overlap);
                        assert_eq!(rack_interferes(&p, &rack, 0.0, 0.0, shift, MESH_SAMPLES, false), collides, "z{} {:?} backlash {b}: {r:?}", p.teeth, p.shift);
                        colliding += usize::from(collides);
                        clear += usize::from(!collides);
                    }
                }
            }
        }
        (colliding, clear)
    }

    // One test per check and backlash, so that they run in parallel; each check meets a collision
    // and clear pairs over its two backlashes.
    #[test]
    fn the_refined_external_check_finds_collisions_between_samples() {
        // Pairs near z35 + z8 at 25 degrees whose 48 regular samples are clear while a reference
        // at every 1/1440 of a pitch collides (found by a search over z28..44 with z7..9, backlash
        // 0.02..0.05, pressure angle 20 and 25): only the refinement finds them, so this fails
        // with it disabled.
        let pair = |alpha: f64, z1, z2, shift2, b| {
            let p = GearSpec { pressure_angle_deg: alpha, ..backlash(&with_fillet(&spur(z1, ShiftMode::None), true), b) };
            let q = GearSpec { teeth: z2, shift: shift2, ..p.clone() };
            (p, q)
        };
        for (p, q) in [
            pair(20.0, 30, 8, ShiftMode::Manual(0.2), 0.035),
            pair(25.0, 35, 8, ShiftMode::None, 0.03),
            pair(25.0, 43, 8, ShiftMode::None, 0.035),
        ] {
            let what = format!("pa{} z{} + z{} {:?} backlash {}", p.pressure_angle_deg, p.teeth, q.teeth, q.shift, p.print.backlash);
            assert_eq!((p.validate(), q.validate()), (Ok(()), Ok(())), "{what}");
            let a_w = parallel_geometry(&p, &q).centre_distance;
            let phi = external_phase(&p, &q, 0.0, 0.0);
            let regular = external_mesh_gap(&p, &q, a_w, 0.0, phi, 0.0, MESH_SAMPLES);
            assert!(!sections_interfere(regular.min_gap, regular.overlap), "{what}: {regular:?}");
            let dense = reference_mesh_gap(&p, &q, a_w, 0.0, phi, 0.0, FINE_PER_PITCH);
            assert!(sections_interfere(dense.min_gap, dense.overlap), "{what}: {dense:?}");
            assert!(external_interferes(&p, &q, a_w, 0.0, phi, 0.0, MESH_SAMPLES), "{what}");
        }
    }

    #[test]
    fn the_refined_checks_match_a_dense_reference_at_low_backlash_external_0_02() {
        let (colliding, clear) = dense_verdicts_agree(0, 0.02);
        assert!(colliding >= 1 && clear >= 1, "{colliding} colliding, {clear} clear");
    }

    #[test]
    fn the_refined_checks_match_a_dense_reference_at_low_backlash_external_0_005() {
        let (colliding, clear) = dense_verdicts_agree(0, 0.005);
        assert!(colliding >= 1 && clear >= 1, "{colliding} colliding, {clear} clear");
    }

    #[test]
    fn the_refined_checks_match_a_dense_reference_at_low_backlash_internal_0_02() {
        let (colliding, clear) = dense_verdicts_agree(1, 0.02);
        assert!(colliding >= 1 && clear >= 1, "{colliding} colliding, {clear} clear");
    }

    #[test]
    fn the_refined_checks_match_a_dense_reference_at_low_backlash_internal_0_005() {
        let (colliding, clear) = dense_verdicts_agree(1, 0.005);
        assert!(colliding >= 1 && clear >= 1, "{colliding} colliding, {clear} clear");
    }

    #[test]
    fn the_refined_checks_match_a_dense_reference_at_low_backlash_rack() {
        let (c1, k1) = dense_verdicts_agree(2, 0.02);
        let (c2, k2) = dense_verdicts_agree(2, 0.005);
        assert!(c1 + c2 >= 1 && k1 + k2 >= 2, "{} colliding, {} clear", c1 + c2, k1 + k2);
    }

    /// The unit square, counter-clockwise.
    fn unit_square() -> Vec<P> {
        vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]
    }

    #[test]
    fn the_touching_rule_matches_the_references_without_backlash() {
        // At backlash 0 the flanks touch on every sample, so the vertex half of the rule runs on
        // every one, in the fast path and in each reference (its own crossing tolerance and its
        // own point-in-polygon on the whole outlines). The verdicts and the gaps below the margin
        // agree; clear and colliding pairs both.
        let samples = 12;
        let none = |s: GearSpec| backlash(&s, 0.0);
        let (mut colliding, mut clear) = (0, 0);
        let mut count = |interferes: bool| {
            colliding += usize::from(interferes);
            clear += usize::from(!interferes);
        };
        for (p, q) in [
            (none(spur(20, ShiftMode::None)), none(spur(40, ShiftMode::None))),
            (none(helical(12, Hand::Right, ShiftMode::Auto, 10.0)), none(helical(30, Hand::Left, ShiftMode::Auto, 10.0))),
            (none(spur(8, ShiftMode::None)), none(spur(40, ShiftMode::None))),
        ] {
            let a_w = parallel_geometry(&p, &q).centre_distance;
            let phi = external_phase(&p, &q, 0.0, 0.0);
            let (new, old) = (external_mesh_gap(&p, &q, a_w, 0.0, phi, 0.0, samples), reference_mesh_gap(&p, &q, a_w, 0.0, phi, 0.0, samples));
            assert_eq!(new.overlap, old.overlap, "z{} + z{}: {new:?} != {old:?}", p.teeth, q.teeth);
            assert!(gaps_agree(new.min_gap, old.min_gap), "z{} + z{}: {new:?} != {old:?}", p.teeth, q.teeth);
            count(new.overlap);
        }
        let at_14_5 = |s: GearSpec| GearSpec { pressure_angle_deg: 14.5, ..s };
        for p in [none(spur(20, ShiftMode::None)), none(at_14_5(spur(20, ShiftMode::None))), none(GearSpec { pressure_angle_deg: 25.0, ..spur(19, ShiftMode::None) })] {
            let rack = rack_for(&p, 20);
            let shift = crate::rack_pair::rack_shift(&p, 0.0, 0.0);
            let (new, old) = (rack_mesh_gap(&p, &rack, 0.0, 0.0, shift, samples), reference_rack_gap(&p, &rack, 0.0, 0.0, shift, samples));
            assert_eq!(new.overlap, old.overlap, "rack z{}: {new:?} != {old:?}", p.teeth);
            assert!(gaps_agree(new.min_gap, old.min_gap), "rack z{}: {new:?} != {old:?}", p.teeth);
            count(new.overlap);
        }
        for (p, z2) in [(none(with_fillet(&spur(20, ShiftMode::None), true)), 60), (none(spur(12, ShiftMode::Auto)), 30)] {
            let ring = backlash(&ring_for(&p, z2), 0.0);
            let (a, phi) = internal_placement(&p, &ring, 0.0, 0.0);
            let new = internal_mesh_gap(&p, &ring, a, 0.0, phi, 0.0, samples);
            let old = reference_internal_gap(&p, &ring, a, 0.0, phi, 0.0, samples, Search::Grid);
            assert_eq!(new.overlap, old.overlap, "z{} in z{z2}: {new:?} != {old:?}", p.teeth);
            assert!(gaps_agree(new.min_gap, old.min_gap), "z{} in z{z2}: {new:?} != {old:?}", p.teeth);
            count(new.overlap);
        }
        assert!(colliding >= 1 && clear >= 3, "{colliding} colliding, {clear} clear");
    }

    #[test]
    fn overlaps_whose_crossings_lie_at_vertices_are_found() {
        // A triangle whose edge runs exactly through two corners of the square, (1, 0) and
        // (0, 1), and which covers the half of the square with its corner (0, 0): overlap 0.5,
        // and every point where the boundaries meet is a vertex.
        let triangle = vec![[1.0, 0.0], [0.0, 1.0], [-1.0, -1.0]];
        assert!(closed_polygons_interfere(&unit_square(), &triangle));
        assert!(closed_polygons_interfere(&triangle, &unit_square()));
        // The same moved 1e-10 off the corners: its edges cross the square's within TOUCH of them.
        let off: Vec<P> = triangle.iter().map(|p| [p[0] + 1e-10, p[1] + 1e-10]).collect();
        assert!(closed_polygons_interfere(&unit_square(), &off));
        // A shallow tip 1e-6 deep: its flanks rise at 1e-3, so they cross the square's bottom at
        // x = 0.5 -+ 0.001, and the square's bottom has vertices 5e-7 either side of each crossing
        // (within 5e-10 of the flank's line, inside TOUCH): no crossing counts, the tip is inside.
        let c = 1e-3;
        let mut square = vec![[0.0, 0.0]];
        for x in [0.5 - c - 5e-7, 0.5 - c + 5e-7, 0.5 + c - 5e-7, 0.5 + c + 5e-7] {
            square.push([x, 0.0]);
        }
        square.extend([[1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]);
        let y0 = 1e-6 - 1e-3;
        let tip = vec![[0.5, 1e-6], [-0.5, y0], [0.5, -1.0], [1.5, y0]];
        assert!(closed_polygons_interfere(&square, &tip));
        assert!(closed_polygons_interfere(&tip, &square));
    }

    #[test]
    fn touching_polygons_do_not_interfere() {
        // Collinear overlapping edges: a square beside the unit square, sharing part of its side.
        let beside = vec![[1.0, 0.5], [2.0, 0.5], [2.0, 1.5], [1.0, 1.5]];
        assert!(!closed_polygons_interfere(&unit_square(), &beside));
        // A vertex on an edge: a triangle standing on the square's top with its apex.
        let standing = vec![[0.5, 1.0], [1.0, 2.0], [0.0, 2.0]];
        assert!(!closed_polygons_interfere(&unit_square(), &standing));
        // A corner on a corner, and a hair apart.
        let corner = vec![[1.0, 1.0], [2.0, 1.0], [2.0, 2.0], [1.0, 2.0]];
        assert!(!closed_polygons_interfere(&unit_square(), &corner));
        let apart: Vec<P> = beside.iter().map(|p| [p[0] + 1e-12, p[1]]).collect();
        assert!(!closed_polygons_interfere(&unit_square(), &apart));
        // A hair across (within TOUCH) touches; a little more than TOUCH interferes.
        let hair: Vec<P> = beside.iter().map(|p| [p[0] - 5e-10, p[1]]).collect();
        assert!(!closed_polygons_interfere(&unit_square(), &hair));
        let across: Vec<P> = beside.iter().map(|p| [p[0] - 1e-8, p[1]]).collect();
        assert!(closed_polygons_interfere(&unit_square(), &across));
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
