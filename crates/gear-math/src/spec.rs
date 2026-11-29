//! Gear specification types and validation. Lengths in mm, angles in degrees.

use crate::centre::{bore_cut_diameter, bore_size, nut_slot, screw, screw_side_wall};
use crate::dims::cyl_dims;
use crate::pockets::{hole_diameter, pocket_radii, spoke_span, MIN_HOLE_DIAMETER, MIN_RING_WIDTH, POCKET_CLEARANCE};
use std::f64::consts::PI;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GearType {
    Spur,
    Helical,
    Herringbone,
    /// Two helical rows of opposite hand with a groove between them.
    DoubleHelical,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Hand {
    Right,
    Left,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShiftMode {
    None,
    Auto,
    Manual(f64),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Bore {
    None,
    Round { d: f64 },
    D { d: f64, flat_depth: f64 },
    Hex { across_flats: f64 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SetScrew {
    None,
    M3,
    M4,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BodyStyle {
    Solid,
    Spokes { count: u32 },
    Holes { count: u32 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Centre {
    pub bore: Bore,
    /// (width, depth)
    pub keyway: Option<(f64, f64)>,
    /// (diameter, height)
    pub hub: Option<(f64, f64)>,
    pub set_screw: SetScrew,
    pub nut_trap: bool,
    pub body: BodyStyle,
    pub rim_thickness: f64,
    /// 0 = cut through
    pub web_thickness: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Print {
    pub backlash: f64,
    pub bore_oversize: f64,
    pub tooth_chamfer: f64,
    pub root_fillet: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GearSpec {
    pub gear_type: GearType,
    pub module: f64,
    pub teeth: u32,
    pub pressure_angle_deg: f64,
    pub face_width: f64,
    pub helix_angle_deg: f64,
    /// The hand of a helical gear; of the lower half or row of a herringbone or double helical one.
    pub hand: Hand,
    /// The groove between the rows of a double helical gear, mm; 0 for every other type.
    pub groove_width: f64,
    pub shift: ShiftMode,
    pub addendum: f64,
    pub dedendum: f64,
    pub centre: Centre,
    pub print: Print,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpecError {
    pub field: &'static str,
    pub reason: String,
}

/// The largest tip diameter the plugin builds, in mm.
pub const MAX_TIP_DIAMETER: f64 = 2000.0;
/// The most turns a sweep may twist the teeth (one row counts: a herringbone's half, a double
/// helical gear's row).
pub const MAX_TWIST_TURNS: f64 = 4.0;

fn err(field: &'static str, reason: impl Into<String>) -> Result<(), SpecError> {
    Err(SpecError { field, reason: reason.into() })
}

impl Default for GearSpec {
    fn default() -> Self {
        GearSpec {
            gear_type: GearType::Spur,
            module: 2.0,
            teeth: 20,
            pressure_angle_deg: 20.0,
            face_width: 10.0,
            helix_angle_deg: 20.0,
            hand: Hand::Right,
            groove_width: 0.0,
            shift: ShiftMode::None,
            addendum: 1.0,
            dedendum: 1.25,
            centre: Centre {
                bore: Bore::None,
                keyway: None,
                hub: None,
                set_screw: SetScrew::None,
                nut_trap: false,
                body: BodyStyle::Solid,
                rim_thickness: 0.0,
                web_thickness: 0.0,
            },
            print: Print { backlash: 0.1, bore_oversize: 0.2, tooth_chamfer: 0.0, root_fillet: true },
        }
    }
}

impl GearSpec {
    /// Checks every rule, including those that need the root circle.
    // `!(x > 0.0)` and the like are meant: they also refuse NaN.
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    pub fn validate(&self) -> Result<(), SpecError> {
        self.validate_finite()?;
        if !(0.3..=20.0).contains(&self.module) {
            return err("module", "module must be between 0.3 and 20 mm");
        }
        if !(4..=400).contains(&self.teeth) {
            return err("teeth", "teeth must be between 4 and 400");
        }
        if !(14.5..=30.0).contains(&self.pressure_angle_deg) {
            return err("pressure_angle", "pressure angle must be between 14.5 and 30 degrees");
        }
        if !(self.face_width > 0.0 && self.face_width <= 500.0) {
            return err("face_width", "face width must be above 0 and at most 500 mm");
        }
        if self.gear_type == GearType::DoubleHelical {
            if !(self.groove_width >= 0.5) {
                return err("groove_width", "groove width must be at least 0.5 mm");
            }
            if !((self.face_width - self.groove_width) / 2.0 >= 1.0) {
                return err("groove_width", "each tooth row, (face width - groove width) / 2, must be at least 1 mm wide");
            }
        }
        if self.gear_type != GearType::Spur && !(0.0..=45.0).contains(&self.helix_angle_deg) {
            return err("helix_angle", "helix angle must be between 0 and 45 degrees");
        }
        if let ShiftMode::Manual(x) = self.shift {
            if !(-0.6..=1.0).contains(&x) {
                return err("profile_shift", "profile shift must be between -0.6 and 1.0");
            }
        }
        if !(self.addendum > 0.0 && self.addendum <= 1.5) {
            return err("addendum", "addendum must be above 0 and at most 1.5 module");
        }
        if !(self.dedendum >= self.addendum + 0.1 && self.dedendum <= 2.0) {
            return err("dedendum", "dedendum must be at least the addendum + 0.1 and at most 2 module");
        }
        if !(0.0..=1.0).contains(&self.print.backlash) {
            return err("backlash", "backlash must be between 0 and 1 mm");
        }
        if !(0.0..=1.0).contains(&self.print.bore_oversize) {
            return err("bore_oversize", "bore oversize must be between 0 and 1 mm");
        }
        let dims = cyl_dims(self);
        if !(dims.root_r > 0.0) {
            return err("dedendum", "the root circle would pass the centre: use a smaller dedendum or more teeth");
        }
        if !(dims.tip_r > dims.base_r) {
            return err("addendum", "the tip circle would be inside the base circle: use a larger addendum or profile shift");
        }
        // Copies of the tooth stop closing into a profile at several metres (commands.md).
        if 2.0 * dims.tip_r > MAX_TIP_DIAMETER {
            return err("module", "the gear is larger than 2000 mm across");
        }
        if dims.row_twist_rad.abs() > MAX_TWIST_TURNS * 2.0 * PI {
            return err("face_width", "the gear is too wide for this helix angle and tooth count: its teeth would turn more than 4 times");
        }
        self.validate_centre()?;
        self.validate_root_circle()?;
        if !(self.print.tooth_chamfer >= 0.0 && self.print.tooth_chamfer < 0.4 * self.module) {
            return err("tooth_chamfer", "tooth chamfer must be at least 0 and below 0.4 module");
        }
        if !(self.print.tooth_chamfer < self.face_width / 2.0) {
            return err("tooth_chamfer", "tooth chamfer must be below half the face width");
        }
        if self.print.tooth_chamfer > 0.0 && self.gear_type != GearType::Spur {
            return err("tooth_chamfer", "a tooth chamfer is only available on spur gears");
        }
        if !(dims.tip_land > 0.0) {
            let field = if matches!(self.shift, ShiftMode::Manual(_)) { "profile_shift" } else { "teeth" };
            return err(field, "the teeth come to a point at this tooth count and profile shift");
        }
        Ok(())
    }

    /// Refuses a number that is not finite, naming its field.
    fn validate_finite(&self) -> Result<(), SpecError> {
        let c = &self.centre;
        let p = &self.print;
        let mut fields = vec![
            ("module", self.module),
            ("pressure_angle", self.pressure_angle_deg),
            ("face_width", self.face_width),
            ("helix_angle", self.helix_angle_deg),
            ("addendum", self.addendum),
            ("dedendum", self.dedendum),
            ("rim_thickness", c.rim_thickness),
            ("web_thickness", c.web_thickness),
            ("backlash", p.backlash),
            ("bore_oversize", p.bore_oversize),
            ("tooth_chamfer", p.tooth_chamfer),
        ];
        if let ShiftMode::Manual(x) = self.shift {
            fields.push(("profile_shift", x));
        }
        if self.gear_type == GearType::DoubleHelical {
            fields.push(("groove_width", self.groove_width));
        }
        match c.bore {
            Bore::None => {}
            Bore::Round { d } => fields.push(("bore_diameter", d)),
            Bore::D { d, flat_depth } => fields.extend([("bore_diameter", d), ("d_flat_depth", flat_depth)]),
            Bore::Hex { across_flats } => fields.push(("bore_diameter", across_flats)),
        }
        if let Some((width, depth)) = c.keyway {
            fields.extend([("keyway_width", width), ("keyway_depth", depth)]);
        }
        if let Some((d, h)) = c.hub {
            fields.extend([("hub_diameter", d), ("hub_height", h)]);
        }
        match fields.into_iter().find(|(_, x)| !x.is_finite()) {
            Some((field, _)) => err(field, format!("{} must be a finite number", field.replace('_', " "))),
            None => Ok(()),
        }
    }

    /// The bore's size as the size rules use it (a hex counts by its corners).
    fn bore_size(&self) -> f64 {
        bore_size(&self.centre.bore, self.print.bore_oversize)
    }

    /// Rules that compare the centre features with the root circle.
    /// Assumes the module, teeth and shift ranges have already been checked.
    // `!(x >= y)` is meant: it also refuses NaN.
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    fn validate_root_circle(&self) -> Result<(), SpecError> {
        let c = &self.centre;
        let root_r = cyl_dims(self).root_r;
        let bore_size = self.bore_size();
        if c.bore != Bore::None && bore_cut_diameter(&c.bore, self.print.bore_oversize) > 2.0 * root_r - 2.0 * self.module {
            return err("bore_diameter", "bore must leave at least 1 module of material below the root circle");
        }
        if let Some((hub_d, _)) = c.hub {
            if hub_d > 2.0 * root_r {
                return err("hub_diameter", "hub diameter must not exceed the root diameter");
            }
        }
        if let (Some((_, depth)), Bore::Round { d }) = (c.keyway, &c.bore) {
            let reach = (d + self.print.bore_oversize) / 2.0 + depth;
            match c.hub {
                Some((hub_d, _)) if reach > hub_d / 2.0 - 1.0 => {
                    return err("keyway_depth", "the keyway must end at least 1 mm inside the hub");
                }
                None if reach > root_r - self.module => {
                    return err("keyway_depth", "the keyway must end at least 1 module below the root circle");
                }
                _ => {}
            }
        }
        if let BodyStyle::Spokes { count } | BodyStyle::Holes { count } = c.body {
            if !(3..=12).contains(&count) {
                return err("body_count", "spoke or hole count must be between 3 and 12");
            }
            if !(c.rim_thickness >= self.module) {
                return err("rim_thickness", "rim thickness must be at least one module");
            }
            let inner_r = c.hub.map_or(bore_size / 2.0, |(hub_d, _)| hub_d / 2.0);
            if root_r - c.rim_thickness < inner_r + POCKET_CLEARANCE {
                return err("rim_thickness", "rim must leave at least 3 mm between the rim and the hub or bore");
            }
            let hub_d = c.hub.map_or(0.0, |(d, _)| d);
            let (r_in, r_out) = pocket_radii(bore_size, hub_d, root_r, c.rim_thickness);
            if r_out - r_in < MIN_RING_WIDTH {
                return err("rim_thickness", "the spokes or holes need a ring at least 2 mm wide; use a thinner rim");
            }
            match c.body {
                BodyStyle::Holes { .. } if hole_diameter(r_in, r_out, count) < MIN_HOLE_DIAMETER => {
                    return err("body_count", "the holes would be under 2 mm across; use fewer holes or a thinner rim");
                }
                BodyStyle::Spokes { .. } if spoke_span(r_in, self.module, count) <= 0.0 => {
                    return err("body_count", "the spokes would overlap next to the hub or bore; use fewer spokes");
                }
                _ => {}
            }
        }
        Ok(())
    }

    // `!(x > 0.0)` is meant: it also refuses NaN.
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    fn validate_centre(&self) -> Result<(), SpecError> {
        let c = &self.centre;
        let given_size = match c.bore {
            Bore::None => None,
            Bore::Round { d } | Bore::D { d, .. } => Some(d),
            Bore::Hex { across_flats } => Some(across_flats),
        };
        if given_size.is_some_and(|d| !(d > 0.0)) {
            return err("bore_diameter", "bore size must be above 0");
        }
        if let Bore::D { d, flat_depth } = c.bore {
            if !(flat_depth > 0.0 && flat_depth < d / 2.0) {
                return err("d_flat_depth", "D flat depth must be above 0 and below half the bore diameter");
            }
        }
        if let Some((width, depth)) = c.keyway {
            let Bore::Round { d } = c.bore else {
                return err("keyway_width", "a keyway needs a round bore");
            };
            if !(width > 0.0 && width < d) {
                return err("keyway_width", "keyway width must be above 0 and below the bore diameter");
            }
            if !(depth > 0.0) {
                return err("keyway_depth", "keyway depth must be above 0");
            }
        }
        let bore_size = self.bore_size();
        if let Some((hub_d, hub_h)) = c.hub {
            if !(hub_d > bore_size + 2.0) {
                return err("hub_diameter", "hub diameter must exceed the bore by more than 2 mm");
            }
            if !(hub_h > 0.0) {
                return err("hub_height", "hub height must be above 0");
            }
        }
        if !matches!(c.body, BodyStyle::Solid) && !(c.web_thickness >= 0.0 && c.web_thickness < self.face_width) {
            return err("web_thickness", "web thickness must be at least 0 and below the face width");
        }
        // Screw diameter and the nut's own thickness, for the hub height and wall rules.
        let nominal = match c.set_screw {
            SetScrew::None => None,
            SetScrew::M3 => Some((3.0, 2.4)),
            SetScrew::M4 => Some((4.0, 3.2)),
        };
        if let Some((screw_d, _)) = nominal {
            match c.hub {
                Some((_, h)) if h >= screw_d + 3.0 => {}
                _ => return err("set_screw", "a set screw needs a hub at least screw diameter + 3 mm high"),
            }
        }
        if c.nut_trap {
            let (Some((_, nut_t)), Some(slot_screw), Some((hub_d, _))) = (nominal, screw(&c.set_screw), c.hub) else {
                return err("nut_trap", "a nut trap needs a set screw and a hub");
            };
            if (hub_d - bore_size) / 2.0 < nut_t + 2.0 {
                return err("nut_trap", "hub wall must be at least nut thickness + 2 mm");
            }
            let slot = nut_slot(&slot_screw, screw_side_wall(&c.bore, self.print.bore_oversize), hub_d / 2.0);
            if slot.outer_corner_radius() > hub_d / 2.0 {
                return err("nut_trap", "the nut trap would break out of the side of the hub; use a wider hub");
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bad(f: impl FnOnce(&mut GearSpec), field: &str) {
        let mut s = GearSpec::default();
        f(&mut s);
        assert_eq!(s.validate().unwrap_err().field, field);
    }

    fn ok(f: impl FnOnce(&mut GearSpec)) {
        let mut s = GearSpec::default();
        f(&mut s);
        assert_eq!(s.validate(), Ok(()));
    }

    #[test]
    fn default_is_valid() {
        assert_eq!(GearSpec::default().validate(), Ok(()));
    }

    #[test]
    fn serde_round_trip_uses_snake_case() {
        let base = GearSpec::default();
        let s = GearSpec {
            shift: ShiftMode::Manual(0.3),
            centre: Centre { bore: Bore::D { d: 5.0, flat_depth: 0.5 }, ..base.centre.clone() },
            ..base
        };
        let j = serde_json::to_string(&s).unwrap();
        assert!(j.contains("\"spur\"") && j.contains("\"manual\"") && j.contains("\"d\""));
        assert_eq!(serde_json::from_str::<GearSpec>(&j).unwrap(), s);
    }

    #[test]
    fn module_range() {
        bad(|s| s.module = 0.29, "module");
        bad(|s| s.module = 20.1, "module");
        ok(|s| s.module = 0.3);
        ok(|s| s.module = 20.0);
    }

    #[test]
    fn teeth_range() {
        bad(|s| s.teeth = 3, "teeth");
        bad(|s| s.teeth = 401, "teeth");
        ok(|s| s.teeth = 4);
    }

    #[test]
    fn tip_diameter_at_most_2000_mm() {
        let e = GearSpec { module: 20.0, teeth: 400, ..GearSpec::default() }.validate().unwrap_err();
        assert_eq!(e.field, "module");
        assert_eq!(e.reason, "the gear is larger than 2000 mm across");
        // tip diameter 20 * (90 + 2) = 1840
        ok(|s| {
            s.module = 20.0;
            s.teeth = 90;
        });
    }

    #[test]
    fn pressure_angle_range() {
        bad(|s| s.pressure_angle_deg = 14.0, "pressure_angle");
        bad(|s| s.pressure_angle_deg = 30.5, "pressure_angle");
    }

    #[test]
    fn face_width_range() {
        bad(|s| s.face_width = 0.0, "face_width");
        bad(|s| s.face_width = 500.1, "face_width");
        ok(|s| s.face_width = 500.0);
    }

    #[test]
    fn helix_angle_range_ignored_for_spur() {
        bad(|s| { s.gear_type = GearType::Helical; s.helix_angle_deg = 46.0 }, "helix_angle");
        bad(|s| { s.gear_type = GearType::Herringbone; s.helix_angle_deg = -1.0 }, "helix_angle");
        ok(|s| s.helix_angle_deg = 90.0);
    }

    #[test]
    fn manual_shift_range() {
        bad(|s| s.shift = ShiftMode::Manual(-0.7), "profile_shift");
        bad(|s| s.shift = ShiftMode::Manual(1.1), "profile_shift");
        ok(|s| s.shift = ShiftMode::Manual(1.0));
    }

    #[test]
    fn d_flat_depth_range() {
        bad(|s| s.centre.bore = Bore::D { d: 6.0, flat_depth: 0.0 }, "d_flat_depth");
        bad(|s| s.centre.bore = Bore::D { d: 6.0, flat_depth: 3.0 }, "d_flat_depth");
        ok(|s| s.centre.bore = Bore::D { d: 6.0, flat_depth: 1.0 });
    }

    #[test]
    fn keyway_rules() {
        bad(|s| s.centre.keyway = Some((2.0, 1.0)), "keyway_width");
        bad(|s| {
            s.centre.bore = Bore::Hex { across_flats: 8.0 };
            s.centre.keyway = Some((2.0, 1.0));
        }, "keyway_width");
        bad(|s| {
            s.centre.bore = Bore::Round { d: 6.0 };
            s.centre.keyway = Some((6.0, 1.0));
        }, "keyway_width");
        bad(|s| {
            s.centre.bore = Bore::Round { d: 6.0 };
            s.centre.keyway = Some((2.0, 0.0));
        }, "keyway_depth");
        ok(|s| {
            s.centre.bore = Bore::Round { d: 6.0 };
            s.centre.keyway = Some((2.0, 1.0));
        });
    }

    #[test]
    fn hub_rules() {
        bad(|s| {
            s.centre.bore = Bore::Round { d: 6.0 };
            s.centre.hub = Some((8.0, 5.0));
        }, "hub_diameter");
        bad(|s| s.centre.hub = Some((2.0, 5.0)), "hub_diameter");
        bad(|s| s.centre.hub = Some((10.0, 0.0)), "hub_height");
        ok(|s| {
            s.centre.bore = Bore::Round { d: 6.0 };
            s.centre.hub = Some((8.1, 5.0));
        });
    }

    #[test]
    fn set_screw_needs_tall_enough_hub() {
        bad(|s| s.centre.set_screw = SetScrew::M3, "set_screw");
        bad(|s| {
            s.centre.set_screw = SetScrew::M3;
            s.centre.hub = Some((12.0, 5.9));
        }, "set_screw");
        bad(|s| {
            s.centre.set_screw = SetScrew::M4;
            s.centre.hub = Some((12.0, 6.9));
        }, "set_screw");
        ok(|s| {
            s.centre.set_screw = SetScrew::M3;
            s.centre.hub = Some((12.0, 6.0));
        });
        ok(|s| {
            s.centre.set_screw = SetScrew::M4;
            s.centre.hub = Some((12.0, 7.0));
        });
    }

    #[test]
    fn nut_trap_rules() {
        bad(|s| s.centre.nut_trap = true, "nut_trap");
        bad(|s| {
            s.centre.nut_trap = true;
            s.centre.hub = Some((12.0, 10.0));
        }, "nut_trap");
        // M3: wall (12-6)/2 = 3 < 4.4
        bad(|s| {
            s.centre.bore = Bore::Round { d: 6.0 };
            s.centre.set_screw = SetScrew::M3;
            s.centre.nut_trap = true;
            s.centre.hub = Some((12.0, 10.0));
        }, "nut_trap");
        // M3: wall (15-6)/2 = 4.5 >= 4.4
        ok(|s| {
            s.centre.bore = Bore::Round { d: 6.0 };
            s.centre.set_screw = SetScrew::M3;
            s.centre.nut_trap = true;
            s.centre.hub = Some((15.0, 10.0));
        });
        // M4: wall 4.5 < 5.2
        bad(|s| {
            s.centre.bore = Bore::Round { d: 6.0 };
            s.centre.set_screw = SetScrew::M4;
            s.centre.nut_trap = true;
            s.centre.hub = Some((15.0, 10.0));
        }, "nut_trap");
    }

    #[test]
    fn tooth_chamfer_range() {
        bad(|s| s.print.tooth_chamfer = -0.1, "tooth_chamfer");
        bad(|s| s.print.tooth_chamfer = 0.8, "tooth_chamfer");
        ok(|s| s.print.tooth_chamfer = 0.79);
    }

    #[test]
    fn bore_size_must_be_positive() {
        bad(|s| s.centre.bore = Bore::Round { d: 0.0 }, "bore_diameter");
        bad(|s| s.centre.bore = Bore::D { d: -1.0, flat_depth: -0.5 }, "bore_diameter");
        bad(|s| s.centre.bore = Bore::Hex { across_flats: 0.0 }, "bore_diameter");
    }

    #[test]
    fn pointed_teeth_are_refused() {
        // 4 teeth, Auto shift: tip land -2.2 mm.
        bad(|s| { s.teeth = 4; s.shift = ShiftMode::Auto }, "teeth");
        // No shift in range points the 20-tooth default (x = 1.0 leaves 0.27 mm of tip land),
        // so use 6 teeth: x = 0.8 gives tip land -1.26 mm.
        bad(|s| { s.teeth = 6; s.shift = ShiftMode::Manual(0.8) }, "profile_shift");
        ok(|s| s.shift = ShiftMode::Manual(1.0));
        ok(|s| { s.teeth = 10; s.shift = ShiftMode::Auto });
    }

    #[test]
    fn tooth_chamfer_is_spur_only() {
        bad(|s| { s.gear_type = GearType::Helical; s.print.tooth_chamfer = 0.2 }, "tooth_chamfer");
        bad(|s| { s.gear_type = GearType::Herringbone; s.print.tooth_chamfer = 0.2 }, "tooth_chamfer");
        ok(|s| { s.gear_type = GearType::Helical; s.print.tooth_chamfer = 0.0 });
        ok(|s| s.print.tooth_chamfer = 0.2);
    }

    #[test]
    fn holes_must_be_at_least_2_mm() {
        // root_r 17.5, bore 5 (r_in 5.5); rim 12 leaves r_out 5.5: no ring at all
        bad(|s| {
            s.centre.bore = Bore::Round { d: 5.0 };
            s.centre.body = BodyStyle::Holes { count: 5 };
            s.centre.rim_thickness = 12.0;
        }, "rim_thickness");
        // ring 3 wide: holes 3 mm
        ok(|s| {
            s.centre.bore = Bore::Round { d: 5.0 };
            s.centre.body = BodyStyle::Holes { count: 5 };
            s.centre.rim_thickness = 9.0;
        });
        // ring 1.9 wide: refused by the 2 mm ring rule
        bad(|s| {
            s.centre.bore = Bore::Round { d: 5.0 };
            s.centre.body = BodyStyle::Holes { count: 5 };
            s.centre.rim_thickness = 10.1;
        }, "rim_thickness");
        // ring 8 wide but 12 holes at r_mid 9.5 leave 2 * 9.5 * sin(15 deg) - 3 = 1.92 mm each
        bad(|s| {
            s.centre.bore = Bore::Round { d: 5.0 };
            s.centre.body = BodyStyle::Holes { count: 12 };
            s.centre.rim_thickness = 4.0;
        }, "body_count");
    }

    #[test]
    fn spoke_pockets_must_have_a_span() {
        // module 10: spoke half-width 7.5, wider than the 7 mm inner radius of an 8 mm bore
        // (rim 10: a rim must be at least one module)
        bad(|s| {
            s.module = 10.0;
            s.centre.bore = Bore::Round { d: 8.0 };
            s.centre.body = BodyStyle::Spokes { count: 5 };
            s.centre.rim_thickness = 10.0;
        }, "body_count");
        ok(|s| {
            s.module = 10.0;
            s.centre.bore = Bore::Round { d: 40.0 };
            s.centre.body = BodyStyle::Spokes { count: 5 };
            s.centre.rim_thickness = 10.0;
        });
    }

    // Root-circle rules. Default gear: module 2, 20 teeth, root radius 17.5 mm.
    #[test]
    fn bore_must_leave_a_module_below_root() {
        // root diameter 35; bore + oversize must be <= 35 - 2*2 = 31
        bad(|s| s.centre.bore = Bore::Round { d: 31.0 }, "bore_diameter");
        ok(|s| s.centre.bore = Bore::Round { d: 30.0 });
    }

    #[test]
    fn hub_must_fit_root_circle() {
        bad(|s| s.centre.hub = Some((36.0, 5.0)), "hub_diameter");
        ok(|s| s.centre.hub = Some((35.0, 5.0)));
    }

    #[test]
    fn body_count_range() {
        bad(|s| { s.centre.body = BodyStyle::Spokes { count: 2 }; s.centre.rim_thickness = 3.0 }, "body_count");
        bad(|s| { s.centre.body = BodyStyle::Holes { count: 13 }; s.centre.rim_thickness = 3.0 }, "body_count");
    }

    #[test]
    fn non_finite_numbers_are_refused_naming_the_field() {
        for x in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            bad(|s| s.module = x, "module");
            bad(|s| s.pressure_angle_deg = x, "pressure_angle");
            bad(|s| s.face_width = x, "face_width");
            bad(|s| s.helix_angle_deg = x, "helix_angle");
            bad(|s| s.shift = ShiftMode::Manual(x), "profile_shift");
            bad(|s| s.addendum = x, "addendum");
            bad(|s| s.dedendum = x, "dedendum");
            bad(|s| s.centre.bore = Bore::Round { d: x }, "bore_diameter");
            bad(|s| s.centre.bore = Bore::Hex { across_flats: x }, "bore_diameter");
            bad(|s| s.centre.bore = Bore::D { d: 6.0, flat_depth: x }, "d_flat_depth");
            bad(|s| { s.centre.bore = Bore::Round { d: 6.0 }; s.centre.keyway = Some((x, 1.0)) }, "keyway_width");
            bad(|s| { s.centre.bore = Bore::Round { d: 6.0 }; s.centre.keyway = Some((2.0, x)) }, "keyway_depth");
            bad(|s| s.centre.hub = Some((x, 5.0)), "hub_diameter");
            bad(|s| s.centre.hub = Some((12.0, x)), "hub_height");
            bad(|s| { s.centre.body = BodyStyle::Holes { count: 5 }; s.centre.rim_thickness = x }, "rim_thickness");
            bad(|s| { s.centre.body = BodyStyle::Holes { count: 5 }; s.centre.rim_thickness = 3.0; s.centre.web_thickness = x }, "web_thickness");
            bad(|s| s.print.backlash = x, "backlash");
            bad(|s| s.print.bore_oversize = x, "bore_oversize");
            bad(|s| s.print.tooth_chamfer = x, "tooth_chamfer");
        }
        ok(|s| s.shift = ShiftMode::Manual(0.5));
    }

    #[test]
    fn addendum_range() {
        bad(|s| s.addendum = 0.0, "addendum");
        bad(|s| s.addendum = -2.0, "addendum");
        bad(|s| s.addendum = 1.51, "addendum");
        ok(|s| { s.addendum = 1.5; s.dedendum = 1.6 });
        ok(|s| { s.addendum = 0.01; s.dedendum = 0.11 });
    }

    #[test]
    fn dedendum_range() {
        bad(|s| s.dedendum = 12.0, "dedendum");
        bad(|s| s.dedendum = -2.0, "dedendum");
        bad(|s| s.dedendum = 2.01, "dedendum");
        // at least addendum + 0.1
        bad(|s| s.dedendum = 1.09, "dedendum");
        ok(|s| s.dedendum = 1.1);
        ok(|s| s.dedendum = 2.0);
    }

    #[test]
    fn root_circle_must_stay_outside_the_centre() {
        // 4 teeth, pitch radius 4, shift -0.6: root radius 4 - 2 * (2 - -0.6) = -1.2
        bad(|s| { s.teeth = 4; s.shift = ShiftMode::Manual(-0.6); s.dedendum = 2.0 }, "dedendum");
    }

    #[test]
    fn tip_circle_must_be_outside_the_base_circle() {
        // 4 teeth, addendum 0.1, shift -0.6: tip radius 4 - 1 = 3 < base radius 3.76
        let s = GearSpec { teeth: 4, shift: ShiftMode::Manual(-0.6), addendum: 0.1, dedendum: 0.2, ..GearSpec::default() };
        let d = cyl_dims(&s);
        assert!(d.root_r > 0.0 && d.tip_r < d.base_r, "{d:?}");
        assert_eq!(s.validate().unwrap_err().field, "addendum");
    }

    #[test]
    fn twist_of_more_than_four_turns_is_refused() {
        // module 0.3, 4 teeth, helix 45: pitch radius 0.8485, so 21.33 mm of face width turns 8 pi
        let helical = |width: f64, gear_type: GearType| GearSpec {
            gear_type,
            module: 0.3,
            teeth: 4,
            helix_angle_deg: 45.0,
            face_width: width,
            shift: ShiftMode::Auto,
            ..GearSpec::default()
        };
        let limit = 8.0 * std::f64::consts::PI * 0.6 * std::f64::consts::SQRT_2 / 45f64.to_radians().tan();
        let e = helical(limit + 0.01, GearType::Helical).validate().unwrap_err();
        assert_eq!(e.field, "face_width");
        assert!(e.reason.contains("too wide for this helix angle and tooth count"), "{}", e.reason);
        assert_eq!(helical(limit - 0.01, GearType::Helical).validate(), Ok(()));
        // a herringbone sweeps each half with half the twist
        assert_eq!(helical(2.0 * limit - 0.02, GearType::Herringbone).validate(), Ok(()));
        assert_eq!(helical(2.0 * limit + 0.02, GearType::Herringbone).validate().unwrap_err().field, "face_width");
    }

    fn double_helical(f: impl FnOnce(&mut GearSpec)) -> GearSpec {
        let mut s = GearSpec { gear_type: GearType::DoubleHelical, groove_width: 3.0, ..GearSpec::default() };
        f(&mut s);
        s
    }

    #[test]
    fn default_double_helical_is_valid() {
        assert_eq!(double_helical(|_| {}).validate(), Ok(()));
    }

    #[test]
    fn groove_width_at_least_half_a_millimetre() {
        let field = |f: fn(&mut GearSpec)| double_helical(f).validate().map_err(|e| e.field);
        assert_eq!(field(|s| s.groove_width = 0.49), Err("groove_width"));
        assert_eq!(field(|s| s.groove_width = 0.0), Err("groove_width"));
        assert_eq!(field(|s| s.groove_width = -1.0), Err("groove_width"));
        assert_eq!(field(|s| s.groove_width = 0.5), Ok(()));
        for x in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let e = double_helical(|s| s.groove_width = x).validate().unwrap_err();
            assert_eq!((e.field, e.reason.as_str()), ("groove_width", "groove width must be a finite number"));
        }
    }

    #[test]
    fn each_row_at_least_one_millimetre() {
        // face width 10: a groove of 8 leaves rows of 1 mm, 8.01 leaves 0.995
        let field = |groove: f64, face: f64| double_helical(|s| { s.groove_width = groove; s.face_width = face }).validate().map_err(|e| e.field);
        assert_eq!(field(8.0, 10.0), Ok(()));
        assert_eq!(field(8.01, 10.0), Err("groove_width"));
        // the default groove of 3 needs a face width of 5
        assert_eq!(field(3.0, 5.0), Ok(()));
        assert_eq!(field(3.0, 4.99), Err("groove_width"));
        let e = double_helical(|s| s.groove_width = 9.0).validate().unwrap_err();
        assert!(e.reason.contains("1 mm"), "{}", e.reason);
    }

    #[test]
    fn groove_width_only_counts_for_double_helical() {
        for gear_type in [GearType::Spur, GearType::Helical, GearType::Herringbone] {
            for groove in [f64::NAN, 0.0, 9.5] {
                let s = GearSpec { gear_type: gear_type.clone(), groove_width: groove, ..GearSpec::default() };
                assert_eq!(s.validate(), Ok(()), "{gear_type:?} {groove}");
            }
        }
    }

    #[test]
    fn double_helical_shares_the_herringbone_rules() {
        assert_eq!(double_helical(|s| s.helix_angle_deg = 46.0).validate().unwrap_err().field, "helix_angle");
        assert_eq!(double_helical(|s| s.helix_angle_deg = -1.0).validate().unwrap_err().field, "helix_angle");
        assert_eq!(double_helical(|s| s.helix_angle_deg = 45.0).validate(), Ok(()));
        let e = double_helical(|s| s.print.tooth_chamfer = 0.2).validate().unwrap_err();
        assert_eq!((e.field, e.reason.as_str()), ("tooth_chamfer", "a tooth chamfer is only available on spur gears"));
    }

    #[test]
    fn double_helical_twist_limit_counts_one_row() {
        // as in twist_of_more_than_four_turns_is_refused: one row may be `limit` wide
        let limit = 8.0 * std::f64::consts::PI * 0.6 * std::f64::consts::SQRT_2 / 45f64.to_radians().tan();
        let gear = |width: f64| GearSpec {
            gear_type: GearType::DoubleHelical,
            groove_width: 3.0,
            module: 0.3,
            teeth: 4,
            helix_angle_deg: 45.0,
            face_width: width,
            shift: ShiftMode::Auto,
            ..GearSpec::default()
        };
        assert_eq!(gear(2.0 * limit + 3.0 - 0.02).validate(), Ok(()));
        let e = gear(2.0 * limit + 3.0 + 0.02).validate().unwrap_err();
        assert_eq!(e.field, "face_width");
        assert!(e.reason.contains("more than 4 times"), "{}", e.reason);
    }

    #[test]
    fn keyway_depth_must_stay_inside_hub_or_below_root() {
        // no hub: (6 + 0.2) / 2 + depth <= root_r - module = 15.5, so depth <= 12.4
        let keyed = |depth: f64, hub: Option<(f64, f64)>| GearSpec {
            centre: Centre { bore: Bore::Round { d: 6.0 }, keyway: Some((2.0, depth)), hub, ..GearSpec::default().centre },
            ..GearSpec::default()
        };
        assert_eq!(keyed(12.3, None).validate(), Ok(()));
        assert_eq!(keyed(12.5, None).validate().unwrap_err().field, "keyway_depth");
        // hub 12: 3.1 + depth <= 6 - 1, so depth <= 1.9
        assert_eq!(keyed(1.8, Some((12.0, 6.0))).validate(), Ok(()));
        assert_eq!(keyed(2.0, Some((12.0, 6.0))).validate().unwrap_err().field, "keyway_depth");
    }

    #[test]
    fn hex_bore_rules_use_the_corner_radius() {
        // across flats 26 + 0.2 oversize: corner diameter 30.25 <= 31; across flats 27: 31.41 > 31
        ok(|s| s.centre.bore = Bore::Hex { across_flats: 26.0 });
        bad(|s| s.centre.bore = Bore::Hex { across_flats: 27.0 }, "bore_diameter");
        // hub must exceed the corner diameter (8.2 / sqrt 3 * 2 = 9.47) by 2 mm
        bad(|s| { s.centre.bore = Bore::Hex { across_flats: 8.0 }; s.centre.hub = Some((11.4, 5.0)) }, "hub_diameter");
        ok(|s| { s.centre.bore = Bore::Hex { across_flats: 8.0 }; s.centre.hub = Some((11.5, 5.0)) });
        // nut trap wall: (hub - 9.47) / 2 >= 4.4 needs a hub of 18.27
        let trap = |hub_d: f64| GearSpec {
            centre: Centre {
                bore: Bore::Hex { across_flats: 8.0 },
                hub: Some((hub_d, 10.0)),
                set_screw: SetScrew::M3,
                nut_trap: true,
                ..GearSpec::default().centre
            },
            ..GearSpec::default()
        };
        assert_eq!(trap(18.2).validate().unwrap_err().field, "nut_trap");
        assert_eq!(trap(18.3).validate(), Ok(()));
        // pockets: the ring starts 3 mm outside the corner radius (4.73), at 7.73;
        // root_r 17.5 - rim 7.7 = 9.8 leaves 2.07 for holes, rim 7.8 leaves 1.97
        let holes = |rim: f64| GearSpec {
            centre: Centre {
                bore: Bore::Hex { across_flats: 8.0 },
                body: BodyStyle::Holes { count: 3 },
                rim_thickness: rim,
                ..GearSpec::default().centre
            },
            ..GearSpec::default()
        };
        assert_eq!(holes(7.7).validate(), Ok(()));
        assert_eq!(holes(7.8).validate().unwrap_err().field, "rim_thickness");
    }

    #[test]
    fn rim_at_least_one_module() {
        let style = |body: BodyStyle, rim: f64| GearSpec {
            centre: Centre { bore: Bore::Round { d: 5.0 }, body, rim_thickness: rim, ..GearSpec::default().centre },
            ..GearSpec::default()
        };
        for body in [BodyStyle::Spokes { count: 5 }, BodyStyle::Holes { count: 5 }] {
            assert_eq!(style(body.clone(), 1.99).validate().unwrap_err().field, "rim_thickness", "{body:?}");
            assert_eq!(style(body, 2.0).validate(), Ok(()));
        }
    }

    #[test]
    fn spoke_ring_at_least_2_mm_wide() {
        // root_r 17.5, bore 5: r_in 5.5; rim 10 leaves a 2 mm ring, 10.1 leaves 1.9
        let spokes = |rim: f64| GearSpec {
            centre: Centre {
                bore: Bore::Round { d: 5.0 },
                body: BodyStyle::Spokes { count: 3 },
                rim_thickness: rim,
                ..GearSpec::default().centre
            },
            ..GearSpec::default()
        };
        assert_eq!(spokes(10.0).validate(), Ok(()));
        assert_eq!(spokes(10.1).validate().unwrap_err().field, "rim_thickness");
    }

    #[test]
    fn web_thickness_below_face_width() {
        let web = |w: f64| GearSpec {
            centre: Centre {
                bore: Bore::Round { d: 5.0 },
                body: BodyStyle::Holes { count: 5 },
                rim_thickness: 3.0,
                web_thickness: w,
                ..GearSpec::default().centre
            },
            ..GearSpec::default()
        };
        assert_eq!(web(0.0).validate(), Ok(()));
        assert_eq!(web(9.9).validate(), Ok(()));
        assert_eq!(web(10.0).validate().unwrap_err().field, "web_thickness");
        assert_eq!(web(-0.1).validate().unwrap_err().field, "web_thickness");
    }

    #[test]
    fn backlash_and_oversize_ranges() {
        bad(|s| s.print.backlash = -0.1, "backlash");
        // a backlash that would also point the teeth is reported as backlash, not teeth
        bad(|s| s.print.backlash = 5.0, "backlash");
        bad(|s| s.print.bore_oversize = -0.1, "bore_oversize");
        bad(|s| s.print.bore_oversize = 1.1, "bore_oversize");
        ok(|s| { s.print.backlash = 1.0; s.print.bore_oversize = 1.0 });
        ok(|s| { s.print.backlash = 0.0; s.print.bore_oversize = 0.0 });
    }

    #[test]
    fn tooth_chamfer_below_half_the_face_width() {
        // 0.4 module would allow 0.79; a 1.5 mm face allows less than 0.75
        bad(|s| { s.face_width = 1.5; s.print.tooth_chamfer = 0.75 }, "tooth_chamfer");
        ok(|s| { s.face_width = 1.5; s.print.tooth_chamfer = 0.74 });
    }

    #[test]
    fn nut_trap_slot_must_stay_inside_the_hub() {
        // M4, no bore, hub 10.4: the wall (5.2) passes the nut thickness rule (3.2 + 2), but the
        // slot (centred at 2.6, outer face 4.3, half width 3.6) has its outer corners at 5.61
        let trap = |hub_d: f64| GearSpec {
            centre: Centre { hub: Some((hub_d, 10.0)), set_screw: SetScrew::M4, nut_trap: true, ..GearSpec::default().centre },
            ..GearSpec::default()
        };
        let e = trap(10.4).validate().unwrap_err();
        assert_eq!(e.field, "nut_trap");
        assert!(e.reason.contains("hub"), "{}", e.reason);
        // outer corner hypot(hub_r / 2 + 1.7, 3.6) <= hub_r from hub_r 5.868 (hub 11.736)
        assert_eq!(trap(11.7).validate().unwrap_err().field, "nut_trap");
        assert_eq!(trap(11.8).validate(), Ok(()));
    }

    #[test]
    fn rim_must_leave_room_for_hub() {
        // root_r 17.5, hub radius 4: root_r - rim must be at least 4 + 3 = 7 -> rim <= 10.5
        bad(|s| {
            s.centre.hub = Some((8.0, 5.0));
            s.centre.body = BodyStyle::Spokes { count: 5 };
            s.centre.rim_thickness = 11.0;
        }, "rim_thickness");
        ok(|s| {
            s.centre.hub = Some((8.0, 5.0));
            s.centre.body = BodyStyle::Spokes { count: 5 };
            s.centre.rim_thickness = 3.0;
        });
    }
}
