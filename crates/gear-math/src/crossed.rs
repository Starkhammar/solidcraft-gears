//! Crossed helical gears: two helical gears on skew axes, touching at a point. Lengths in mm,
//! angles in radians.

use crate::dims::{cyl_dims, undercut_free_shift};
use crate::mesh::PartnerRequest;
use crate::spec::{GearSpec, GearType, Hand, ShiftMode, SpecError};

/// The geometry of a crossed helical pair.
#[derive(Clone, Debug, PartialEq)]
pub struct CrossedPair {
    /// Signed, radians: the partner's axis is the picked axis turned by this about the line of
    /// centres (picked to partner).
    pub shaft_angle: f64,
    /// The sum of the pitch radii, mm.
    pub centre_distance: f64,
    /// Partner teeth / picked teeth.
    pub ratio: f64,
    /// The smaller gap between one gear's tip circle and the other's root circle, mm.
    pub tip_clearance: f64,
}

/// The helix angle signed by hand: positive for a right hand.
fn signed_helix(spec: &GearSpec) -> f64 {
    let beta = spec.helix_angle_deg.to_radians();
    match spec.hand {
        Hand::Right => beta,
        Hand::Left => -beta,
    }
}

/// The pair's geometry, without checking that the two can mesh. The tooth lines must coincide at
/// the contact point, so the shaft angle is -(signed helix 1 + signed helix 2); the gears are
/// unshifted, so the centre distance is the sum of the pitch radii.
pub fn crossed_geometry(picked: &GearSpec, partner: &GearSpec) -> CrossedPair {
    let d1 = cyl_dims(picked);
    let d2 = cyl_dims(partner);
    CrossedPair {
        shaft_angle: -(signed_helix(picked) + signed_helix(partner)),
        centre_distance: d1.pitch_r + d2.pitch_r,
        ratio: partner.teeth as f64 / picked.teeth as f64,
        tip_clearance: (d1.pitch_r + d2.pitch_r - d1.tip_r - d2.root_r)
            .min(d1.pitch_r + d2.pitch_r - d2.tip_r - d1.root_r),
    }
}

fn refuse<T>(field: &'static str, reason: impl Into<String>) -> Result<T, SpecError> {
    Err(SpecError { field, reason: reason.into() })
}

/// Values closer than this count as the same.
const SAME: f64 = 1e-12;

fn type_refusal<T>() -> Result<T, SpecError> {
    refuse("type", "crossed axes need two helical gears")
}

/// The type rule of a crossed pair, which [`crossed_partner`] applies first: the picked gear is
/// helical (the partner always is).
pub fn crossed_types(picked: &GearType) -> Result<(), SpecError> {
    if *picked != GearType::Helical {
        return type_refusal();
    }
    Ok(())
}

/// Checks that `partner` meshes with `picked` as a crossed helical pair. The contact is a point,
/// so instead of the 2D check: the shaft angle, no shift, a picked gear free of undercut without
/// it (as `crossed_partner` asks of the partner), the tip clearance.
pub fn check_crossed(picked: &GearSpec, partner: &GearSpec) -> Result<CrossedPair, SpecError> {
    if picked.gear_type != GearType::Helical || partner.gear_type != GearType::Helical {
        return type_refusal();
    }
    if (picked.module - partner.module).abs() > SAME {
        return refuse("module", "a crossed helical partner needs the picked gear's module");
    }
    if (picked.pressure_angle_deg - partner.pressure_angle_deg).abs() > SAME {
        return refuse("pressure_angle", "a crossed helical partner needs the picked gear's pressure angle");
    }
    let d1 = cyl_dims(picked);
    // The partner's undercut rule (crossed_partner), at the picked end too: without profile
    // shift this gear would be undercut, so neither its shift nor shift None can be used.
    let beta1 = picked.helix_angle_deg.to_radians();
    if undercut_free_shift(picked.addendum, picked.teeth, d1.alpha_t, beta1) > 1e-9 {
        let least = least_unshifted_teeth(picked.addendum, d1.alpha_t, beta1);
        return refuse(
            "gear",
            format!(
                "the picked gear has too few teeth for a crossed mate at helix angle {}°: crossed helical gears cannot use \
                 profile shift, and without it {} teeth are undercut; use at least {least} teeth",
                picked.helix_angle_deg, picked.teeth
            ),
        );
    }
    let x1 = d1.x;
    // As the undercut rule: a shift of rounding size is none.
    if x1.abs() > 1e-9 {
        return refuse(
            "gear",
            format!("crossed helical gears are built without profile shift, and the picked gear has a shift of {x1:.3}"),
        );
    }
    let x2 = cyl_dims(partner).x;
    if x2.abs() > 1e-9 {
        return refuse(
            "profile_shift",
            format!("crossed helical gears are built without profile shift, and the partner has a shift of {x2:.3}"),
        );
    }
    let pair = crossed_geometry(picked, partner);
    if pair.shaft_angle.abs() < 1.0_f64.to_radians() {
        let degrees = pair.shaft_angle.to_degrees();
        // Not "-0.0" for a sum that rounds to zero.
        let shown = if degrees.abs() < 0.05 { 0.0 } else { degrees };
        return refuse(
            "helix_angle",
            format!("these helix angles and hands put the shafts parallel (shaft angle {shown:.1}°): use relation meshes"),
        );
    }
    if pair.tip_clearance <= 1e-9 {
        return refuse(
            "teeth",
            format!(
                "the tips of one gear would reach into the other's root (tip clearance {:.3} mm)",
                pair.tip_clearance
            ),
        );
    }
    Ok(pair)
}

/// The least tooth count (at least 4) that is free of undercut without profile shift: the
/// undercut-free shift addendum - z sin^2(alpha_t) / (2 cos beta) is 0 at
/// z = 2 addendum cos beta / sin^2(alpha_t).
fn least_unshifted_teeth(addendum: f64, alpha_t: f64, beta: f64) -> u32 {
    (2.0 * addendum * beta.cos() / alpha_t.sin().powi(2)).ceil().max(4.0) as u32
}

/// The specification of a helical gear of `helix_angle_deg` and `hand` that meshes with `picked`
/// on a crossed axis. Without profile shift, so its tooth count must be free of undercut.
pub fn crossed_partner(picked: &GearSpec, req: &PartnerRequest, helix_angle_deg: f64, hand: Hand) -> Result<GearSpec, SpecError> {
    crossed_types(&picked.gear_type)?;
    let mut partner = GearSpec {
        gear_type: GearType::Helical,
        teeth: req.teeth,
        face_width: req.face_width.unwrap_or(picked.face_width),
        helix_angle_deg,
        hand,
        groove_width: 0.0,
        shift: ShiftMode::None,
        centre: req.centre.clone(),
        ..picked.clone()
    };
    partner.print.bore_oversize = req.bore_oversize;
    // A tooth chamfer is for spur gears only.
    partner.print.tooth_chamfer = 0.0;
    partner.print.root_fillet = req.root_fillet;
    partner.validate()?;
    let alpha_t = cyl_dims(&partner).alpha_t;
    let beta = helix_angle_deg.to_radians();
    if undercut_free_shift(partner.addendum, req.teeth, alpha_t, beta) > 1e-9 {
        let least = least_unshifted_teeth(partner.addendum, alpha_t, beta);
        return refuse(
            "teeth",
            format!(
                "a crossed helical partner is built without profile shift, and {} teeth would be undercut: use at least {least} teeth",
                req.teeth
            ),
        );
    }
    check_crossed(picked, &partner)?;
    Ok(partner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::phase::external_phase;

    fn close(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-6, "{a} != {b}");
    }

    fn helical(teeth: u32, helix: f64, hand: Hand, shift: ShiftMode) -> GearSpec {
        GearSpec { gear_type: GearType::Helical, teeth, helix_angle_deg: helix, hand, shift, ..GearSpec::default() }
    }

    fn request(teeth: u32, centre: crate::spec::Centre) -> PartnerRequest {
        PartnerRequest {
            gear_type: None,
            teeth,
            face_width: None,
            centre,
            bore_oversize: 0.3,
            tooth_chamfer: 0.4,
            root_fillet: false,
        }
    }

    #[test]
    fn crossed_reference_pairs() {
        // (picked, partner helix, hand, teeth, centre distance, signed shaft angle in degrees, ratio)
        let cases = [
            (helical(20, 20.0, Hand::Right, ShiftMode::None), 25.0, Hand::Right, 15, 37.834224, -45.0, 0.75),
            (helical(20, 20.0, Hand::Right, ShiftMode::None), 30.0, Hand::Left, 15, 38.604064, 10.0, 0.75),
            (helical(10, 45.0, Hand::Right, ShiftMode::None), 45.0, Hand::Right, 20, 42.426407, -90.0, 2.0),
        ];
        for (picked, helix, hand, teeth, a, sigma, ratio) in cases {
            let partner = crossed_partner(&picked, &request(teeth, picked.centre.clone()), helix, hand).unwrap();
            for pair in [crossed_geometry(&picked, &partner), check_crossed(&picked, &partner).unwrap()] {
                close(pair.centre_distance, a);
                close(pair.shaft_angle.to_degrees(), sigma);
                close(pair.ratio, ratio);
                // 0.25 m_n for standard teeth
                close(pair.tip_clearance, 0.5);
            }
        }
    }

    #[test]
    fn the_shaft_angle_is_the_sum_for_one_hand_and_the_difference_for_two() {
        let picked = helical(20, 20.0, Hand::Left, ShiftMode::None);
        let sigma = |helix: f64, hand: Hand| {
            crossed_geometry(&picked, &helical(15, helix, hand, ShiftMode::None)).shaft_angle.to_degrees()
        };
        close(sigma(25.0, Hand::Left), 45.0);
        close(sigma(30.0, Hand::Right), -10.0);
        close(sigma(10.0, Hand::Right), 10.0);
    }

    #[test]
    fn crossed_partner_phase() {
        let picked = helical(20, 20.0, Hand::Right, ShiftMode::None);
        let partner = crossed_partner(&picked, &request(15, picked.centre.clone()), 25.0, Hand::Right).unwrap();
        close(external_phase(&picked, &partner, 0.0, 0.0).to_degrees(), 9.396482);
    }

    #[test]
    fn crossed_partner_takes_the_picked_teeth_and_the_request() {
        let mut picked = GearSpec { module: 1.5, addendum: 0.9, dedendum: 1.2, face_width: 8.0, ..helical(20, 20.0, Hand::Right, ShiftMode::None) };
        picked.print.backlash = 0.2;
        let mut centre = picked.centre.clone();
        centre.bore = crate::spec::Bore::Round { d: 5.0 };
        let partner = crossed_partner(&picked, &request(15, centre.clone()), 25.0, Hand::Left).unwrap();
        assert_eq!(partner.gear_type, GearType::Helical);
        assert_eq!(partner.teeth, 15);
        assert_eq!(partner.module, 1.5);
        assert_eq!(partner.pressure_angle_deg, 20.0);
        assert_eq!(partner.addendum, 0.9);
        assert_eq!(partner.dedendum, 1.2);
        assert_eq!(partner.helix_angle_deg, 25.0);
        assert_eq!(partner.hand, Hand::Left);
        assert_eq!(partner.face_width, 8.0);
        assert_eq!(partner.shift, ShiftMode::None);
        assert_eq!(partner.centre, centre);
        assert_eq!(partner.print.backlash, 0.2);
        assert_eq!(partner.print.bore_oversize, 0.3);
        assert_eq!(partner.print.tooth_chamfer, 0.0);
        assert!(!partner.print.root_fillet);
        let req = PartnerRequest { face_width: Some(12.0), ..request(15, centre) };
        assert_eq!(crossed_partner(&picked, &req, 25.0, Hand::Left).unwrap().face_width, 12.0);
    }

    #[test]
    fn a_profile_shift_of_rounding_size_counts_as_none() {
        let picked = helical(20, 20.0, Hand::Right, ShiftMode::Manual(1e-12));
        let partner = helical(15, 25.0, Hand::Right, ShiftMode::Manual(1e-12));
        assert!(check_crossed(&picked, &partner).is_ok(), "{:?}", check_crossed(&picked, &partner));
        let partner = helical(15, 25.0, Hand::Right, ShiftMode::Manual(-1e-12));
        assert!(check_crossed(&picked, &partner).is_ok(), "{:?}", check_crossed(&picked, &partner));
    }

    const TOO_FEW_12: &str = "the picked gear has too few teeth for a crossed mate at helix angle 20°: crossed helical gears \
                              cannot use profile shift, and without it 12 teeth are undercut; use at least 15 teeth";

    /// The picked gear gets the partner's undercut rule: an unshifted gear that is undercut is
    /// refused, naming the least tooth count at its helix angle (2 cos 20 / sin^2 21.173 = 14.40).
    #[test]
    fn an_undercut_picked_gear_is_refused() {
        let partner = helical(30, 25.0, Hand::Right, ShiftMode::None);
        let e = check_crossed(&helical(6, 20.0, Hand::Right, ShiftMode::None), &partner).unwrap_err();
        assert_eq!(e.field, "gear");
        assert_eq!(
            e.reason,
            "the picked gear has too few teeth for a crossed mate at helix angle 20°: crossed helical gears \
             cannot use profile shift, and without it 6 teeth are undercut; use at least 15 teeth"
        );
        assert_eq!(check_crossed(&helical(14, 20.0, Hand::Left, ShiftMode::None), &partner).unwrap_err().field, "gear");
        assert!(check_crossed(&helical(15, 20.0, Hand::Right, ShiftMode::None), &partner).is_ok());
        // at 45 degrees: 2 cos 45 / sin^2 27.236 = 6.73
        let e = check_crossed(&helical(6, 45.0, Hand::Right, ShiftMode::None), &partner).unwrap_err();
        assert!(e.reason.contains("at helix angle 45°") && e.reason.ends_with("use at least 7 teeth"), "{}", e.reason);
        assert!(check_crossed(&helical(7, 45.0, Hand::Right, ShiftMode::None), &helical(30, 45.0, Hand::Right, ShiftMode::None)).is_ok());
        // through crossed_partner too
        let picked = helical(8, 20.0, Hand::Right, ShiftMode::None);
        let e = crossed_partner(&picked, &request(30, picked.centre.clone()), 25.0, Hand::Right).unwrap_err();
        assert!(e.reason.contains("8 teeth are undercut"), "{}", e.reason);
    }

    #[test]
    fn crossed_refusals() {
        let picked = helical(20, 20.0, Hand::Right, ShiftMode::None);
        let partner = helical(15, 25.0, Hand::Right, ShiftMode::None);
        let req = request(15, picked.centre.clone());

        let spur = GearSpec { gear_type: GearType::Spur, ..picked.clone() };
        let e = check_crossed(&spur, &partner).unwrap_err();
        assert_eq!(e.field, "type");
        assert_eq!(e.reason, "crossed axes need two helical gears");
        assert_eq!(check_crossed(&picked, &GearSpec { gear_type: GearType::Herringbone, ..partner.clone() }).unwrap_err().field, "type");
        assert_eq!(crossed_partner(&spur, &req, 25.0, Hand::Right).unwrap_err().field, "type");

        assert_eq!(check_crossed(&picked, &GearSpec { module: 2.5, ..partner.clone() }).unwrap_err().field, "module");
        let e = check_crossed(&picked, &GearSpec { pressure_angle_deg: 25.0, ..partner.clone() }).unwrap_err();
        assert_eq!(e.field, "pressure_angle");

        let e = crossed_partner(&picked, &req, 20.0, Hand::Left).unwrap_err();
        assert_eq!(e.field, "helix_angle");
        assert_eq!(e.reason, "these helix angles and hands put the shafts parallel (shaft angle 0.0°): use relation meshes");
        let e = check_crossed(&picked, &helical(15, 20.5, Hand::Left, ShiftMode::None)).unwrap_err();
        assert_eq!(e.field, "helix_angle");
        assert!(e.reason.contains("(shaft angle 0.5°)"), "{}", e.reason);
        assert!(check_crossed(&picked, &helical(15, 21.5, Hand::Left, ShiftMode::None)).is_ok());

        // 12 teeth, helix 20, Auto: x 0.167050; without its shift it would be undercut, so the
        // refusal does not send the user to profile shift None
        let shifted = helical(12, 20.0, Hand::Right, ShiftMode::Auto);
        let e = crossed_partner(&shifted, &req, 25.0, Hand::Right).unwrap_err();
        assert_eq!(e.field, "gear");
        assert_eq!(e.reason, TOO_FEW_12);
        // a shift the gear does not need: the shift refusal
        let shifted = helical(20, 20.0, Hand::Right, ShiftMode::Manual(0.2));
        let e = check_crossed(&shifted, &partner).unwrap_err();
        assert_eq!(e.field, "gear");
        assert_eq!(e.reason, "crossed helical gears are built without profile shift, and the picked gear has a shift of 0.200");
        let e = check_crossed(&picked, &GearSpec { shift: ShiftMode::Manual(0.2), ..partner.clone() }).unwrap_err();
        assert_eq!(e.field, "profile_shift");
        assert_eq!(e.reason, "crossed helical gears are built without profile shift, and the partner has a shift of 0.200");

        // 2 cos 25 / sin^2 21.880 = 13.05
        let e = crossed_partner(&picked, &request(12, picked.centre.clone()), 25.0, Hand::Right).unwrap_err();
        assert_eq!(e.field, "teeth");
        assert_eq!(
            e.reason,
            "a crossed helical partner is built without profile shift, and 12 teeth would be undercut: use at least 14 teeth"
        );
        assert!(crossed_partner(&picked, &request(14, picked.centre.clone()), 25.0, Hand::Right).is_ok());

        let tall = GearSpec { addendum: 1.0, dedendum: 0.9, ..partner.clone() };
        let e = check_crossed(&picked, &tall).unwrap_err();
        assert_eq!(e.field, "teeth");
        assert!(e.reason.contains("tip clearance -0.200"), "{}", e.reason);
    }
}
