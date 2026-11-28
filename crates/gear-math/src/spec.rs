//! Gear specification types and validation. Lengths in mm, angles in degrees.

use crate::dims::cyl_dims;
use crate::pockets::{hole_diameter, pocket_radii, spoke_span, MIN_HOLE_DIAMETER};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GearType {
    Spur,
    Helical,
    Herringbone,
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
    pub hand: Hand,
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
    pub fn validate(&self) -> Result<(), SpecError> {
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
        if self.gear_type != GearType::Spur && !(0.0..=45.0).contains(&self.helix_angle_deg) {
            return err("helix_angle", "helix angle must be between 0 and 45 degrees");
        }
        if let ShiftMode::Manual(x) = self.shift {
            if !(-0.6..=1.0).contains(&x) {
                return err("profile_shift", "profile shift must be between -0.6 and 1.0");
            }
        }
        // Copies of the tooth stop closing into a profile at several metres (commands.md).
        if 2.0 * cyl_dims(self).tip_r > MAX_TIP_DIAMETER {
            return err("module", "the gear is larger than 2000 mm across");
        }
        self.validate_centre()?;
        self.validate_root_circle()?;
        if !(self.print.tooth_chamfer >= 0.0 && self.print.tooth_chamfer < 0.4 * self.module) {
            return err("tooth_chamfer", "tooth chamfer must be at least 0 and below 0.4 module");
        }
        if self.print.tooth_chamfer > 0.0 && self.gear_type != GearType::Spur {
            return err("tooth_chamfer", "a tooth chamfer is only available on spur gears");
        }
        if cyl_dims(self).tip_land <= 0.0 {
            let field = if matches!(self.shift, ShiftMode::Manual(_)) { "profile_shift" } else { "teeth" };
            return err(field, "the teeth come to a point at this tooth count and profile shift");
        }
        Ok(())
    }

    fn bore_size(&self) -> f64 {
        match self.centre.bore {
            Bore::None => 0.0,
            Bore::Round { d } | Bore::D { d, .. } => d,
            Bore::Hex { across_flats } => across_flats,
        }
    }

    /// Rules that compare the centre features with the root circle.
    /// Assumes the module, teeth and shift ranges have already been checked.
    fn validate_root_circle(&self) -> Result<(), SpecError> {
        let c = &self.centre;
        let root_r = cyl_dims(self).root_r;
        let bore_size = self.bore_size();
        if c.bore != Bore::None && bore_size + self.print.bore_oversize > 2.0 * root_r - 2.0 * self.module {
            return err("bore_diameter", "bore must leave at least 1 module of material below the root circle");
        }
        if let Some((hub_d, _)) = c.hub {
            if hub_d > 2.0 * root_r {
                return err("hub_diameter", "hub diameter must not exceed the root diameter");
            }
        }
        if let BodyStyle::Spokes { count } | BodyStyle::Holes { count } = c.body {
            if !(3..=12).contains(&count) {
                return err("body_count", "spoke or hole count must be between 3 and 12");
            }
            let inner_r = c.hub.map_or(bore_size / 2.0, |(hub_d, _)| hub_d / 2.0);
            if root_r - c.rim_thickness < inner_r + 3.0 {
                return err("rim_thickness", "rim must leave at least 3 mm between the rim and the hub or bore");
            }
            let hub_d = c.hub.map_or(0.0, |(d, _)| d);
            let (r_in, r_out) = pocket_radii(bore_size, hub_d, root_r, c.rim_thickness);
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
        if c.bore != Bore::None && !(self.bore_size() > 0.0) {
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
        let screw = match c.set_screw {
            SetScrew::None => None,
            SetScrew::M3 => Some((3.0, 2.4)),
            SetScrew::M4 => Some((4.0, 3.2)),
        };
        if let Some((screw_d, _)) = screw {
            match c.hub {
                Some((_, h)) if h >= screw_d + 3.0 => {}
                _ => return err("set_screw", "a set screw needs a hub at least screw diameter + 3 mm high"),
            }
        }
        if c.nut_trap {
            let (Some((_, nut_t)), Some((hub_d, _))) = (screw, c.hub) else {
                return err("nut_trap", "a nut trap needs a set screw and a hub");
            };
            if (hub_d - bore_size) / 2.0 < nut_t + 2.0 {
                return err("nut_trap", "hub wall must be at least nut thickness + 2 mm");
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
        }, "body_count");
        // ring 3 wide: holes 3 mm
        ok(|s| {
            s.centre.bore = Bore::Round { d: 5.0 };
            s.centre.body = BodyStyle::Holes { count: 5 };
            s.centre.rim_thickness = 9.0;
        });
        // ring 1.9 wide
        bad(|s| {
            s.centre.bore = Bore::Round { d: 5.0 };
            s.centre.body = BodyStyle::Holes { count: 5 };
            s.centre.rim_thickness = 10.1;
        }, "body_count");
    }

    #[test]
    fn spoke_pockets_must_have_a_span() {
        // module 10: spoke half-width 7.5, wider than the 7 mm inner radius of an 8 mm bore
        bad(|s| {
            s.module = 10.0;
            s.centre.bore = Bore::Round { d: 8.0 };
            s.centre.body = BodyStyle::Spokes { count: 5 };
            s.centre.rim_thickness = 3.0;
        }, "body_count");
        ok(|s| {
            s.module = 10.0;
            s.centre.bore = Bore::Round { d: 40.0 };
            s.centre.body = BodyStyle::Spokes { count: 5 };
            s.centre.rim_thickness = 3.0;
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
