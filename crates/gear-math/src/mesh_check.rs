//! A 2D check that two placed gears mesh: their mid-plane sections as polygons, turned through
//! one pitch of the picked gear. Lengths in mm, angles in radians.

use crate::dims::cyl_dims;
use crate::outline::{tooth_segments, Seg};
use crate::phase::mid_twist;
use crate::spec::GearSpec;
use std::f64::consts::PI;

/// Samples through one pitch of the picked gear.
pub const MESH_SAMPLES: usize = 48;

/// Points per arc of the outline polygon.
const ARC_POINTS: usize = 17;

/// How far beyond the other gear's tip circle segments still take part, mm.
const REACH_MARGIN: f64 = 0.5;

type P = [f64; 2];

fn rotate(p: P, a: f64) -> P {
    let (s, c) = a.sin_cos();
    [p[0] * c - p[1] * s, p[0] * s + p[1] * c]
}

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
    let points = (0..spec.teeth).flat_map(|k| tooth.iter().map(move |p| rotate(*p, pitch * k as f64))).collect();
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

fn point_to_segment(p: P, a: P, b: P) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
    (p[0] - a[0] - t * dx).hypot(p[1] - a[1] - t * dy)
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
    let mut best = f64::INFINITY;
    let mut crossed = false;
    for s in sa {
        for t in sb {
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
            best = best
                .min(point_to_segment(s.from, t.from, t.to))
                .min(point_to_segment(s.to, t.from, t.to))
                .min(point_to_segment(t.from, s.from, s.to))
                .min(point_to_segment(t.to, s.from, s.to));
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
    let (p1, p2) = (gear_outline(picked), gear_outline(partner));
    let (tip1, tip2) = (cyl_dims(picked).tip_r, cyl_dims(partner).tip_r);
    let (z1, z2) = (picked.teeth as f64, partner.teeth as f64);
    let (s, c) = position_angle.sin_cos();
    let centre = [centre_distance * c, centre_distance * s];
    // A point takes part only within its reach of the other gear's centre; its own radius does not
    // change as it turns, so the points that can never reach are left out once, here.
    let (reach1, reach2) = (tip2 + REACH_MARGIN, tip1 + REACH_MARGIN);
    let s1 = reachable_segments(&p1.points, centre_distance - reach1);
    let s2 = reachable_segments(&p2.points, centre_distance - reach2);
    let near_partner = |p: P| {
        let (dx, dy) = (p[0] - centre[0], p[1] - centre[1]);
        dx * dx + dy * dy < reach1 * reach1
    };
    let near_picked = |p: P| p[0] * p[0] + p[1] * p[1] < reach2 * reach2;
    let (base1, base2) = (picked_rotation + mid_twist(picked), partner_rotation + mid_twist(partner));
    let mut result = MeshGap { min_gap: f64::INFINITY, max_gap: f64::NEG_INFINITY, overlap: false };
    for i in 0..samples {
        let e = 2.0 * PI / z1 * i as f64 / samples as f64;
        let a = placed_pieces(&s1, base1 + e, [0.0, 0.0], &near_partner);
        let b = placed_pieces(&s2, base2 - e * z1 / z2, centre, &near_picked);
        let (g, crossed) = pieces_gap(&a, &b);
        result.min_gap = result.min_gap.min(g);
        result.max_gap = result.max_gap.max(g);
        result.overlap |= crossed;
    }
    result
}

/// The segments of the closed polygon `pts` with an end point at least `min_r` from its centre.
fn reachable_segments(pts: &[P], min_r: f64) -> Vec<(P, P)> {
    let n = pts.len();
    // A hair of slack so that rounding cannot drop a point the exact test would keep.
    let limit = min_r - 1e-9;
    let far: Vec<bool> = pts.iter().map(|p| limit <= 0.0 || p[0] * p[0] + p[1] * p[1] >= limit * limit).collect();
    (0..n).filter(|&i| far[i] || far[(i + 1) % n]).map(|i| (pts[i], pts[(i + 1) % n])).collect()
}

/// `segs` turned by `angle` and moved by `offset`, as pieces, those with an end point `keep` accepts.
fn placed_pieces(segs: &[(P, P)], angle: f64, offset: P, keep: &dyn Fn(P) -> bool) -> Vec<Piece> {
    let (s, c) = angle.sin_cos();
    let place = |p: P| [p[0] * c - p[1] * s + offset[0], p[0] * s + p[1] * c + offset[1]];
    segs.iter()
        .filter_map(|&(from, to)| {
            let (from, to) = (place(from), place(to));
            (keep(from) || keep(to)).then(|| piece(from, to))
        })
        .collect()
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

    /// `external_mesh_gap` as it was before the radius pre-filter: every point turned and tested
    /// on every sample.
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
            let (g, crossed) = polyline_gap(&a, true, &b, true, &near_partner, &near_picked);
            result.min_gap = result.min_gap.min(g);
            result.max_gap = result.max_gap.max(g);
            result.overlap |= crossed;
        }
        result
    }

    #[test]
    fn the_pre_filtered_check_matches_the_reference() {
        let auto = ShiftMode::Auto;
        let none = ShiftMode::None;
        // (picked, partner, theta, psi in degrees, extra partner turn in pitches)
        let cases = [
            (spur(20, none.clone()), spur(40, none.clone()), 0.0_f64, 0.0_f64, 0.0),
            (spur(20, none.clone()), spur(40, none.clone()), 37.0, 11.0, 0.0),
            (spur(20, none.clone()), spur(40, none.clone()), 0.0, 0.0, 0.5),
            (spur(4, auto.clone()), spur(40, auto.clone()), 0.0, 0.0, 0.0),
            (spur(4, auto.clone()), spur(4, auto.clone()), 0.0, 0.0, 0.0),
            (spur(5, auto.clone()), spur(400, auto.clone()), 120.0, 3.0, 0.0),
            (spur(7, none.clone()), spur(20, none.clone()), 0.0, 0.0, 0.0),
            (spur(8, none.clone()), spur(40, none.clone()), 0.0, 0.0, 0.0),
            (spur(10, auto.clone()), spur(10, auto.clone()), 0.0, 0.0, 0.0),
            (spur(10, auto.clone()), spur(20, auto.clone()), -45.0, 2.0, 0.0),
            (spur(17, auto.clone()), spur(100, auto.clone()), 0.0, 0.0, 0.0),
            (spur(20, ShiftMode::Manual(0.5)), spur(20, none.clone()), 0.0, 0.0, 0.0),
            (spur(30, ShiftMode::Manual(-0.3)), spur(50, ShiftMode::Manual(0.3)), 200.0, 0.0, 0.0),
            (spur(100, auto.clone()), spur(400, auto.clone()), 0.0, 0.0, 0.0),
            (spur(400, auto.clone()), spur(400, auto.clone()), 0.0, 0.0, 0.0),
            (spur(400, auto.clone()), spur(400, auto.clone()), 0.0, 0.0, 0.25),
            (helical(12, Hand::Right, auto.clone(), 10.0), helical(30, Hand::Left, auto.clone(), 10.0), 0.0, 0.0, 0.0),
            (helical(20, Hand::Right, none.clone(), 10.0), helical(30, Hand::Left, none.clone(), 6.0), 30.0, 7.0, 0.0),
            (helical(6, Hand::Left, auto.clone(), 8.0), helical(60, Hand::Right, auto.clone(), 8.0), 90.0, 0.0, 0.0),
            (helical(41, Hand::Right, auto.clone(), 10.0), helical(100, Hand::Left, auto.clone(), 10.0), 0.0, 0.0, 0.3),
            (helical(250, Hand::Right, none.clone(), 10.0), helical(400, Hand::Left, none.clone(), 10.0), 0.0, 0.0, 0.0),
            (
                GearSpec { helix_angle_deg: 35.0, ..helical(10, Hand::Right, ShiftMode::Manual(0.4), 10.0) },
                GearSpec { helix_angle_deg: 35.0, ..helical(23, Hand::Left, ShiftMode::Manual(0.1), 10.0) },
                0.0,
                0.0,
                0.0,
            ),
        ];
        let mut overlapping = 0;
        for (picked, partner, theta_deg, psi_deg, turn) in cases {
            for root_fillet in [false, true] {
                let (a, b) = (with_fillet(&picked, root_fillet), with_fillet(&partner, root_fillet));
                let (theta, psi) = (theta_deg.to_radians(), psi_deg.to_radians());
                let a_w = parallel_geometry(&a, &b).centre_distance;
                let phi = external_phase(&a, &b, psi, theta) + turn * 2.0 * PI / b.teeth as f64;
                let new = external_mesh_gap(&a, &b, a_w, psi, phi, theta, MESH_SAMPLES);
                let old = reference_mesh_gap(&a, &b, a_w, psi, phi, theta, MESH_SAMPLES);
                let what = format!("z{} + z{} theta {theta_deg} fillet {root_fillet}: {new:?} != {old:?}", a.teeth, b.teeth);
                assert_eq!(new.overlap, old.overlap, "{what}");
                assert!((new.min_gap - old.min_gap).abs() < 1e-12, "{what}");
                assert!((new.max_gap - old.max_gap).abs() < 1e-12, "{what}");
                overlapping += usize::from(old.overlap);
            }
        }
        // The cases include collisions, not only clean meshes.
        assert!(overlapping >= 4, "{overlapping}");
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
