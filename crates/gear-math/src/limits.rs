//! The limits the plugin applies, by name, so that the manual can quote them.
//!
//! `GearSpec::validate` (spec.rs) and `warnings` apply these constants, and so do the partner rules
//! that repeat a range (`mesh::teeth_for_ratio`, the smallest ring's search in `internal`, the
//! shortest rack's search in `rack_pair`). The tests below hold each limit to the rule: accepted
//! at its value and refused just past it.
//!
//! Limits quoted as they already are elsewhere: `spec::{MAX_TIP_DIAMETER, MAX_TWIST_TURNS}`,
//! `pockets::{MIN_HOLE_DIAMETER, MIN_RING_WIDTH, POCKET_CLEARANCE}`,
//! `dims::stated_least_ring_backlash(module)`, and the shortest arc SolidCraft builds,
//! `outline::{MIN_ARC_CHORD, MIN_ARC_SWEEP}` (a gear whose tip or root arc would be shorter is
//! refused as teeth that come to a point or spaces that close).

/// Module, mm.
pub const MODULE_MIN: f64 = 0.3;
pub const MODULE_MAX: f64 = 20.0;
/// Teeth of a spur, helical, herringbone or double helical gear.
pub const TEETH_MIN: u32 = 4;
pub const TEETH_MAX: u32 = 400;
/// Teeth of a ring gear. Its most is the wheels' most (a test holds them equal).
pub const RING_TEETH_MIN: u32 = 10;
pub const RING_TEETH_MAX: u32 = 400;
/// Teeth of a rack.
pub const RACK_TEETH_MIN: u32 = 4;
pub const RACK_TEETH_MAX: u32 = 200;
/// Pressure angle, degrees.
pub const PRESSURE_ANGLE_MIN: f64 = 14.5;
pub const PRESSURE_ANGLE_MAX: f64 = 30.0;
/// Helix angle, degrees (from 0).
pub const HELIX_ANGLE_MAX: f64 = 45.0;
/// Face width, mm (above 0).
pub const FACE_WIDTH_MAX: f64 = 500.0;
/// The groove of a double helical gear, mm.
pub const GROOVE_WIDTH_MIN: f64 = 0.5;
/// Each tooth row of a double helical gear, (face width - groove width) / 2, mm.
pub const ROW_WIDTH_MIN: f64 = 1.0;
/// A manual profile shift, in modules.
pub const SHIFT_MIN: f64 = -0.6;
pub const SHIFT_MAX: f64 = 1.0;
/// Addendum and dedendum, in modules; the dedendum is at least the addendum plus this much.
pub const ADDENDUM_MAX: f64 = 1.5;
pub const DEDENDUM_MAX: f64 = 2.0;
pub const DEDENDUM_OVER_ADDENDUM: f64 = 0.1;
/// Backlash and bore oversize, mm (from 0).
pub const BACKLASH_MAX: f64 = 1.0;
pub const BORE_OVERSIZE_MAX: f64 = 1.0;
/// A tooth chamfer stays below this many modules.
pub const CHAMFER_PER_MODULE: f64 = 0.4;
/// Spokes or holes of the body.
pub const BODY_COUNT_MIN: u32 = 3;
pub const BODY_COUNT_MAX: u32 = 12;
/// A hub's diameter exceeds the bore by more than this, mm.
pub const HUB_OVER_BORE: f64 = 2.0;
/// A set screw needs a hub at least the screw's diameter plus this high, mm.
pub const SET_SCREW_HUB_EXTRA: f64 = 3.0;
/// A nut trap needs a hub wall of at least the nut's thickness plus this, mm.
pub const NUT_WALL_EXTRA: f64 = 2.0;
/// A keyway ends at least this far inside the hub, mm.
pub const KEYWAY_HUB_MARGIN: f64 = 1.0;
/// A rack is at least this much taller than its teeth, mm.
pub const RACK_OVER_TEETH: f64 = 1.0;
/// Warnings: a tip land under this (mm), a module under this, a printed width under this (mm).
pub const THIN_TIP: f64 = 0.4;
pub const SMALL_MODULE: f64 = 0.8;
pub const THIN_FACE: f64 = 0.4;

// Worms and worm wheels (0.4.0). Each was set from builds on real solids, recorded in
// docs/reference/commands.md, "Worm gears (0.4.0 feasibility)".

/// Starts (threads) of a worm: worms of 1 to 4 starts built valid at 6 and 10 modules across.
pub const WORM_STARTS_MIN: u32 = 1;
pub const WORM_STARTS_MAX: u32 = 4;
/// The most starts of a worm under a strong (throated) wheel: with 1 start SolidCraft built 89 of
/// the 90 strong wheels tried; with 2 starts it refused 13 of 90 (at 3 planes and at 5, with
/// nothing in common), and the turntable's 2-start wheel of 3 planes touches its worm; none for 3
/// or 4 starts built. The plain wheel serves worms of more starts.
pub const STRONG_WHEEL_STARTS_MAX: u32 = 1;
/// A worm's axial module, mm: the 1.25 pair builds and runs clear (0.034 mm apart at the closest);
/// module 5 builds (with 5 planes) in about a minute and runs clear.
pub const WORM_MODULE_MIN: f64 = 1.25;
pub const WORM_MODULE_MAX: f64 = 5.0;
/// A worm's pitch diameter in axial modules: 6 modules built for 1 to 4 starts, 20 modules for 1
/// and 4 starts (the worm alone).
pub const WORM_DIAMETER_MODULES_MIN: f64 = 6.0;
pub const WORM_DIAMETER_MODULES_MAX: f64 = 20.0;
/// The steepest thread, degrees of lead angle: the coil built 53° and 63° cleanly; 45 is one step
/// under, and the plain wheel's helix limit (its helix is the lead angle). A guard, not a limit a
/// worm reaches: with at most `WORM_STARTS_MAX` starts and at least `WORM_DIAMETER_MODULES_MIN`
/// modules across, the steepest worm is 33.7°.
pub const LEAD_ANGLE_MAX: f64 = 45.0;
/// The longest worm, in leads (turns of one thread): 20 turns built in 6 s.
pub const WORM_TURNS_MAX: f64 = 20.0;
/// The least wall between a worm's root and its bore cut, mm: a strength choice (worms built
/// with walls down to 0.93 mm).
pub const WORM_CORE_WALL_MIN: f64 = 2.0;
/// The share of the axial pitch the worm's thread takes at its pitch line.
pub const THREAD_SHARE_MIN: f64 = 0.40;
pub const THREAD_SHARE_MAX: f64 = 0.50;
/// Warning: a worm's thread tip land under this, mm (two perimeters of a 0.4 mm nozzle).
pub const THIN_THREAD_TIP: f64 = 0.8;
/// Teeth of a worm wheel: 80 built with 3 and 5 planes; 12 (at 25°) is the fewest built and run
/// clear, and the least for a pressure angle never goes below it.
pub const WORM_WHEEL_TEETH_MAX: u32 = 80;
pub const WORM_WHEEL_TEETH_FLOOR: u32 = 12;
/// A worm wheel's width, at most this many times its worm's tip diameter: a 15 mm wheel (0.68
/// tip diameters) met its thread within 0.047 ± 0.01 mm at every height.
pub const WHEEL_WIDTH_PER_TIP_DIAMETER: f64 = 0.7;
/// A strong wheel wider than this (mm) is built from 5 planes instead of 3.
pub const WHEEL_FIVE_PLANES_WIDTH: f64 = 12.0;
/// The fewest teeth of a strong wheel of 5 planes (wider than `WHEEL_FIVE_PLANES_WIDTH`): the one
/// 1-start wheel SolidCraft refused had 12 teeth and 5 planes (module 2 at 25°); every 5-plane
/// wheel tried from 17 teeth up built (z17 at 20° for modules 1.25 to 5, z17 at 25° for module 2,
/// z24 and more at both).
pub const WHEEL_FIVE_PLANES_TEETH_MIN: u32 = 17;
/// The strong wheel's outer planes lie this far past each face, mm.
pub const WHEEL_PLANE_OVERREACH: f64 = 0.3;
/// The strong wheel's outer radius is its pitch radius plus this many normal modules.
pub const WHEEL_OUTER_ADDENDUM: f64 = 1.5;
/// The least backlash of a strong wheel, mm: every pair built at 0.1 stayed 0.024 mm apart or more.
pub const STRONG_WHEEL_BACKLASH_MIN: f64 = 0.1;
/// About how long SolidCraft takes to build a strong wheel, with 3 planes and with 5: a fixed
/// time in seconds (`STRONG_WHEEL_SECONDS_BASE`) plus this many seconds a tooth (most of it the
/// union of the sectors; quoted by the preview's note, rounded up to 5 s). Fitted to the build
/// table of commands.md (1 start) so that it is never more than a third under any measured wheel
/// (the small 5-plane wheels take far longer a tooth than the large ones: m2 z17 at 25° 15.5 mm
/// wide about 100 s, m2 z80 86 to 118 s), nor under the whole Mate run of the turntable wheel
/// (55 to 72 s), and no more than about half over the largest.
pub const STRONG_WHEEL_SECONDS_PER_TOOTH: [f64; 2] = [0.7, 1.0];
/// The fixed part of a strong wheel's time, seconds, with 3 planes and with 5
/// (`STRONG_WHEEL_SECONDS_PER_TOOTH`).
pub const STRONG_WHEEL_SECONDS_BASE: [f64; 2] = [21.0, 50.0];
/// About how long SolidCraft takes to move or turn a strong wheel that is already built, seconds:
/// an edit that moves one to fit (a worm made longer, a wheel of other teeth or width, a new
/// thread) takes this much more than the wheel's own build, if any. Measured on solidcraft-cli
/// 0.53.0 with the turntable pair: a new pitch diameter (the wheel calculated again and moved)
/// 105 to 107 s against 50 s quoted for the build; a longer worm (the wheel moved along it) 70 to
/// 75 s; a worm of 2 starts (the wheel rebuilt plain and moved) 70 to 75 s.
pub const STRONG_WHEEL_MOVE_SECONDS: f64 = 55.0;
/// The lead angle under which a worm is likely to hold its wheel, degrees (a literature figure,
/// not measured; quoted by the manual's caution).
pub const SELF_HOLDING_LEAD_ANGLE: f64 = 6.0;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spec::{Bore, BodyStyle, Form, GearSpec, GearType, SetScrew, ShiftMode, WheelKind};

    fn d() -> GearSpec {
        GearSpec::default()
    }

    fn ring() -> GearSpec {
        GearSpec { gear_type: GearType::Ring, teeth: 60, ring_rim: 5.0, ..d() }
    }

    fn rack() -> GearSpec {
        GearSpec { gear_type: GearType::Rack, teeth: 10, rack_height: 12.0, form: Form::Straight, ..d() }
    }

    fn double_helical() -> GearSpec {
        GearSpec { gear_type: GearType::DoubleHelical, face_width: 10.0, groove_width: 3.0, ..d() }
    }

    fn accepted(s: GearSpec) {
        assert_eq!(s.validate(), Ok(()), "{s:?}");
    }

    fn refused(s: GearSpec) -> &'static str {
        s.validate().unwrap_err().field
    }

    /// A spur gear m2 z20 with a round bore of 5 mm (cut at 5.2 with the default oversize) and a hub.
    fn with_hub(hub_d: f64, hub_h: f64) -> GearSpec {
        let mut s = d();
        s.centre.bore = Bore::Round { d: 5.0 };
        s.centre.hub = Some((hub_d, hub_h));
        s
    }

    /// A ring takes as many teeth as a wheel: the smallest ring's search and Mate's partner range
    /// rely on it, so the two may not drift apart unnoticed.
    #[test]
    fn a_ring_has_at_most_a_wheels_teeth() {
        assert_eq!(RING_TEETH_MAX, TEETH_MAX);
    }

    /// The worm limits that lean on others: the strong wheel's starts are a worm's, a worm wheel's
    /// teeth a wheel's, and the plain wheel (helix = the lead angle) must stay a valid helical gear.
    #[test]
    fn the_worm_limits_sit_inside_the_others() {
        assert!((WORM_STARTS_MIN..=WORM_STARTS_MAX).contains(&STRONG_WHEEL_STARTS_MAX));
        const {
            assert!(TEETH_MIN <= WORM_WHEEL_TEETH_FLOOR && WORM_WHEEL_TEETH_MAX <= TEETH_MAX);
            assert!(LEAD_ANGLE_MAX <= HELIX_ANGLE_MAX);
            assert!(MODULE_MIN <= WORM_MODULE_MIN && WORM_MODULE_MAX <= MODULE_MAX);
            assert!(THREAD_SHARE_MIN < THREAD_SHARE_MAX && THREAD_SHARE_MAX <= 0.5);
            assert!(STRONG_WHEEL_BACKLASH_MIN <= BACKLASH_MAX);
        }
    }

    #[test]
    fn limits_are_the_rules_validate_applies() {
        // module, at z20: 440 mm across at the largest
        accepted(GearSpec { module: MODULE_MAX, ..d() });
        assert_eq!(refused(GearSpec { module: MODULE_MAX + 0.01, ..d() }), "module");
        accepted(GearSpec { module: MODULE_MIN, ..d() });
        assert_eq!(refused(GearSpec { module: MODULE_MIN - 0.01, ..d() }), "module");

        // teeth of a wheel, a ring and a rack
        accepted(GearSpec { teeth: TEETH_MAX, module: 1.0, ..d() });
        assert_eq!(refused(GearSpec { teeth: TEETH_MAX + 1, module: 1.0, ..d() }), "teeth");
        // four teeth come to a point unless they are short
        accepted(GearSpec { teeth: TEETH_MIN, addendum: 0.5, ..d() });
        assert_eq!(refused(GearSpec { teeth: TEETH_MIN - 1, addendum: 0.5, ..d() }), "teeth");
        accepted(GearSpec { teeth: RING_TEETH_MIN, ..ring() });
        assert_eq!(refused(GearSpec { teeth: RING_TEETH_MIN - 1, ..ring() }), "teeth");
        accepted(GearSpec { teeth: RING_TEETH_MAX, module: 1.0, ..ring() });
        assert_eq!(refused(GearSpec { teeth: RING_TEETH_MAX + 1, module: 1.0, ..ring() }), "teeth");
        accepted(GearSpec { teeth: RACK_TEETH_MIN, ..rack() });
        assert_eq!(refused(GearSpec { teeth: RACK_TEETH_MIN - 1, ..rack() }), "teeth");
        accepted(GearSpec { teeth: RACK_TEETH_MAX, module: 1.0, ..rack() });
        assert_eq!(refused(GearSpec { teeth: RACK_TEETH_MAX + 1, module: 1.0, ..rack() }), "teeth");

        // pressure angle, helix angle, face width
        accepted(GearSpec { pressure_angle_deg: PRESSURE_ANGLE_MIN, ..d() });
        assert_eq!(refused(GearSpec { pressure_angle_deg: PRESSURE_ANGLE_MIN - 0.1, ..d() }), "pressure_angle");
        accepted(GearSpec { pressure_angle_deg: PRESSURE_ANGLE_MAX, ..d() });
        assert_eq!(refused(GearSpec { pressure_angle_deg: PRESSURE_ANGLE_MAX + 0.1, ..d() }), "pressure_angle");
        let helical = GearSpec { gear_type: GearType::Helical, ..d() };
        accepted(GearSpec { helix_angle_deg: HELIX_ANGLE_MAX, ..helical.clone() });
        assert_eq!(refused(GearSpec { helix_angle_deg: HELIX_ANGLE_MAX + 0.1, ..helical }), "helix_angle");
        accepted(GearSpec { face_width: FACE_WIDTH_MAX, ..d() });
        assert_eq!(refused(GearSpec { face_width: FACE_WIDTH_MAX + 0.1, ..d() }), "face_width");

        // a double helical gear's groove and rows (face width 10)
        accepted(GearSpec { groove_width: GROOVE_WIDTH_MIN, ..double_helical() });
        assert_eq!(refused(GearSpec { groove_width: GROOVE_WIDTH_MIN - 0.01, ..double_helical() }), "groove_width");
        accepted(GearSpec { groove_width: 10.0 - 2.0 * ROW_WIDTH_MIN, ..double_helical() });
        assert_eq!(refused(GearSpec { groove_width: 10.0 - 2.0 * ROW_WIDTH_MIN + 0.1, ..double_helical() }), "groove_width");

        // profile shift, at 30 teeth
        let shifted = |x| GearSpec { teeth: 30, shift: ShiftMode::Manual(x), ..d() };
        accepted(shifted(SHIFT_MIN));
        assert_eq!(refused(shifted(SHIFT_MIN - 0.01)), "profile_shift");
        accepted(shifted(SHIFT_MAX));
        assert_eq!(refused(shifted(SHIFT_MAX + 0.01)), "profile_shift");

        // addendum and dedendum, in modules
        accepted(GearSpec { addendum: ADDENDUM_MAX, dedendum: 1.75, ..d() });
        assert_eq!(refused(GearSpec { addendum: ADDENDUM_MAX + 0.01, dedendum: 1.75, ..d() }), "addendum");
        accepted(GearSpec { dedendum: DEDENDUM_MAX, ..d() });
        assert_eq!(refused(GearSpec { dedendum: DEDENDUM_MAX + 0.01, ..d() }), "dedendum");
        accepted(GearSpec { addendum: 1.0, dedendum: 1.0 + DEDENDUM_OVER_ADDENDUM, ..d() });
        assert_eq!(refused(GearSpec { addendum: 1.0, dedendum: 1.0 + DEDENDUM_OVER_ADDENDUM - 0.01, ..d() }), "dedendum");

        // fit for printing (backlash at module 5, where a full millimetre leaves the tips a land)
        let mut s = GearSpec { module: 5.0, ..d() };
        s.print.backlash = BACKLASH_MAX;
        accepted(s.clone());
        s.print.backlash = BACKLASH_MAX + 0.01;
        assert_eq!(refused(s), "backlash");
        let mut s = d();
        s.print.bore_oversize = BORE_OVERSIZE_MAX;
        accepted(s.clone());
        s.print.bore_oversize = BORE_OVERSIZE_MAX + 0.01;
        assert_eq!(refused(s), "bore_oversize");
        // the chamfer must be below 0.4 module: 0.8 mm at module 2
        let mut s = d();
        s.print.tooth_chamfer = CHAMFER_PER_MODULE * 2.0 - 0.01;
        accepted(s.clone());
        s.print.tooth_chamfer = CHAMFER_PER_MODULE * 2.0;
        assert_eq!(refused(s), "tooth_chamfer");

        // spokes or holes, at m2 z60 with a rim of 3 mm (twelve spokes meet at the centre: holes)
        let body = |body| {
            let mut s = GearSpec { teeth: 60, ..d() };
            s.centre.body = body;
            s.centre.rim_thickness = 3.0;
            s
        };
        accepted(body(BodyStyle::Spokes { count: BODY_COUNT_MIN }));
        assert_eq!(refused(body(BodyStyle::Spokes { count: BODY_COUNT_MIN - 1 })), "body_count");
        accepted(body(BodyStyle::Holes { count: BODY_COUNT_MAX }));
        assert_eq!(refused(body(BodyStyle::Holes { count: BODY_COUNT_MAX + 1 })), "body_count");

        // the hub must exceed the 5 mm bore by more than 2 mm (the rule counts a round bore without
        // its oversize: centre::bore_size)
        accepted(with_hub(5.0 + HUB_OVER_BORE + 0.1, 5.0));
        assert_eq!(refused(with_hub(5.0 + HUB_OVER_BORE, 5.0)), "hub_diameter");

        // an M3 set screw needs a hub 3 + 3 mm high
        let mut s = with_hub(16.0, 3.0 + SET_SCREW_HUB_EXTRA);
        s.centre.set_screw = SetScrew::M3;
        accepted(s.clone());
        s.centre.hub = Some((16.0, 3.0 + SET_SCREW_HUB_EXTRA - 0.1));
        assert_eq!(refused(s), "set_screw");

        // an M3 nut (2.4 mm thick) needs a hub wall of 2.4 + 2 mm round the 5 mm bore
        let nut_trap = |hub_d: f64| {
            let mut s = with_hub(hub_d, 10.0);
            s.centre.set_screw = SetScrew::M3;
            s.centre.nut_trap = true;
            s
        };
        accepted(nut_trap(5.0 + 2.0 * (2.4 + NUT_WALL_EXTRA) + 0.1));
        assert_eq!(refused(nut_trap(5.0 + 2.0 * (2.4 + NUT_WALL_EXTRA) - 0.1)), "nut_trap");

        // a keyway in a 5 mm bore (2.6 mm to its edge) must end 1 mm inside a 16 mm hub
        let keyway = |depth| {
            let mut s = with_hub(16.0, 5.0);
            s.centre.keyway = Some((2.0, depth));
            s
        };
        accepted(keyway(8.0 - KEYWAY_HUB_MARGIN - 2.6 - 0.01));
        assert_eq!(refused(keyway(8.0 - KEYWAY_HUB_MARGIN - 2.6 + 0.01)), "keyway_depth");

        // a rack m2 must be 1 mm taller than its 4.5 mm teeth
        accepted(GearSpec { module: 2.0, rack_height: 4.5 + RACK_OVER_TEETH, ..rack() });
        assert_eq!(refused(GearSpec { module: 2.0, rack_height: 4.5 + RACK_OVER_TEETH - 0.1, ..rack() }), "rack_height");

        // a worm: the turntable's (module 2, d1 20, 40 mm long, 25°, share 0.45, backlash 0.1)
        use crate::worm::{thread, turntable_worm as worm};
        accepted(worm(WORM_STARTS_MIN));
        assert_eq!(refused(worm(WORM_STARTS_MIN - 1)), "starts");
        accepted(worm(WORM_STARTS_MAX));
        assert_eq!(refused(worm(WORM_STARTS_MAX + 1)), "starts");
        // its axial module, at 10 modules across
        let module = |m: f64| GearSpec { module: m, worm_diameter: 10.0 * m, ..worm(1) };
        accepted(module(WORM_MODULE_MIN));
        assert_eq!(refused(GearSpec { module: WORM_MODULE_MIN - 0.01, ..module(WORM_MODULE_MIN) }), "module");
        accepted(module(WORM_MODULE_MAX));
        assert_eq!(refused(GearSpec { module: WORM_MODULE_MAX + 0.01, ..module(WORM_MODULE_MAX) }), "module");
        // its pitch diameter in modules
        let across = |d: f64| GearSpec { worm_diameter: d, ..worm(1) };
        accepted(across(2.0 * WORM_DIAMETER_MODULES_MIN));
        assert_eq!(refused(across(2.0 * WORM_DIAMETER_MODULES_MIN - 0.01)), "worm_diameter");
        accepted(across(2.0 * WORM_DIAMETER_MODULES_MAX));
        assert_eq!(refused(across(2.0 * WORM_DIAMETER_MODULES_MAX + 0.01)), "worm_diameter");
        // the steepest thread the ranges allow (4 starts on 6 modules) is under the lead angle limit
        let steepest = GearSpec { worm_diameter: 2.0 * WORM_DIAMETER_MODULES_MIN, ..worm(WORM_STARTS_MAX) };
        accepted(steepest.clone());
        assert!(thread(&steepest).lead_angle.to_degrees() < LEAD_ANGLE_MAX);
        // its thread share
        accepted(GearSpec { thread_share: THREAD_SHARE_MIN, ..worm(1) });
        assert_eq!(refused(GearSpec { thread_share: THREAD_SHARE_MIN - 0.001, ..worm(1) }), "thread_share");
        accepted(GearSpec { thread_share: THREAD_SHARE_MAX, ..worm(1) });
        assert_eq!(refused(GearSpec { thread_share: THREAD_SHARE_MAX + 0.001, ..worm(1) }), "thread_share");
        // its length, in leads (6.283185 mm)
        let lead = thread(&worm(1)).lead;
        accepted(GearSpec { face_width: WORM_TURNS_MAX * lead, ..worm(1) });
        assert_eq!(refused(GearSpec { face_width: WORM_TURNS_MAX * lead + 0.01, ..worm(1) }), "worm_length");
        // the core wall under its thread (root radius 7.512407, bore oversize 0.2)
        let mut bored = worm(1);
        bored.centre.bore = Bore::Round { d: 2.0 * (thread(&bored).rf1 - WORM_CORE_WALL_MIN) - 0.2 };
        accepted(bored.clone());
        bored.centre.bore = Bore::Round { d: 2.0 * (thread(&bored).rf1 - WORM_CORE_WALL_MIN) - 0.2 + 0.01 };
        assert_eq!(refused(bored), "bore_diameter");

        // its worm wheel (40 teeth, 12 mm wide, strong)
        let req = crate::mesh::PartnerRequest {
            gear_type: None,
            teeth: 40,
            face_width: None,
            centre: d().centre,
            bore_oversize: 0.2,
            tooth_chamfer: 0.0,
            root_fillet: true,
        };
        let wheel = |starts: u32, kind: WheelKind| crate::worm::wheel_for(&worm(starts), &req, kind).unwrap();
        let strong = wheel(1, WheelKind::Strong);
        accepted(GearSpec { teeth: WORM_WHEEL_TEETH_FLOOR, ..strong.clone() });
        assert_eq!(refused(GearSpec { teeth: WORM_WHEEL_TEETH_FLOOR - 1, ..strong.clone() }), "teeth");
        accepted(GearSpec { teeth: WORM_WHEEL_TEETH_MAX, ..strong.clone() });
        assert_eq!(refused(GearSpec { teeth: WORM_WHEEL_TEETH_MAX + 1, ..strong.clone() }), "teeth");
        let widest = WHEEL_WIDTH_PER_TIP_DIAMETER * 2.0 * thread(&strong).ra1;
        accepted(GearSpec { face_width: widest, ..strong.clone() });
        assert_eq!(refused(GearSpec { face_width: widest + 0.01, ..strong.clone() }), "face_width");
        let mut s = strong.clone();
        s.print.backlash = STRONG_WHEEL_BACKLASH_MIN;
        accepted(s.clone());
        s.print.backlash = STRONG_WHEEL_BACKLASH_MIN - 0.01;
        assert_eq!(refused(s), "backlash");
        accepted(wheel(STRONG_WHEEL_STARTS_MAX, WheelKind::Strong));
        let more = wheel(STRONG_WHEEL_STARTS_MAX + 1, WheelKind::Plain);
        accepted(more.clone());
        assert_eq!(refused(GearSpec { wheel_kind: WheelKind::Strong, ..more }), "wheel_kind");
        let e = GearSpec { wheel_kind: WheelKind::Strong, ..wheel(STRONG_WHEEL_STARTS_MAX + 1, WheelKind::Plain) }.validate().unwrap_err();
        assert_eq!(e.reason, "the strong wheel is made for 1-start worms: choose the plain wheel, or a worm of 1 start");
        // a strong wheel wider than this gets 5 planes
        assert_eq!(crate::worm::plane_count(WHEEL_FIVE_PLANES_WIDTH), 3);
        assert_eq!(crate::worm::plane_count(WHEEL_FIVE_PLANES_WIDTH + 0.01), 5);
        // and 5 planes need at least 17 teeth; fewer are built from 3, up to 12 mm wide
        let five = |teeth: u32, face_width: f64| GearSpec { teeth, face_width, ..strong.clone() };
        accepted(five(WHEEL_FIVE_PLANES_TEETH_MIN, WHEEL_FIVE_PLANES_WIDTH + 0.01));
        accepted(five(WHEEL_FIVE_PLANES_TEETH_MIN - 1, WHEEL_FIVE_PLANES_WIDTH));
        let e = five(WHEEL_FIVE_PLANES_TEETH_MIN - 1, WHEEL_FIVE_PLANES_WIDTH + 0.01).validate().unwrap_err();
        assert_eq!(
            (e.field, e.reason.as_str()),
            ("face_width", "a strong wheel of fewer than 17 teeth may be at most 12 mm wide: make it at most 12 mm wide, or give it more teeth")
        );
        // the plain wheel has no such bound
        accepted(GearSpec { wheel_kind: WheelKind::Plain, ..five(WHEEL_FIVE_PLANES_TEETH_MIN - 1, 16.0) });
    }

    /// The worm limits as docs/limits.md quotes them.
    #[test]
    fn the_limits_page_quotes_the_worm_limits() {
        let text = include_str!("../../../docs/limits.md");
        for quoted in [
            format!("{WORM_STARTS_MIN} to {WORM_STARTS_MAX} starts"),
            format!("axial module of {WORM_MODULE_MIN} to {WORM_MODULE_MAX}"),
            format!("pitch diameter of {WORM_DIAMETER_MODULES_MIN} to {WORM_DIAMETER_MODULES_MAX} axial modules"),
            format!("lead angle up to {LEAD_ANGLE_MAX}°"),
            format!("thread share of {THREAD_SHARE_MIN} to {THREAD_SHARE_MAX}"),
            format!("at most {WORM_TURNS_MAX} leads"),
            format!("core wall of at least {WORM_CORE_WALL_MIN} mm"),
            format!("thread tip under {THIN_THREAD_TIP} mm"),
            format!("{WORM_WHEEL_TEETH_FLOOR} to {WORM_WHEEL_TEETH_MAX} teeth"),
            format!("at most {WHEEL_WIDTH_PER_TIP_DIAMETER} times its worm's tip diameter"),
            format!("made for {STRONG_WHEEL_STARTS_MAX}-start worms only"),
            format!("backlash of at least {STRONG_WHEEL_BACKLASH_MIN} mm"),
            format!("wider than {WHEEL_FIVE_PLANES_WIDTH} mm (5 planes) at least {WHEEL_FIVE_PLANES_TEETH_MIN} teeth"),
        ] {
            assert!(text.contains(&quoted), "limits.md does not say {quoted:?}");
        }
    }

    /// The worm figures docs/limits.md and the README quote besides the limits above: the
    /// self-holding lead angle, the default worm's lead angle, the preview's estimate for the
    /// default wheel and the time an edit adds to move a strong wheel.
    #[test]
    fn the_documents_quote_the_worm_figures() {
        use crate::spec::WheelKind;
        let lead = crate::worm::lead_angle(2.0, 1, 20.0).to_degrees();
        let default_lead = format!("{:.1}°", lead);
        let wheel = GearSpec { teeth: 40, face_width: 12.0, wheel_kind: WheelKind::Strong, ..GearSpec::default() };
        let estimate = crate::wheel_sections::strong_wheel_seconds(&wheel);
        let at_20 = GearSpec { pressure_angle_deg: 20.0, ..crate::worm::turntable_worm(1) };
        let least_20 = crate::wheel_sections::least_wheel_teeth(&at_20);
        let limits = include_str!("../../../docs/limits.md");
        for quoted in [
            format!("lead angle is under about {SELF_HOLDING_LEAD_ANGLE}° (the default worm's is {default_lead})"),
            format!("({estimate} s for the default 40 teeth)"),
            format!("takes SolidCraft about {STRONG_WHEEL_MOVE_SECONDS} s more"),
            format!("a worm wheel has {WORM_WHEEL_TEETH_FLOOR} to {WORM_WHEEL_TEETH_MAX} teeth (more at a pressure angle of 20°, where its teeth would be undercut: {least_20})"),
        ] {
            assert!(limits.contains(&quoted), "limits.md does not say {quoted:?}");
        }
        let readme = include_str!("../../../README.md");
        for quoted in [
            format!("a worm has {WORM_STARTS_MIN} to {WORM_STARTS_MAX} starts and an axial module of {WORM_MODULE_MIN} to {WORM_MODULE_MAX}"),
            format!("its wheel has {WORM_WHEEL_TEETH_FLOOR} to {WORM_WHEEL_TEETH_MAX} teeth (at least {least_20} at a pressure angle of 20°)"),
            format!("made for {STRONG_WHEEL_STARTS_MAX}-start worms only (a worm of {} to {WORM_STARTS_MAX} starts", STRONG_WHEEL_STARTS_MAX + 1),
            format!("wider than {WHEEL_FIVE_PLANES_WIDTH} mm needs at least {WHEEL_FIVE_PLANES_TEETH_MIN} teeth"),
            format!("under about {SELF_HOLDING_LEAD_ANGLE}°, as the default's {default_lead}"),
            format!("with the default {STRONG_WHEEL_STARTS_MAX}-start worm and a 40-tooth wheel the worm turns 40 times"),
        ] {
            assert!(readme.contains(&quoted), "README.md does not say {quoted:?}");
        }
        let usage = include_str!("../../../docs/usage.md");
        for quoted in [
            format!("a worm's axial module {WORM_MODULE_MIN} to {WORM_MODULE_MAX}"),
            format!("| {WORM_STARTS_MIN} to {WORM_STARTS_MAX}; the strong wheel {STRONG_WHEEL_STARTS_MAX} only |"),
            format!("| {WORM_DIAMETER_MODULES_MIN} to {WORM_DIAMETER_MODULES_MAX} axial modules; the lead angle at most {LEAD_ANGLE_MAX}° |"),
            format!("| {THREAD_SHARE_MIN} to {THREAD_SHARE_MAX}; a thread tip under {THIN_THREAD_TIP} mm is warned |"),
            format!("at most {WHEEL_WIDTH_PER_TIP_DIAMETER} times its worm's tip diameter, and a strong one wider than {WHEEL_FIVE_PLANES_WIDTH} mm at least {WHEEL_FIVE_PLANES_TEETH_MIN} teeth"),
            format!("| at most {WORM_TURNS_MAX} leads;"),
            format!("strong: backlash at least {STRONG_WHEEL_BACKLASH_MIN} mm"),
            format!("a core wall of at least {WORM_CORE_WALL_MIN} mm under its thread's root"),
            format!("a thread tip under {THIN_THREAD_TIP} mm wide (`thin_thread_tip`)"),
            format!("the top of its thread is under {THIN_THREAD_TIP} mm wide"),
            format!("a lead angle of {:.2}°", lead),
        ] {
            assert!(usage.contains(&quoted), "usage.md does not say {quoted:?}");
        }
    }

    /// The worm limits that the reference quotes but no rule holds yet are quoted from their
    /// constants (`WHEEL_PLANE_OVERREACH` and `WHEEL_OUTER_ADDENDUM` are also held by the wheel
    /// sections' tests, `LEAD_ANGLE_MAX` by the rule of a worm's pitch diameter).
    #[test]
    fn the_reference_quotes_the_worm_limits() {
        let text = include_str!("../../../docs/reference/commands.md");
        for quoted in [
            format!("`WHEEL_PLANE_OVERREACH` {WHEEL_PLANE_OVERREACH} mm"),
            format!("`WHEEL_OUTER_ADDENDUM` {WHEEL_OUTER_ADDENDUM}\nnormal modules"),
            format!("`SELF_HOLDING_LEAD_ANGLE` {SELF_HOLDING_LEAD_ANGLE}°"),
            format!("`LEAD_ANGLE_MAX` {LEAD_ANGLE_MAX}"),
            format!("`STRONG_WHEEL_STARTS_MAX` {STRONG_WHEEL_STARTS_MAX}"),
            format!("`WHEEL_FIVE_PLANES_TEETH_MIN` {WHEEL_FIVE_PLANES_TEETH_MIN}"),
            format!("`STRONG_WHEEL_SECONDS_BASE` [{}, {}] s", STRONG_WHEEL_SECONDS_BASE[0], STRONG_WHEEL_SECONDS_BASE[1]),
            format!("`STRONG_WHEEL_SECONDS_PER_TOOTH` [{}, {}] s a tooth", STRONG_WHEEL_SECONDS_PER_TOOTH[0], STRONG_WHEEL_SECONDS_PER_TOOTH[1]),
            format!("`STRONG_WHEEL_MOVE_SECONDS` {STRONG_WHEEL_MOVE_SECONDS} s"),
            format!("{} points a side, at radii i² / {}²", crate::wheel_sections::RADII + 1, crate::wheel_sections::RADII),
        ] {
            assert!(text.contains(&quoted), "commands.md does not say {quoted:?}");
        }
    }

    #[test]
    fn warnings_use_the_limits() {
        use crate::dims::cyl_dims;
        use crate::warnings::warnings;
        let codes = |s: &GearSpec| -> Vec<&'static str> {
            assert_eq!(s.validate(), Ok(()), "{s:?}");
            warnings(s, &cyl_dims(s)).iter().map(|w| w.code).collect()
        };
        let small = |module| GearSpec { module, teeth: 40, shift: ShiftMode::Auto, ..d() };
        assert!(codes(&small(SMALL_MODULE - 0.01)).contains(&"small_module"));
        assert!(!codes(&small(SMALL_MODULE)).contains(&"small_module"));
        assert!(codes(&GearSpec { face_width: THIN_FACE - 0.01, ..d() }).contains(&"thin_face"));
        assert!(!codes(&GearSpec { face_width: THIN_FACE, ..d() }).contains(&"thin_face"));
        // the worm's tip land, 0.45 π 2 − 0.05 − 2 · 2 tan 25° at share 0.45: the share that leaves 0.8 mm
        let share = (THIN_THREAD_TIP + 0.05 + 4.0 * 25_f64.to_radians().tan()) / (2.0 * std::f64::consts::PI);
        let worm = |share| GearSpec { thread_share: share, ..crate::worm::turntable_worm(1) };
        assert!(codes(&worm(share - 1e-6)).contains(&"thin_thread_tip"));
        assert!(!codes(&worm(share + 1e-6)).contains(&"thin_thread_tip"));
    }
}
