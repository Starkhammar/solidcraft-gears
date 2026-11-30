//! The rotation a partner gear needs so that its teeth fall into the picked gear's gaps.
//! Angles in radians.

use crate::dims::cyl_dims;
use crate::spec::{GearSpec, GearType};
use std::f64::consts::PI;

/// The twist of the gear's section at its mid-plane, relative to its lower face: a ring's as its
/// family's; 0 for a rack, which does not turn.
pub fn mid_twist(spec: &GearSpec) -> f64 {
    if spec.gear_type == GearType::Rack {
        return 0.0;
    }
    let d = cyl_dims(spec);
    match spec.family() {
        GearType::Spur => 0.0,
        // A worm's and a worm wheel's dimensions are their helical stand-ins'.
        GearType::Helical | GearType::Worm | GearType::WormWheel => d.twist_rad / 2.0,
        // The mid-plane of a mirrored gear is where the lower half or row ends.
        GearType::Herringbone | GearType::DoubleHelical => d.row_twist_rad,
        GearType::Ring | GearType::Rack => unreachable!("a family is a wheel type"),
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

    /// How far the builder turns `spec`'s section at its mid-plane from its lower face, stated
    /// from the builder's geometry and not from `mid_twist`: the lower face has tooth 0 on +x; a
    /// helical section at height h is turned by h tan(beta) / pitch_r, counter-clockwise for a
    /// right hand; the mid-plane of a helical gear is at half its width, of a herringbone or
    /// double helical gear at the top of its lower row.
    fn builder_mid_rotation(spec: &GearSpec) -> f64 {
        let beta = spec.helix_angle_deg.to_radians();
        let pitch_r = spec.teeth as f64 * spec.module / (2.0 * beta.cos());
        let height = match spec.gear_type {
            GearType::Spur => return 0.0,
            GearType::Helical | GearType::Herringbone => spec.face_width / 2.0,
            GearType::DoubleHelical => (spec.face_width - spec.groove_width) / 2.0,
            GearType::Ring | GearType::Rack | GearType::Worm | GearType::WormWheel => unreachable!("this test turns wheels only"),
        };
        let turn = height * beta.tan() / pitch_r;
        match spec.hand {
            Hand::Right => turn,
            Hand::Left => -turn,
        }
    }

    /// The directions of the tooth centres of `spec`'s real outline turned by `rotation`: the
    /// angular midpoints of its tip arcs (the runs of outline points on the tip circle).
    fn tooth_centres(spec: &GearSpec, rotation: f64) -> Vec<f64> {
        let tip_r = crate::dims::cyl_dims(spec).tip_r;
        let points = crate::mesh_check::gear_outline(spec).points;
        let on_tip: Vec<bool> = points.iter().map(|p| (p[0].hypot(p[1]) - tip_r).abs() < 1e-9 * tip_r).collect();
        let angle = |i: usize| points[i][1].atan2(points[i][0]);
        let mut centres = Vec::new();
        let mut i = 0;
        while i < points.len() {
            if !on_tip[i] {
                i += 1;
                continue;
            }
            let first = i;
            while i + 1 < points.len() && on_tip[i + 1] {
                i += 1;
            }
            // A tip arc has many points: two points alone would be a flank touching the circle.
            assert!(i > first + 2, "z{}: a tip run of {} points", spec.teeth, i - first + 1);
            let sweep = centred(angle(i) - angle(first), 2.0 * PI);
            centres.push(angle(first) + sweep / 2.0 + rotation);
            i += 1;
        }
        assert_eq!(centres.len(), spec.teeth as usize, "tip arcs of z{}", spec.teeth);
        centres
    }

    /// The directions of the space centres: midway between neighbouring tooth centres.
    fn space_centres(teeth: &[f64]) -> Vec<f64> {
        (0..teeth.len())
            .map(|k| {
                let (a, b) = (teeth[k], teeth[(k + 1) % teeth.len()]);
                a + centred(b - a, 2.0 * PI) / 2.0
            })
            .collect()
    }

    /// How far the nearest of `angles` is from `target`, signed, in (-pi, pi].
    fn nearest(angles: &[f64], target: f64) -> f64 {
        angles
            .iter()
            .map(|a| centred(a - target, 2.0 * PI))
            .min_by(|a, b| a.abs().total_cmp(&b.abs()))
            .unwrap()
    }

    #[test]
    fn a_partner_space_faces_a_picked_tooth_at_the_mid_plane() {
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
        // the picked gear of either hand, the partner of the other
        let hands = [(Hand::Right, Hand::Left), (Hand::Left, Hand::Right)];
        for ((family, w1, w2), (hand1, hand2)) in families.into_iter().flat_map(|f| hands.clone().map(|h| (f.clone(), h))) {
            for (z1, z2) in [(20, 40), (12, 31), (17, 23), (31, 12)] {
                let picked = with(family.clone(), hand1.clone(), z1, w1);
                let partner = with(family.clone(), hand2.clone(), z2, w2);
                let ratio = z1 as f64 / z2 as f64;
                for psi_deg in [0.0_f64, 3.3, 11.0, 47.0, -130.0] {
                    for theta_deg in [0.0_f64, 30.0, 37.0, 181.0, -75.0] {
                        let (psi, theta) = (psi_deg.to_radians(), theta_deg.to_radians());
                        let phi = external_phase(&picked, &partner, psi, theta);
                        // The sections at the shared mid-plane, from the outlines themselves.
                        let teeth = tooth_centres(&picked, psi + builder_mid_rotation(&picked));
                        let spaces = space_centres(&tooth_centres(&partner, phi + builder_mid_rotation(&partner)));
                        let what = format!("{family:?} {hand1:?} z{z1} w{w1} + z{z2} w{w2}, psi {psi_deg}, theta {theta_deg}");
                        // Turn the pair until a picked tooth centre lies on the line of centres
                        // (at theta from the picked centre); the partner turns the other way by
                        // z1 / z2, and a space centre must then face it (at theta + pi from the
                        // partner's centre).
                        let u = -nearest(&teeth, theta);
                        let off = nearest(&spaces.iter().map(|s| s - u * ratio).collect::<Vec<_>>(), theta + PI);
                        assert!(off.abs() < 1e-9, "{what}: a space is off the line by {} deg", off.to_degrees());
                        // And the other way round: a space on the line brings a tooth onto it.
                        let v = -nearest(&spaces, theta + PI);
                        let off = nearest(&teeth.iter().map(|t| t - v / ratio).collect::<Vec<_>>(), theta);
                        assert!(off.abs() < 1e-9, "{what}: a tooth is off the line by {} deg", off.to_degrees());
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
