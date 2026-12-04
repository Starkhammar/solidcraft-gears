//! The strong worm wheel's tooth spaces, calculated on planes across its width (offset planes).
//! Lengths in mm, angles in radians.
//!
//! Frame of the calculation: the wheel's axis is Z through the origin, its mid-plane z = 0; the
//! worm's axis is parallel to +Y through (a, 0, 0), a = r1 + r2, r2 = z2 m_x / 2. A plane z = h
//! is parallel to the worm's axis, and a helicoid that turns is the same helicoid slid along its
//! axis, so the worm's section in the plane is a fixed "rack" that slides along Y by r2 ψ while the
//! wheel turns by ψ (it rolls on r2 in every plane). At h = 0 the rack is the straight-sided rack
//! of the axial pressure angle and the wheel's section is the involute.
//!
//! A wheel point at radius r and angle β is inside the generating thread at some ψ exactly when,
//! with α = β + ψ, Y_L(r cos α) ≤ r sin α − r2 (α − β) ≤ Y_R(r cos α) and r cos α ≥ X_tip(h).
//! So the tooth space at radius r spans
//!
//! ```text
//! β_max(r) = max_α [Y_R(r cos α) − r sin α + r2 α] / r2
//! β_min(r) = min_α [Y_L(r cos α) − r sin α + r2 α] / r2,   over r cos α ≥ X_tip(h)
//! ```
//!
//! one maximisation per radius. This is the swept region itself: the envelope of the flanks, the
//! trochoid the tip corner leaves at the root, the root circle and any undercut come out of it
//! without special cases.
//!
//! The generating thread ("hob") is the worm's own thread (`worm::thread`: the same flanks, share,
//! tip and hand), thickened by the whole backlash and reaching the wheel's root clearance deeper,
//! or to where its flanks meet when they meet before that (its tip is then a point, and the root
//! of the space the point's trochoid).

use crate::limits::*;
use crate::phase::mid_twist;
use crate::spec::{GearSpec, GearType};
use crate::worm::{plain_wheel, plane_count, thread};
use std::f64::consts::PI;

/// Samples of α in a space search, before the refinement.
const SAMPLES: usize = 400;
/// Ternary steps that refine the best sample, within one sample step of it.
const REFINE_STEPS: usize = 80;
/// A section's radii are i² / RADII² of the way from the root to the outer radius, i = 0..=RADII:
/// 31 points a side, which the builder draws as a spline through every one of them (the same
/// number in every plane, so that SolidCraft's loft gets sections of one structure; commands.md,
/// "The strong wheel's build table").
pub const RADII: usize = 30;

#[cfg(test)]
thread_local! {
    /// The flank evaluations made on this thread: the work a calculation costs.
    static FLANK_CALLS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// The thread that generates a wheel's tooth spaces, in the frame of the module documentation.
#[derive(Clone, Debug, PartialEq)]
pub struct Generating {
    /// Centre distance, r1 + r2.
    pub a: f64,
    /// The wheel's pitch radius, z2 m_x / 2 (it rolls on it in every plane).
    pub r2: f64,
    /// The worm's lead / 2π.
    pub p: f64,
    /// The worm's pitch radius.
    pub r1: f64,
    /// tan of the axial pressure angle (the flanks are straight in the axial section).
    pub tan_ax: f64,
    /// The generating thread's axial thickness at r1: the worm's thread plus the whole backlash,
    /// share π m_x + backlash / 2 (the wheel's space).
    pub t1: f64,
    /// The generating thread's tip radius: the worm's tip plus the wheel's root clearance
    /// (dedendum − addendum) m_n, or the radius where its flanks meet, r1 + t1 / (2 tan α_x), when
    /// that is smaller (its sides would cross past it).
    pub tip: f64,
    /// +1 for a right hand, −1 for a left hand.
    pub hand: f64,
}

/// The generating thread of `wheel` (a worm wheel: its worm's fields and its teeth).
pub fn generating(wheel: &GearSpec) -> Generating {
    let t = thread(wheel);
    let r2 = wheel.teeth as f64 * t.m_x / 2.0;
    let c = (wheel.dedendum - wheel.addendum) * t.m_n;
    let t1 = wheel.thread_share * PI * t.m_x + wheel.print.backlash / 2.0;
    // The worm's thread is thinner by the whole backlash and has a tip land (`validate`), so the
    // point lies outside the worm's tip: the wheel keeps a root clearance to the real thread.
    let point = t.r1 + t1 / (2.0 * t.tan_ax);
    Generating {
        a: t.r1 + r2,
        r2,
        p: t.lead / (2.0 * PI),
        r1: t.r1,
        tan_ax: t.tan_ax,
        t1,
        tip: (t.ra1 + c).min(point),
        hand: t.hand,
    }
}

/// The extent of a tooth space at one radius in one plane: the angles of its two sides, and the α
/// (the wheel's angle at which the thread cut that side, see the module documentation) of each.
#[derive(Clone, Debug, PartialEq)]
pub struct SpaceAt {
    pub beta_min: f64,
    pub beta_max: f64,
    pub alpha_min: f64,
    pub alpha_max: f64,
}

impl Generating {
    /// The generating thread's two flanks in the plane z = h at X (< a): (Y_L, Y_R). The thread is
    /// centred on Y = 0 in the worm's axial plane that faces the wheel.
    pub fn flanks(&self, h: f64, x: f64) -> (f64, f64) {
        #[cfg(test)]
        FLANK_CALLS.with(|c| c.set(c.get() + 1));
        let u = self.a - x;
        let rho = (u * u + h * h).sqrt();
        let theta = h.atan2(u);
        let half = self.t1 / 2.0 - (rho - self.r1) * self.tan_ax;
        let y = self.hand * self.p * theta;
        (y - half, y + half)
    }

    /// The X of the generating thread's tip line in the plane z = h, while the tip reaches it.
    pub fn x_tip(&self, h: f64) -> Option<f64> {
        (h.abs() < self.tip).then(|| self.a - (self.tip * self.tip - h * h).sqrt())
    }

    /// The tooth space at radius `r` in the plane z = h, or None where the thread does not reach.
    pub fn space(&self, h: f64, r: f64) -> Option<SpaceAt> {
        let xt = self.x_tip(h)?;
        if r < xt {
            return None;
        }
        let a0 = (xt / r).min(1.0).acos();
        let side = |al: f64, y: f64| (y - r * al.sin() + self.r2 * al) / self.r2;
        let (mut bmax, mut amax, mut bmin, mut amin) = (f64::MIN, 0.0, f64::MAX, 0.0);
        for i in 0..=SAMPLES {
            let al = -a0 + 2.0 * a0 * i as f64 / SAMPLES as f64;
            let (yl, yr) = self.flanks(h, r * al.cos());
            let v = side(al, yr);
            if v > bmax {
                (bmax, amax) = (v, al);
            }
            let v = side(al, yl);
            if v < bmin {
                (bmin, amin) = (v, al);
            }
        }
        if a0 > 0.0 {
            let step = 2.0 * a0 / SAMPLES as f64;
            // The largest of sign · f within one step of `centre`.
            let refine = |f: &dyn Fn(f64) -> f64, centre: f64, sign: f64| {
                let (mut lo, mut hi) = ((centre - step).max(-a0), (centre + step).min(a0));
                for _ in 0..REFINE_STEPS {
                    let m1 = lo + (hi - lo) / 3.0;
                    let m2 = hi - (hi - lo) / 3.0;
                    if sign * f(m1) > sign * f(m2) {
                        hi = m2
                    } else {
                        lo = m1
                    }
                }
                let c = 0.5 * (lo + hi);
                (f(c), c)
            };
            let right = |al: f64| side(al, self.flanks(h, r * al.cos()).1);
            let left = |al: f64| side(al, self.flanks(h, r * al.cos()).0);
            let (v, c) = refine(&right, amax, 1.0);
            if v > bmax {
                (bmax, amax) = (v, c);
            }
            let (v, c) = refine(&left, amin, -1.0);
            if v < bmin {
                (bmin, amin) = (v, c);
            }
        }
        Some(SpaceAt { beta_min: bmin, beta_max: bmax, alpha_min: amin, alpha_max: amax })
    }
}

/// One plane's tooth space, closed by the root arc and the outer arc.
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    /// The plane's height above the wheel's mid-plane.
    pub h: f64,
    /// The root radius in this plane (the generating thread's tip line).
    pub r_root: f64,
    /// The wheel's tip radius in this plane (`wheel_tip_radius`).
    pub r_tip: f64,
    /// The radius the space is drawn out to: the outer radius r2 + `WHEEL_OUTER_ADDENDUM` m_n,
    /// plus 1 mm, so that the cutter passes the blank.
    pub r_out: f64,
    /// The side at the larger angle (counter-clockwise), from r_root to r_out: 31 points (x, y).
    pub right: Vec<[f64; 2]>,
    /// The side at the smaller angle, from r_root to r_out: 31 points (x, y).
    pub left: Vec<[f64; 2]>,
}

/// The heights of the planes a wheel of `width` is calculated on, from its mid-plane: from
/// −(width / 2 + `WHEEL_PLANE_OVERREACH`) to +, evenly, `plane_count(width)` of them, 0 among them.
pub fn station_heights(width: f64) -> Vec<f64> {
    let e = width / 2.0 + WHEEL_PLANE_OVERREACH;
    let n = plane_count(width);
    (0..n).map(|i| -e + 2.0 * e * i as f64 / (n - 1) as f64).collect()
}

/// The wheel's outer radius, r2 + `WHEEL_OUTER_ADDENDUM` m_n.
pub fn outer_radius(wheel: &GearSpec) -> f64 {
    let t = thread(wheel);
    wheel.teeth as f64 * t.m_x / 2.0 + WHEEL_OUTER_ADDENDUM * t.m_n
}

/// The widest strong wheel the generating thread still cuts through at its outermost plane
/// (`station_heights`: half the width plus `WHEEL_PLANE_OVERREACH` from the mid-plane), mm: there
/// the thread's tip line X = a − √(tip² − h²) must lie inside the outer radius r_e, so
/// h < √(tip² − (a − r_e)²). Below that the root also lies below the hollowed tip
/// (`wheel_tip_radius`: the throat's radius r_f1 + c is smaller than the thread's tip). 0 when
/// no width is.
pub fn widest_strong_wheel(wheel: &GearSpec) -> f64 {
    let g = generating(wheel);
    let gap = g.a - outer_radius(wheel);
    let reach = (g.tip * g.tip - gap * gap).max(0.0).sqrt();
    (2.0 * (reach - WHEEL_PLANE_OVERREACH)).max(0.0)
}

/// The radius of the hollowed tip of `wheel` at height `h` above its mid-plane: the throat, the
/// circle of radius R_t = r_f1 + c (the worm's root and the root clearance) about the worm's axis,
/// where it lies inside the outer radius r_e; r_e elsewhere.
pub fn wheel_tip_radius(wheel: &GearSpec, h: f64) -> f64 {
    let g = generating(wheel);
    let r_e = outer_radius(wheel);
    let r_t = throat_radius(wheel);
    if h.abs() < r_t {
        (g.a - (r_t * r_t - h * h).sqrt()).min(r_e)
    } else {
        r_e
    }
}

/// The throat's radius R_t = r_f1 + c about the worm's axis: the worm's root and the root clearance.
fn throat_radius(wheel: &GearSpec) -> f64 {
    let t = thread(wheel);
    t.rf1 + (wheel.dedendum - wheel.addendum) * t.m_n
}

/// The hollow of the strong wheel's blank in its radial profile, in (r, z), z from the wheel's
/// lower face: the throat circle (centre (a, width / 2), radius R_t) from `from` (the lower end)
/// to `to` (the upper end), through its innermost point (a − R_t, width / 2).
#[derive(Clone, Debug, PartialEq)]
pub struct ThroatArc {
    pub centre: [f64; 2],
    pub from: [f64; 2],
    pub to: [f64; 2],
}

/// The radial profile of the strong wheel's blank, in the plane through its axis, as (r, z) with z
/// from the lower face (0 .. width): from (r_in, width) down the inner side, out along the lower
/// face, up the outer side, which is r_e (`outer_radius`) hollowed by the throat where the throat
/// lies inside it (`wheel_tip_radius`), and back along the upper face to (r_in, width). Revolved
/// one tooth pitch about the axis it makes one sector of the wheel with its hollowed tops.
#[derive(Clone, Debug, PartialEq)]
pub struct BlankProfile {
    /// The polyline before the throat (or the whole closed outline when there is none).
    pub before: Vec<[f64; 2]>,
    pub throat: Option<ThroatArc>,
    /// The polyline after the throat, back to the first point (empty when there is none).
    pub after: Vec<[f64; 2]>,
}

/// The blank's profile of `wheel` from radius `r_in` (see [`BlankProfile`]).
pub fn blank_profile(wheel: &GearSpec, r_in: f64) -> BlankProfile {
    let g = generating(wheel);
    let (r_e, r_t, w) = (outer_radius(wheel), throat_radius(wheel), wheel.face_width);
    let mid = w / 2.0;
    let gap = g.a - r_e;
    if r_t <= gap {
        let before = vec![[r_in, w], [r_in, 0.0], [r_e, 0.0], [r_e, w], [r_in, w]];
        return BlankProfile { before, throat: None, after: Vec::new() };
    }
    // where the throat meets r_e, above and below the mid-plane
    let half = (r_t * r_t - gap * gap).sqrt();
    let centre = [g.a, mid];
    if half < mid {
        let (from, to) = ([r_e, mid - half], [r_e, mid + half]);
        BlankProfile {
            before: vec![[r_in, w], [r_in, 0.0], [r_e, 0.0], from],
            throat: Some(ThroatArc { centre, from, to }),
            after: vec![to, [r_e, w], [r_in, w]],
        }
    } else {
        // the throat reaches both faces
        let x = g.a - (r_t * r_t - mid * mid).sqrt();
        let (from, to) = ([x, 0.0], [x, w]);
        BlankProfile { before: vec![[r_in, w], [r_in, 0.0], from], throat: Some(ThroatArc { centre, from, to }), after: vec![to, [r_in, w]] }
    }
}

/// The angle of the centre of tooth space 0 at the mid-plane, in the wheel's frame: where the
/// plain wheel has it, π / z2 + `mid_twist` of the plain wheel.
pub fn space_zero_angle(wheel: &GearSpec) -> f64 {
    PI / wheel.teeth as f64 + mid_twist(&plain_wheel(wheel))
}

/// About how long SolidCraft takes to build the strong `wheel`, seconds, rounded up to 5 s:
/// `STRONG_WHEEL_SECONDS_BASE` plus `STRONG_WHEEL_SECONDS_PER_TOOTH` times its teeth, for its planes.
pub fn strong_wheel_seconds(wheel: &GearSpec) -> u32 {
    let five = usize::from(plane_count(wheel.face_width) > 3);
    let seconds = STRONG_WHEEL_SECONDS_BASE[five] + STRONG_WHEEL_SECONDS_PER_TOOTH[five] * wheel.teeth as f64;
    ((seconds / 5.0).ceil() * 5.0) as u32
}

/// About how long an edit takes that moves or turns the strong wheel `wheel` (as it is after the
/// edit), seconds: [`strong_wheel_seconds`] when it is calculated again (`rebuilt`), plus
/// `STRONG_WHEEL_MOVE_SECONDS`, rounded up to 5 s.
pub fn strong_wheel_edit_seconds(wheel: &GearSpec, rebuilt: bool) -> u32 {
    let build = if rebuilt { strong_wheel_seconds(wheel) as f64 } else { 0.0 };
    (((build + STRONG_WHEEL_MOVE_SECONDS) / 5.0).ceil() * 5.0) as u32
}

/// The tooth space 0 of `wheel` in each of its planes (`station_heights`), from the lowest up, as
/// points (x, y) in the wheel's frame: turned so that the space's centre at the mid-plane lies at
/// `space_zero_angle`.
pub fn wheel_sections(wheel: &GearSpec) -> Vec<Section> {
    let g = generating(wheel);
    let turn = space_zero_angle(wheel);
    let r_out = outer_radius(wheel) + 1.0;
    let point = |r: f64, beta: f64| [r * (beta + turn).cos(), r * (beta + turn).sin()];
    station_heights(wheel.face_width)
        .into_iter()
        .map(|h| {
            // A valid strong wheel is narrower than `widest_strong_wheel`, so the generating
            // thread reaches every plane, inside the outer radius.
            let r_root = g.x_tip(h).expect("a plane outside the worm's thread");
            let (mut right, mut left) = (Vec::with_capacity(RADII + 1), Vec::with_capacity(RADII + 1));
            for i in 0..=RADII {
                let s = i as f64 / RADII as f64;
                let r = r_root + (r_out - r_root) * s * s;
                let at = g.space(h, r).expect("r is at or above the root");
                right.push(point(r, at.beta_max));
                left.push(point(r, at.beta_min));
            }
            Section { h, r_root, r_tip: wheel_tip_radius(wheel, h), r_out, right, left }
        })
        .collect()
}

/// Whether the worm's tip (radius `ra1`) undercuts a working side of the wheel in the plane z = h
/// (Willis): the wheel radius at which a flank point touches must still rise as the point goes
/// deeper into the wheel; past the envelope's limit point it falls, and the tip cuts the flank away.
pub fn slice_undercut(g: &Generating, h: f64, ra1: f64) -> bool {
    if h.abs() >= ra1 {
        return false;
    }
    let x_t = g.a - (ra1 * ra1 - h * h).sqrt();
    // The wheel radius the flank point at X touches: where the flank's normal meets the pitch
    // line X = r2.
    let contact = |right: bool, x: f64| {
        let y = |x: f64| {
            let (l, r) = g.flanks(h, x);
            if right {
                r
            } else {
                l
            }
        };
        let e = 1e-6;
        let (yx, dy) = (y(x), (y(x + e) - y(x - e)) / (2.0 * e));
        let u = -(x - g.r2) / dy - yx;
        (x * x + (yx + u) * (yx + u)).sqrt()
    };
    [true, false].into_iter().any(|right| contact(right, x_t + 1e-4) < contact(right, x_t))
}

/// The fewest teeth a worm wheel may have: the least, from `WORM_WHEEL_TEETH_FLOOR` up, whose
/// working sides the worm's tip does not undercut at the wheel's mid-plane (the classical rack
/// bound, 2 / sin² α_x rounded up: 17 at 20°, 12 at 25°). It does not depend on the wheel's width,
/// so a worm and its wheel give the same; a gear of another type carries no worm, and gets the
/// floor. Off the mid-plane a flank's contact radius may dip by a few thousandths of a millimetre
/// at the tip (2.5e-5 mm for z17 at 20°), far below what a printer shows: it is not counted. More
/// than `WORM_WHEEL_TEETH_MAX` when no count up to it is free of undercut.
pub fn least_wheel_teeth(worm_or_wheel: &GearSpec) -> u32 {
    if !matches!(worm_or_wheel.gear_type, GearType::WormWheel | GearType::Worm) {
        return WORM_WHEEL_TEETH_FLOOR;
    }
    let ra1 = thread(worm_or_wheel).ra1;
    (WORM_WHEEL_TEETH_FLOOR..=WORM_WHEEL_TEETH_MAX)
        .find(|&teeth| {
            let g = generating(&GearSpec { gear_type: GearType::WormWheel, teeth, ..worm_or_wheel.clone() });
            !slice_undercut(&g, 0.0, ra1)
        })
        .unwrap_or(WORM_WHEEL_TEETH_MAX + 1)
}

/// Heights across the face at which `wheel_tip_land` looks for the thinnest tip.
const TIP_HEIGHTS: usize = 24;

/// The strong wheel's tooth (arc) at radius `r` in the plane z = h; the whole pitch where the
/// thread does not reach.
fn tooth_at(wheel: &GearSpec, g: &Generating, h: f64, r: f64) -> f64 {
    let pitch = 2.0 * PI / wheel.teeth as f64;
    g.space(h, r).map(|s| (pitch - (s.beta_max - s.beta_min)) * r).unwrap_or(pitch * r)
}

/// The strong wheel's thinnest tip land across its face, mm: its tooth (arc) at its tip radius
/// (`wheel_tip_radius`). The land narrows from the mid-plane as the hollowed tip rises, and widens
/// again on the outer cylinder, so it is thinnest where the hollow meets the cylinder; taken there
/// and at 25 heights evenly from one face to the other.
pub fn wheel_tip_land(wheel: &GearSpec) -> f64 {
    let g = generating(wheel);
    let half = wheel.face_width / 2.0;
    let r_t = throat_radius(wheel);
    let corner = (r_t * r_t - (g.a - outer_radius(wheel)).powi(2)).max(0.0).sqrt();
    (0..=TIP_HEIGHTS)
        .map(|i| -half + wheel.face_width * i as f64 / TIP_HEIGHTS as f64)
        .chain([-corner, corner].into_iter().filter(|h| h.abs() <= half))
        .map(|h| tooth_at(wheel, &g, h, wheel_tip_radius(wheel, h)))
        .fold(f64::INFINITY, f64::min)
}

/// A worm pair's thinnest places at the wheel's mid-plane, mm.
#[derive(Clone, Debug, PartialEq)]
pub struct Strength {
    /// The wheel's tooth (arc) half an axial module above its root.
    pub wheel_root_tooth: f64,
    /// The wheel's tooth (arc) at its tip.
    pub wheel_tip_land: f64,
    /// The worm's thread, axially, at its pitch radius.
    pub worm_pitch_thickness: f64,
    /// The worm's thread, axially, at its tip.
    pub worm_tip: f64,
}

/// The wheel's and its worm's thicknesses at the wheel's mid-plane.
pub fn mid_plane_strength(wheel: &GearSpec) -> Strength {
    let t = thread(wheel);
    let g = generating(wheel);
    let tooth = |r: f64| tooth_at(wheel, &g, 0.0, r);
    let root = g.x_tip(0.0).expect("the thread reaches its own axial plane");
    Strength {
        wheel_root_tooth: tooth(root + 0.5 * t.m_x),
        wheel_tip_land: tooth(wheel_tip_radius(wheel, 0.0)),
        worm_pitch_thickness: t.thickness,
        worm_tip: t.tip_land,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dims::inv;
    use crate::mesh::PartnerRequest;
    use crate::spec::{Hand, WheelKind};
    use crate::worm::{lead_angle, turntable_worm, wheel_for};

    /// The reference pair's wheel: m_x 2, 1 start, d1 18, `teeth`, `angle`°, `share`, backlash 0.1,
    /// 11 mm wide, right hand.
    fn pair_wheel(teeth: u32, angle: f64, share: f64) -> GearSpec {
        GearSpec {
            gear_type: GearType::WormWheel,
            module: 2.0,
            teeth,
            pressure_angle_deg: angle,
            face_width: 11.0,
            helix_angle_deg: lead_angle(2.0, 1, 18.0).to_degrees(),
            worm_diameter: 18.0,
            thread_share: share,
            worm_starts: 1,
            ..GearSpec::default()
        }
    }

    fn turntable_wheel(teeth: u32, width: Option<f64>) -> GearSpec {
        let req = PartnerRequest {
            gear_type: None,
            teeth,
            face_width: width,
            centre: GearSpec::default().centre,
            bore_oversize: 0.2,
            tooth_chamfer: 0.0,
            root_fillet: true,
        };
        wheel_for(&turntable_worm(1), &req, WheelKind::Strong).unwrap()
    }

    fn flank_calls() -> u64 {
        FLANK_CALLS.with(|c| c.get())
    }

    /// At the mid-plane the space is the plain wheel's (share 0.5: its standard teeth leave the
    /// same space), taken from `cyl_dims` of the plain wheel, independently of the envelope.
    #[test]
    fn mid_plane_is_the_involute() {
        let wheel = pair_wheel(40, 20.0, 0.5);
        let g = generating(&wheel);
        let root = g.x_tip(0.0).unwrap();
        assert!((root - 37.515291).abs() < 1e-6, "{root}");
        let plain = crate::dims::cyl_dims(&plain_wheel(&wheel));
        let (ax, rb, r2) = (plain.alpha_t, plain.base_r, plain.pitch_r);
        let space = PI * plain.m_t - plain.tooth_thickness_t;
        let r_e = outer_radius(&wheel);
        let (mut r, mut checked, mut worst) = (rb.max(root), 0, 0.0_f64);
        while r <= r_e {
            let s = g.space(0.0, r).unwrap();
            // generated by the flank, not by the tip corner
            if r * s.alpha_max.cos() > root + 1e-9 {
                let involute = space / (2.0 * r2) - inv(ax) + inv((rb / r).min(1.0).acos());
                worst = worst.max((s.beta_max - involute).abs() * r);
                checked += 1;
            }
            // the mid-plane's space is symmetric
            assert!((s.beta_min + s.beta_max).abs() < 1e-12, "{r}");
            r += 0.01;
        }
        assert!(checked > 400, "{checked}");
        assert!(worst < 1e-9, "{worst}");
    }

    #[test]
    fn space_zero_matches_the_plain_wheel() {
        for hand in [Hand::Right, Hand::Left] {
            let wheel = GearSpec { hand: hand.clone(), ..pair_wheel(40, 20.0, 0.5) };
            let g = generating(&wheel);
            let s = g.space(0.0, g.r2).unwrap();
            assert!((s.beta_min + s.beta_max).abs() / 2.0 < 1e-12);
            let zero = space_zero_angle(&wheel);
            assert!((zero - (PI / 40.0 + mid_twist(&plain_wheel(&wheel)))).abs() < 1e-15);
            // the plain wheel twists by half its width's helix: tan γ / r2 a mm, 5.5 mm
            let half = 5.5 * (1.0 / 9.0) / 40.0 * g.hand;
            assert!((zero - PI / 40.0 - half).abs() < 1e-12, "{hand:?}");
            // the mid-plane section is that space turned by space_zero_angle
            let mid = &wheel_sections(&wheel)[1];
            assert_eq!(mid.h, 0.0);
            for (p, q) in mid.right.iter().zip(&mid.left) {
                let (a, b) = (p[1].atan2(p[0]), q[1].atan2(q[0]));
                assert!(((a + b) / 2.0 - zero).abs() < 1e-12);
            }
        }
    }

    #[test]
    fn smooth_in_h() {
        for hand in [Hand::Right, Hand::Left] {
            let g = generating(&GearSpec { hand: hand.clone(), ..pair_wheel(40, 20.0, 0.5) });
            let centre = |h: f64| {
                let s = g.space(h, g.r2).unwrap();
                (s.beta_min + s.beta_max) / 2.0
            };
            let rate = 1.2 * (1.0 / 9.0) / g.r2;
            let mut h = -6.0;
            while h < 6.0 - 1e-9 {
                let turned = (centre(h + 0.05) - centre(h)) / 0.05;
                assert!(turned.abs() <= rate, "{hand:?} {h} {turned} {rate}");
                // counter-clockwise going up for a right hand, clockwise for a left
                assert!(turned * g.hand > 0.0, "{hand:?} {h} {turned}");
                h += 0.05;
            }
        }
    }

    #[test]
    fn undercut_bound() {
        let at = |teeth: u32, angle: f64, h: f64| {
            let wheel = pair_wheel(teeth, angle, 0.5);
            slice_undercut(&generating(&wheel), h, thread(&wheel).ra1)
        };
        // judged at the mid-plane: undercut at 16 teeth and not at 17 at 20°, at 11 and not at
        // 12 at 25° (off the mid-plane a z17 flank dips about 2.5e-5 mm at the tip: not counted)
        assert!(at(16, 20.0, 0.0) && !at(17, 20.0, 0.0));
        assert!(at(11, 25.0, 0.0) && !at(12, 25.0, 0.0));
        assert_eq!(least_wheel_teeth(&pair_wheel(40, 20.0, 0.5)), 17);
        assert_eq!(least_wheel_teeth(&pair_wheel(40, 25.0, 0.45)), 12);
        // whatever the width
        for width in [2.1, 10.9, 15.0] {
            assert_eq!(least_wheel_teeth(&GearSpec { face_width: width, ..pair_wheel(40, 20.0, 0.5) }), 17, "{width}");
        }
        // the ceilings of the rack's bounds 2 / sin² α_x
        let rack = |angle: f64| {
            let g = generating(&pair_wheel(40, angle, 0.5));
            2.0 / g.tan_ax.atan().sin().powi(2)
        };
        assert!((rack(20.0) - 16.913).abs() < 0.001, "{}", rack(20.0));
        assert!((rack(25.0) - 11.086).abs() < 0.001, "{}", rack(25.0));
        // a worm gives its own wheel's bound, and a gear without a worm the floor
        let worm = GearSpec { pressure_angle_deg: 20.0, ..turntable_worm(1) };
        assert_eq!(least_wheel_teeth(&worm), 17);
        assert_eq!(least_wheel_teeth(&turntable_worm(1)), 12);
        assert_eq!(least_wheel_teeth(&GearSpec::default()), WORM_WHEEL_TEETH_FLOOR);
        // the wheel rules and the pair rule use it, for a helical wheel by its worm
        let e = GearSpec { teeth: 16, ..pair_wheel(40, 20.0, 0.5) }.validate().unwrap_err();
        assert_eq!(e.field, "teeth");
        assert!(e.reason.contains("use 17 to 80 (at a pressure angle of 20°)"), "{}", e.reason);
        let mut helical = plain_wheel(&GearSpec { teeth: 16, ..turntable_wheel(40, None) });
        helical.pressure_angle_deg = 20.0;
        assert_eq!(crate::worm::check_worm(&worm, &helical).unwrap_err().field, "teeth");
        helical.teeth = 17;
        assert!(crate::worm::check_worm(&worm, &helical).is_ok());
    }

    /// A spec with the turntable's worm fields, as a strong wheel of `teeth` and `width`.
    fn wheel_of(module: f64, starts: u32, d1: f64, angle: f64, share: f64, teeth: u32, width: f64) -> GearSpec {
        GearSpec {
            gear_type: GearType::WormWheel,
            module,
            teeth,
            pressure_angle_deg: angle,
            face_width: width,
            helix_angle_deg: lead_angle(module, starts, d1).to_degrees(),
            worm_diameter: d1,
            thread_share: share,
            worm_starts: starts,
            ..GearSpec::default()
        }
    }

    /// Every section of `wheel` is finite and ordered: the root below the tip below the outer
    /// radius, each side from the root out, the space's sides apart (touching only at a pointed
    /// generating tip's root).
    fn sections_are_sound(wheel: &GearSpec) {
        let g = generating(wheel);
        for s in wheel_sections(wheel) {
            assert!(s.r_root < s.r_tip && s.r_tip < s.r_out, "{wheel:?}: {} {} {}", s.r_root, s.r_tip, s.r_out);
            for p in s.right.iter().chain(&s.left) {
                assert!(p[0].is_finite() && p[1].is_finite(), "{wheel:?}");
            }
            for i in 0..=RADII {
                let f = i as f64 / RADII as f64;
                let r = s.r_root + (s.r_out - s.r_root) * f * f;
                let at = g.space(s.h, r).unwrap();
                let gap = at.beta_max - at.beta_min;
                if i == 0 {
                    assert!(gap > -1e-12, "{wheel:?}: h {} root gap {gap}", s.h);
                } else {
                    assert!(gap > 0.0, "{wheel:?}: h {} r {r} gap {gap}", s.h);
                }
            }
        }
    }

    /// The generating thread's flanks would cross past the point where they meet: with the
    /// turntable at 30° (share 0.45), and at share 0.40 with the tallest teeth, its tip is that
    /// point, and the sides stay apart.
    #[test]
    fn a_pointed_generating_thread_keeps_its_sides_apart() {
        let steep = wheel_of(2.0, 1, 20.0, 30.0, 0.45, 40, 12.0);
        let g = generating(&steep);
        let t = thread(&steep);
        let point = t.r1 + g.t1 / (2.0 * g.tan_ax);
        assert!(point < t.ra1 + 0.25 * t.m_n, "{point}");
        assert_eq!(g.tip, point);
        // the real thread's tip stays inside: the wheel keeps a root clearance to it
        assert!(g.tip > t.ra1);
        assert_eq!(steep.validate(), Ok(()));
        sections_are_sound(&steep);
        let mut found = 0;
        for (addendum, dedendum) in [(1.5, 2.0), (1.5, 1.6), (1.0, 2.0)] {
            for angle in [14.5, 20.0, 25.0, 30.0] {
                let wheel = GearSpec { addendum, dedendum, ..wheel_of(2.0, 1, 20.0, angle, 0.40, 40, 12.0) };
                if wheel.validate().is_ok() {
                    found += 1;
                    sections_are_sound(&wheel);
                }
            }
        }
        assert!(found >= 4, "{found}");
    }

    /// A strong wheel the thread no longer cuts through at its outermost plane is refused on its
    /// width, naming the widest that builds: accepted at it, refused 0.01 mm past it.
    #[test]
    fn a_wheel_wider_than_its_thread_reaches_is_refused() {
        let cases = [
            // module 5, pitch diameter 19 modules, 0.7 of the tip diameter wide
            wheel_of(5.0, 1, 95.0, 25.0, 0.45, 40, 0.7 * (95.0 + 2.0 * 5.0 * lead_angle(5.0, 1, 95.0).cos())),
            GearSpec { addendum: 0.5, dedendum: 0.6, ..wheel_of(1.25, 1, 25.0, 25.0, 0.45, 40, 18.37) },
            wheel_of(1.25, 1, 25.0, 14.5, 0.45, 40, 19.24),
        ];
        for wheel in cases {
            let e = wheel.validate().unwrap_err();
            assert_eq!(e.field, "face_width", "{wheel:?}: {}", e.reason);
            let widest = widest_strong_wheel(&wheel);
            let quoted = ((widest * 100.0).ceil() - 1.0) / 100.0;
            assert!(e.reason.contains(&crate::worm::mm(quoted)), "{} {quoted}", e.reason);
            let at = GearSpec { face_width: quoted, ..wheel.clone() };
            assert_eq!(at.validate(), Ok(()), "{quoted}");
            sections_are_sound(&at);
            assert_eq!(GearSpec { face_width: quoted + 0.01, ..wheel }.validate().unwrap_err().field, "face_width");
        }
    }

    /// A strong wheel whose teeth come to a point somewhere across its face is refused.
    #[test]
    fn a_pointed_strong_wheel_is_refused() {
        let mut wheel = wheel_of(1.25, 1, 25.0, 25.0, 0.5, 17, 13.74);
        wheel.print.backlash = 1.0;
        assert!(wheel_tip_land(&wheel) <= 0.0, "{}", wheel_tip_land(&wheel));
        let e = wheel.validate().unwrap_err();
        assert_eq!(e.field, "teeth", "{}", e.reason);
        assert!(e.reason.starts_with("the teeth come to a point"), "{}", e.reason);
        // and the warning never says a negative width
        let dims = crate::dims::cyl_dims(&plain_wheel(&wheel));
        for w in crate::warnings::warnings(&wheel, &dims) {
            assert!(!w.message.contains("-0") && !w.message.contains(" -"), "{}", w.message);
        }
    }

    /// No spec `validate` accepts makes `wheel_sections` panic or give crossed or unfinished
    /// sections: the corners of the limits.
    #[test]
    fn every_valid_corner_has_sound_sections() {
        let mut built = 0;
        for module in [WORM_MODULE_MIN, WORM_MODULE_MAX] {
            for starts in [1, STRONG_WHEEL_STARTS_MAX] {
                for modules in [WORM_DIAMETER_MODULES_MIN, WORM_DIAMETER_MODULES_MAX] {
                    for angle in [PRESSURE_ANGLE_MIN, 20.0, PRESSURE_ANGLE_MAX] {
                        for share in [THREAD_SHARE_MIN, THREAD_SHARE_MAX] {
                            for (addendum, dedendum) in [(1.0, 1.25), (0.5, 0.6), (ADDENDUM_MAX, DEDENDUM_MAX)] {
                                for teeth in [WORM_WHEEL_TEETH_FLOOR, 17, WORM_WHEEL_TEETH_MAX] {
                                    for backlash in [STRONG_WHEEL_BACKLASH_MIN, BACKLASH_MAX] {
                                        let mut wheel = GearSpec { addendum, dedendum, ..wheel_of(module, starts, modules * module, angle, share, teeth, 1.0) };
                                        wheel.print.backlash = backlash;
                                        let widest = WHEEL_WIDTH_PER_TIP_DIAMETER * 2.0 * thread(&wheel).ra1;
                                        for width in [0.25 * widest, widest.min(widest_strong_wheel(&wheel) - 0.01)] {
                                            let wheel = GearSpec { face_width: width, ..wheel.clone() };
                                            if wheel.validate().is_ok() {
                                                sections_are_sound(&wheel);
                                                built += 1;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        assert!(built > 200, "{built}");
    }

    #[test]
    fn strength_table() {
        let close = |a: f64, b: f64| assert!((a - b).abs() <= 0.005, "{a} != {b}");
        let s = mid_plane_strength(&pair_wheel(40, 20.0, 0.5));
        close(s.wheel_root_tooth, 3.85);
        close(s.wheel_tip_land, 1.47);
        close(s.worm_pitch_thickness, 3.09);
        close(s.worm_tip, 1.64);
        let s = mid_plane_strength(&pair_wheel(40, 25.0, 0.45));
        close(s.wheel_root_tooth, 4.50);
        close(s.wheel_tip_land, 1.42);
        close(s.worm_pitch_thickness, 2.78);
        close(s.worm_tip, 0.91);
    }

    #[test]
    fn the_tip_is_thinnest_where_the_hollow_meets_the_cylinder() {
        let close = |a: f64, b: f64| assert!((a - b).abs() < 5e-4, "{a} != {b}");
        let wheel = turntable_wheel(40, None);
        let g = generating(&wheel);
        let land = |h: f64| tooth_at(&wheel, &g, h, wheel_tip_radius(&wheel, h));
        // The three lands (1.4189 at the mid-plane, 1.1677 at the corner h = 3.866, 2.3395 at
        // h = 6) were confirmed by an independent brute force of the swept thread, which agreed
        // to 1.4e-14 mm; the others here follow from these sections.
        // 1.419 at the mid-plane (as `mid_plane_strength`), thinner towards the corner at
        // |h| = √((r_f1 + c)² − (a − r_e)²) = 3.867, wider again on the cylinder
        close(land(0.0), 1.419);
        close(mid_plane_strength(&wheel).wheel_tip_land, land(0.0));
        let corner = (8.009926_f64.powi(2) - (50.0 - 42.985112_f64).powi(2)).sqrt();
        close(corner, 3.8666);
        close(wheel_tip_land(&wheel), land(corner));
        close(wheel_tip_land(&wheel), 1.1677);
        assert!(land(corner - 0.5) > land(corner) && land(corner + 0.5) > land(corner));
        close(land(6.0), 2.340);
        // fewer teeth, thinner
        close(wheel_tip_land(&turntable_wheel(12, None)), 0.5163);
    }

    #[test]
    fn stations() {
        let close = |a: &[f64], b: &[f64]| {
            assert_eq!(a.len(), b.len());
            assert!(a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-12), "{a:?} != {b:?}");
        };
        close(&station_heights(12.0), &[-6.3, 0.0, 6.3]);
        close(&station_heights(15.0), &[-7.8, -3.9, 0.0, 3.9, 7.8]);
        for wheel in [turntable_wheel(40, None), turntable_wheel(80, Some(16.0)), pair_wheel(17, 20.0, 0.5)] {
            let sections = wheel_sections(&wheel);
            assert_eq!(sections.len(), plane_count(wheel.face_width));
            for s in &sections {
                assert_eq!((s.right.len(), s.left.len()), (RADII + 1, RADII + 1));
                assert!(s.r_root < s.r_tip && s.r_tip < s.r_out, "{} {} {}", s.r_root, s.r_tip, s.r_out);
                // both sides start on the root circle and end on the outer one
                for side in [&s.right, &s.left] {
                    let r = |p: &[f64; 2]| p[0].hypot(p[1]);
                    assert!((r(&side[0]) - s.r_root).abs() < 1e-9);
                    assert!((r(&side[RADII]) - s.r_out).abs() < 1e-9);
                }
            }
        }
        // the turntable wheel's numbers at its mid-plane
        let mid = &wheel_sections(&turntable_wheel(40, None))[1];
        assert!((mid.r_root - 37.512407).abs() < 1e-6, "{}", mid.r_root);
        assert!((mid.r_out - 43.985112).abs() < 1e-6, "{}", mid.r_out);
        // the throat: r2 + m_n at the mid-plane, r_e past the throat's reach
        let wheel = turntable_wheel(40, None);
        assert!((wheel_tip_radius(&wheel, 0.0) - (40.0 + 1.990074)).abs() < 1e-6);
        assert!((wheel_tip_radius(&wheel, 8.1) - 42.985112).abs() < 1e-6);
    }

    /// The blank's outer side is `wheel_tip_radius` across the face: r_e, hollowed by the throat
    /// (centre (a, W/2), radius R_t 8.009926) between W/2 ∓ 3.8666; a narrow wheel is hollowed from
    /// face to face; a closed outline either way.
    #[test]
    fn the_blank_profile_follows_the_tip_radius() {
        // to the 6 decimals the figures are given to (the corner's height to 1e-5)
        let close = |a: f64, b: f64| assert!((a - b).abs() < 1e-5, "{a} != {b}");
        let wheel = turntable_wheel(40, None);
        let p = blank_profile(&wheel, 2.5);
        let arc = p.throat.clone().unwrap();
        let half = (8.009926_f64.powi(2) - (50.0 - 42.985112_f64).powi(2)).sqrt();
        assert_eq!(&p.before[..3], &[[2.5, 12.0], [2.5, 0.0], [outer_radius(&wheel), 0.0]]);
        close(arc.centre[0], 50.0);
        close(arc.centre[1], 6.0);
        for (end, z) in [(arc.from, 6.0 - half), (arc.to, 6.0 + half)] {
            close(end[0], 42.985112);
            close(end[1], z);
            close(wheel_tip_radius(&wheel, end[1] - 6.0), end[0]);
            close((end[0] - 50.0).hypot(end[1] - 6.0), 8.009926);
        }
        assert_eq!((p.before.last(), p.after.first()), (Some(&arc.from), Some(&arc.to)));
        assert_eq!(&p.after[1..], &[[outer_radius(&wheel), 12.0], [2.5, 12.0]]);
        // 6 mm wide: the throat reaches both faces, at the tip radius there
        let narrow = turntable_wheel(40, Some(6.0));
        let p = blank_profile(&narrow, 2.5);
        let arc = p.throat.unwrap();
        close(arc.from[0], wheel_tip_radius(&narrow, -3.0));
        assert_eq!((arc.from[1], arc.to[1], arc.from[0]), (0.0, 6.0, arc.to[0]));
        assert!(arc.from[0] < outer_radius(&narrow));
        assert_eq!((p.before, p.after), (vec![[2.5, 6.0], [2.5, 0.0], arc.from], vec![arc.to, [2.5, 6.0]]));
    }

    #[test]
    fn the_quoted_time_is_never_far_under_the_build_table() {
        // The build table of commands.md, 1 start: (teeth, planes, seconds measured), 25°/0.45
        // and 20°/0.5 (its first column is z17 at 20°), modules 1.25 to 5; and an m2
        // z17 at 25°, 15.5 mm wide.
        let three = [
            [(12, 10), (24, 40), (40, 46), (60, 53), (80, 58)],
            [(12, 17), (24, 35), (40, 62), (60, 67), (80, 73)],
            [(12, 10), (24, 18), (40, 36), (60, 46), (80, 64)],
            [(12, 14), (24, 23), (40, 40), (60, 39), (80, 47)],
            [(17, 13), (24, 15), (40, 26), (60, 31), (80, 47)],
            [(17, 15), (24, 21), (40, 37), (60, 43), (80, 61)],
            [(17, 15), (24, 23), (40, 30), (60, 39), (80, 61)],
            [(17, 17), (24, 22), (40, 39), (60, 40), (80, 48)],
        ];
        let five = [
            vec![(17, 100), (24, 56), (40, 79), (60, 87), (80, 118)],
            vec![(12, 25), (24, 55), (40, 60), (60, 84), (80, 102)],
            vec![(12, 27), (24, 62), (40, 69), (60, 102), (80, 120)],
            vec![(17, 26), (24, 53), (40, 76), (60, 88), (80, 86)],
            vec![(17, 22), (24, 34), (40, 52), (60, 77), (80, 74)],
            vec![(17, 26), (24, 41), (40, 70), (60, 82), (80, 97)],
        ];
        let rows = three.iter().map(|r| (12.0, r.to_vec())).chain(five.iter().map(|r| (15.5, r.clone())));
        for (width, row) in rows {
            for (teeth, measured) in row {
                let wheel = GearSpec { teeth, face_width: width, ..GearSpec::default() };
                let quoted = strong_wheel_seconds(&wheel) as f64;
                assert!(quoted >= measured as f64 * 2.0 / 3.0, "z{teeth} {width} mm: {quoted} s for {measured} s");
                assert!(quoted <= measured as f64 * 3.0 + 20.0, "z{teeth} {width} mm: {quoted} s for {measured} s");
            }
        }
        // whole plugin runs (solidcraft-cli 0.53.0): Mate's turntable wheel (55 to 72 s), an edit
        // that rebuilt it with 50 teeth (61 s), and one with 40 teeth 15 mm wide (66 s)
        for (teeth, width, measured) in [(40, 12.0, 72.0), (50, 12.0, 61.0), (40, 15.0, 66.0)] {
            let quoted = strong_wheel_seconds(&GearSpec { teeth, face_width: width, ..GearSpec::default() }) as f64;
            assert!(quoted >= measured * 2.0 / 3.0 && quoted <= measured * 3.0 + 20.0, "z{teeth} {width} mm: {quoted} s for {measured} s");
        }
        // whole edits that move the turntable's strong wheel (solidcraft-cli 0.53.0): a new pitch
        // diameter, the wheel calculated again and moved (105 and 107 s); a longer worm, the wheel
        // moved (70 to 75 s); a worm of 2 starts, the wheel rebuilt plain and moved (70 to 75 s)
        let turntable = GearSpec { teeth: 40, face_width: 12.0, ..GearSpec::default() };
        for (rebuilt, measured) in [(true, 105.0), (true, 107.0), (false, 70.0), (false, 75.0)] {
            let quoted = strong_wheel_edit_seconds(&turntable, rebuilt) as f64;
            assert!(quoted >= measured * 2.0 / 3.0 && quoted <= measured * 3.0 + 20.0, "rebuilt {rebuilt}: {quoted} s for {measured} s");
        }
        assert_eq!((strong_wheel_edit_seconds(&turntable, true), strong_wheel_edit_seconds(&turntable, false)), (105, 55));
        // the turntable wheel, and module 5 at 80 teeth, 30 mm wide
        assert_eq!(strong_wheel_seconds(&GearSpec { teeth: 40, face_width: 12.0, ..GearSpec::default() }), 50);
        assert_eq!(strong_wheel_seconds(&GearSpec { teeth: 80, face_width: 30.0, ..GearSpec::default() }), 130);
    }

    #[test]
    fn sections_take_milliseconds() {
        for (wheel, planes) in [(turntable_wheel(40, None), 3), (turntable_wheel(80, Some(16.0)), 5)] {
            let calls = flank_calls();
            let start = std::time::Instant::now();
            let sections = wheel_sections(&wheel);
            let took = start.elapsed();
            let calls = flank_calls() - calls;
            assert_eq!(sections.len(), planes);
            // The work is fixed: per radius 401 samples and two refinements of 2 × 80 + 1
            // evaluations, 31 radii a plane.
            let per_plane = (RADII as u64 + 1) * ((SAMPLES as u64 + 1) + 2 * (2 * REFINE_STEPS as u64 + 1));
            assert_eq!(per_plane, 22_413);
            assert!(calls <= planes as u64 * per_plane, "{calls}");
            assert!(took.as_millis() < 50, "{planes} planes took {took:?}");
            println!("{planes} planes: {took:?}, {calls} flank evaluations");
        }
    }
}
