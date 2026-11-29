//! The rotation a partner gear needs so that its teeth fall into the picked gear's gaps.
//! Angles in radians.

use crate::dims::cyl_dims;
use crate::spec::{GearSpec, GearType};
use std::f64::consts::PI;

/// The twist of the gear's section at its mid-plane, relative to its lower face.
pub fn mid_twist(spec: &GearSpec) -> f64 {
    let d = cyl_dims(spec);
    match spec.gear_type {
        GearType::Spur => 0.0,
        GearType::Helical => d.twist_rad / 2.0,
        // The mid-plane of a mirrored gear is where the lower half or row ends.
        GearType::Herringbone | GearType::DoubleHelical => d.row_twist_rad,
    }
}

/// `angle` brought into [0, 2 pi / teeth).
pub fn wrap_to_pitch(angle: f64, teeth: u32) -> f64 {
    let pitch = 2.0 * PI / teeth as f64;
    let wrapped = angle.rem_euclid(pitch);
    // rem_euclid can round a tiny negative angle up to the pitch itself.
    if wrapped >= pitch {
        0.0
    } else {
        wrapped
    }
}

/// The face rotation `partner` needs, measured in the same reference direction as `picked`'s, so
/// that its teeth fall into the picked gear's gaps when it sits at `position_angle` from the picked
/// gear's centre and the picked gear has turned by `picked_rotation`. Both mid-planes are coplanar.
pub fn external_phase(picked: &GearSpec, partner: &GearSpec, picked_rotation: f64, position_angle: f64) -> f64 {
    let (z1, z2) = (picked.teeth as f64, partner.teeth as f64);
    let u1 = picked_rotation + mid_twist(picked) - position_angle;
    let phi2 = position_angle + PI + PI / z2 - (z1 / z2) * u1 - mid_twist(partner);
    wrap_to_pitch(phi2, partner.teeth)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spec::{GearSpec, GearType, Hand, ShiftMode};

    fn close(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-6, "{a} != {b}");
    }

    fn spur(teeth: u32, shift: ShiftMode) -> GearSpec {
        let mut s = GearSpec { teeth, shift, ..GearSpec::default() };
        s.print.root_fillet = false;
        s
    }

    fn helical(teeth: u32, hand: Hand, shift: ShiftMode, width: f64) -> GearSpec {
        GearSpec { gear_type: GearType::Helical, helix_angle_deg: 20.0, hand, face_width: width, ..spur(teeth, shift) }
    }

    #[test]
    fn mid_twist_of_each_type() {
        let mut base = helical(20, Hand::Right, ShiftMode::None, 10.0);
        base.print.backlash = 0.0;
        let of = |gear_type: GearType, groove: f64| {
            mid_twist(&GearSpec { gear_type, groove_width: groove, ..base.clone() }).to_degrees()
        };
        close(of(GearType::Spur, 0.0), 0.0);
        close(of(GearType::Helical, 0.0), 4.899078);
        close(of(GearType::Herringbone, 0.0), 4.899078);
        close(of(GearType::DoubleHelical, 3.0), 3.429354);
    }

    #[test]
    fn wrap_to_pitch_lands_in_one_pitch() {
        let pitch = 2.0 * std::f64::consts::PI / 20.0;
        close(wrap_to_pitch(pitch * 3.25, 20), pitch * 0.25);
        close(wrap_to_pitch(-pitch * 0.25, 20), pitch * 0.75);
        assert_eq!(wrap_to_pitch(0.0, 20), 0.0);
        let tiny_below = wrap_to_pitch(-1e-18, 20);
        assert!((0.0..pitch).contains(&tiny_below), "{tiny_below}");
    }

    /// `angle` brought into [-period / 2, period / 2).
    fn centred(angle: f64, period: f64) -> f64 {
        (angle + period / 2.0).rem_euclid(period) - period / 2.0
    }

    #[test]
    fn a_partner_space_faces_a_picked_tooth_at_the_mid_plane() {
        use std::f64::consts::PI;
        let with = |gear_type: GearType, hand: Hand, teeth: u32, width: f64| {
            let base = helical(teeth, hand, ShiftMode::None, width);
            GearSpec { gear_type, groove_width: 3.0, ..base }
        };
        // (family, picked width, partner width)
        let families = [
            (GearType::Spur, 10.0, 6.0),
            (GearType::Helical, 10.0, 6.0),
            (GearType::Helical, 4.0, 13.0),
            (GearType::Herringbone, 10.0, 10.0),
            (GearType::DoubleHelical, 10.0, 10.0),
        ];
        for (family, w1, w2) in families {
            for (z1, z2) in [(20, 40), (12, 31), (17, 23), (31, 12)] {
                let picked = with(family.clone(), Hand::Right, z1, w1);
                let partner = with(family.clone(), Hand::Left, z2, w2);
                let (p1, p2) = (2.0 * PI / z1 as f64, 2.0 * PI / z2 as f64);
                for psi_deg in [0.0_f64, 3.3, 11.0, 47.0, -130.0] {
                    for theta_deg in [0.0_f64, 30.0, 37.0, 181.0, -75.0] {
                        let (psi, theta) = (psi_deg.to_radians(), theta_deg.to_radians());
                        let phi = external_phase(&picked, &partner, psi, theta);
                        // At the mid-plane the picked gear's teeth lie at psi + its twist + k p1 (tooth
                        // 0 on +X at the lower face, counter-clockwise positive). Turn the pair back
                        // until one of them points at theta; the partner turns the other way by z1/z2.
                        let u = centred(psi + mid_twist(&picked) - theta, p1);
                        let partner_mid = phi + mid_twist(&partner) + u * z1 as f64 / z2 as f64;
                        // The partner's spaces lie half a pitch past its teeth; one must face theta + pi.
                        let off = centred(theta + PI - (partner_mid + p2 / 2.0), p2);
                        assert!(
                            off.abs() < 1e-9,
                            "{family:?} z{z1} w{w1} + z{z2} w{w2}, psi {psi_deg}, theta {theta_deg}: off by {} deg",
                            off.to_degrees()
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn external_phase_reference_values() {
        // (picked, partner, picked rotation, position angle, partner phase), degrees
        let cases = [
            (spur(20, ShiftMode::None), spur(40, ShiftMode::None), 0.0_f64, 0.0_f64, 4.5),
            (spur(20, ShiftMode::None), spur(40, ShiftMode::None), 11.0, 37.0, 0.5),
            (spur(10, ShiftMode::Auto), spur(20, ShiftMode::None), 0.0, 0.0, 9.0),
            (
                helical(12, Hand::Right, ShiftMode::Auto, 10.0),
                helical(30, Hand::Left, ShiftMode::None, 10.0),
                11.0,
                37.0,
                5.4,
            ),
            (
                helical(20, Hand::Right, ShiftMode::None, 10.0),
                helical(30, Hand::Left, ShiftMode::None, 6.0),
                7.0,
                30.0,
                2.026913,
            ),
        ];
        for (picked, partner, psi, theta, expected) in cases {
            let phi = external_phase(&picked, &partner, psi.to_radians(), theta.to_radians());
            close(phi.to_degrees(), expected);
        }
    }
}
