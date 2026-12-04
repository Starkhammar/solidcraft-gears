//! Gear specification types and validation. Lengths in mm, angles in degrees.

use crate::centre::{bore_cut_diameter, bore_size, nut_slot, screw, screw_side_wall};
use crate::dims::{cyl_dims, ring_outer_radius, ring_virtual};
use crate::limits::*;
use crate::rack::{rack_length, rack_pitch};
use crate::ranges::{self, bound, End, Range, Unit};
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
    /// An internal gear: teeth on the inside of a rim.
    Ring,
    /// A straight bar of teeth: a gear of infinite radius.
    Rack,
    /// A worm: a ZA thread (straight flanks in the axial section) on a cylinder. Its `teeth` are
    /// its starts, `module` its axial module, `face_width` its length, `worm_diameter` its pitch
    /// diameter, `helix_angle_deg` its lead angle (derived, `worm::lead_angle`).
    Worm,
    /// The wheel a worm turns. Its `module` is its worm's axial module (its own transverse
    /// module); `worm_diameter`, `worm_starts` and `thread_share` are its worm's; `helix_angle_deg`
    /// is the worm's lead angle (derived).
    WormWheel,
}

/// How a worm wheel's teeth are made.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WheelKind {
    /// Teeth calculated from the worm's thread (the throated wheel), touching it along lines.
    #[default]
    Strong,
    /// A standard helical wheel at the worm's lead angle, touching it at points.
    Plain,
}

/// The tooth form of a ring gear or a rack.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Form {
    Straight,
    Helical,
    /// Rings only.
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
    /// The hand of a helical gear; of the lower half or row of a herringbone or double helical one.
    pub hand: Hand,
    /// The groove between the rows of a double helical gear, mm; 0 for every other type.
    pub groove_width: f64,
    pub shift: ShiftMode,
    pub addendum: f64,
    pub dedendum: f64,
    pub centre: Centre,
    pub print: Print,
    /// The tooth form of a ring gear or a rack; `Straight` for every other type.
    pub form: Form,
    /// The rim outside a ring gear's tooth roots, mm; 0 for every other type.
    pub ring_rim: f64,
    /// A rack's whole height from its tooth tips to its back, mm; 0 for every other type.
    pub rack_height: f64,
    /// A worm's pitch diameter, or a worm wheel's worm's, mm; 0 for every other type.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub worm_diameter: f64,
    /// The share of the axial pitch a worm's thread takes at its pitch line (a worm wheel's: its
    /// worm's); 0 for every other type.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub thread_share: f64,
    /// A worm's starts, or a worm wheel's worm's; 0 for every other type.
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub worm_starts: u32,
    /// How a worm wheel's teeth are made; `Strong` (unused) for every other type.
    #[serde(default, skip_serializing_if = "is_strong")]
    pub wheel_kind: WheelKind,
}

// The worm fields are written only when they are set, so a gear of another type serialises as
// it did before worms existed.
fn is_zero(x: &f64) -> bool {
    *x == 0.0
}

fn is_zero_u32(x: &u32) -> bool {
    *x == 0
}

fn is_strong(k: &WheelKind) -> bool {
    *k == WheelKind::Strong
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

/// Rules that compare a computed length with a limit accept it this close past the limit, so a
/// value given at the limit is not refused for rounding.
const ROUNDING: f64 = 1e-9;

fn err(field: &'static str, reason: impl Into<String>) -> Result<(), SpecError> {
    Err(SpecError { field, reason: reason.into() })
}

/// The tooth-count range of a spur, helical, herringbone or double helical gear, a ring gear or
/// a rack (a worm's teeth are its starts, a worm wheel's range depends on its pressure angle:
/// `worm::check_wheel_teeth`).
pub fn check_teeth(gear_type: &GearType, teeth: u32) -> Result<(), SpecError> {
    let z = f64::from(teeth);
    match gear_type {
        GearType::Ring => ranges::RING_TEETH.check("teeth", z, " for a ring gear", ""),
        GearType::Rack => ranges::RACK_TEETH.check("teeth", z, " for a rack", ""),
        _ => ranges::TEETH.check("teeth", z, "", &ranges::other_teeth()),
    }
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
            form: Form::Straight,
            ring_rim: 0.0,
            rack_height: 0.0,
            worm_diameter: 0.0,
            thread_share: 0.0,
            worm_starts: 0,
            wheel_kind: WheelKind::Strong,
        }
    }
}

/// Whether a worm of `starts` starts and `backlash` (mm) can have the strong wheel, which
/// [`GearSpec::validate`] asks of every strong wheel before its width and teeth: the strong wheel
/// is made for 1-start worms (`STRONG_WHEEL_STARTS_MAX`), with at least
/// `STRONG_WHEEL_BACKLASH_MIN` of backlash. It reads no other value, so a dialog can offer the
/// strong wheel only where it passes.
// `!(x >= y)` is meant: it also refuses NaN.
#[allow(clippy::neg_cmp_op_on_partial_ord)]
pub fn strong_wheel_for(starts: u32, backlash: f64) -> Result<(), SpecError> {
    if starts > STRONG_WHEEL_STARTS_MAX {
        return err(
            "wheel_kind",
            format!(
                "the strong wheel is made for {STRONG_WHEEL_STARTS_MAX}-start worms: choose the plain wheel, or a worm of {STRONG_WHEEL_STARTS_MAX} start"
            ),
        );
    }
    if !(backlash >= STRONG_WHEEL_BACKLASH_MIN - ROUNDING) {
        let range = Range::closed(STRONG_WHEEL_BACKLASH_MIN, BACKLASH_MAX, Unit::Mm);
        let why = " (its calculated sides lean up to 0.024 mm towards the thread between the planes)";
        return Err(range.refusal("backlash", backlash, " for the strong wheel", why));
    }
    Ok(())
}

impl GearSpec {
    /// The wheel type whose teeth this gear has: a ring's or a rack's by its form (spur, helical
    /// or herringbone); every other type is its own family.
    pub fn family(&self) -> GearType {
        match (&self.gear_type, &self.form) {
            (GearType::Ring | GearType::Rack, Form::Straight) => GearType::Spur,
            (GearType::Ring | GearType::Rack, Form::Helical) => GearType::Helical,
            (GearType::Ring | GearType::Rack, Form::Herringbone) => GearType::Herringbone,
            (t, _) => t.clone(),
        }
    }

    /// The helix angle of the gear's family in radians: 0 for the spur family.
    pub fn helix_rad(&self) -> f64 {
        match self.family() {
            GearType::Spur => 0.0,
            _ => self.helix_angle_deg.to_radians(),
        }
    }

    /// Checks every rule, including those that need the root circle.
    // `!(x > 0.0)` and the like are meant: they also refuse NaN.
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    pub fn validate(&self) -> Result<(), SpecError> {
        self.validate_finite()?;
        match self.gear_type {
            GearType::Worm => return self.validate_worm(),
            GearType::WormWheel => return self.validate_worm_wheel(),
            _ => {}
        }
        ranges::MODULE.check("module", self.module, "", "")?;
        let wheel = !matches!(self.gear_type, GearType::Ring | GearType::Rack);
        if wheel {
            check_teeth(&self.gear_type, self.teeth)?;
        }
        self.validate_pressure_angle()?;
        ranges::FACE_WIDTH.check("face_width", self.face_width, "", "")?;
        if self.gear_type == GearType::DoubleHelical {
            let rows = (self.face_width - self.groove_width) / 2.0 >= ROW_WIDTH_MIN;
            if !(self.groove_width >= GROOVE_WIDTH_MIN && rows) {
                return Err(self.groove_refusal());
            }
        }
        if self.family() != GearType::Spur {
            ranges::HELIX_ANGLE.check("helix_angle", self.helix_angle_deg, "", "")?;
        }
        if let (true, ShiftMode::Manual(x)) = (wheel, &self.shift) {
            ranges::PROFILE_SHIFT.check("profile_shift", *x, "", "")?;
        }
        self.validate_heights_and_print()?;
        match self.gear_type {
            GearType::Ring => return self.validate_ring(),
            GearType::Rack => return self.validate_rack(),
            GearType::Spur | GearType::Helical | GearType::Herringbone | GearType::DoubleHelical => {}
            GearType::Worm | GearType::WormWheel => unreachable!("validated above"),
        }
        let dims = cyl_dims(self);
        // A root circle of less than this radius does not build (commands.md, M1 of Task 8 fix round 2).
        if !(dims.root_r >= crate::outline::MIN_SPLINE_CHORD) {
            return err("dedendum", "the root circle would pass the centre: use a smaller dedendum or more teeth");
        }
        // The flank runs from the base circle (or the root circle above it) to the tip circle:
        // SolidCraft cannot fit a spline shorter than `MIN_SPLINE_CHORD`.
        if !(dims.tip_r > dims.base_r) {
            return err("addendum", "the tip circle would be inside the base circle: use a larger addendum or profile shift");
        }
        if !(dims.tip_r - dims.base_r.max(dims.root_r) >= crate::outline::MIN_SPLINE_CHORD) {
            // The flank starts on the root circle when it lies outside the base circle (never
            // reached through `validate`: the tip is then a whole tooth depth outside it).
            let start = if dims.root_r > dims.base_r { "root circle" } else { "base circle" };
            return err(
                "addendum",
                format!("the tooth flank between the {start} and the tip circle would be under 0.001 mm, too short to draw: use a larger addendum or profile shift"),
            );
        }
        // Copies of the tooth stop closing into a profile at several metres (commands.md).
        if 2.0 * dims.tip_r > MAX_TIP_DIAMETER {
            return err(
                "module",
                format!(
                    "the gear would be {} mm across, more than {MAX_TIP_DIAMETER} mm: use a smaller module or fewer teeth",
                    ranges::number(bound(2.0 * dims.tip_r, true))
                ),
            );
        }
        if dims.row_twist_rad.abs() > MAX_TWIST_TURNS * 2.0 * PI {
            return Err(self.twist_refusal(dims.row_twist_rad));
        }
        self.validate_centre()?;
        self.validate_root_circle()?;
        let chamfer = self.print.tooth_chamfer;
        if !(chamfer >= 0.0 && chamfer < CHAMFER_PER_MODULE * self.module && chamfer < self.face_width / 2.0) {
            let (most, why) = if CHAMFER_PER_MODULE * self.module <= self.face_width / 2.0 {
                (CHAMFER_PER_MODULE * self.module, format!("{CHAMFER_PER_MODULE} module"))
            } else {
                (self.face_width / 2.0, "half the face width".to_string())
            };
            let range = Range::new(End::Incl(0.0), End::Excl(bound(most, false)), Unit::Mm);
            return Err(range.refusal("tooth_chamfer", chamfer, "", &format!(" ({why})")));
        }
        if self.print.tooth_chamfer > 0.0 && self.gear_type != GearType::Spur {
            return err("tooth_chamfer", "a tooth chamfer is only available on spur gears");
        }
        if !(dims.tip_land > 0.0) {
            let field = if matches!(self.shift, ShiftMode::Manual(_)) { "profile_shift" } else { "teeth" };
            return err(field, "the teeth come to a point at this tooth count and profile shift");
        }
        // The flanks start at the root circle, or radially below the base circle; a tooth as wide
        // as the angular pitch there leaves no space to reach the root circle in.
        let start = dims.root_r.max(dims.base_r);
        let roll = ((start / dims.base_r).powi(2) - 1.0).max(0.0).sqrt();
        let half_tooth = dims.base_half_angle - (roll - roll.atan());
        let closing = "the tooth spaces close above the root circle at this tooth count and pressure angle: use a smaller dedendum";
        if !(half_tooth < PI / self.teeth as f64) {
            return err("dedendum", closing);
        }
        // Just inside those two boundaries the tip arc or the root arc shrinks to a length
        // SolidCraft cannot build (`outline::arc_drawable`).
        let segs = crate::outline::tooth_segments(&dims, self.teeth, self.print.root_fillet);
        match crate::outline::short_arc(&dims, &segs) {
            Some(crate::outline::ShortArc::Tip) => {
                let field = if matches!(self.shift, ShiftMode::Manual(_)) { "profile_shift" } else { "teeth" };
                err(field, "the teeth come to a point at this tooth count and profile shift")
            }
            Some(crate::outline::ShortArc::Root) => err("dedendum", closing),
            None => Ok(()),
        }
    }

    // `!(x >= y)` and the like are meant: they also refuse NaN.
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    fn validate_pressure_angle(&self) -> Result<(), SpecError> {
        ranges::PRESSURE_ANGLE.check("pressure_angle", self.pressure_angle_deg, "", "")
    }

    /// The addendum, dedendum, backlash and bore oversize ranges, shared by every type.
    // `!(x > 0.0)` and the like are meant: they also refuse NaN.
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    fn validate_heights_and_print(&self) -> Result<(), SpecError> {
        ranges::ADDENDUM.check("addendum", self.addendum, "", "")?;
        if !(self.dedendum >= self.addendum + DEDENDUM_OVER_ADDENDUM && self.dedendum <= DEDENDUM_MAX) {
            let least = bound(self.addendum + DEDENDUM_OVER_ADDENDUM, true);
            let range = Range::closed(least, DEDENDUM_MAX, Unit::Modules);
            return Err(range.refusal("dedendum", self.dedendum, "", &format!(" (at least the addendum + {DEDENDUM_OVER_ADDENDUM})")));
        }
        ranges::BACKLASH.check("backlash", self.print.backlash, "", "")?;
        ranges::BORE_OVERSIZE.check("bore_oversize", self.print.bore_oversize, "", "")
    }

    /// The rules of a worm's thread, on a worm or on a worm wheel (its worm's), in this order:
    /// starts, axial module, pitch diameter, lead angle, thread share; then the shared heights and
    /// print settings; then the thread's tip land and the space at its root.
    // `!(x >= y)` and the like are meant: they also refuse NaN.
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    fn validate_thread(&self) -> Result<(), SpecError> {
        ranges::STARTS.check("starts", f64::from(self.worm_starts), "", "")?;
        let whose = if self.gear_type == GearType::Worm { " for a worm" } else { " for a worm wheel" };
        ranges::WORM_MODULE.check("module", self.module, whose, "")?;
        let m = self.module;
        let (least, most) = (WORM_DIAMETER_MODULES_MIN * m, WORM_DIAMETER_MODULES_MAX * m);
        if !(self.worm_diameter >= least - ROUNDING && self.worm_diameter <= most + ROUNDING) {
            let range = Range::closed(bound(least, true), bound(most, false), Unit::Mm);
            let why = format!(
                " at a module of {} ({WORM_DIAMETER_MODULES_MIN} to {WORM_DIAMETER_MODULES_MAX} modules)",
                ranges::number(m)
            );
            return Err(range.refusal("worm_diameter", self.worm_diameter, "", &why));
        }
        let gamma = crate::worm::lead_angle(m, self.worm_starts, self.worm_diameter).to_degrees();
        if gamma > LEAD_ANGLE_MAX {
            return err(
                "worm_diameter",
                format!("the thread is too steep to build (lead angle {gamma:.1}°): use a larger pitch diameter or fewer starts"),
            );
        }
        ranges::THREAD_SHARE.check("thread_share", self.thread_share, "", " (of the axial pitch)")?;
        self.validate_heights_and_print()?;
        let t = crate::worm::thread(self);
        if !(t.tip_land > 0.0) {
            return err("thread_share", "the thread comes to a point: use a larger thread share or a smaller pressure angle");
        }
        if !(t.root_space() > 0.0) {
            return err("dedendum", "the spaces between the threads close at the root: use a smaller dedendum");
        }
        Ok(())
    }

    /// The rules of a worm, after the finite check.
    // `!(x >= y)` and the like are meant: they also refuse NaN.
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    fn validate_worm(&self) -> Result<(), SpecError> {
        self.validate_pressure_angle()?;
        if self.teeth != self.worm_starts {
            return err("starts", format!("set the worm's teeth to its starts ({})", self.worm_starts));
        }
        self.validate_thread()?;
        let t = crate::worm::thread(self);
        let turns = WORM_TURNS_MAX * t.lead;
        if !(self.face_width >= t.lead - ROUNDING && self.face_width <= turns.min(FACE_WIDTH_MAX) + ROUNDING) {
            let range = Range::closed(bound(t.lead, true), bound(turns.min(FACE_WIDTH_MAX), false), Unit::Mm);
            let why = if turns < FACE_WIDTH_MAX {
                format!(" (1 to {WORM_TURNS_MAX} leads of {} mm)", crate::worm::mm(t.lead))
            } else {
                format!(" (at least one lead of {} mm)", crate::worm::mm(t.lead))
            };
            return Err(range.refusal("worm_length", self.face_width, "", &why));
        }
        if self.print.tooth_chamfer != 0.0 {
            return err("tooth_chamfer", "a tooth chamfer is only available on spur gears");
        }
        if !matches!(self.centre.body, BodyStyle::Solid) {
            return err("body_style", "a worm is built solid: it has no spokes or holes");
        }
        self.validate_centre()?;
        self.validate_core_wall(&t)?;
        self.validate_root_circle()
    }

    /// The wall between a worm's root and its bore cut must be at least `WORM_CORE_WALL_MIN`.
    fn validate_core_wall(&self, t: &crate::worm::Thread) -> Result<(), SpecError> {
        let bore = &self.centre.bore;
        let oversize = self.print.bore_oversize;
        if *bore == Bore::None {
            return Ok(());
        }
        let wall = t.rf1 - bore_cut_diameter(bore, oversize) / 2.0;
        if wall >= WORM_CORE_WALL_MIN - ROUNDING {
            return Ok(());
        }
        // the largest bore of this kind that leaves the wall, in the size it is given by
        Err(self.bore_refusal())
    }

    /// The rules of a worm wheel, after the finite check: its worm's thread, its tooth count, then
    /// the plain wheel (a helical gear) as `validate` takes it, then the wheel's own.
    // `!(x >= y)` and the like are meant: they also refuse NaN.
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    fn validate_worm_wheel(&self) -> Result<(), SpecError> {
        self.validate_pressure_angle()?;
        self.validate_thread()?;
        crate::worm::check_wheel_teeth(self)?;
        crate::worm::plain_wheel(self).validate()?;
        let t = crate::worm::thread(self);
        let widest = WHEEL_WIDTH_PER_TIP_DIAMETER * 2.0 * t.ra1;
        if !(self.face_width <= widest + ROUNDING) {
            let range = Range::new(End::Excl(0.0), End::Incl(bound(widest, false)), Unit::Mm);
            let why = format!(" ({WHEEL_WIDTH_PER_TIP_DIAMETER} times its worm's tip diameter)");
            return Err(range.refusal("face_width", self.face_width, " for this worm wheel", &why));
        }
        if self.wheel_kind == WheelKind::Strong {
            strong_wheel_for(self.worm_starts, self.print.backlash)?;
            // The thread must still cut the blank at the outermost plane.
            let widest = crate::wheel_sections::widest_strong_wheel(self);
            if !(self.face_width < widest) {
                // to 0.01 mm, below the limit, so that the width quoted is accepted
                let quoted = ((widest * 100.0).ceil() - 1.0).max(0.0) / 100.0;
                return err(
                    "face_width",
                    format!(
                        "the worm's thread does not reach the edges of a strong wheel this wide: make it at most {} mm wide",
                        crate::worm::mm(quoted)
                    ),
                );
            }
            // SolidCraft refused a 5-plane wheel of fewer teeth (commands.md, the build table)
            if crate::worm::plane_count(self.face_width) > 3 && self.teeth < WHEEL_FIVE_PLANES_TEETH_MIN {
                return err(
                    "face_width",
                    format!(
                        "a strong wheel of fewer than {WHEEL_FIVE_PLANES_TEETH_MIN} teeth may be at most {WHEEL_FIVE_PLANES_WIDTH} mm wide: \
                         make it at most {WHEEL_FIVE_PLANES_WIDTH} mm wide, or give it more teeth"
                    ),
                );
            }
            if !(crate::wheel_sections::wheel_tip_land(self) > 0.0) {
                return err(
                    "teeth",
                    "the teeth come to a point at this tooth count: use more teeth, less backlash or a smaller thread share",
                );
            }
        }
        Ok(())
    }

    /// Refuses a number that is not finite, naming its field.
    fn validate_finite(&self) -> Result<(), SpecError> {
        let c = &self.centre;
        let p = &self.print;
        let length = if self.gear_type == GearType::Worm { "worm_length" } else { "face_width" };
        let mut fields = vec![
            ("module", self.module),
            ("pressure_angle", self.pressure_angle_deg),
            (length, self.face_width),
            ("helix_angle", self.helix_angle_deg),
            ("addendum", self.addendum),
            ("dedendum", self.dedendum),
            ("rim_thickness", c.rim_thickness),
            ("web_thickness", c.web_thickness),
            ("backlash", p.backlash),
            ("bore_oversize", p.bore_oversize),
            ("tooth_chamfer", p.tooth_chamfer),
        ];
        // A ring, rack, worm or worm wheel has no shift (its dimensions ignore it), as the range
        // check in validate.
        let wheel = !matches!(self.gear_type, GearType::Ring | GearType::Rack | GearType::Worm | GearType::WormWheel);
        if let (true, ShiftMode::Manual(x)) = (wheel, &self.shift) {
            fields.push(("profile_shift", *x));
        }
        match self.gear_type {
            GearType::DoubleHelical => fields.push(("groove_width", self.groove_width)),
            GearType::Ring => fields.push(("ring_rim", self.ring_rim)),
            GearType::Rack => fields.push(("rack_height", self.rack_height)),
            GearType::Worm | GearType::WormWheel => {
                fields.extend([("worm_diameter", self.worm_diameter), ("thread_share", self.thread_share)])
            }
            GearType::Spur | GearType::Helical | GearType::Herringbone => {}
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
            Some((field, _)) => err(field, format!("{} must be a finite number", ranges::title(field))),
            None => Ok(()),
        }
    }

    /// The rules of a ring gear, after the shared ones of [`GearSpec::validate`].
    // `!(x >= y)` and the like are meant: they also refuse NaN.
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    fn validate_ring(&self) -> Result<(), SpecError> {
        check_teeth(&self.gear_type, self.teeth)?;
        let d = cyl_dims(self);
        if 2.0 * d.root_r > MAX_TIP_DIAMETER {
            return err(
                "module",
                format!(
                    "the ring would be {} mm across its tooth roots, more than {MAX_TIP_DIAMETER} mm: use a smaller module or fewer teeth",
                    ranges::number(bound(2.0 * d.root_r, true))
                ),
            );
        }
        // the thickest rim: the ring's outside at most MAX_TIP_DIAMETER across
        let thickest = MAX_TIP_DIAMETER / 2.0 - (ring_outer_radius(self) - self.ring_rim);
        if !(self.ring_rim >= self.module && 2.0 * ring_outer_radius(self) <= MAX_TIP_DIAMETER) {
            if thickest < self.module {
                let reason = format!(
                    "a rim of at least one module ({} mm) takes the ring past {MAX_TIP_DIAMETER} mm across: use a smaller module or fewer teeth",
                    ranges::number(self.module)
                );
                return err("ring_rim", reason);
            }
            let range = Range::closed(bound(self.module, true), bound(thickest, false), Unit::Mm);
            let why = format!(" (at least one module, and the ring at most {MAX_TIP_DIAMETER} mm across)");
            return Err(range.refusal("ring_rim", self.ring_rim, "", &why));
        }
        if d.row_twist_rad.abs() > MAX_TWIST_TURNS * 2.0 * PI {
            return Err(self.twist_refusal(d.row_twist_rad));
        }
        if !(cyl_dims(&ring_virtual(self)).tip_land > 0.0) {
            return err("dedendum", "the ring's tooth spaces come to a point at the root: use a smaller dedendum");
        }
        if !(d.tip_land > 0.0) {
            return err("teeth", "the ring's teeth come to a point at this tooth count");
        }
        // The ring is built from its virtual gear's outline: its tip arc is the ring's root, its
        // root arc the ring's tips; either may be too short to build (`outline::arc_drawable`).
        let virtual_dims = cyl_dims(&ring_virtual(self));
        match crate::outline::short_arc(&virtual_dims, &crate::outline::tooth_segments(&virtual_dims, self.teeth, false)) {
            Some(crate::outline::ShortArc::Tip) => err("dedendum", "the ring's tooth spaces come to a point at the root: use a smaller dedendum"),
            Some(crate::outline::ShortArc::Root) => err("teeth", "the ring's teeth come to a point at this tooth count"),
            None => Ok(()),
        }
    }

    /// The rules of a rack, after the shared ones of [`GearSpec::validate`].
    // `!(x >= y)` and the like are meant: they also refuse NaN.
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    fn validate_rack(&self) -> Result<(), SpecError> {
        // the most teeth within the length, never more than a rack may have
        let within = (MAX_TIP_DIAMETER / rack_pitch(self)).floor();
        if !(RACK_TEETH_MIN..=RACK_TEETH_MAX).contains(&self.teeth) || rack_length(self) > MAX_TIP_DIAMETER {
            let most = if within < f64::from(RACK_TEETH_MAX) { within.max(f64::from(RACK_TEETH_MIN)) } else { f64::from(RACK_TEETH_MAX) };
            let why = if most < f64::from(RACK_TEETH_MAX) { format!(" (a rack at most {MAX_TIP_DIAMETER} mm long at this module)") } else { String::new() };
            let range = Range::closed(f64::from(RACK_TEETH_MIN), most, Unit::Count);
            return Err(range.refusal("teeth", f64::from(self.teeth), " for a rack", &why));
        }
        if self.form == Form::Herringbone {
            return err("form", "a rack is straight or helical");
        }
        let m = self.module;
        let teeth_height = (self.addendum + self.dedendum) * m;
        if !(self.rack_height >= teeth_height + RACK_OVER_TEETH) {
            let range = Range::new(End::Incl(bound(teeth_height + RACK_OVER_TEETH, true)), End::Open, Unit::Mm);
            let why = format!(" ({RACK_OVER_TEETH} mm more than its teeth are deep)");
            return Err(range.refusal("rack_height", self.rack_height, " for this rack", &why));
        }
        let d = cyl_dims(self);
        if !(d.tip_land > 0.0) {
            return err("addendum", "the rack's teeth come to a point: use a smaller addendum or less backlash");
        }
        let pitch = PI * d.m_t;
        let root_space = pitch - d.tooth_thickness_t - 2.0 * self.dedendum * m * d.alpha_t.tan();
        if !(root_space > 0.0) {
            return err("dedendum", "the rack's tooth spaces close at the root: use a smaller dedendum");
        }
        Ok(())
    }

    /// The bore's size as the size rules use it (a hex counts by its corners).
    fn bore_size(&self) -> f64 {
        bore_size(&self.centre.bore, self.print.bore_oversize)
    }

    /// The refusal of a bore size outside its range: above 0, and at most what leaves 1 module of
    /// material below the root circle (a worm: `WORM_CORE_WALL_MIN` under its thread's root), as
    /// the bore is given (a hex across its flats), with its oversize.
    // `!(x > y)` is meant: it also catches NaN.
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    fn bore_refusal(&self) -> SpecError {
        let oversize = self.print.bore_oversize;
        let (cut, why) = if self.gear_type == GearType::Worm {
            let wall = format!(" (a core wall of at least {WORM_CORE_WALL_MIN} mm under the thread)");
            (2.0 * (crate::worm::thread(self).rf1 - WORM_CORE_WALL_MIN), wall)
        } else {
            (2.0 * cyl_dims(self).root_r - 2.0 * self.module, " (1 module of material below the root circle)".to_string())
        };
        let (given, across) = match self.centre.bore {
            Bore::Hex { across_flats } => (across_flats, cut * 3f64.sqrt() / 2.0 - oversize),
            Bore::Round { d } | Bore::D { d, .. } => (d, cut - oversize),
            Bore::None => (0.0, cut - oversize),
        };
        let largest = bound(across, false);
        if !(largest > 0.0) {
            return SpecError { field: "bore_diameter", reason: format!("this gear has no room for a bore{why}: choose no bore") };
        }
        let flats = if matches!(self.centre.bore, Bore::Hex { .. }) { " across the flats" } else { "" };
        let whose = if given > 0.0 { " for this gear" } else { "" };
        Range::new(End::Excl(0.0), End::Incl(largest), Unit::Mm).refusal("bore_diameter", given, whose, &format!("{flats}{why}"))
    }

    /// The refusal of a keyway `depth` deep in a round bore of `d` outside its range: above 0,
    /// ending at least `KEYWAY_HUB_MARGIN` inside a hub, else 1 module below the root circle (a
    /// worm: leaving `WORM_CORE_WALL_MIN` under its thread, and within a hub too), as the bore is
    /// cut with its oversize.
    // `!(x > y)` is meant: it also catches NaN.
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    fn keyway_refusal(&self, d: f64, depth: f64) -> SpecError {
        let edge = (d + self.print.bore_oversize) / 2.0;
        let mut limits = Vec::new();
        if let Some((hub_d, _)) = self.centre.hub {
            limits.push((hub_d / 2.0 - KEYWAY_HUB_MARGIN, format!("the keyway must end at least {KEYWAY_HUB_MARGIN} mm inside the hub")));
        }
        if self.gear_type == GearType::Worm {
            let wall = format!("it must leave a core wall of at least {WORM_CORE_WALL_MIN} mm under the thread");
            limits.push((crate::worm::thread(self).rf1 - WORM_CORE_WALL_MIN, wall));
        } else if self.centre.hub.is_none() {
            limits.push((cyl_dims(self).root_r - self.module, "the keyway must end at least 1 module below the root circle".into()));
        }
        let (reach, why) = limits.into_iter().min_by(|a, b| a.0.total_cmp(&b.0)).expect("a hub or the gear bounds a keyway");
        let deepest = bound(reach - edge, false);
        if !(deepest > 0.0) {
            let reason = format!("this bore leaves no room for a keyway ({why}): use a smaller bore or no keyway");
            return SpecError { field: "keyway_depth", reason };
        }
        Range::new(End::Excl(0.0), End::Incl(deepest), Unit::Mm).refusal("keyway_depth", depth, "", &format!(" ({why})"))
    }

    /// The refusal of a hub diameter outside its range: more than the bore + `HUB_OVER_BORE`
    /// (a hex counts by its corners), at most the root diameter.
    // `!(x > y)` is meant: it also catches NaN.
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    fn hub_refusal(&self, hub_d: f64) -> SpecError {
        let root_d = 2.0 * cyl_dims(self).root_r;
        if !(bound(self.bore_size() + HUB_OVER_BORE, true) < bound(root_d, false)) {
            let reason = format!(
                "this gear has no room for a hub round its bore (more than the bore + {HUB_OVER_BORE} mm, at most the root \
                 diameter of {} mm): use a smaller bore or no hub",
                ranges::number(bound(root_d, false))
            );
            return SpecError { field: "hub_diameter", reason };
        }
        let range = Range::new(End::Excl(bound(self.bore_size() + HUB_OVER_BORE, true)), End::Incl(bound(root_d, false)), Unit::Mm);
        let why = format!(" (more than the bore + {HUB_OVER_BORE} mm, at most the root diameter)");
        range.refusal("hub_diameter", hub_d, " for this gear", &why)
    }

    /// The refusal of a double helical gear's groove: at least `GROOVE_WIDTH_MIN`, and leaving each
    /// tooth row `ROW_WIDTH_MIN` of the face width.
    // `!(x > y)` is meant: it also catches NaN.
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    fn groove_refusal(&self) -> SpecError {
        let widest = self.face_width - 2.0 * ROW_WIDTH_MIN;
        if !(widest >= GROOVE_WIDTH_MIN) {
            let reason = format!(
                "a face width of {} mm leaves no room for a groove of at least {GROOVE_WIDTH_MIN} mm and two tooth rows \
                 of at least {ROW_WIDTH_MIN} mm: make the face width at least {} mm",
                ranges::number(self.face_width),
                ranges::number(GROOVE_WIDTH_MIN + 2.0 * ROW_WIDTH_MIN)
            );
            return SpecError { field: "groove_width", reason };
        }
        let range = Range::closed(GROOVE_WIDTH_MIN, bound(widest, false), Unit::Mm);
        let whose = format!(" for a face width of {} mm", ranges::number(self.face_width));
        range.refusal("groove_width", self.groove_width, &whose, &format!(" (each tooth row at least {ROW_WIDTH_MIN} mm wide)"))
    }

    /// The refusal of a gear whose teeth would turn more than `MAX_TWIST_TURNS` times over a row
    /// (`twist`, radians): the widest face width that keeps them to it.
    fn twist_refusal(&self, twist: f64) -> SpecError {
        let k = MAX_TWIST_TURNS * 2.0 * PI / twist.abs();
        let widest = if self.gear_type == GearType::DoubleHelical {
            (self.face_width - self.groove_width) * k + self.groove_width
        } else {
            self.face_width * k
        };
        let range = Range::new(End::Excl(0.0), End::Incl(bound(widest, false)), Unit::Mm);
        let why = format!(" (its teeth turn at most {MAX_TWIST_TURNS} times; or use a smaller helix angle or more teeth)");
        range.refusal("face_width", self.face_width, " at this helix angle and tooth count", &why)
    }

    /// Rules that compare the centre features with the root circle.
    /// Assumes the module, teeth and shift ranges have already been checked.
    // `!(x >= y)` is meant: it also refuses NaN.
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    fn validate_root_circle(&self) -> Result<(), SpecError> {
        let c = &self.centre;
        let root_r = cyl_dims(self).root_r;
        let bore_size = self.bore_size();
        // A worm's bore has its own rule, the core wall (`validate_core_wall`).
        if c.bore != Bore::None
            && self.gear_type != GearType::Worm
            && bore_cut_diameter(&c.bore, self.print.bore_oversize) > 2.0 * root_r - 2.0 * self.module
        {
            return Err(self.bore_refusal());
        }
        if let Some((hub_d, _)) = c.hub {
            if hub_d > 2.0 * root_r {
                return Err(self.hub_refusal(hub_d));
            }
        }
        if let (Some((_, depth)), Bore::Round { d }) = (c.keyway, &c.bore) {
            let reach = (d + self.print.bore_oversize) / 2.0 + depth;
            let too_deep = match c.hub {
                // a worm's keyway runs its whole length, under the thread too: it is judged as its
                // bore is, by the core wall it leaves, with a hub or without
                _ if self.gear_type == GearType::Worm => {
                    let in_hub = c.hub.is_some_and(|(hub_d, _)| reach > hub_d / 2.0 - KEYWAY_HUB_MARGIN);
                    in_hub || reach > crate::worm::thread(self).rf1 - WORM_CORE_WALL_MIN + ROUNDING
                }
                Some((hub_d, _)) => reach > hub_d / 2.0 - KEYWAY_HUB_MARGIN,
                None => reach > root_r - self.module,
            };
            if too_deep {
                return Err(self.keyway_refusal(*d, depth));
            }
        }
        if let BodyStyle::Spokes { count } | BodyStyle::Holes { count } = c.body {
            ranges::BODY_COUNT.check("body_count", f64::from(count), "", "")?;
            let inner_r = c.hub.map_or(bore_size / 2.0, |(hub_d, _)| hub_d / 2.0);
            let hub_d = c.hub.map_or(0.0, |(d, _)| d);
            let (r_in, r_out) = pocket_radii(bore_size, hub_d, root_r, c.rim_thickness);
            let clear = root_r - c.rim_thickness >= inner_r + POCKET_CLEARANCE;
            if !(c.rim_thickness >= self.module && clear && r_out - r_in >= MIN_RING_WIDTH) {
                // the thickest rim leaves POCKET_CLEARANCE to the hub or bore and a ring MIN_RING_WIDTH wide
                let ring_inner = pocket_radii(bore_size, hub_d, root_r, 0.0).0;
                let thickest = (root_r - inner_r - POCKET_CLEARANCE).min(root_r - ring_inner - MIN_RING_WIDTH);
                if bound(thickest, false) < bound(self.module, true) {
                    let reason = format!(
                        "this gear has no room for spokes or holes inside a rim of at least one module ({} mm): \
                         use a solid body, a smaller hub or bore, or more teeth",
                        ranges::number(self.module)
                    );
                    return err("rim_thickness", reason);
                }
                let range = Range::closed(bound(self.module, true), bound(thickest, false), Unit::Mm);
                let why = format!(
                    " (at least one module; the spokes or holes need a ring at least {MIN_RING_WIDTH} mm wide, \
                     {POCKET_CLEARANCE} mm from the hub or bore)"
                );
                return Err(range.refusal("rim_thickness", c.rim_thickness, " for this gear", &why));
            }
            let fits = |n: u32| match c.body {
                BodyStyle::Holes { .. } => hole_diameter(r_in, r_out, n) >= MIN_HOLE_DIAMETER,
                _ => spoke_span(r_in, self.module, n) > 0.0,
            };
            if !fits(count) {
                let holes = matches!(c.body, BodyStyle::Holes { .. });
                let most = (BODY_COUNT_MIN..count).rev().find(|&n| fits(n));
                let reason = match (most, holes) {
                    (Some(most), _) => {
                        let range = Range::closed(f64::from(BODY_COUNT_MIN), f64::from(most), Unit::Count);
                        let why = if holes {
                            format!(" (more holes would be under {MIN_HOLE_DIAMETER} mm across)")
                        } else {
                            " (more spokes would overlap next to the hub or bore)".to_string()
                        };
                        return Err(range.refusal("body_count", f64::from(count), " for this gear", &why));
                    }
                    (None, true) => format!("the holes would be under {MIN_HOLE_DIAMETER} mm across: use a thinner rim, or a solid body"),
                    (None, false) => "the spokes would overlap next to the hub or bore: use a smaller hub or bore, or a solid body".to_string(),
                };
                return err("body_count", reason);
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
            return Err(self.bore_refusal());
        }
        if let Bore::D { d, flat_depth } = c.bore {
            if !(flat_depth > 0.0 && flat_depth < d / 2.0) {
                let range = Range::new(End::Excl(0.0), End::Excl(d / 2.0), Unit::Mm);
                return Err(range.refusal("d_flat_depth", flat_depth, "", " (half the bore size)"));
            }
        }
        if let Some((width, depth)) = c.keyway {
            let Bore::Round { d } = c.bore else {
                return err("keyway_width", "a keyway needs a round bore");
            };
            if !(width > 0.0 && width < d) {
                let range = Range::new(End::Excl(0.0), End::Excl(d), Unit::Mm);
                return Err(range.refusal("keyway_width", width, "", " (the bore size)"));
            }
            if !(depth > 0.0) {
                return Err(self.keyway_refusal(d, depth));
            }
        }
        let bore_size = self.bore_size();
        if let Some((hub_d, hub_h)) = c.hub {
            if !(hub_d > bore_size + HUB_OVER_BORE) {
                return Err(self.hub_refusal(hub_d));
            }
            ranges::ABOVE_ZERO.check("hub_height", hub_h, "", "")?;
        }
        if !matches!(c.body, BodyStyle::Solid) && !(c.web_thickness >= 0.0 && c.web_thickness < self.face_width) {
            let range = Range::new(End::Incl(0.0), End::Excl(self.face_width), Unit::Mm);
            return Err(range.refusal("web_thickness", c.web_thickness, "", " (the face width)"));
        }
        // Screw diameter and the nut's own thickness, for the hub height and wall rules.
        let nominal = match c.set_screw {
            SetScrew::None => None,
            SetScrew::M3 => Some((3.0, 2.4)),
            SetScrew::M4 => Some((4.0, 3.2)),
        };
        if let Some((screw_d, _)) = nominal {
            match c.hub {
                Some((_, h)) if h >= screw_d + SET_SCREW_HUB_EXTRA => {}
                _ => {
                    return err(
                        "set_screw",
                        format!("a set screw needs a hub at least screw diameter + {SET_SCREW_HUB_EXTRA} mm high"),
                    )
                }
            }
        }
        if c.nut_trap {
            let (Some((_, nut_t)), Some(slot_screw), Some((hub_d, _))) = (nominal, screw(&c.set_screw), c.hub) else {
                return err("nut_trap", "a nut trap needs a set screw and a hub");
            };
            if (hub_d - bore_size) / 2.0 < nut_t + NUT_WALL_EXTRA {
                return err("nut_trap", format!("hub wall must be at least nut thickness + {NUT_WALL_EXTRA} mm"));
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
        assert_eq!(e.reason, "the gear would be 8040 mm across, more than 2000 mm: use a smaller module or fewer teeth");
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
        assert!(e.reason.contains("at this helix angle and tooth count: use more than 0 and at most 21.32 mm"), "{}", e.reason);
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
            assert_eq!((e.field, e.reason.as_str()), ("groove_width", "Groove width must be a finite number"));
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
        assert!(e.reason.contains("(its teeth turn at most 4 times;"), "{}", e.reason);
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

    fn ring(f: impl FnOnce(&mut GearSpec)) -> GearSpec {
        let mut s = GearSpec { gear_type: GearType::Ring, teeth: 60, ring_rim: 5.0, ..GearSpec::default() };
        s.print.root_fillet = false;
        f(&mut s);
        s
    }

    fn rack(f: impl FnOnce(&mut GearSpec)) -> GearSpec {
        let mut s = GearSpec { gear_type: GearType::Rack, teeth: 10, rack_height: 12.0, ..GearSpec::default() };
        s.print.root_fillet = false;
        f(&mut s);
        s
    }

    fn field_of(s: &GearSpec) -> Result<(), &'static str> {
        s.validate().map_err(|e| e.field)
    }

    /// A ring or rack has no profile shift (the dialog does not show it): a shift it holds is
    /// neither range- nor finite-checked, so no refusal names `profile_shift`.
    #[test]
    fn rings_and_racks_ignore_a_profile_shift() {
        for x in [f64::NAN, f64::INFINITY, 5.0] {
            assert_eq!(field_of(&ring(|s| s.shift = ShiftMode::Manual(x))), Ok(()), "ring {x}");
            assert_eq!(field_of(&rack(|s| s.shift = ShiftMode::Manual(x))), Ok(()), "rack {x}");
        }
        // a wheel's is still checked
        assert_eq!(field_of(&GearSpec { shift: ShiftMode::Manual(f64::NAN), ..GearSpec::default() }), Err("profile_shift"));
    }

    #[test]
    fn ring_rules() {
        assert_eq!(field_of(&ring(|_| {})), Ok(()));
        assert_eq!(field_of(&ring(|s| s.teeth = 9)), Err("teeth"));
        assert_eq!(field_of(&ring(|s| s.teeth = 10)), Ok(()));
        assert_eq!(field_of(&ring(|s| s.teeth = 401)), Err("teeth"));
        assert_eq!(ring(|s| s.teeth = 9).validate().unwrap_err().reason, "Teeth 9 is too few for a ring gear: use 10 to 400.");
        assert_eq!(field_of(&ring(|s| s.ring_rim = 1.9)), Err("ring_rim"));
        assert_eq!(field_of(&ring(|s| s.ring_rim = 2.0)), Ok(()));
        assert_eq!(field_of(&ring(|s| s.ring_rim = f64::NAN)), Err("ring_rim"));
        // module 20: z95 has its roots at 975, the rim of 20 takes it to 995
        let big = |teeth: u32| ring(|s| { s.module = 20.0; s.teeth = teeth; s.ring_rim = 20.0 });
        assert_eq!(field_of(&big(95)), Ok(()));
        // z96: roots at 985, outside 1005
        let e = big(96).validate().unwrap_err();
        assert_eq!((e.field, e.reason.as_str()), ("ring_rim", "a rim of at least one module (20 mm) takes the ring past 2000 mm across: use a smaller module or fewer teeth"));
        // z99: roots at 1015
        let e = big(99).validate().unwrap_err();
        assert_eq!((e.field, e.reason.as_str()), ("module", "the ring would be 2030 mm across its tooth roots, more than 2000 mm: use a smaller module or fewer teeth"));
        assert_eq!(field_of(&ring(|s| s.form = Form::Herringbone)), Ok(()));
        assert_eq!(field_of(&ring(|s| s.form = Form::Helical)), Ok(()));
        assert_eq!(field_of(&ring(|s| { s.form = Form::Helical; s.helix_angle_deg = 46.0 })), Err("helix_angle"));
        // a straight ring ignores its helix angle, as a spur gear does
        assert_eq!(field_of(&ring(|s| s.helix_angle_deg = 90.0)), Ok(()));
        // the wheel-only rules do not apply: a bore and a chamfer are ignored
        assert_eq!(field_of(&ring(|s| { s.centre.bore = Bore::Round { d: 500.0 }; s.print.tooth_chamfer = 5.0 })), Ok(()));
    }

    #[test]
    fn ring_twist_and_pointed_outlines() {
        // module 0.3, 10 teeth, helix 45: pitch radius 2.1213, so 4 turns take 53.3 mm of face width
        let limit = 8.0 * PI * 1.5 * std::f64::consts::SQRT_2 / 45f64.to_radians().tan();
        let twisted = |width: f64| ring(|s| {
            s.module = 0.3;
            s.teeth = 10;
            s.ring_rim = 0.3;
            s.form = Form::Helical;
            s.helix_angle_deg = 45.0;
            s.face_width = width;
        });
        assert_eq!(field_of(&twisted(limit - 0.01)), Ok(()));
        let e = twisted(limit + 0.01).validate().unwrap_err();
        assert_eq!(e.field, "face_width");
        assert!(e.reason.contains("(its teeth turn at most 4 times;"), "{}", e.reason);
        // the virtual gear's teeth (the ring's spaces) come to a point: a large dedendum on 10 teeth
        let e = ring(|s| { s.teeth = 10; s.dedendum = 2.0; s.pressure_angle_deg = 30.0 }).validate().unwrap_err();
        assert_eq!(e.field, "dedendum", "{}", e.reason);
        assert_eq!(e.reason, "the ring's tooth spaces come to a point at the root: use a smaller dedendum");
        // the ring's own teeth come to a point: almost a rack, pi - 0.5 - 6 tan 25 = -0.16 mm at the tip,
        // while its spaces keep pi + 0.5 - 6.4 tan 25 = 0.66 mm at the root
        let e = ring(|s| {
            s.teeth = 400;
            s.addendum = 1.5;
            s.dedendum = 1.6;
            s.pressure_angle_deg = 25.0;
            s.print.backlash = 1.0;
        })
        .validate()
        .unwrap_err();
        assert_eq!((e.field, e.reason.as_str()), ("teeth", "the ring's teeth come to a point at this tooth count"));
    }

    #[test]
    fn rack_rules() {
        assert_eq!(field_of(&rack(|_| {})), Ok(()));
        let e = rack(|s| s.rack_height = 5.4).validate().unwrap_err();
        assert_eq!((e.field, e.reason.as_str()), ("rack_height", "Height 5.4 mm is too small for this rack: use at least 5.5 mm (1 mm more than its teeth are deep)."));
        assert_eq!(field_of(&rack(|s| s.rack_height = 5.5)), Ok(()));
        assert_eq!(field_of(&rack(|s| s.rack_height = f64::NAN)), Err("rack_height"));
        assert_eq!(field_of(&rack(|s| s.form = Form::Herringbone)), Err("form"));
        assert_eq!(field_of(&rack(|s| s.form = Form::Helical)), Ok(()));
        // module 20: z31 is 1947.8 mm long, z32 2010.6 mm
        let long = |teeth: u32| rack(|s| { s.module = 20.0; s.teeth = teeth; s.rack_height = 50.0 });
        assert_eq!(field_of(&long(31)), Ok(()));
        let e = long(32).validate().unwrap_err();
        assert_eq!((e.field, e.reason.as_str()), ("teeth", "Teeth 32 is too many for a rack: use 4 to 31 (a rack at most 2000 mm long at this module)."));
        assert_eq!(field_of(&rack(|s| s.teeth = 3)), Err("teeth"));
        assert_eq!(field_of(&rack(|s| s.teeth = 4)), Ok(()));
        assert_eq!(field_of(&rack(|s| s.teeth = 200)), Ok(()));
        assert_eq!(field_of(&rack(|s| s.teeth = 201)), Err("teeth"));
        // dedendum 2 at 30 degrees: the root space is 3.1916 - 8 tan 30 = -1.43 mm
        let e = rack(|s| { s.dedendum = 2.0; s.pressure_angle_deg = 30.0 }).validate().unwrap_err();
        assert_eq!((e.field, e.reason.as_str()), ("dedendum", "the rack's tooth spaces close at the root: use a smaller dedendum"));
        // addendum 1.5 at 30 degrees with backlash 1: the tip is 3.1416 - 0.5 - 6 tan 30 = -0.82 mm
        let e = rack(|s| { s.addendum = 1.5; s.dedendum = 1.6; s.pressure_angle_deg = 30.0; s.print.backlash = 1.0 })
            .validate()
            .unwrap_err();
        assert_eq!(e.field, "addendum", "{}", e.reason);
        // the wheel-only rules do not apply
        assert_eq!(field_of(&rack(|s| s.centre.bore = Bore::Round { d: 500.0 })), Ok(()));
    }

    #[test]
    fn family_and_helix() {
        let helical_ring = ring(|s| s.form = Form::Helical);
        assert_eq!(helical_ring.family(), GearType::Helical);
        assert!((helical_ring.helix_rad() - 20f64.to_radians()).abs() < 1e-15);
        assert_eq!(ring(|s| s.form = Form::Herringbone).family(), GearType::Herringbone);
        let straight_rack = rack(|_| {});
        assert_eq!(straight_rack.family(), GearType::Spur);
        assert_eq!(straight_rack.helix_rad(), 0.0);
        let double = GearSpec { gear_type: GearType::DoubleHelical, groove_width: 3.0, ..GearSpec::default() };
        assert_eq!(double.family(), GearType::DoubleHelical);
        assert!((double.helix_rad() - 20f64.to_radians()).abs() < 1e-15);
        assert_eq!(GearSpec::default().family(), GearType::Spur);
        assert_eq!(GearSpec::default().helix_rad(), 0.0);
    }

    #[test]
    fn serde_round_trip_of_ring_and_rack() {
        for s in [ring(|s| s.form = Form::Herringbone), rack(|s| s.form = Form::Helical)] {
            let j = serde_json::to_string(&s).unwrap();
            assert!(j.contains("\"ring\"") || j.contains("\"rack\""), "{j}");
            assert!(j.contains("\"herringbone\"") || j.contains("\"helical\""), "{j}");
            assert_eq!(serde_json::from_str::<GearSpec>(&j).unwrap(), s);
        }
    }

    /// A wheel whose tooth spaces close above its root circle (the neighbouring flanks meet before
    /// they reach it: a large dedendum at a high pressure angle) cannot be drawn: refused on
    /// `dedendum`. Spur m0.3 z400 at 25 degrees, addendum 1.5, dedendum 2, Auto, backlash 0 was
    /// accepted and then failed in SolidCraft; with dedendum 1.6 it is open.
    #[test]
    fn tooth_spaces_that_close_above_the_root_are_refused() {
        let gear = |hf: f64| {
            let mut s = GearSpec { module: 0.3, teeth: 400, pressure_angle_deg: 25.0, addendum: 1.5, dedendum: hf, ..GearSpec::default() };
            s.centre.bore = Bore::None;
            s.print.backlash = 0.0;
            s
        };
        let e = gear(2.0).validate().unwrap_err();
        assert_eq!(
            (e.field, e.reason.as_str()),
            ("dedendum", "the tooth spaces close above the root circle at this tooth count and pressure angle: use a smaller dedendum")
        );
        assert_eq!(gear(1.6).validate(), Ok(()));
        // a tip circle 0.00046 mm outside the base circle leaves a flank SolidCraft cannot fit
        let mut short = GearSpec { module: 0.3, teeth: 10, addendum: 0.3, dedendum: 0.4, shift: ShiftMode::Manual(-0.6), ..GearSpec::default() };
        short.centre.bore = Bore::None;
        assert_eq!(short.validate().unwrap_err().field, "addendum");
        assert_eq!(GearSpec { addendum: 0.35, dedendum: 0.45, ..short }.validate(), Ok(()));
        // the default gear and a deep one at 20 degrees are open
        assert_eq!(GearSpec::default().validate(), Ok(()));
        assert_eq!(GearSpec { dedendum: 2.0, ..GearSpec::default() }.validate(), Ok(()));
    }

    /// An arc SolidCraft cannot build (`outline::arc_drawable`) is refused by the rule of the
    /// boundary it lies at. Real builds (commands.md, "The shortest arc"), each spur, no bore,
    /// width 5, backlash 0: m0.3 z30 at 30 degrees, addendum 1, without fillet, dedendum
    /// 1.8403542262120967 (a root arc of chord 2e-5 mm) failed to extrude and is refused on
    /// `dedendum` as spaces that close; 1.840140 (4.1e-5 mm) builds and is accepted. m5 z10 at 20
    /// degrees, shift 0.6996170258135075 (a tip arc of 1.8e-6 rad) failed and is refused on
    /// `profile_shift`; 0.6995829855171884 (7.2e-6 rad) builds.
    #[test]
    fn an_arc_too_short_to_build_is_refused() {
        let gear = |m: f64, z: u32, pa: f64, hf: f64, shift: ShiftMode| {
            let mut s = GearSpec { module: m, teeth: z, pressure_angle_deg: pa, dedendum: hf, shift, ..GearSpec::default() };
            s.centre.bore = Bore::None;
            s.print.backlash = 0.0;
            s.print.root_fillet = false;
            s
        };
        let e = gear(0.3, 30, 30.0, 1.8403542262120967, ShiftMode::None).validate().unwrap_err();
        assert_eq!(
            (e.field, e.reason.as_str()),
            ("dedendum", "the tooth spaces close above the root circle at this tooth count and pressure angle: use a smaller dedendum")
        );
        assert_eq!(gear(0.3, 30, 30.0, 1.840140, ShiftMode::None).validate(), Ok(()));
        let e = gear(5.0, 10, 20.0, 1.25, ShiftMode::Manual(0.6996170258135075)).validate().unwrap_err();
        assert_eq!((e.field, e.reason.as_str()), ("profile_shift", "the teeth come to a point at this tooth count and profile shift"));
        assert_eq!(gear(5.0, 10, 20.0, 1.25, ShiftMode::Manual(0.6995829855171884)).validate(), Ok(()));
    }

    /// The root circle must keep a radius of at least `MIN_SPLINE_CHORD` (0.001 mm): module 0.3,
    /// 4 teeth, 14.5 degrees, addendum 0.35, dedendum 2 has a root radius of about 1e-16 (on real
    /// solids, root radius 0.0003 failed to extrude and 3e-6 gave four bodies; 0.001 builds).
    #[test]
    fn the_root_circle_keeps_a_least_radius() {
        let gear = |ha: f64, hf: f64, shift: ShiftMode| {
            let mut s = GearSpec { module: 0.3, teeth: 4, pressure_angle_deg: 14.5, addendum: ha, dedendum: hf, shift, ..GearSpec::default() };
            s.centre.bore = Bore::None;
            s
        };
        let e = gear(0.35, 2.0, ShiftMode::None).validate().unwrap_err();
        assert_eq!((e.field, e.reason.as_str()), ("dedendum", "the root circle would pass the centre: use a smaller dedendum or more teeth"));
        assert_eq!(gear(0.7, 1.7, ShiftMode::Manual(-0.3)).validate().unwrap_err().field, "dedendum");
        // root radius 0.3 (2 - 1.996) = 0.0012: accepted; 0.0009: refused
        assert_eq!(gear(0.35, 1.996, ShiftMode::None).validate(), Ok(()));
        assert_eq!(gear(0.35, 1.997, ShiftMode::None).validate().unwrap_err().field, "dedendum");
    }

    /// A tip circle just outside the base circle leaves a flank too short to draw: said so, not
    /// that the tip is inside the base circle.
    #[test]
    fn a_flank_too_short_to_draw_is_said_so() {
        let mut short = GearSpec { module: 0.3, teeth: 10, addendum: 0.3, dedendum: 0.4, shift: ShiftMode::Manual(-0.6), ..GearSpec::default() };
        short.centre.bore = Bore::None;
        let d = cyl_dims(&short);
        assert!(d.tip_r > d.base_r);
        let e = short.validate().unwrap_err();
        assert_eq!(
            (e.field, e.reason.as_str()),
            ("addendum", "the tooth flank between the base circle and the tip circle would be under 0.001 mm, too short to draw: use a larger addendum or profile shift")
        );
        let s = GearSpec { teeth: 4, shift: ShiftMode::Manual(-0.6), addendum: 0.1, dedendum: 0.2, ..GearSpec::default() };
        assert!(s.validate().unwrap_err().reason.starts_with("the tip circle would be inside the base circle"));
    }

    use crate::mesh::PartnerRequest;
    use crate::worm::{thread, turntable_worm, wheel_for};

    fn field(s: &GearSpec) -> &'static str {
        s.validate().unwrap_err().field
    }

    fn accepted(s: &GearSpec) {
        assert_eq!(s.validate(), Ok(()), "{s:?}");
    }

    fn worm() -> GearSpec {
        turntable_worm(1)
    }

    /// A worm of `module` with a pitch diameter of 10 modules.
    fn worm_of_module(module: f64) -> GearSpec {
        GearSpec { module, worm_diameter: 10.0 * module, ..worm() }
    }

    fn wheel(starts: u32, kind: WheelKind) -> GearSpec {
        let req = PartnerRequest {
            gear_type: None,
            teeth: 40,
            face_width: None,
            centre: GearSpec::default().centre,
            bore_oversize: 0.2,
            tooth_chamfer: 0.0,
            root_fillet: true,
        };
        let mut worm = turntable_worm(starts);
        // a 2-start strong wheel at 25° needs 5 planes: wider than 12 mm is not asked here
        worm.print.backlash = 0.1;
        wheel_for(&worm, &req, kind).unwrap()
    }

    #[test]
    fn worm_rules() {
        accepted(&worm());
        // starts (the worm's teeth are its starts)
        accepted(&turntable_worm(WORM_STARTS_MAX));
        assert_eq!(field(&turntable_worm(WORM_STARTS_MAX + 1)), "starts");
        assert_eq!(field(&turntable_worm(WORM_STARTS_MIN - 1)), "starts");
        assert_eq!(field(&GearSpec { teeth: 2, ..worm() }), "starts");
        // axial module
        accepted(&worm_of_module(WORM_MODULE_MIN));
        accepted(&worm_of_module(WORM_MODULE_MAX));
        let e = GearSpec { module: WORM_MODULE_MIN - 0.01, ..worm_of_module(WORM_MODULE_MIN) }.validate().unwrap_err();
        assert_eq!((e.field, e.reason.as_str()), ("module", "Module 1.24 mm is too small for a worm: use 1.25 to 5 mm."));
        assert_eq!(field(&GearSpec { module: WORM_MODULE_MAX + 0.01, ..worm_of_module(WORM_MODULE_MAX) }), "module");
        // pitch diameter, in axial modules
        accepted(&GearSpec { worm_diameter: WORM_DIAMETER_MODULES_MIN * 2.0, ..worm() });
        let e = GearSpec { worm_diameter: WORM_DIAMETER_MODULES_MIN * 2.0 - 0.01, ..worm() }.validate().unwrap_err();
        assert_eq!(e.field, "worm_diameter");
        assert_eq!(e.reason, "Pitch diameter 11.99 mm is too small: use 12 to 40 mm at a module of 2 (6 to 20 modules).");
        accepted(&GearSpec { worm_diameter: WORM_DIAMETER_MODULES_MAX * 2.0, ..worm() });
        assert_eq!(field(&GearSpec { worm_diameter: WORM_DIAMETER_MODULES_MAX * 2.0 + 0.01, ..worm() }), "worm_diameter");
        // the lead angle limit binds nothing inside the other ranges: the steepest thread they
        // allow (4 starts on 6 modules, 33.7°) is accepted
        let steepest = GearSpec { worm_diameter: WORM_DIAMETER_MODULES_MIN * 2.0, ..turntable_worm(WORM_STARTS_MAX) };
        accepted(&steepest);
        assert!(thread(&steepest).lead_angle.to_degrees() < LEAD_ANGLE_MAX);
        // thread share
        accepted(&GearSpec { thread_share: THREAD_SHARE_MIN, ..worm() });
        assert_eq!(field(&GearSpec { thread_share: THREAD_SHARE_MIN - 0.001, ..worm() }), "thread_share");
        accepted(&GearSpec { thread_share: THREAD_SHARE_MAX, ..worm() });
        assert_eq!(field(&GearSpec { thread_share: THREAD_SHARE_MAX + 0.001, ..worm() }), "thread_share");
        // length: one lead to 20 leads
        let lead = thread(&worm()).lead;
        accepted(&GearSpec { face_width: lead, ..worm() });
        assert_eq!(field(&GearSpec { face_width: lead - 0.01, ..worm() }), "worm_length");
        accepted(&GearSpec { face_width: WORM_TURNS_MAX * lead, ..worm() });
        assert_eq!(field(&GearSpec { face_width: WORM_TURNS_MAX * lead + 0.01, ..worm() }), "worm_length");
        // the thread comes to a point (share 0.40 at 30°: tip land share π m − backlash / 2 − 2 ha m tan α_n)
        let pointed = |backlash: f64| {
            let mut s = GearSpec { thread_share: 0.4, pressure_angle_deg: 30.0, ..worm() };
            s.print.backlash = backlash;
            s
        };
        let flat = 2.0 * (0.4 * std::f64::consts::PI * 2.0 - 4.0 * 30_f64.to_radians().tan());
        accepted(&pointed(flat - 1e-6));
        let e = pointed(flat + 1e-6).validate().unwrap_err();
        assert_eq!(
            (e.field, e.reason.as_str()),
            ("thread_share", "the thread comes to a point: use a larger thread share or a smaller pressure angle")
        );
        // the spaces close at the root (share 0.5 at 30°, no backlash: (1 − share) π m = 2 hf m tan α_n)
        let deep = |dedendum: f64| {
            let mut s = GearSpec { thread_share: 0.5, pressure_angle_deg: 30.0, dedendum, ..worm() };
            s.print.backlash = 0.0;
            s
        };
        let closing = 0.5 * std::f64::consts::PI / (2.0 * 30_f64.to_radians().tan());
        accepted(&deep(closing - 1e-6));
        assert_eq!(field(&deep(closing + 1e-6)), "dedendum");
        // the core wall under the thread: root radius 7.512407, so a round bore of at most
        // 2 (7.512407 − 2) − 0.2 = 10.824814 mm with the default oversize
        let bored = |bore: Bore| GearSpec { centre: Centre { bore, ..worm().centre }, ..worm() };
        let reach = thread(&worm()).rf1 - WORM_CORE_WALL_MIN;
        accepted(&bored(Bore::Round { d: 2.0 * reach - 0.2 }));
        let e = bored(Bore::Round { d: 2.0 * reach - 0.2 + 0.01 }).validate().unwrap_err();
        assert_eq!(e.field, "bore_diameter");
        assert!(e.reason.ends_with(" mm is too large for this gear: use more than 0 and at most 10.82 mm (a core wall of at least 2 mm under the thread)."), "{}", e.reason);
        accepted(&bored(Bore::Hex { across_flats: reach * 3f64.sqrt() - 0.2 }));
        let e = bored(Bore::Hex { across_flats: reach * 3f64.sqrt() - 0.2 + 0.01 }).validate().unwrap_err();
        assert_eq!(e.field, "bore_diameter");
        assert!(e.reason.ends_with("is too large for this gear: use more than 0 and at most 9.34 mm across the flats (a core wall of at least 2 mm under the thread)."), "{}", e.reason);
        accepted(&bored(Bore::D { d: 2.0 * reach - 0.2, flat_depth: 1.0 }));
        assert_eq!(field(&bored(Bore::D { d: 2.0 * reach - 0.2 + 0.01, flat_depth: 1.0 })), "bore_diameter");
        // the core wall replaces the wheels' "1 module under the root": at module 5 it allows more
        let big = worm_of_module(5.0);
        let reach = thread(&big).rf1 - WORM_CORE_WALL_MIN;
        let d = 2.0 * reach - 0.2;
        assert!(d + 0.2 > 2.0 * thread(&big).rf1 - 2.0 * 5.0);
        accepted(&GearSpec { centre: Centre { bore: Bore::Round { d }, ..big.centre.clone() }, ..big });
        // a keyway is judged by the core wall too: module 1.25, pitch diameter 25 (root radius
        // 10.939445), a round 5 mm bore (cut 5.2): at most 10.939445 − 2 − 2.6 = 6.339 mm deep
        let fine = GearSpec { module: 1.25, worm_diameter: 25.0, ..worm() };
        let keyed = |depth: f64| GearSpec { centre: Centre { bore: Bore::Round { d: 5.0 }, keyway: Some((2.0, depth)), ..fine.centre.clone() }, ..fine.clone() };
        accepted(&keyed(6.33));
        let e = keyed(7.0).validate().unwrap_err();
        assert_eq!(e.field, "keyway_depth");
        assert_eq!(e.reason, "Keyway depth 7 mm is too large: use more than 0 and at most 6.33 mm (it must leave a core wall of at least 2 mm under the thread).");
        assert_eq!(field(&keyed(6.35)), "keyway_depth");
        // with a hub as well: the keyway still runs under the thread (the turntable worm, round 5
        // bore, hub 15 x 5, keyway 2 x 3.9 leaves 1.012 mm; root radius 7.512407 − 2 − 2.6 = 2.912)
        let hubbed = |depth: f64| {
            let w = worm();
            GearSpec { centre: Centre { bore: Bore::Round { d: 5.0 }, keyway: Some((2.0, depth)), hub: Some((15.0, 5.0)), ..w.centre.clone() }, ..w }
        };
        let e = hubbed(3.9).validate().unwrap_err();
        assert_eq!((e.field, e.reason.as_str()), ("keyway_depth", "Keyway depth 3.9 mm is too large: use more than 0 and at most 2.91 mm (it must leave a core wall of at least 2 mm under the thread)."));
        accepted(&hubbed(2.91));
        assert_eq!(field(&hubbed(2.92)), "keyway_depth");
        // at module 5 the core wall allows a deeper keyway than the wheels' "1 module under the root"
        let big = worm_of_module(5.0);
        let deep = thread(&big).rf1 - WORM_CORE_WALL_MIN - 2.6 - 0.01;
        assert!(2.6 + deep > thread(&big).rf1 - 5.0);
        accepted(&GearSpec { centre: Centre { bore: Bore::Round { d: 5.0 }, keyway: Some((2.0, deep)), ..big.centre.clone() }, ..big });
        // no spokes or holes, no chamfer
        let spokes = GearSpec { centre: Centre { body: BodyStyle::Spokes { count: 5 }, rim_thickness: 3.0, ..worm().centre }, ..worm() };
        assert_eq!(field(&spokes), "body_style");
        let mut chamfered = worm();
        chamfered.print.tooth_chamfer = 0.2;
        assert_eq!(field(&chamfered), "tooth_chamfer");
        // the centre rules with the root diameter (15.024814) as the root circle
        let hub = |d: f64| GearSpec { centre: Centre { hub: Some((d, 5.0)), ..worm().centre }, ..worm() };
        accepted(&hub(15.02));
        assert_eq!(field(&hub(15.03)), "hub_diameter");
        // not finite
        assert_eq!(field(&GearSpec { worm_diameter: f64::NAN, ..worm() }), "worm_diameter");
        assert_eq!(field(&GearSpec { face_width: f64::INFINITY, ..worm() }), "worm_length");
    }

    /// The worm rules' messages say what to do, and a worm wheel's tooth count is judged by the
    /// worm wheel's range before the plain wheel's.
    #[test]
    fn worm_messages_name_the_remedy() {
        let e = GearSpec { teeth: 2, ..worm() }.validate().unwrap_err();
        assert_eq!((e.field, e.reason.as_str()), ("starts", "set the worm's teeth to its starts (1)"));
        // the turntable worm is bounded by its 20 leads, a module 5 worm of 4 starts by FACE_WIDTH_MAX
        let lead = thread(&worm()).lead;
        let e = GearSpec { face_width: WORM_TURNS_MAX * lead + 0.01, ..worm() }.validate().unwrap_err();
        assert_eq!(e.reason, format!("Length {} mm is too large: use 6.29 to 125.66 mm (1 to 20 leads of 6.28 mm).", WORM_TURNS_MAX * lead + 0.01));
        let big = GearSpec { module: 5.0, worm_diameter: 50.0, ..turntable_worm(4) };
        accepted(&GearSpec { face_width: FACE_WIDTH_MAX, ..big.clone() });
        let e = GearSpec { face_width: FACE_WIDTH_MAX + 0.01, ..big }.validate().unwrap_err();
        assert_eq!((e.field, e.reason.as_str()), ("worm_length", "Length 500.01 mm is too large: use 62.84 to 500 mm (at least one lead of 62.83 mm)."));
        for teeth in [3, 500] {
            let e = GearSpec { teeth, ..wheel(1, WheelKind::Strong) }.validate().unwrap_err();
            assert_eq!(e.field, "teeth");
            assert!(e.reason.contains("for a worm wheel: use 12 to 80 (at a pressure angle of 25°)"), "{}", e.reason);
        }
    }

    #[test]
    fn worm_wheel_rules() {
        let strong = wheel(1, WheelKind::Strong);
        accepted(&strong);
        accepted(&wheel(1, WheelKind::Plain));
        // the plain wheel's rules, their field kept
        assert_eq!(field(&GearSpec { face_width: 0.0, ..strong.clone() }), "face_width");
        let hub = GearSpec { centre: Centre { hub: Some((80.0, 5.0)), ..strong.centre.clone() }, ..strong.clone() };
        assert_eq!(field(&hub), "hub_diameter");
        // the worm's thread rules
        assert_eq!(field(&GearSpec { worm_starts: WORM_STARTS_MAX + 1, ..strong.clone() }), "starts");
        assert_eq!(field(&GearSpec { module: 1.0, ..strong.clone() }), "module");
        assert_eq!(field(&GearSpec { thread_share: 0.3, ..strong.clone() }), "thread_share");
        // teeth
        accepted(&GearSpec { teeth: WORM_WHEEL_TEETH_FLOOR, ..strong.clone() });
        let e = GearSpec { teeth: WORM_WHEEL_TEETH_FLOOR - 1, ..strong.clone() }.validate().unwrap_err();
        assert_eq!((e.field, e.reason.as_str()), ("teeth", "Teeth 11 is too few for a worm wheel: use 12 to 80 (at a pressure angle of 25°)."));
        accepted(&GearSpec { teeth: WORM_WHEEL_TEETH_MAX, ..strong.clone() });
        assert_eq!(field(&GearSpec { teeth: WORM_WHEEL_TEETH_MAX + 1, ..strong.clone() }), "teeth");
        // width: at most 0.7 of the worm's tip diameter (23.980149)
        let widest = WHEEL_WIDTH_PER_TIP_DIAMETER * 2.0 * thread(&strong).ra1;
        assert!((widest - 16.786104).abs() < 1e-6);
        accepted(&GearSpec { face_width: widest, ..strong.clone() });
        assert_eq!(field(&GearSpec { face_width: widest + 0.01, ..strong.clone() }), "face_width");
        // the strong wheel's backlash; the plain wheel takes none
        let with_backlash = |kind: WheelKind, backlash: f64| {
            let mut s = GearSpec { wheel_kind: kind, ..strong.clone() };
            s.print.backlash = backlash;
            s
        };
        accepted(&with_backlash(WheelKind::Strong, STRONG_WHEEL_BACKLASH_MIN));
        let e = with_backlash(WheelKind::Strong, STRONG_WHEEL_BACKLASH_MIN - 0.01).validate().unwrap_err();
        assert_eq!(e.field, "backlash");
        assert!(e.reason.contains("mm is too small for the strong wheel: use 0.1 to 1 mm"), "{}", e.reason);
        accepted(&with_backlash(WheelKind::Plain, 0.0));
        // the strong wheel for at most 2 starts; the plain wheel for any
        accepted(&wheel(STRONG_WHEEL_STARTS_MAX, WheelKind::Strong));
        let three = GearSpec { wheel_kind: WheelKind::Plain, ..wheel(STRONG_WHEEL_STARTS_MAX + 1, WheelKind::Plain) };
        accepted(&three);
        assert_eq!(field(&GearSpec { wheel_kind: WheelKind::Strong, ..three }), "wheel_kind");
        // a plain wheel with a worm of share 0.45 is accepted (it warns of the play)
        let plain = wheel(1, WheelKind::Plain);
        assert_eq!(plain.thread_share, 0.45);
        accepted(&plain);
    }

    #[test]
    fn serde_round_trip_of_worm_and_wheel() {
        for s in [worm(), wheel(1, WheelKind::Strong), wheel(2, WheelKind::Plain)] {
            let j = serde_json::to_string(&s).unwrap();
            assert!(j.contains("\"worm_diameter\":20.0") && j.contains("\"worm_starts\""), "{j}");
            // serde_json reads a float back to within its last bit
            let back = serde_json::from_str::<GearSpec>(&j).unwrap();
            assert!((back.helix_angle_deg - s.helix_angle_deg).abs() < 1e-12);
            assert_eq!(GearSpec { helix_angle_deg: s.helix_angle_deg, ..back }, s);
        }
        let j = serde_json::to_string(&worm()).unwrap();
        assert!(j.contains("\"worm\"") && j.contains("\"thread_share\":0.45"), "{j}");
        let j = serde_json::to_string(&wheel(1, WheelKind::Plain)).unwrap();
        assert!(j.contains("\"worm_wheel\"") && j.contains("\"wheel_kind\":\"plain\""), "{j}");
    }

    #[test]
    fn other_types_keep_the_new_fields_at_default() {
        let spur = GearSpec::default();
        assert_eq!((spur.worm_diameter, spur.thread_share, spur.worm_starts, spur.wheel_kind.clone()), (0.0, 0.0, 0, WheelKind::Strong));
        // a gear of another type serialises without the worm keys, and reads back with them at default
        let j = serde_json::to_string(&spur).unwrap();
        assert!(!j.contains("worm") && !j.contains("thread_share") && !j.contains("wheel_kind"), "{j}");
        assert_eq!(serde_json::from_str::<GearSpec>(&j).unwrap(), spur);
        // partners made by the other rules keep them at default
        let req = PartnerRequest {
            gear_type: None,
            teeth: 30,
            face_width: None,
            centre: spur.centre.clone(),
            bore_oversize: 0.2,
            tooth_chamfer: 0.0,
            root_fillet: true,
        };
        let partners = [
            crate::mesh::mesh_partner(&spur, &req).unwrap(),
            crate::internal::ring_partner(&spur, &PartnerRequest { teeth: 60, ..req.clone() }, 5.0).unwrap(),
            crate::rack_pair::rack_partner(&spur, &PartnerRequest { teeth: 10, ..req.clone() }, 12.0).unwrap(),
        ];
        for p in partners {
            assert_eq!((p.worm_diameter, p.thread_share, p.worm_starts, p.wheel_kind), (0.0, 0.0, 0, WheelKind::Strong));
        }
    }
}
