//! Derived dimensions of a cylindrical gear. Lengths in mm, angles in radians.

use crate::spec::{GearSpec, GearType, Hand, ShiftMode};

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

pub fn cyl_dims(spec: &GearSpec) -> CylDims {
    let m = spec.module;
    let z = spec.teeth as f64;
    let alpha = spec.pressure_angle_deg.to_radians();
    let beta = match spec.gear_type {
        GearType::Spur => 0.0,
        GearType::Helical | GearType::Herringbone | GearType::DoubleHelical => spec.helix_angle_deg.to_radians(),
    };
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
    };
    let (twist_rad, row_twist_rad) = match spec.gear_type {
        GearType::Spur => (0.0, 0.0),
        GearType::Helical | GearType::Herringbone | GearType::DoubleHelical => {
            (spec.face_width * twist_rate, row_width * twist_rate)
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
}
