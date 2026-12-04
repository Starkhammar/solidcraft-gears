//! The range of each number field of the dialogs, said one way everywhere: a refusal of a value
//! outside it reads "<Title> <value> is too large: use <range>." (or too small, too few, too
//! many), naming the field as the dialog shows it, what was entered and the whole range, and the
//! dialogs' descriptions show the same range before anything is typed.
//!
//! The bounds are the constants of [`crate::limits`]; the ranges here only say which constant
//! bounds which field, whether the bound itself is allowed, and in what unit. Bounds that depend
//! on other values (a bore against the root circle, a worm's pitch diameter against its module)
//! are worked out where the rule is applied and put into a [`Range`] there.

use crate::limits::*;
use crate::spec::SpecError;

/// How a field's value is counted and shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Unit {
    /// Millimetres: "50 mm".
    Mm,
    /// Degrees: "40°".
    Degrees,
    /// Modules: "2 modules", "1 module".
    Modules,
    /// A count: "Teeth 2 is too few".
    Count,
    /// A plain number (a ratio, a share).
    Plain,
}

/// One end of a range: none, the value itself allowed, or only values beyond it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum End {
    Open,
    Incl(f64),
    Excl(f64),
}

/// A field's allowed values, from `low` to `high`, in `unit`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Range {
    pub low: End,
    pub high: End,
    pub unit: Unit,
}

/// A number as a refusal shows it: as given, without trailing zeros (`20`, `0.3`, `-0.6`).
pub fn number(x: f64) -> String {
    if x.is_finite() && x.abs() < 1e9 {
        let s = format!("{x}");
        if s == "-0" {
            "0".into()
        } else {
            s
        }
    } else {
        format!("{x:e}")
    }
}

/// A computed bound, to 0.01, rounded towards the inside of the range so that the value quoted
/// is accepted: `up` rounds a lower bound up, otherwise down.
pub fn bound(x: f64, up: bool) -> f64 {
    let scaled = x * 100.0;
    // a bound a hair off a hundredth (from the arithmetic) is that hundredth
    let near = scaled.round();
    let r = if (scaled - near).abs() < 1e-6 {
        near
    } else if up {
        scaled.ceil()
    } else {
        scaled.floor()
    };
    r / 100.0
}

impl Unit {
    /// The unit after `x`: " mm", "°", " module(s)", or nothing.
    fn after(self, x: f64) -> &'static str {
        match self {
            Unit::Mm => " mm",
            Unit::Degrees => "°",
            Unit::Modules if x == 1.0 => " module",
            Unit::Modules => " modules",
            Unit::Count | Unit::Plain => "",
        }
    }
}

impl Range {
    pub const fn new(low: End, high: End, unit: Unit) -> Self {
        Range { low, high, unit }
    }

    /// From `low` to `high`, both allowed.
    pub const fn closed(low: f64, high: f64, unit: Unit) -> Self {
        Range { low: End::Incl(low), high: End::Incl(high), unit }
    }

    /// Whether `x` lies in the range (never for NaN).
    pub fn contains(&self, x: f64) -> bool {
        let low = match self.low {
            End::Open => !x.is_nan(),
            End::Incl(a) => x >= a,
            End::Excl(a) => x > a,
        };
        let high = match self.high {
            End::Open => !x.is_nan(),
            End::Incl(b) => x <= b,
            End::Excl(b) => x < b,
        };
        low && high
    }

    /// Whether `x` lies below the range (else, outside it, above).
    fn below(&self, x: f64) -> bool {
        match self.low {
            End::Open => false,
            End::Incl(a) => x < a,
            End::Excl(a) => x <= a,
        }
    }

    /// The value with its unit, as a refusal quotes what was entered: "50 mm", "40°", "2".
    pub fn value(&self, x: f64) -> String {
        format!("{}{}", number(x), self.unit.after(x))
    }

    /// The range in words, with its unit: "0.3 to 20 mm", "more than 0 and at most 500 mm",
    /// "at least 0.5 mm", "4 to 400".
    pub fn text(&self) -> String {
        let n = number;
        let (body, last) = match (self.low, self.high) {
            (End::Incl(a), End::Incl(b)) => (format!("{} to {}", n(a), n(b)), b),
            (End::Excl(a), End::Incl(b)) => (format!("more than {} and at most {}", n(a), n(b)), b),
            (End::Incl(a), End::Excl(b)) => (format!("at least {} and less than {}", n(a), n(b)), b),
            (End::Excl(a), End::Excl(b)) => (format!("more than {} and less than {}", n(a), n(b)), b),
            (End::Incl(a), End::Open) => (format!("at least {}", n(a)), a),
            (End::Excl(a), End::Open) => (format!("more than {}", n(a)), a),
            (End::Open, End::Incl(b)) => (format!("at most {}", n(b)), b),
            (End::Open, End::Excl(b)) => (format!("less than {}", n(b)), b),
            (End::Open, End::Open) => return "any number".into(),
        };
        format!("{body}{}", self.unit.after(last))
    }

    /// The refusal of `x`, outside this range, on `field`: "<Title> <x> is too large<whose>: use
    /// <range><note>." `whose` names what the range is for when it depends on the type (" for a
    /// ring gear"); `note` adds to the range (" (a ring gear 10 to 400, a rack 4 to 200)").
    pub fn refusal(&self, field: &'static str, x: f64, whose: &str, note: &str) -> SpecError {
        let too = match (self.unit, self.below(x)) {
            (Unit::Count, true) => "too few",
            (Unit::Count, false) => "too many",
            (_, true) => "too small",
            (_, false) => "too large",
        };
        let reason = format!("{} {} is {too}{whose}: use {}{note}.", title(field), self.value(x), self.text());
        SpecError { field, reason }
    }

    /// Ok when `x` lies in the range, else [`Range::refusal`].
    pub fn check(&self, field: &'static str, x: f64, whose: &str, note: &str) -> Result<(), SpecError> {
        if self.contains(x) {
            Ok(())
        } else {
            Err(self.refusal(field, x, whose, note))
        }
    }
}

/// The refusal of a count that is not a whole number: "Teeth must be a whole number, not 20.5."
pub fn not_whole(field: &'static str, x: f64) -> SpecError {
    SpecError { field, reason: format!("{} must be a whole number, not {}.", title(field), number(x)) }
}

/// The title the dialogs show for each field (Create Gear, which Edit Gear opens, and Mate
/// Gear give a field the same title: `gears-plugin`'s manifest tests hold the two to this).
/// A key no dialog shows (`gear_id`) is its own name.
pub fn title(field: &str) -> &str {
    match field {
        "addendum" => "Addendum",
        "angle" => "Angle",
        "axis" => "Axis",
        "backlash" => "Backlash",
        "body_count" => "Spokes or holes",
        "body_style" => "Body",
        "bore_diameter" => "Bore size",
        "bore_oversize" => "Bore oversize",
        "bore_type" => "Bore",
        "d_flat_depth" => "D flat depth",
        "dedendum" => "Dedendum",
        "face_width" => "Face width",
        "form" => "Tooth form",
        "gap" => "Gap",
        "gear" => "Gear",
        "groove_width" => "Groove width",
        "hand" => "Hand",
        "helix_angle" => "Helix angle",
        "hub" => "Hub",
        "hub_diameter" => "Hub diameter",
        "hub_height" => "Hub height",
        "keyway" => "Keyway",
        "keyway_depth" => "Keyway depth",
        "keyway_width" => "Keyway width",
        "module" => "Module",
        "nut_trap" => "Nut trap",
        "own_face_width" => "Own face width",
        "pos_x" => "Position X",
        "pos_y" => "Position Y",
        "pos_z" => "Position Z",
        "pressure_angle" => "Pressure angle",
        "profile_shift" => "Shift amount",
        "profile_shift_mode" => "Profile shift",
        "rack_height" => "Height",
        "rack_offset" => "Offset along the rack",
        "ratio" => "Ratio",
        "relation" => "Relation",
        "rim_thickness" => "Rim thickness",
        "ring_rim" => "Rim thickness",
        "root_fillet" => "Root fillet",
        "set_screw" => "Set screw",
        "side" => "Side",
        "size_by" => "Size by",
        "starts" => "Starts",
        "teeth" => "Teeth",
        "thread_share" => "Thread share",
        "tooth_chamfer" => "Tooth chamfer",
        "topic" => "Topic",
        "type" => "Type",
        "web_thickness" => "Web thickness",
        "wheel_kind" => "Wheel",
        "worm_diameter" => "Pitch diameter",
        "worm_length" => "Length",
        other => other,
    }
}

use End::{Excl, Incl, Open};
use Unit::{Count, Degrees, Mm, Modules, Plain};

// The ranges that depend on nothing else (some fields have a second bound worked out from other
// values where the rule is applied).

pub const MODULE: Range = Range::closed(MODULE_MIN, MODULE_MAX, Mm);
/// A worm's (and so its wheel's) axial module.
pub const WORM_MODULE: Range = Range::closed(WORM_MODULE_MIN, WORM_MODULE_MAX, Mm);
/// Teeth of a spur, helical, herringbone or double helical gear.
pub const TEETH: Range = Range::closed(TEETH_MIN as f64, TEETH_MAX as f64, Count);
pub const RING_TEETH: Range = Range::closed(RING_TEETH_MIN as f64, RING_TEETH_MAX as f64, Count);
pub const RACK_TEETH: Range = Range::closed(RACK_TEETH_MIN as f64, RACK_TEETH_MAX as f64, Count);
pub const PRESSURE_ANGLE: Range = Range::closed(PRESSURE_ANGLE_MIN, PRESSURE_ANGLE_MAX, Degrees);
pub const HELIX_ANGLE: Range = Range::closed(0.0, HELIX_ANGLE_MAX, Degrees);
pub const FACE_WIDTH: Range = Range::new(Excl(0.0), Incl(FACE_WIDTH_MAX), Mm);
pub const PROFILE_SHIFT: Range = Range::closed(SHIFT_MIN, SHIFT_MAX, Modules);
pub const ADDENDUM: Range = Range::new(Excl(0.0), Incl(ADDENDUM_MAX), Modules);
pub const BACKLASH: Range = Range::closed(0.0, BACKLASH_MAX, Mm);
pub const BORE_OVERSIZE: Range = Range::closed(0.0, BORE_OVERSIZE_MAX, Mm);
pub const BODY_COUNT: Range = Range::closed(BODY_COUNT_MIN as f64, BODY_COUNT_MAX as f64, Count);
pub const STARTS: Range = Range::closed(WORM_STARTS_MIN as f64, WORM_STARTS_MAX as f64, Count);
pub const THREAD_SHARE: Range = Range::closed(THREAD_SHARE_MIN, THREAD_SHARE_MAX, Plain);
/// A bore's size, a hub's height, a keyway's depth: above 0 (their other bound, if any, depends
/// on the gear).
pub const ABOVE_ZERO: Range = Range::new(Excl(0.0), Open, Mm);
/// Mate Gear's gap on a shaft.
pub const GAP: Range = Range::new(Incl(0.0), Open, Mm);
/// Mate Gear's ratio (the tooth count it gives has its own range).
pub const RATIO: Range = Range::new(Excl(0.0), Open, Plain);

/// What Teeth's refusal for a wheel adds: the other types' ranges.
pub fn other_teeth() -> String {
    format!(" (a ring gear {}, a rack {})", RING_TEETH.text(), RACK_TEETH.text())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_read_as_one_pattern() {
        assert_eq!(MODULE.refusal("module", 50.0, "", "").reason, "Module 50 mm is too large: use 0.3 to 20 mm.");
        assert_eq!(
            TEETH.refusal("teeth", 2.0, "", &other_teeth()).reason,
            "Teeth 2 is too few: use 4 to 400 (a ring gear 10 to 400, a rack 4 to 200)."
        );
        assert_eq!(PRESSURE_ANGLE.refusal("pressure_angle", 40.0, "", "").reason, "Pressure angle 40° is too large: use 14.5 to 30°.");
        assert_eq!(FACE_WIDTH.refusal("face_width", 0.0, "", "").reason, "Face width 0 mm is too small: use more than 0 and at most 500 mm.");
        assert_eq!(ADDENDUM.refusal("addendum", 2.0, "", "").reason, "Addendum 2 modules is too large: use more than 0 and at most 1.5 modules.");
        assert_eq!(PROFILE_SHIFT.refusal("profile_shift", -1.0, "", "").reason, "Shift amount -1 modules is too small: use -0.6 to 1 module.");
        assert_eq!(RACK_TEETH.refusal("teeth", 300.0, " for a rack", "").reason, "Teeth 300 is too many for a rack: use 4 to 200.");
        assert_eq!(GAP.refusal("gap", -1.0, "", "").reason, "Gap -1 mm is too small: use at least 0 mm.");
        assert_eq!(RATIO.text(), "more than 0");
        assert_eq!(not_whole("teeth", 20.5).reason, "Teeth must be a whole number, not 20.5.");
        assert_eq!(number(-0.0), "0");
        assert_eq!(number(1e12), "1e12");
    }

    #[test]
    fn ends_are_held_exactly() {
        assert!(FACE_WIDTH.contains(FACE_WIDTH_MAX) && !FACE_WIDTH.contains(0.0) && !FACE_WIDTH.contains(f64::NAN));
        assert!(GAP.contains(0.0) && !GAP.contains(-1e-9));
        assert!(Range::new(Incl(0.0), Excl(1.0), Mm).contains(0.0) && !Range::new(Incl(0.0), Excl(1.0), Mm).contains(1.0));
        assert_eq!(bound(11.987, false), 11.98);
        assert_eq!(bound(11.981, true), 11.99);
        assert_eq!(bound(12.000000001, true), 12.0);
    }
}
