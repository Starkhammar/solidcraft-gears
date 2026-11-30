//! Outline of one tooth as lines, arcs and smooth point runs, and the area of the gear outline.
//! Lengths in mm, angles in radians.

use crate::dims::CylDims;

/// One piece of the tooth outline.
#[derive(Clone, Debug, PartialEq)]
pub enum Seg {
    Line { from: [f64; 2], to: [f64; 2] },
    /// Counter-clockwise around `centre`.
    Arc { centre: [f64; 2], from: [f64; 2], to: [f64; 2] },
    /// A smooth curve through the points, in order.
    Spline { points: Vec<[f64; 2]> },
}

/// Points per flank spline.
const FLANK_POINTS: usize = 41;
/// Points per fillet spline.
const FILLET_POINTS: usize = 41;
/// Resampled points per spline interval when integrating the area (40 intervals -> 2000 per flank).
const AREA_SUBDIVISIONS: usize = 50;
/// The shortest spline the outline of a valid gear has, end to end, mm: SolidCraft fits a spline
/// to its points within 0.001 mm and refuses one whose points coincide ("a curve needs at least 2
/// distinct points"). `validate` refuses the gears whose flank would be shorter (a tip circle
/// within this of the base circle) and whose tooth spaces close above the root circle; a root
/// fillet shorter than this, just inside that boundary, is left out ([`fillet_fits`]).
pub const MIN_SPLINE_CHORD: f64 = 0.001;
/// The shortest arc chord the outline of a valid gear has, mm. On real builds SolidCraft refuses
/// to extrude an outline holding an arc of a chord of 1e-5 to 2e-5 mm ("SMLib's result is not a
/// closed solid", "no closed profiles") and builds one of 2.5e-5 mm and more (below about 7e-6 mm
/// the arc's ends are joined and it builds again); twice the largest failure
/// (docs/reference/commands.md, "The shortest arc").
pub const MIN_ARC_CHORD: f64 = 4e-5;
/// The smallest sweep of an arc of the outline of a valid gear, radians. SolidCraft refuses to
/// extrude an outline holding an arc of a sweep of 1e-6 to 4.5e-6 rad at radii of 34 to 795 mm
/// ("a NURBS form that is not its analytic surface"), and built every one of 6e-6 rad tried, at
/// radii of 13 to 973 mm (commands.md, "The shortest arc"). The root arc of a pinned test design
/// (spur m0.3 z400 at 14.5 degrees, 1.5 / 2, backlash 0) sweeps 6.8e-6 rad.
pub const MIN_ARC_SWEEP: f64 = 6e-6;

/// Whether SolidCraft builds an arc of `radius` that sweeps `sweep` radians as part of an
/// outline: its chord at least [`MIN_ARC_CHORD`] and its sweep at least [`MIN_ARC_SWEEP`].
pub fn arc_drawable(radius: f64, sweep: f64) -> bool {
    sweep >= MIN_ARC_SWEEP && 2.0 * radius * (sweep / 2.0).sin() >= MIN_ARC_CHORD
}

/// Which arc of an outline SolidCraft would not build ([`arc_drawable`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ShortArc {
    /// The arc on the tip circle (the teeth come close to a point).
    Tip,
    /// The arc on the root circle (the tooth spaces come close to closing).
    Root,
}

/// The first arc about the gear's centre in `segs` (one tooth of `d`, as [`tooth_segments`] gives
/// it) that SolidCraft would not build, and which circle it lies on.
pub fn short_arc(d: &CylDims, segs: &[Seg]) -> Option<ShortArc> {
    segs.iter().find_map(|seg| match seg {
        Seg::Arc { centre, from, to } if *centre == [0.0, 0.0] => {
            let (r, sweep) = (from[0].hypot(from[1]), (to[1].atan2(to[0]) - from[1].atan2(from[0])).rem_euclid(2.0 * std::f64::consts::PI));
            let on = if (r - d.tip_r).abs() < (r - d.root_r).abs() { ShortArc::Tip } else { ShortArc::Root };
            (!arc_drawable(r, sweep)).then_some(on)
        }
        _ => None,
    })
}

/// Fillet radius as a multiple of the normal module (the rack tip radius).
/// Uses the normal module in the transverse plane, without helix correction, by choice.
const FILLET_RADIUS_PER_MODULE: f64 = 0.38;

type P = [f64; 2];

fn polar(r: f64, a: f64) -> P {
    [r * a.cos(), r * a.sin()]
}

fn mirror(p: P) -> P {
    [p[0], -p[1]]
}

fn rotate(p: P, a: f64) -> P {
    let (s, c) = a.sin_cos();
    [p[0] * c - p[1] * s, p[0] * s + p[1] * c]
}

fn mirror_seg(seg: &Seg) -> Seg {
    match seg {
        Seg::Line { from, to } => Seg::Line { from: mirror(*to), to: mirror(*from) },
        Seg::Arc { centre, from, to } => Seg::Arc { centre: mirror(*centre), from: mirror(*to), to: mirror(*from) },
        Seg::Spline { points } => Seg::Spline { points: points.iter().rev().map(|p| mirror(*p)).collect() },
    }
}

/// The right flank: the involute below the X axis.
struct Flank {
    base_r: f64,
    base_half_angle: f64,
}

impl Flank {
    /// Point at involute roll `t`.
    fn point(&self, t: f64) -> P {
        polar(self.base_r * (1.0 + t * t).sqrt(), -(self.base_half_angle - (t - t.atan())))
    }

    /// Unit normal at roll `t` pointing into the tooth space.
    fn normal(&self, t: f64) -> P {
        rotate([t.sin(), -t.cos()], -self.base_half_angle)
    }
}

/// Where a fillet circle touches the right side of the tooth.
enum Touch {
    /// On the radial line below the base circle, at this radius.
    Line(f64),
    /// On the involute, at this roll.
    Involute(f64),
}

struct Fillet {
    centre: P,
    radius: f64,
    touch: Touch,
    /// Where the circle touches the root circle.
    root_point: P,
}

/// The circle of radius `rho` in the tooth space right of the tooth, tangent to the flank (or the
/// radial line below the base circle) and to the root circle from outside.
fn fillet_circle(d: &CylDims, flank: &Flank, rho: f64) -> Fillet {
    let b = d.base_r;
    let reach = d.root_r + rho; // distance of the centre from the gear centre
    let line_dir = polar(1.0, -d.base_half_angle);
    let line_normal = polar(1.0, -d.base_half_angle - std::f64::consts::FRAC_PI_2);
    // On the radial line at radius u the centre is at distance sqrt(u^2 + rho^2);
    // on the involute at roll t it is at distance sqrt(b^2 + (b t + rho)^2).
    let (touch, centre) = if d.root_r < b && b * b + rho * rho >= reach * reach {
        let u = (reach * reach - rho * rho).sqrt();
        (Touch::Line(u), [u * line_dir[0] + rho * line_normal[0], u * line_dir[1] + rho * line_normal[1]])
    } else {
        let t = ((reach * reach - b * b).sqrt() - rho) / b;
        let (p, n) = (flank.point(t), flank.normal(t));
        (Touch::Involute(t), [p[0] + rho * n[0], p[1] + rho * n[1]])
    };
    let k = d.root_r / centre[0].hypot(centre[1]);
    Fillet { centre, radius: rho, touch, root_point: [centre[0] * k, centre[1] * k] }
}

/// The largest fillet up to 0.38 module whose root point is not past the middle of the tooth
/// space. Returns the fillet and whether it was reduced to meet the middle.
fn fitted_fillet(d: &CylDims, flank: &Flank, teeth: u32) -> (Fillet, bool) {
    let middle = -std::f64::consts::PI / teeth as f64;
    let fits = |f: &Fillet| f.root_point[1].atan2(f.root_point[0]) >= middle;
    let full = fillet_circle(d, flank, FILLET_RADIUS_PER_MODULE * d.m_n);
    if fits(&full) {
        // The root arc left between two full fillets; one too short to build is left out and
        // the fillets taken to meet (their ends then move together by less than its chord).
        let sweep = 2.0 * std::f64::consts::PI / teeth as f64 + 2.0 * full.root_point[1].atan2(full.root_point[0]);
        let meets = sweep >= 1e-9 && !arc_drawable(d.root_r, sweep);
        return (full, meets);
    }
    let (mut lo, mut hi) = (0.0, full.radius);
    for _ in 0..100 {
        let mid = 0.5 * (lo + hi);
        if fits(&fillet_circle(d, flank, mid)) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    (fillet_circle(d, flank, lo), true)
}

/// The fitted fillet ([`fitted_fillet`]) when it can be drawn: its chord, from its root point to
/// where it touches the flank, at least [`MIN_SPLINE_CHORD`]. Just inside the dedendum at which the
/// tooth spaces close the fitted fillet shrinks towards a point; there none is drawn.
fn drawable_fillet(d: &CylDims, flank: &Flank, teeth: u32) -> Option<(Fillet, bool)> {
    let (f, reduced) = fitted_fillet(d, flank, teeth);
    let touch = match f.touch {
        Touch::Line(u) => polar(u, -d.base_half_angle),
        Touch::Involute(t) => flank.point(t),
    };
    let chord = (touch[0] - f.root_point[0]).hypot(touch[1] - f.root_point[1]);
    (chord >= MIN_SPLINE_CHORD).then_some((f, reduced))
}

/// Whether a gear of `teeth` with `d` gets its root fillet: false when the fillet that fits its
/// tooth space is too small to draw, so that [`tooth_segments`] leaves it out (the outline is then
/// the one without a fillet) and `warnings` says so (`fillet_left_out`).
pub fn fillet_fits(d: &CylDims, teeth: u32) -> bool {
    drawable_fillet(d, &Flank { base_r: d.base_r, base_half_angle: d.base_half_angle }, teeth).is_some()
}

fn set_last_point(seg: &mut Seg, p: P) {
    match seg {
        Seg::Line { to, .. } | Seg::Arc { to, .. } => *to = p,
        Seg::Spline { points } => *points.last_mut().unwrap() = p,
    }
}

/// Whether a root arc is needed from the mirror of `start` to `start` rotated by one tooth.
/// Below 1e-9 rad the two ends have met (to rounding), and an arc would risk a near-full circle.
fn root_arc_needed(start: P, teeth: u32) -> bool {
    let sweep = 2.0 * std::f64::consts::PI / teeth as f64 + 2.0 * start[1].atan2(start[0]);
    sweep >= 1e-9
}

/// Points along the fillet circle from its root point to `end`, the short way round.
fn fillet_points(f: &Fillet, end: P) -> Vec<P> {
    let c = f.centre;
    let a0 = (f.root_point[1] - c[1]).atan2(f.root_point[0] - c[0]);
    let a1 = (end[1] - c[1]).atan2(end[0] - c[0]);
    let tau = 2.0 * std::f64::consts::PI;
    let sweep = (a1 - a0 + std::f64::consts::PI).rem_euclid(tau) - std::f64::consts::PI;
    let n = FILLET_POINTS - 1;
    let mut pts: Vec<P> = (0..=n)
        .map(|i| {
            let a = a0 + sweep * i as f64 / n as f64;
            [c[0] + f.radius * a.cos(), c[1] + f.radius * a.sin()]
        })
        .collect();
    pts[0] = f.root_point;
    pts[n] = end;
    pts
}

/// One tooth centred on +X, counter-clockwise, from the root point right of the tooth
/// to the root point right of the next tooth. Consecutive segments share end points exactly.
pub fn tooth_segments(d: &CylDims, teeth: u32, root_fillet: bool) -> Vec<Seg> {
    let b = d.base_r;
    let flank = Flank { base_r: b, base_half_angle: d.base_half_angle };
    let roll = |r: f64| ((r / b).powi(2) - 1.0).sqrt();
    let tip_roll = roll(d.tip_r);

    // Right side from the root circle up to the start of the flank spline.
    let mut lower: Vec<Seg> = Vec::new();
    let mut meets_middle = false;
    let start_roll;
    // A fillet too small to draw is left out ([`fillet_fits`]).
    if let Some((f, reduced)) = root_fillet.then(|| drawable_fillet(d, &flank, teeth)).flatten() {
        meets_middle = reduced;
        match f.touch {
            Touch::Line(u) => {
                start_roll = 0.0;
                let touch = polar(u, -d.base_half_angle);
                lower.push(Seg::Spline { points: fillet_points(&f, touch) });
                lower.push(Seg::Line { from: touch, to: flank.point(0.0) });
            }
            Touch::Involute(t) => {
                start_roll = t;
                lower.push(Seg::Spline { points: fillet_points(&f, flank.point(t)) });
            }
        }
    } else if d.root_r < b {
        start_roll = 0.0;
        lower.push(Seg::Line { from: polar(d.root_r, -d.base_half_angle), to: flank.point(0.0) });
    } else {
        start_roll = roll(d.root_r);
    }

    let n = FLANK_POINTS - 1;
    let right: Vec<P> = (0..=n)
        .map(|i| flank.point(start_roll + (tip_roll - start_roll) * i as f64 / n as f64))
        .collect();
    let tip_right = right[n];
    let start = lower.first().map_or(right[0], |s| match s {
        Seg::Line { from, .. } => *from,
        Seg::Spline { points } => points[0],
        Seg::Arc { .. } => unreachable!(),
    });
    let next_start = rotate(start, 2.0 * std::f64::consts::PI / teeth as f64);

    let mut segs = lower.clone();
    segs.push(Seg::Spline { points: right.clone() });
    segs.push(Seg::Arc { centre: [0.0, 0.0], from: tip_right, to: mirror(tip_right) });
    segs.push(mirror_seg(&Seg::Spline { points: right }));
    segs.extend(lower.iter().rev().map(mirror_seg));
    if meets_middle || !root_arc_needed(start, teeth) {
        // The ends of the tooth space meet: no root arc. The mirrored root point and the next
        // tooth's start point agree to rounding; use the latter so the outline closes exactly.
        set_last_point(segs.last_mut().unwrap(), next_start);
    } else {
        segs.push(Seg::Arc { centre: [0.0, 0.0], from: mirror(start), to: next_start });
    }
    segs
}

/// Twice the signed area swept from the origin along the straight piece `a`-`b`.
fn cross(a: P, b: P) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

/// Points of a natural cubic spline through `pts` (chord-length parameter), with `sub`
/// resampled intervals per input interval.
fn resample(pts: &[P], sub: usize) -> Vec<P> {
    let n = pts.len();
    if n < 3 {
        return pts.to_vec();
    }
    let h: Vec<f64> = pts.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).collect();
    // Second derivatives for each coordinate (natural: zero at both ends), by the Thomas algorithm.
    let second = |k: usize| -> Vec<f64> {
        let mut m = vec![0.0; n];
        let mut diag = vec![0.0; n];
        let mut rhs = vec![0.0; n];
        for i in 1..n - 1 {
            diag[i] = 2.0 * (h[i - 1] + h[i]);
            rhs[i] = 6.0 * ((pts[i + 1][k] - pts[i][k]) / h[i] - (pts[i][k] - pts[i - 1][k]) / h[i - 1]);
        }
        for i in 2..n - 1 {
            let w = h[i - 1] / diag[i - 1];
            diag[i] -= w * h[i - 1];
            rhs[i] -= w * rhs[i - 1];
        }
        for i in (1..n - 1).rev() {
            m[i] = (rhs[i] - h[i] * m[i + 1]) / diag[i];
        }
        m
    };
    let (mx, my) = (second(0), second(1));
    let eval = |i: usize, s: f64, k: usize, m: &[f64]| -> f64 {
        let (a, b) = ((h[i] - s) / h[i], s / h[i]);
        a * pts[i][k] + b * pts[i + 1][k] + ((a * a * a - a) * m[i] + (b * b * b - b) * m[i + 1]) * h[i] * h[i] / 6.0
    };
    let mut out = Vec::with_capacity((n - 1) * sub + 1);
    for (i, &len) in h.iter().enumerate() {
        for j in 0..sub {
            let s = len * j as f64 / sub as f64;
            out.push([eval(i, s, 0, &mx), eval(i, s, 1, &my)]);
        }
    }
    out.push(pts[n - 1]);
    out
}

/// Twice the signed area swept from the origin along one segment.
fn swept2(seg: &Seg) -> f64 {
    match seg {
        Seg::Line { from, to } => cross(*from, *to),
        Seg::Arc { centre: c, from, to } => {
            let r = (from[0] - c[0]).hypot(from[1] - c[1]);
            let a0 = (from[1] - c[1]).atan2(from[0] - c[0]);
            let a1 = (to[1] - c[1]).atan2(to[0] - c[0]);
            let sweep = (a1 - a0).rem_euclid(2.0 * std::f64::consts::PI);
            r * r * sweep + c[0] * r * (a1.sin() - a0.sin()) - c[1] * r * (a1.cos() - a0.cos())
        }
        Seg::Spline { points } => resample(points, AREA_SUBDIVISIONS).windows(2).map(|w| cross(w[0], w[1])).sum(),
    }
}

/// Area of the full gear outline made of `teeth` copies of `segs`.
pub fn outline_area(segs: &[Seg], teeth: u32) -> f64 {
    0.5 * teeth as f64 * segs.iter().map(swept2).sum::<f64>()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dims::cyl_dims;
    use crate::spec::{GearSpec, GearType, ShiftMode};
    use std::f64::consts::PI;

    fn spec(f: impl FnOnce(&mut GearSpec)) -> GearSpec {
        let mut s = GearSpec::default();
        f(&mut s);
        s
    }

    fn segs(s: &GearSpec, fillet: bool) -> Vec<Seg> {
        tooth_segments(&cyl_dims(s), s.teeth, fillet)
    }

    fn points(seg: &Seg) -> Vec<[f64; 2]> {
        match seg {
            Seg::Line { from, to } | Seg::Arc { from, to, .. } => vec![*from, *to],
            Seg::Spline { points } => points.clone(),
        }
    }

    fn first(seg: &Seg) -> [f64; 2] {
        points(seg)[0]
    }

    fn last(seg: &Seg) -> [f64; 2] {
        *points(seg).last().unwrap()
    }

    fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
        (a[0] - b[0]).hypot(a[1] - b[1])
    }

    /// Direction of travel at the start (`at_end` false) or end of a segment.
    fn direction(seg: &Seg, at_end: bool) -> f64 {
        let v = match seg {
            Seg::Line { from, to } => [to[0] - from[0], to[1] - from[1]],
            Seg::Arc { .. } => panic!("not used next to a fillet"),
            Seg::Spline { points: p } => {
                // Second-order one-sided difference.
                let n = p.len();
                let (a, b, c, sign) =
                    if at_end { (p[n - 1], p[n - 2], p[n - 3], 1.0) } else { (p[0], p[1], p[2], -1.0) };
                [sign * (3.0 * a[0] - 4.0 * b[0] + c[0]), sign * (3.0 * a[1] - 4.0 * b[1] + c[1])]
            }
        };
        v[1].atan2(v[0])
    }

    /// Specs that cover small and large gears, shifted, helical and narrow tooth spaces.
    /// Invalid specs (such as pointed teeth) are left out.
    fn variety() -> Vec<GearSpec> {
        let mut out = vec![];
        for teeth in [4, 6, 8, 10, 12, 17, 20, 30, 41, 80, 200, 400] {
            for shift in [ShiftMode::None, ShiftMode::Auto, ShiftMode::Manual(-0.5), ShiftMode::Manual(0.8)] {
                out.push(spec(|s| {
                    s.teeth = teeth;
                    s.shift = shift.clone();
                }));
            }
            out.push(spec(|s| {
                s.teeth = teeth;
                s.gear_type = GearType::Helical;
                s.helix_angle_deg = 30.0;
            }));
            out.push(spec(|s| {
                s.teeth = teeth;
                s.pressure_angle_deg = 14.5;
                s.dedendum = 1.4;
            }));
        }
        out.retain(|s| s.validate().is_ok());
        out
    }

    #[test]
    fn segments_are_connected() {
        for s in variety() {
            for fillet in [false, true] {
                let sg = segs(&s, fillet);
                for w in sg.windows(2) {
                    assert!(dist(last(&w[0]), first(&w[1])) < 1e-12, "teeth {} fillet {fillet}", s.teeth);
                    assert_eq!(last(&w[0]), first(&w[1]), "not bit-exact: teeth {} fillet {fillet}", s.teeth);
                }
                let p = first(&sg[0]);
                let a = 2.0 * PI / s.teeth as f64;
                let rotated = [p[0] * a.cos() - p[1] * a.sin(), p[0] * a.sin() + p[1] * a.cos()];
                assert!(dist(last(sg.last().unwrap()), rotated) < 1e-12, "teeth {} fillet {fillet}", s.teeth);
            }
        }
    }

    #[test]
    fn no_fillet_area_matches_reference() {
        let check = |s: GearSpec, expected: f64| {
            let area = outline_area(&segs(&s, false), s.teeth);
            assert!((area - expected).abs() < 0.01, "{area} != {expected}");
        };
        check(spec(|s| s.print.backlash = 0.0), 1226.1057);
        check(GearSpec::default(), 1221.6619);
        check(
            spec(|s| {
                s.print.backlash = 0.0;
                s.gear_type = GearType::Helical;
                s.helix_angle_deg = 20.0;
            }),
            1394.1221,
        );
        check(
            spec(|s| {
                s.print.backlash = 0.0;
                s.teeth = 10;
                s.shift = ShiftMode::Auto;
            }),
            349.5844,
        );
    }

    #[test]
    fn fillet_adds_material_and_stays_in_bounds() {
        for s in variety() {
            let d = cyl_dims(&s);
            let plain = outline_area(&segs(&s, false), s.teeth);
            let sg = segs(&s, true);
            let filleted = outline_area(&sg, s.teeth);
            assert!(filleted > plain, "teeth {}: {filleted} <= {plain}", s.teeth);
            assert!(filleted < PI * d.tip_r * d.tip_r, "teeth {}", s.teeth);
            for p in sg.iter().flat_map(points) {
                assert!(p[0].hypot(p[1]) >= d.root_r - 1e-9, "teeth {}: {p:?} inside root circle", s.teeth);
            }
        }
    }

    #[test]
    fn fillet_is_tangent() {
        for s in variety() {
            let sg = segs(&s, true);
            assert!(matches!(sg[0], Seg::Spline { .. }), "teeth {}: no fillet first", s.teeth);
            let diff = (direction(&sg[0], true) - direction(&sg[1], false)).abs();
            assert!(diff.to_degrees() < 1.0, "teeth {}: {} degrees", s.teeth, diff.to_degrees());
        }
    }

    #[test]
    fn large_gear_has_no_radial_line() {
        let sg = segs(&spec(|s| s.teeth = 80), false);
        assert!(!sg.iter().any(|g| matches!(g, Seg::Line { .. })));
    }

    #[test]
    fn small_gear_without_fillet_has_radial_lines() {
        let sg = segs(&GearSpec::default(), false);
        assert_eq!(sg.iter().filter(|g| matches!(g, Seg::Line { .. })).count(), 2);
    }

    #[test]
    fn fillets_meet_in_narrow_space_without_root_arc() {
        // 4 teeth, shift -0.5: the space at the root is too narrow for a 0.38 module fillet.
        let s = spec(|s| {
            s.teeth = 4;
            s.shift = ShiftMode::Manual(-0.5);
        });
        let sg = segs(&s, true);
        assert!(matches!(sg.last(), Some(Seg::Spline { .. })));
        // The last fillet ends in the middle of the space, on the root circle.
        let p = last(sg.last().unwrap());
        assert!((p[1].atan2(p[0]) - PI / 4.0).abs() < 1e-9);
        assert!((p[0].hypot(p[1]) - cyl_dims(&s).root_r).abs() < 1e-9);
        // With room to spare, the root arc stays.
        assert!(matches!(segs(&GearSpec::default(), true).last(), Some(Seg::Arc { .. })));
    }

    #[test]
    fn root_arc_is_omitted_when_its_ends_meet() {
        let teeth = 12;
        let half_space = PI / teeth as f64;
        let at = |a: f64| [17.0 * a.cos(), 17.0 * a.sin()];
        assert!(!root_arc_needed(at(-half_space), teeth));
        assert!(!root_arc_needed(at(-half_space + 1e-13), teeth));
        assert!(!root_arc_needed(at(-half_space - 1e-13), teeth));
        assert!(!root_arc_needed(at(-half_space + 4e-10), teeth));
        assert!(root_arc_needed(at(-half_space + 1e-6), teeth));
        assert!(root_arc_needed(at(-0.1), teeth));
    }

    #[test]
    fn root_arc_never_sweeps_more_than_half_a_turn() {
        for s in variety() {
            for fillet in [false, true] {
                for g in segs(&s, fillet) {
                    if let Seg::Arc { from, to, .. } = g {
                        let sweep = (to[1].atan2(to[0]) - from[1].atan2(from[0])).rem_euclid(2.0 * PI);
                        assert!(sweep < PI, "teeth {} fillet {fillet}: sweep {sweep}", s.teeth);
                    }
                }
            }
        }
    }

    #[test]
    fn symmetric() {
        for s in variety() {
            for fillet in [false, true] {
                let d = cyl_dims(&s);
                let mut sg = segs(&s, fillet);
                // The root arc runs to the next tooth, so it is not part of the tooth's mirror image.
                if let Some(Seg::Arc { from, .. }) = sg.last() {
                    if (from[0].hypot(from[1]) - d.root_r).abs() < 1e-9 {
                        sg.pop();
                    }
                }
                let pts: Vec<[f64; 2]> = sg.iter().flat_map(points).collect();
                for p in &pts {
                    let m = [p[0], -p[1]];
                    assert!(pts.iter().any(|q| dist(*q, m) < 1e-9), "teeth {} fillet {fillet}: {p:?}", s.teeth);
                }
            }
        }
    }

    /// The shortest spline of a gear's outline, end to end (infinite when it has none).
    fn shortest_spline(s: &crate::spec::GearSpec) -> f64 {
        tooth_segments(&crate::dims::cyl_dims(s), s.teeth, s.print.root_fillet)
            .into_iter()
            .filter_map(|seg| match seg {
                Seg::Spline { points } => {
                    let (a, b) = (points[0], points[points.len() - 1]);
                    Some(if points.len() < 2 { 0.0 } else { (b[0] - a[0]).hypot(b[1] - a[1]) })
                }
                _ => None,
            })
            .fold(f64::INFINITY, f64::min)
    }

    /// What `every_spline_of_a_valid_gear_can_be_fitted` checks: for each gear `validate`
    /// accepts, every spline `tooth_segments` emits (flank and fillet, with the fillet as the gear
    /// asks for it) has at least 2 points and runs at least `MIN_SPLINE_CHORD` (0.001 mm) from end
    /// to end, the shortest spline SolidCraft's fit takes. Two parts:
    ///
    /// - a sweep of the corners of the valid range: modules 0.3 to 20, 4 (the fewest teeth the
    ///   plugin allows) to 400 teeth, pressure angles 14.5 to 30, six pairs of tooth heights, four
    ///   shifts, backlash 0 and 0.1, fillet on and off;
    /// - the "tooth spaces close" boundary, where `fitted_fillet` shrinks the fillet towards a
    ///   point: for a spread of modules, tooth counts, pressure angles and backlash 0 and 0.1 the dedendum at which the
    ///   spaces close is found by bisection, and the gears 1e-6, 1e-4, 1e-3 and 1e-2 module below
    ///   it (where valid) are checked with the fillet on.
    ///
    /// Before the first fix, 582 of the 12012 valid corners then swept gave a fillet spline of
    /// length 0 or under 0.001 mm: 574 with tooth spaces that close above the root circle (now
    /// refused on `dedendum`), 8 with a tip circle less than 0.001 mm outside the base circle (now
    /// refused on `addendum`). Before the second, gears just inside the boundary kept a fillet
    /// shorter than 0.001 mm (a band up to 0.0067 module of dedendum wide); such a fillet is now
    /// left out ([`fillet_fits`]).
    #[test]
    fn every_spline_of_a_valid_gear_can_be_fitted() {
        use crate::spec::{Bore, GearSpec, ShiftMode};
        let gear = |m: f64, z: u32, pa: f64, ha: f64, hf: f64, shift: ShiftMode, backlash: f64, fillet: bool| {
            let mut s = GearSpec { module: m, teeth: z, pressure_angle_deg: pa, addendum: ha, dedendum: hf, shift, ..GearSpec::default() };
            s.centre.bore = Bore::None;
            s.print.backlash = backlash;
            s.print.root_fillet = fillet;
            s
        };
        let mut checked = 0;
        for &m in &[0.3, 0.5, 1.0, 2.0, 5.0, 20.0] {
            for &z in &[4u32, 6, 10, 20, 50, 100, 200, 300, 400] {
                for &pa in &[14.5, 20.0, 25.0, 30.0] {
                    for &(ha, hf) in &[(1.0, 1.25), (1.5, 2.0), (1.0, 2.0), (1.5, 1.6), (0.3, 0.4), (1.25, 1.5)] {
                        for shift in [ShiftMode::None, ShiftMode::Auto, ShiftMode::Manual(1.0), ShiftMode::Manual(-0.6)] {
                            for &backlash in &[0.0, 0.1] {
                                for &fillet in &[true, false] {
                                    let s = gear(m, z, pa, ha, hf, shift.clone(), backlash, fillet);
                                    if s.validate().is_err() {
                                        continue;
                                    }
                                    checked += 1;
                                    let shortest = shortest_spline(&s);
                                    assert!(shortest >= MIN_SPLINE_CHORD, "m{m} z{z} pa{pa} {ha}/{hf} {shift:?} b{backlash} fillet {fillet}: {shortest:e}");
                                }
                            }
                        }
                    }
                }
            }
        }
        assert!(checked > 10000, "{checked}");
        let closes = |s: &GearSpec| matches!(s.validate(), Err(e) if e.reason.starts_with("the tooth spaces close"));
        let mut near = 0;
        for &m in &[0.3, 1.0, 5.0] {
            for &z in &[30u32, 31, 50, 100, 400] {
                for (pa, backlash) in [22.5, 25.0, 27.5, 29.5, 30.0].into_iter().flat_map(|pa| [(pa, 0.0), (pa, 0.1)]) {
                    let at = |hf: f64| gear(m, z, pa, 1.0, hf, ShiftMode::None, backlash, true);
                    if !closes(&at(2.0)) || closes(&at(1.1)) {
                        continue;
                    }
                    let (mut open, mut shut) = (1.1, 2.0);
                    for _ in 0..60 {
                        let mid = (open + shut) / 2.0;
                        if closes(&at(mid)) {
                            shut = mid;
                        } else {
                            open = mid;
                        }
                    }
                    for below in [1e-6, 1e-4, 1e-3, 1e-2] {
                        let s = at(shut - below);
                        if s.validate().is_ok() {
                            near += 1;
                            let shortest = shortest_spline(&s);
                            assert!(shortest >= MIN_SPLINE_CHORD, "m{m} z{z} pa{pa} b{backlash} dedendum {} below the boundary: {shortest:e}", shut - below);
                        }
                    }
                }
            }
        }
        assert!(near > 100, "{near}");
    }

    /// The arcs of the outline a gear is built from, each as (radius, sweep in radians): a wheel's
    /// as it asks for its fillet, a ring's from its virtual gear (as `build_teeth` draws it).
    fn arcs(s: &GearSpec) -> Vec<(f64, f64)> {
        let segs = match s.gear_type {
            GearType::Ring => tooth_segments(&cyl_dims(&crate::dims::ring_virtual(s)), s.teeth, false),
            _ => tooth_segments(&cyl_dims(s), s.teeth, s.print.root_fillet),
        };
        segs.into_iter()
            .filter_map(|seg| match seg {
                Seg::Arc { centre: [0.0, 0.0], from, to } => {
                    Some((from[0].hypot(from[1]), (to[1].atan2(to[0]) - from[1].atan2(from[0])).rem_euclid(2.0 * PI)))
                }
                _ => None,
            })
            .collect()
    }

    /// Whether every arc of `s`'s outline is one SolidCraft builds ([`arc_drawable`]).
    fn arcs_build(s: &GearSpec) -> bool {
        arcs(s).into_iter().all(|(r, sweep)| arc_drawable(r, sweep))
    }

    /// Every arc of a gear `validate` accepts can be built. SolidCraft refuses to extrude an
    /// outline with an arc of a chord of 1e-5 to 2e-5 mm ("not a closed solid", "no closed
    /// profiles") or of a sweep of 1e-6 to 4.5e-6 rad ("a NURBS form that is not its analytic
    /// surface"; real builds, docs/reference/commands.md, "The shortest arc"). Such arcs appear
    /// at boundaries where a piece of the outline shrinks to a point, each checked here from
    /// 1e-9 to 1e-2 module inside it:
    ///
    /// - a wheel's root arc where its tooth spaces close above the root circle (the dedendum,
    ///   bisected), without a fillet and with one (which may be left out there);
    /// - a filleted wheel's root arc where the full fillet stops fitting the space (the
    ///   dedendum at which the outline loses its root arc, bisected);
    /// - a wheel's tip arc where its teeth come to a point (the manual profile shift, bisected);
    /// - a ring's root arc (its virtual gear's tip) where its spaces come to a point at the root
    ///   (the dedendum, bisected).
    #[test]
    fn every_arc_of_a_valid_gear_can_be_built() {
        use crate::spec::{Bore, ShiftMode};
        let gear = |m: f64, z: u32, pa: f64, ha: f64, hf: f64, shift: ShiftMode, backlash: f64, fillet: bool| {
            let mut s = GearSpec { module: m, teeth: z, pressure_angle_deg: pa, addendum: ha, dedendum: hf, shift, ..GearSpec::default() };
            s.centre.bore = Bore::None;
            s.print.backlash = backlash;
            s.print.root_fillet = fillet;
            s
        };
        // The value of `at` just on the side of the boundary where `inside` holds, within 1e-15.
        let boundary = |at: &dyn Fn(f64) -> bool, mut inside: f64, mut outside: f64| {
            for _ in 0..70 {
                let mid = (inside + outside) / 2.0;
                if at(mid) {
                    inside = mid;
                } else {
                    outside = mid;
                }
            }
            (inside, (outside - inside).signum())
        };
        let below = [1e-9, 1e-8, 1e-7, 1e-6, 1e-5, 1e-4, 1e-3, 1e-2];
        let mut full_fillet_edges = 0;
        let mut checked = 0;
        let mut check = |s: GearSpec, what: &str| {
            if s.validate().is_ok() {
                checked += 1;
                assert!(arcs_build(&s), "{what}: m{} z{} pa{} {}/{} {:?} b{}: {:?}", s.module, s.teeth, s.pressure_angle_deg, s.addendum, s.dedendum, s.shift, s.print.backlash, arcs(&s));
            }
        };
        let closes = |s: &GearSpec| matches!(s.validate(), Err(e) if e.reason.starts_with("the tooth spaces close"));
        for &m in &[0.3, 1.0, 5.0, 20.0] {
            for &z in &[30u32, 31, 50, 100, 400] {
                for &pa in &[14.5, 20.0, 22.5, 25.0, 27.5, 30.0] {
                    for &backlash in &[0.0, 0.1] {
                        for &fillet in &[false, true] {
                            let at = |hf: f64| gear(m, z, pa, 1.0, hf, ShiftMode::None, backlash, fillet);
                            // where the spaces close (the half tooth at the flank's start reaches half the pitch)
                            let open = |hf: f64| !closes(&gear(m, z, pa, 1.0, hf, ShiftMode::None, backlash, false));
                            if !open(1.1) {
                                continue;
                            }
                            let top = if open(2.0) { 2.0 } else { boundary(&open, 1.1, 2.0).0 };
                            if !open(2.0) {
                                let (edge, dir) = boundary(&open, 1.1, 2.0);
                                for b in below {
                                    check(at(edge - dir * b), "closing");
                                }
                            }
                            if fillet {
                                // where the full fillet stops fitting: the last segment is no longer an arc
                                let has_root_arc = |hf: f64| matches!(tooth_segments(&cyl_dims(&at(hf)), z, true).last(), Some(Seg::Arc { .. }));
                                if has_root_arc(1.1) && !has_root_arc(top) {
                                    let (edge, dir) = boundary(&has_root_arc, 1.1, top);
                                    full_fillet_edges += 1;
                                    for b in below {
                                        // spaces that are open without the fillet are not refused as closing with it
                                        assert!(!closes(&at(edge - dir * b)), "m{m} z{z} pa{pa} b{backlash}: refused at {}", edge - dir * b);
                                        check(at(edge - dir * b), "full fillet");
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        for &m in &[0.3, 1.0, 5.0, 20.0] {
            for &z in &[4u32, 5, 6, 8, 10, 12] {
                for &pa in &[14.5, 20.0, 30.0] {
                    let at = |x: f64| gear(m, z, pa, 1.0, 1.25, ShiftMode::Manual(x), 0.0, false);
                    let blunt = |x: f64| crate::dims::cyl_dims(&at(x)).tip_land > 0.0;
                    if !blunt(-0.6) || blunt(1.0) {
                        continue;
                    }
                    let (edge, dir) = boundary(&blunt, -0.6, 1.0);
                    for b in below {
                        check(at(edge - dir * b), "tip");
                    }
                }
            }
        }
        for &m in &[0.3, 1.0, 5.0, 20.0] {
            for &z in &[10u32, 20, 30, 60, 100, 300] {
                for &pa in &[14.5, 20.0, 30.0] {
                    let at = |hf: f64| GearSpec { gear_type: GearType::Ring, ring_rim: 5.0 * m, ..gear(m, z, pa, 1.0, hf, ShiftMode::None, 0.0, false) };
                    let open = |hf: f64| crate::dims::cyl_dims(&crate::dims::ring_virtual(&at(hf))).tip_land > 0.0;
                    if open(2.0) || !open(1.1) {
                        continue;
                    }
                    let (edge, dir) = boundary(&open, 1.1, 2.0);
                    for b in below {
                        check(at(edge - dir * b), "ring root");
                    }
                }
            }
        }
        assert!(full_fillet_edges > 50, "{full_fillet_edges}");
        assert!(checked > 500, "{checked}");
    }

    /// Between two full fillets a root arc too short to build is left out and the fillets meet:
    /// spur m5 z30 at 25 degrees, dedendum 1.336821155645309, backlash 0, fillet on, had a root
    /// arc of 2e-6 rad and failed to extrude in SolidCraft ("a NURBS form that is not its
    /// analytic surface"); without the arc it builds (87505.906 mm³ at width 5, 152 faces). With
    /// dedendum 1.3366 the arc (1.0e-5 rad) is kept.
    #[test]
    fn a_root_arc_too_short_between_full_fillets_is_left_out() {
        use crate::spec::{Bore, ShiftMode};
        let gear = |hf: f64| {
            let mut s = GearSpec { module: 5.0, teeth: 30, pressure_angle_deg: 25.0, dedendum: hf, shift: ShiftMode::None, ..GearSpec::default() };
            s.centre.bore = Bore::None;
            s.print.backlash = 0.0;
            s
        };
        let tight = gear(1.336821155645309);
        assert_eq!(tight.validate(), Ok(()));
        let d = cyl_dims(&tight);
        assert!(fillet_fits(&d, 30));
        let sg = tooth_segments(&d, 30, true);
        assert!(matches!(sg.last(), Some(Seg::Spline { .. })), "{:?}", sg.last());
        assert!(arcs_build(&tight), "{:?}", arcs(&tight));
        let roomy = gear(1.3366);
        assert!(matches!(tooth_segments(&cyl_dims(&roomy), 30, true).last(), Some(Seg::Arc { .. })));
        assert!(arcs_build(&roomy), "{:?}", arcs(&roomy));
    }

    /// The reviewer's gears just inside the boundary (backlash 0): their fitted fillet's chord is under
    /// `MIN_SPLINE_CHORD`, so the fillet is left out (the outline is the one without a fillet) and
    /// `fillet_fits` says so.
    #[test]
    fn a_fillet_too_small_to_draw_is_left_out() {
        use crate::dims::cyl_dims;
        use crate::spec::{Bore, GearSpec, ShiftMode};
        for (m, z, pa, hf) in [(0.3, 30u32, 30.0, 1.84), (0.3, 31, 29.5, 1.95), (0.3, 50, 27.5, 1.795)] {
            let mut s = GearSpec { module: m, teeth: z, pressure_angle_deg: pa, addendum: 1.0, dedendum: hf, shift: ShiftMode::None, ..GearSpec::default() };
            s.centre.bore = Bore::None;
            s.print.backlash = 0.0;
            assert_eq!(s.validate(), Ok(()), "z{z}");
            let d = cyl_dims(&s);
            assert!(!fillet_fits(&d, z), "z{z}");
            assert_eq!(tooth_segments(&d, z, true), tooth_segments(&d, z, false), "z{z}");
            assert!(shortest_spline(&s) >= MIN_SPLINE_CHORD);
        }
        // an ordinary gear keeps its fillet
        let d = cyl_dims(&GearSpec::default());
        assert!(fillet_fits(&d, 20) && tooth_segments(&d, 20, true) != tooth_segments(&d, 20, false));
    }
}
