//! Derived dimensions of a cylindrical gear. Lengths in mm, angles in radians.

use crate::spec::{Form, GearSpec, GearType, Hand, ShiftMode};

/// Transverse (plane of rotation) dimensions of a cylindrical gear.
#[derive(Clone, Debug, PartialEq)]
pub struct CylDims {
    /// Normal module.
    pub m_n: f64,
    pub m_t: f64,
    /// radians
    pub alpha_t: f64,
    pub x: f64,
    pub pitch_r: f64,
    pub base_r: f64,
    pub tip_r: f64,
    pub root_r: f64,
    pub tooth_thickness_t: f64,
    /// radians
    pub base_half_angle: f64,
    pub tip_land: f64,
    /// The helix's twist over the whole face width (for a double helical gear the groove counts
    /// too); positive = counter-clockwise seen from +axis. Informational: builders and the twist
    /// limit use `row_twist_rad`.
    pub twist_rad: f64,
    /// The width one sweep (or the spur extrude) makes: the face width, half of it for a
    /// herringbone, (face width - groove width) / 2 for a double helical gear.
    pub row_width: f64,
    /// The twist of that sweep: of the lower half or row for a herringbone or double helical gear.
    pub row_twist_rad: f64,
}

/// Involute function: tan(a) - a.
pub fn inv(alpha: f64) -> f64 {
    alpha.tan() - alpha
}

/// The smallest profile shift that avoids undercut: x = addendum - z sin^2(alpha_t) / (2 cos beta)
/// (the helix enters through the virtual tooth count z / cos beta).
pub fn undercut_free_shift(addendum: f64, teeth: u32, alpha_t: f64, beta: f64) -> f64 {
    addendum - teeth as f64 * alpha_t.sin().powi(2) / (2.0 * beta.cos())
}

/// The transverse dimensions of `spec`. A ring's are given in the internal convention: `tip_r` is
/// the inner circle of its tooth tips, `root_r` the outer circle of its roots, `base_half_angle`
/// half a tooth space at the base circle; a rack's radii are infinite.
pub fn cyl_dims(spec: &GearSpec) -> CylDims {
    match spec.gear_type {
        GearType::Ring => ring_dims(spec),
        GearType::Rack => rack_dims(spec),
        GearType::Spur | GearType::Helical | GearType::Herringbone | GearType::DoubleHelical => wheel_dims(spec),
        // A worm's and a worm wheel's are those of their helical stand-ins: the worm's pitch,
        // tip and root radii are its own, the wheel's those of the plain wheel.
        GearType::Worm => wheel_dims(&crate::worm::worm_as_helical(spec)),
        GearType::WormWheel => wheel_dims(&crate::worm::plain_wheel(spec)),
    }
}

/// The external gear whose teeth are a ring's tooth spaces: the ring's family with addendum and
/// dedendum swapped and the backlash negative (it widens the ring's spaces by half of it), no
/// shift, fillet, chamfer or centre features. Not validated.
pub fn ring_virtual(ring: &GearSpec) -> GearSpec {
    let base = GearSpec::default();
    let mut v = GearSpec {
        gear_type: ring.family(),
        addendum: ring.dedendum,
        dedendum: ring.addendum,
        shift: ShiftMode::None,
        centre: base.centre,
        form: Form::Straight,
        ring_rim: 0.0,
        ..ring.clone()
    };
    v.print.backlash = -ring.print.backlash;
    v.print.root_fillet = false;
    v.print.tooth_chamfer = 0.0;
    v
}

/// How far a ring's built tooth flanks may lie outside their exact shape, mm: the tolerance its
/// flank splines are fitted to, 0.0015 module, at least 0.001 and at most 0.0075. The plugin
/// fits a ring's splines to this; the mesh mathematics uses the exact outline.
pub fn ring_flank_fit(module: f64) -> f64 {
    (0.0015 * module).clamp(0.001, 0.0075)
}

/// The least backlash of a ring pair, mm: four times the ring's flank fit, so that the built
/// ring, slightly fuller than its exact outline, cannot bind its pinion. Exact, as calculated
/// (module 3: 0.018000000000000002); [`ring_backlash_suffices`] judges a backlash against it and
/// [`stated_least_ring_backlash`] is the figure to tell the user.
pub fn least_ring_backlash(module: f64) -> f64 {
    4.0 * ring_flank_fit(module)
}

/// How far below [`least_ring_backlash`] a backlash may lie and still count as that least, mm:
/// float noise in the calculation, far below anything a user enters.
pub const BACKLASH_TOLERANCE: f64 = 1e-12;

/// Whether `backlash` is enough for a ring pair of `module`: at least the least, to within
/// [`BACKLASH_TOLERANCE`]. `check_internal` refuses a pair with less, and `create` warns
/// `ring_fit` of a ring with less: one rule for both.
pub fn ring_backlash_suffices(module: f64, backlash: f64) -> bool {
    backlash >= least_ring_backlash(module) - BACKLASH_TOLERANCE
}

/// The least backlash as it is stated to the user: rounded up to 0.001 mm, so that entering the
/// figure stated is always enough (module 1.7 needs 0.0102 mm: "0.011"; module 3, 0.018 plus
/// float noise: "0.018"). Formatted with three decimals it is exact.
pub fn stated_least_ring_backlash(module: f64) -> f64 {
    // Less the tolerance first, so that float noise above a whole thousandth does not round up.
    ((least_ring_backlash(module) - BACKLASH_TOLERANCE) * 1000.0).ceil() / 1000.0
}

/// The outside radius of a ring gear: its root circle plus the rim.
pub fn ring_outer_radius(ring: &GearSpec) -> f64 {
    let d = cyl_dims(ring);
    d.pitch_r + ring.dedendum * d.m_n + ring.ring_rim
}

fn ring_dims(ring: &GearSpec) -> CylDims {
    let v = wheel_dims(&ring_virtual(ring));
    let tip_r = v.root_r;
    // Half a space at the tip circle; radial flanks inside the base circle.
    let half_space = if tip_r >= v.base_r { v.base_half_angle - inv((v.base_r / tip_r).acos()) } else { v.base_half_angle };
    CylDims {
        x: 0.0,
        tip_r,
        root_r: v.tip_r,
        tooth_thickness_t: std::f64::consts::PI * v.m_t / 2.0 - ring.print.backlash / 2.0,
        tip_land: tip_r * (2.0 * std::f64::consts::PI / ring.teeth as f64 - 2.0 * half_space),
        ..v
    }
}

fn rack_dims(rack: &GearSpec) -> CylDims {
    let m = rack.module;
    let beta = rack.helix_rad();
    let alpha = rack.pressure_angle_deg.to_radians();
    let m_t = m / beta.cos();
    let alpha_t = (alpha.tan() / beta.cos()).atan();
    let thickness = std::f64::consts::PI * m_t / 2.0 - rack.print.backlash / 2.0;
    CylDims {
        m_n: m,
        m_t,
        alpha_t,
        x: 0.0,
        pitch_r: f64::INFINITY,
        base_r: f64::INFINITY,
        tip_r: f64::INFINITY,
        root_r: f64::INFINITY,
        tooth_thickness_t: thickness,
        base_half_angle: 0.0,
        tip_land: thickness - 2.0 * rack.addendum * m * alpha_t.tan(),
        twist_rad: 0.0,
        row_width: rack.face_width,
        row_twist_rad: 0.0,
    }
}

fn wheel_dims(spec: &GearSpec) -> CylDims {
    let m = spec.module;
    let z = spec.teeth as f64;
    let alpha = spec.pressure_angle_deg.to_radians();
    let beta = spec.helix_rad();
    let m_t = m / beta.cos();
    let alpha_t = (alpha.tan() / beta.cos()).atan();
    let x = match spec.shift {
        ShiftMode::None => 0.0,
        ShiftMode::Manual(x) => x,
        // Never change this rule without a data migration: gears are saved with shift mode
        // `auto` and re-evaluated by every rebuild, while partners made by `mate` hold a frozen
        // copy of the value it gave (`manual` x, or `none`), so a new rule would move the auto
        // gear's teeth and break its meshes.
        ShiftMode::Auto => undercut_free_shift(spec.addendum, spec.teeth, alpha_t, beta).max(0.0),
    };
    let pitch_r = z * m_t / 2.0;
    let base_r = pitch_r * alpha_t.cos();
    let tip_r = pitch_r + m * (spec.addendum + x);
    let root_r = pitch_r - m * (spec.dedendum - x);
    let tooth_thickness_t =
        m * (std::f64::consts::FRAC_PI_2 + 2.0 * x * alpha.tan()) / beta.cos() - spec.print.backlash / 2.0;
    let base_half_angle = tooth_thickness_t / (2.0 * pitch_r) + inv(alpha_t);
    let tip_land = 2.0 * tip_r * (base_half_angle - inv((base_r / tip_r).acos()));
    // Twist per mm of width: zero for spur (beta 0), counter-clockwise seen from +axis for a right hand.
    let twist_rate = match spec.hand {
        Hand::Right => beta.tan() / pitch_r,
        Hand::Left => -beta.tan() / pitch_r,
    };
    let row_width = match spec.gear_type {
        GearType::Spur | GearType::Helical => spec.face_width,
        GearType::Herringbone => spec.face_width / 2.0,
        GearType::DoubleHelical => (spec.face_width - spec.groove_width) / 2.0,
        GearType::Ring | GearType::Rack | GearType::Worm | GearType::WormWheel => {
            unreachable!("cyl_dims gives rings, racks, worms and worm wheels their own dimensions")
        }
    };
    let (twist_rad, row_twist_rad) = match spec.gear_type {
        GearType::Spur => (0.0, 0.0),
        GearType::Helical | GearType::Herringbone | GearType::DoubleHelical => {
            (spec.face_width * twist_rate, row_width * twist_rate)
        }
        GearType::Ring | GearType::Rack | GearType::Worm | GearType::WormWheel => {
            unreachable!("cyl_dims gives rings, racks, worms and worm wheels their own dimensions")
        }
    };
    CylDims {
        m_n: m,
        m_t,
        alpha_t,
        x,
        pitch_r,
        base_r,
        tip_r,
        root_r,
        tooth_thickness_t,
        base_half_angle,
        tip_land,
        twist_rad,
        row_width,
        row_twist_rad,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-5, "{a} != {b}");
    }

    fn no_backlash() -> GearSpec {
        let mut s = GearSpec::default();
        s.print.backlash = 0.0;
        s
    }

    fn helical(hand: Hand) -> GearSpec {
        let mut s = no_backlash();
        s.gear_type = GearType::Helical;
        s.helix_angle_deg = 20.0;
        s.hand = hand;
        s
    }

    #[test]
    #[allow(clippy::approx_constant)] // 3.141593 is the expected thickness (pi/2 * m), not a stand-in for PI
    fn default_without_backlash() {
        let d = cyl_dims(&no_backlash());
        close(d.m_t, 2.0);
        close(d.x, 0.0);
        close(d.pitch_r, 20.0);
        close(d.base_r, 18.793852);
        close(d.tip_r, 22.0);
        close(d.root_r, 17.5);
        close(d.tooth_thickness_t, 3.141593);
        close(d.base_half_angle, 0.093444);
        close(d.tip_land, 1.38976);
        close(d.twist_rad, 0.0);
    }

    #[test]
    fn default_with_backlash() {
        let d = cyl_dims(&GearSpec::default());
        close(d.tooth_thickness_t, 3.091593);
        close(d.base_half_angle, 0.092194);
    }

    #[test]
    fn helical_right() {
        let d = cyl_dims(&helical(Hand::Right));
        close(d.m_t, 2.128356);
        close(d.alpha_t, 21.172832_f64.to_radians());
        close(d.pitch_r, 21.283556);
        close(d.base_r, 19.846813);
        close(d.tip_r, 23.283556);
        close(d.root_r, 18.783556);
        close(d.tooth_thickness_t, 3.343213);
        close(d.twist_rad, 9.798155_f64.to_radians());
    }

    #[test]
    fn helical_left_twists_the_other_way() {
        let d = cyl_dims(&helical(Hand::Left));
        close(d.twist_rad, -9.798155_f64.to_radians());
    }

    #[test]
    fn herringbone_twist_matches_helical() {
        let mut s = helical(Hand::Right);
        s.gear_type = GearType::Herringbone;
        close(cyl_dims(&s).twist_rad, 9.798155_f64.to_radians());
    }

    fn double_helical(hand: Hand) -> GearSpec {
        GearSpec { gear_type: GearType::DoubleHelical, groove_width: 3.0, ..helical(hand) }
    }

    #[test]
    fn double_helical_uses_the_helix_like_helical() {
        let d = cyl_dims(&double_helical(Hand::Right));
        close(d.m_t, 2.128356);
        close(d.pitch_r, 21.283556);
        close(d.root_r, 18.783556);
    }

    /// One row is what one sweep makes: the whole width for helical, half for herringbone,
    /// (width - groove) / 2 for double helical; its twist is the twist rate times the row.
    #[test]
    fn row_width_and_twist_of_each_type() {
        let row = |s: &GearSpec| {
            let d = cyl_dims(s);
            (d.row_width, d.row_twist_rad.to_degrees())
        };
        let spur = no_backlash();
        let (w, t) = row(&spur);
        close(w, 10.0);
        close(t, 0.0);
        let (w, t) = row(&helical(Hand::Right));
        close(w, 10.0);
        close(t, 9.798155);
        let herringbone = GearSpec { gear_type: GearType::Herringbone, ..helical(Hand::Right) };
        let (w, t) = row(&herringbone);
        close(w, 5.0);
        close(t, 4.899078);
        // face width 10, groove 3: rows of 3.5, twist 3.5 tan 20 / 21.283556 rad
        let (w, t) = row(&double_helical(Hand::Right));
        close(w, 3.5);
        close(t, 3.429354);
        let (w, t) = row(&double_helical(Hand::Left));
        close(w, 3.5);
        close(t, -3.429354);
    }

    #[test]
    fn auto_shift_small_gear() {
        let mut s = no_backlash();
        s.teeth = 10;
        s.shift = ShiftMode::Auto;
        let d = cyl_dims(&s);
        close(d.x, 0.415111);
        close(d.tip_r, 12.830222);
        close(d.root_r, 8.330222);
        close(d.tip_land, 0.552117);
    }

    #[test]
    fn auto_shift_of_a_helical_gear_divides_by_cos_beta() {
        // 12 teeth, helix 20: alpha_t 21.1728 deg, x = 1 - 12 sin^2(alpha_t) / (2 cos 20) = 0.16705
        let mut s = helical(Hand::Right);
        s.teeth = 12;
        s.shift = ShiftMode::Auto;
        let d = cyl_dims(&s);
        let expected = 1.0 - 12.0 * d.alpha_t.sin().powi(2) / (2.0 * 20f64.to_radians().cos());
        close(d.x, expected);
        close(d.x, 0.167050);
    }

    #[test]
    fn auto_shift_is_zero_for_20_teeth() {
        let s = GearSpec { shift: ShiftMode::Auto, ..GearSpec::default() };
        close(cyl_dims(&s).x, 0.0);
    }

    fn close6(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-6, "{a} != {b}");
    }

    fn ring(teeth: u32, form: crate::spec::Form) -> GearSpec {
        let mut s = GearSpec { gear_type: GearType::Ring, teeth, form, ring_rim: 5.0, ..GearSpec::default() };
        s.print.root_fillet = false;
        s
    }

    #[test]
    fn ring_dims_follow_the_internal_convention() {
        use crate::spec::Form;
        let r = ring(60, Form::Straight);
        let d = cyl_dims(&r);
        close6(d.tip_r, 58.0);
        close6(d.root_r, 62.5);
        close6(d.base_r, 56.381557);
        close6(d.tip_land, 1.784783);
        close6(d.x, 0.0);
        close6(d.tooth_thickness_t, 3.091593);
        close6(ring_outer_radius(&r), 67.5);
        let v = cyl_dims(&ring_virtual(&r));
        close6(v.tooth_thickness_t, 3.191593);
        close6(v.tip_land, 1.166266);
        close6(d.base_half_angle, v.base_half_angle);

        let h = GearSpec { helix_angle_deg: 20.0, ..ring(60, Form::Helical) };
        let d = cyl_dims(&h);
        close6(d.tip_r, 61.850666);
        close6(d.root_r, 66.350666);
        close6(d.base_r, 59.540438);
        close6(d.tip_land, 1.865209);
        close6(d.twist_rad.to_degrees(), 3.266052);
        close6(crate::phase::mid_twist(&h).to_degrees(), 1.633026);
        // a herringbone ring sweeps half its width
        let hb = cyl_dims(&GearSpec { form: Form::Herringbone, ..h.clone() });
        close6(hb.row_width, 5.0);
        close6(crate::phase::mid_twist(&GearSpec { form: Form::Herringbone, ..h }).to_degrees(), 1.633026);
    }

    #[test]
    fn ring_virtual_swaps_addendum_and_dedendum() {
        use crate::spec::{Form, ShiftMode};
        let mut r = GearSpec { shift: ShiftMode::Manual(0.3), ..ring(60, Form::Helical) };
        r.print.tooth_chamfer = 0.2;
        r.print.root_fillet = true;
        r.centre.bore = crate::spec::Bore::Round { d: 5.0 };
        let v = ring_virtual(&r);
        assert_eq!(v.gear_type, GearType::Helical);
        assert_eq!((v.addendum, v.dedendum), (1.25, 1.0));
        assert_eq!(v.print.backlash, -0.1);
        assert_eq!(v.shift, ShiftMode::None);
        assert!(!v.print.root_fillet);
        assert_eq!(v.print.tooth_chamfer, 0.0);
        assert_eq!(v.centre, GearSpec::default().centre);
        assert_eq!((v.form, v.ring_rim), (Form::Straight, 0.0));
    }

    #[test]
    fn ring_outline_areas() {
        use crate::outline::{outline_area, tooth_segments};
        use crate::spec::Form;
        let area = |r: &GearSpec| outline_area(&tooth_segments(&cyl_dims(&ring_virtual(r)), r.teeth, false), r.teeth);
        let helical = GearSpec { helix_angle_deg: 20.0, ..ring(60, Form::Helical) };
        for (r, expected) in [
            (ring(60, Form::Straight), 11357.4818),
            (helical, 12861.0949),
            (ring(50, Form::Straight), 7891.9542),
            (ring(40, Form::Straight), 5054.6790),
            (ring(400, Form::Straight), 503034.4495),
        ] {
            let a = area(&r);
            assert!((a - expected).abs() < 1e-4, "z{} {:?}: {a} != {expected}", r.teeth, r.form);
        }
    }

    #[test]
    fn rack_dims() {
        let rack = GearSpec { gear_type: GearType::Rack, teeth: 10, rack_height: 12.0, ..GearSpec::default() };
        let d = cyl_dims(&rack);
        close6(d.m_t, 2.0);
        close6(d.x, 0.0);
        assert!(d.pitch_r.is_infinite() && d.base_r.is_infinite() && d.tip_r.is_infinite() && d.root_r.is_infinite());
        close6(d.tooth_thickness_t, 3.091593);
        close6(d.tip_land, 1.635712);
        assert_eq!((d.base_half_angle, d.twist_rad, d.row_twist_rad), (0.0, 0.0, 0.0));
        close6(d.row_width, 10.0);
        let helical = GearSpec { form: crate::spec::Form::Helical, ..rack };
        let d = cyl_dims(&helical);
        close6(d.tip_land, 1.743897);
        assert_eq!(d.twist_rad, 0.0);
        assert_eq!(crate::phase::mid_twist(&helical), 0.0);
    }
}
