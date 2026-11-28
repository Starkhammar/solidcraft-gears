//! Print warnings: specs that are valid but likely to give a weak or poor gear.

use crate::dims::CylDims;
use crate::spec::GearSpec;

#[derive(Clone, Debug, PartialEq)]
pub struct Warning {
    pub code: &'static str,
    pub message: String,
}

/// Warnings for a valid `spec` with its derived `dims`.
pub fn warnings(spec: &GearSpec, dims: &CylDims) -> Vec<Warning> {
    let mut out = Vec::new();
    let mut warn = |code, message: String| out.push(Warning { code, message });
    let z = spec.teeth as f64;
    if dims.x < spec.addendum - z * dims.alpha_t.sin().powi(2) / 2.0 - 1e-9 {
        warn("undercut", "this tooth count needs a positive profile shift to avoid undercut; try Auto".into());
    }
    if dims.tip_land < 0.4 {
        warn("thin_tip", format!("the tooth tip is only {:.2} mm wide and may print poorly", dims.tip_land));
    }
    if spec.module < 0.8 {
        warn("small_module", "a module under 0.8 is too fine for most printers".into());
    }
    if spec.face_width < 0.4 {
        warn("thin_face", "a face width under 0.4 mm is thinner than a print line".into());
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

    #[test]
    fn messages_are_not_empty() {
        let spec = GearSpec { teeth: 10, face_width: 0.3, ..GearSpec::default() };
        let d = cyl_dims(&spec);
        assert!(warnings(&spec, &d).iter().all(|w| !w.message.is_empty()));
    }
}
