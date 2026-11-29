//! Print warnings: specs that are valid but likely to give a weak or poor gear.

use crate::dims::{undercut_free_shift, CylDims};
use crate::limits::{SMALL_MODULE, THIN_FACE, THIN_TIP};
use crate::spec::{GearSpec, GearType};

#[derive(Clone, Debug, PartialEq)]
pub struct Warning {
    pub code: &'static str,
    pub message: String,
}

/// Warnings for a valid `spec` with its derived `dims`.
pub fn warnings(spec: &GearSpec, dims: &CylDims) -> Vec<Warning> {
    let mut out = Vec::new();
    let mut warn = |code, message: String| out.push(Warning { code, message });
    // cos(beta) = normal module / transverse module
    let beta = (dims.m_n / dims.m_t).acos();
    let wheel = !matches!(spec.gear_type, GearType::Ring | GearType::Rack);
    if wheel && dims.x < undercut_free_shift(spec.addendum, spec.teeth, dims.alpha_t, beta) - 1e-9 {
        warn("undercut", "this tooth count needs a positive profile shift to avoid undercut; try Auto".into());
    }
    if wheel && spec.print.root_fillet && !crate::outline::fillet_fits(dims, spec.teeth) {
        warn("fillet_left_out", "the root fillet does not fit at this dedendum and was left out: use a smaller dedendum to have one".into());
    }
    if dims.tip_land < THIN_TIP {
        warn("thin_tip", format!("the tooth tip is only {:.2} mm wide and may print poorly", dims.tip_land));
    }
    if spec.module < SMALL_MODULE {
        warn("small_module", "a module under 0.8 is too fine for most printers".into());
    }
    // A double helical gear's rows print apart, so the row counts; other types print in one piece.
    let printed_width = match spec.gear_type {
        GearType::Spur | GearType::Helical | GearType::Herringbone | GearType::Ring | GearType::Rack => spec.face_width,
        GearType::DoubleHelical => dims.row_width,
    };
    if printed_width < THIN_FACE {
        let message = match spec.gear_type {
            GearType::Spur | GearType::Helical | GearType::Herringbone | GearType::Ring | GearType::Rack => {
                "a face width under 0.4 mm is thinner than a print line"
            }
            GearType::DoubleHelical => "a tooth row under 0.4 mm wide is thinner than a print line",
        };
        warn("thin_face", message.into());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dims::cyl_dims;
    use crate::spec::ShiftMode;

    fn codes(spec: &GearSpec) -> Vec<&'static str> {
        assert_eq!(spec.validate(), Ok(()));
        warnings(spec, &cyl_dims(spec)).iter().map(|w| w.code).collect()
    }

    #[test]
    fn default_has_no_warnings() {
        assert!(codes(&GearSpec::default()).is_empty());
    }

    #[test]
    fn ten_teeth_without_shift_undercut() {
        let spec = GearSpec { teeth: 10, ..GearSpec::default() };
        assert_eq!(codes(&spec), vec!["undercut"]);
    }

    #[test]
    fn auto_shift_never_undercuts() {
        // Backlash 0 so the tip land is the 0.552 mm of the dims tests.
        let mut spec = GearSpec { teeth: 10, shift: ShiftMode::Auto, ..GearSpec::default() };
        spec.print.backlash = 0.0;
        assert!(codes(&spec).is_empty());
    }

    #[test]
    fn manual_shift_below_the_limit_undercuts() {
        let spec = GearSpec { teeth: 10, shift: ShiftMode::Manual(0.2), ..GearSpec::default() };
        assert_eq!(codes(&spec), vec!["undercut"]);
    }

    #[test]
    fn helical_undercut_limit_divides_by_cos_beta() {
        // 12 teeth, helix 20: the limit is x = 0.1671 (0.2173 without cos beta)
        let helical = |x: f64| GearSpec {
            gear_type: crate::spec::GearType::Helical,
            teeth: 12,
            shift: ShiftMode::Manual(x),
            ..GearSpec::default()
        };
        assert!(!codes(&helical(0.2)).contains(&"undercut"));
        assert!(codes(&helical(0.15)).contains(&"undercut"));
        // Auto lands on the limit: no warning
        let auto = GearSpec { shift: ShiftMode::Auto, ..helical(0.0) };
        assert!(!codes(&auto).contains(&"undercut"));
        // spur unchanged: 10 teeth need 0.4151
        let spur = |x: f64| GearSpec { teeth: 10, shift: ShiftMode::Manual(x), ..GearSpec::default() };
        assert!(codes(&spur(0.41)).contains(&"undercut"));
        assert!(!codes(&spur(0.42)).contains(&"undercut"));
    }

    #[test]
    fn thin_tip_below_0_4_mm() {
        // 10 teeth, shift 0.5 (above the 0.415 undercut limit): tip land 0.333 mm (passes validate, which refuses only <= 0).
        let spec = GearSpec { teeth: 10, shift: ShiftMode::Manual(0.5), ..GearSpec::default() };
        let d = cyl_dims(&spec);
        assert!(d.tip_land > 0.0 && d.tip_land < 0.4, "{}", d.tip_land);
        assert_eq!(codes(&spec), vec!["thin_tip"]);
    }

    #[test]
    fn small_module() {
        let spec = GearSpec { module: 0.5, teeth: 40, ..GearSpec::default() };
        assert!(codes(&spec).contains(&"small_module"));
        let spec = GearSpec { module: 0.8, teeth: 40, ..GearSpec::default() };
        assert!(!codes(&spec).contains(&"small_module"));
    }

    #[test]
    fn thin_face() {
        let spec = GearSpec { face_width: 0.3, ..GearSpec::default() };
        assert_eq!(codes(&spec), vec!["thin_face"]);
        let spec = GearSpec { face_width: 0.4, ..GearSpec::default() };
        assert!(codes(&spec).is_empty());
    }

    /// A double helical gear prints its rows apart, so the thin face rule reads one row, not the
    /// total width. (validate keeps rows at least 1 mm, so this only shows on a spec it refuses.)
    #[test]
    fn thin_face_of_a_double_helical_gear_is_its_row() {
        let thin = |face_width: f64, groove_width: f64| {
            let spec = GearSpec { gear_type: crate::spec::GearType::DoubleHelical, face_width, groove_width, ..GearSpec::default() };
            warnings(&spec, &cyl_dims(&spec)).iter().any(|w| w.code == "thin_face")
        };
        // rows of 0.3 in a 10 mm gear
        assert!(thin(10.0, 9.4));
        // rows of 1 mm
        assert!(!thin(10.0, 8.0));
        assert!(!thin(5.0, 3.0));
        // the message names the row, not the face width
        let spec = GearSpec { gear_type: crate::spec::GearType::DoubleHelical, face_width: 10.0, groove_width: 9.4, ..GearSpec::default() };
        let w = warnings(&spec, &cyl_dims(&spec)).into_iter().find(|w| w.code == "thin_face").unwrap();
        assert_eq!(w.message, "a tooth row under 0.4 mm wide is thinner than a print line");
        let spur = GearSpec { face_width: 0.3, ..GearSpec::default() };
        let w = warnings(&spur, &cyl_dims(&spur)).into_iter().find(|w| w.code == "thin_face").unwrap();
        assert_eq!(w.message, "a face width under 0.4 mm is thinner than a print line");
    }

    #[test]
    fn messages_are_not_empty() {
        let spec = GearSpec { teeth: 10, face_width: 0.3, ..GearSpec::default() };
        let d = cyl_dims(&spec);
        assert!(warnings(&spec, &d).iter().all(|w| !w.message.is_empty()));
    }

    #[test]
    fn rings_and_racks_never_warn_undercut() {
        use crate::spec::GearType;
        let ring = GearSpec { gear_type: GearType::Ring, teeth: 10, ring_rim: 5.0, ..GearSpec::default() };
        let rack = GearSpec { gear_type: GearType::Rack, teeth: 4, rack_height: 12.0, ..GearSpec::default() };
        for spec in [ring, rack] {
            assert!(!codes(&spec).contains(&"undercut"), "{:?}", spec.gear_type);
        }
    }

    /// A root fillet that does not fit (its chord under 0.001 mm, just inside the dedendum at
    /// which the tooth spaces close) is left out, and said so.
    #[test]
    fn a_fillet_left_out_is_warned() {
        let mut s = GearSpec { module: 0.3, teeth: 30, pressure_angle_deg: 30.0, dedendum: 1.84, shift: ShiftMode::None, ..GearSpec::default() };
        s.centre.bore = crate::spec::Bore::None;
        s.print.backlash = 0.0;
        let w = warnings(&s, &cyl_dims(&s));
        let left = w.iter().find(|w| w.code == "fillet_left_out").expect("a fillet_left_out warning");
        assert_eq!(left.message, "the root fillet does not fit at this dedendum and was left out: use a smaller dedendum to have one");
        s.print.root_fillet = false;
        assert!(!codes_of(&s).contains(&"fillet_left_out"));
        assert!(!codes_of(&GearSpec::default()).contains(&"fillet_left_out"));
    }

    fn codes_of(spec: &GearSpec) -> Vec<&'static str> {
        warnings(spec, &cyl_dims(spec)).iter().map(|w| w.code).collect()
    }
}
