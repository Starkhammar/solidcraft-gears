//! Worms and worm wheels: the worm's ZA thread (straight flanks in the axial section), the
//! helical stand-ins that place and phase a pair, and the pair's numbers. Lengths in mm, angles
//! in radians unless a name says degrees.
//!
//! A worm of `starts` threads, axial module m_x and pitch diameter d1 has the lead angle
//! tan γ = starts m_x / d1, the normal module m_n = m_x cos γ, the lead starts π m_x and the axial
//! pressure angle tan α_x = tan α_n / cos γ; its tip and root radii are r1 + ha m_n and
//! r1 − hf m_n. Its thread's axial thickness at radius ρ is
//! t(ρ) = share π m_x − backlash / 2 − 2 (ρ − r1) tan α_x.
//!
//! The worm wheel's transverse module is the worm's axial module, and its helix angle the worm's
//! lead angle, of the same hand: as a crossed helical pair at 90°, the worm is a helical gear of
//! `starts` teeth, normal module m_n and helix 90° − γ (`worm_as_helical`), the wheel one of
//! normal module m_n and helix γ (`plain_wheel`). Both are unshifted, so the centre distance is
//! r1 + r2.

use crate::crossed::crossed_geometry;
use crate::dims::cyl_dims;
use crate::limits::*;
use crate::mesh::PartnerRequest;
use crate::spec::{GearSpec, GearType, Hand, ShiftMode, SpecError, WheelKind};
use crate::wheel_sections::least_wheel_teeth;
use std::f64::consts::PI;

/// A worm's thread, or a worm wheel's worm's.
#[derive(Clone, Debug, PartialEq)]
pub struct Thread {
    /// Axial module.
    pub m_x: f64,
    /// Normal module, m_x cos γ.
    pub m_n: f64,
    pub starts: u32,
    /// The axial advance of one thread in one turn, starts π m_x.
    pub lead: f64,
    /// γ, radians.
    pub lead_angle: f64,
    /// Pitch radius.
    pub r1: f64,
    /// Tip radius, r1 + ha m_n.
    pub ra1: f64,
    /// Root radius, r1 − hf m_n.
    pub rf1: f64,
    /// tan of the axial pressure angle, tan α_n / cos γ.
    pub tan_ax: f64,
    /// Axial thickness of the thread at the pitch radius, share π m_x − backlash / 2.
    pub thickness: f64,
    /// Axial thickness of the thread at the tip radius.
    pub tip_land: f64,
    /// +1 for a right hand, −1 for a left hand.
    pub hand: f64,
}

impl Thread {
    /// The thread's axial thickness at radius `rho`.
    pub fn thickness_at(&self, rho: f64) -> f64 {
        self.thickness - 2.0 * (rho - self.r1) * self.tan_ax
    }

    /// The axial gap between two threads at the root radius: π m_x − t(r_f1).
    pub fn root_space(&self) -> f64 {
        PI * self.m_x - self.thickness_at(self.rf1)
    }
}

/// The lead angle of a worm, radians: atan(starts m_x / d1).
pub fn lead_angle(m_x: f64, starts: u32, d1: f64) -> f64 {
    (starts as f64 * m_x / d1).atan()
}

/// The thread of a worm, or of a worm wheel's worm (from the wheel's `module`, `worm_starts`,
/// `worm_diameter`, `thread_share`, pressure angle, addendum, dedendum, backlash and hand).
pub fn thread(spec: &GearSpec) -> Thread {
    let m_x = spec.module;
    let starts = spec.worm_starts;
    let d1 = spec.worm_diameter;
    let gamma = lead_angle(m_x, starts, d1);
    let m_n = m_x * gamma.cos();
    let r1 = d1 / 2.0;
    let tan_ax = spec.pressure_angle_deg.to_radians().tan() / gamma.cos();
    let thickness = spec.thread_share * PI * m_x - spec.print.backlash / 2.0;
    let ra1 = r1 + spec.addendum * m_n;
    let rf1 = r1 - spec.dedendum * m_n;
    Thread {
        m_x,
        m_n,
        starts,
        lead: starts as f64 * PI * m_x,
        lead_angle: gamma,
        r1,
        ra1,
        rf1,
        tan_ax,
        thickness,
        tip_land: thickness - 2.0 * (ra1 - r1) * tan_ax,
        hand: match spec.hand {
            Hand::Right => 1.0,
            Hand::Left => -1.0,
        },
    }
}

/// The section of thread `start` (0 to starts − 1) in the plane through the worm's axis, as
/// (radial, axial) points of a closed polygon, the first point repeated: the trapezoid between
/// ρ = r_f1 − 0.25 m_n (inside the core, so the thread joins it) and r_a1, centred on the axial
/// position start π m_x − lead, one lead below z 0, where the coil starts.
pub fn thread_section(spec: &GearSpec, start: u32) -> Vec<[f64; 2]> {
    let t = thread(spec);
    let centre = start as f64 * PI * t.m_x - t.lead;
    let inner = t.rf1 - 0.25 * t.m_n;
    let half_in = t.thickness_at(inner) / 2.0;
    let half_tip = t.tip_land / 2.0;
    vec![
        [inner, centre - half_in],
        [t.ra1, centre - half_tip],
        [t.ra1, centre + half_tip],
        [inner, centre + half_in],
        [inner, centre - half_in],
    ]
}

/// The worm's fields cleared, as for a gear of another type.
fn without_worm_fields(spec: GearSpec) -> GearSpec {
    GearSpec { worm_diameter: 0.0, thread_share: 0.0, worm_starts: 0, wheel_kind: WheelKind::Strong, ..spec }
}

/// The worm as a helical gear (not validated: its helix is steep): `starts` teeth, normal module
/// m_n, helix 90° − γ, the worm's hand; its pitch radius is the worm's. It places and phases the
/// pair with the crossed helical rules.
pub fn worm_as_helical(worm: &GearSpec) -> GearSpec {
    let t = thread(worm);
    without_worm_fields(GearSpec {
        gear_type: GearType::Helical,
        module: t.m_n,
        teeth: t.starts,
        helix_angle_deg: 90.0 - t.lead_angle.to_degrees(),
        shift: ShiftMode::None,
        ..worm.clone()
    })
}

/// The worm wheel as a standard helical gear: normal module m_n, helix γ, the wheel's hand, teeth
/// and width, unshifted. This is the plain wheel, and the strong wheel's stand-in for placing and
/// phasing. A helical gear is given back as it is (a wheel made with Create that a worm meshes with).
pub fn plain_wheel(wheel: &GearSpec) -> GearSpec {
    if wheel.gear_type != GearType::WormWheel {
        return wheel.clone();
    }
    let t = thread(wheel);
    without_worm_fields(GearSpec {
        gear_type: GearType::Helical,
        module: t.m_n,
        helix_angle_deg: t.lead_angle.to_degrees(),
        shift: ShiftMode::None,
        ..wheel.clone()
    })
}

/// The numbers of a worm pair.
#[derive(Clone, Debug, PartialEq)]
pub struct WormPair {
    /// r1 + r2, mm.
    pub centre_distance: f64,
    /// Wheel teeth / starts.
    pub ratio: f64,
    /// γ, radians.
    pub lead_angle: f64,
    /// The length of worm the wheel's tip circle reaches, 2 √((r2 + ha m_n)² − (a − r_a1)²), mm.
    pub length_needed: f64,
    /// The smaller gap between one part's tip circle and the other's root circle, mm.
    pub tip_clearance: f64,
}

/// The pair's numbers, without checking that the two mesh.
pub fn worm_geometry(worm: &GearSpec, wheel: &GearSpec) -> WormPair {
    let t = thread(worm);
    let w = plain_wheel(wheel);
    let r2 = cyl_dims(&w).pitch_r;
    let a = t.r1 + r2;
    let wheel_tip = r2 + w.addendum * w.module;
    WormPair {
        centre_distance: a,
        ratio: wheel.teeth as f64 / t.starts as f64,
        lead_angle: t.lead_angle,
        length_needed: 2.0 * (wheel_tip.powi(2) - (a - t.ra1).powi(2)).max(0.0).sqrt(),
        tip_clearance: crossed_geometry(&worm_as_helical(worm), &w).tip_clearance,
    }
}

fn refuse<T>(field: &'static str, reason: impl Into<String>) -> Result<T, SpecError> {
    Err(SpecError { field, reason: reason.into() })
}

/// Values closer than this count as the same.
const SAME: f64 = 1e-9;

/// `x` with at most 2 decimals, trailing zeros removed.
pub fn mm(x: f64) -> String {
    let s = format!("{x:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// The worm wheel tooth-count rule (`teeth`): from the least free of undercut on the working
/// sides (`least_wheel_teeth`) to `WORM_WHEEL_TEETH_MAX`.
pub(crate) fn check_wheel_teeth(wheel: &GearSpec) -> Result<(), SpecError> {
    check_teeth_from(wheel, least_wheel_teeth(wheel))
}

/// The tooth-count rule of `wheel` with `least` teeth at the fewest.
fn check_teeth_from(wheel: &GearSpec, least: u32) -> Result<(), SpecError> {
    if !(least..=WORM_WHEEL_TEETH_MAX).contains(&wheel.teeth) {
        return refuse(
            "teeth",
            format!(
                "a worm wheel needs {least} to {WORM_WHEEL_TEETH_MAX} teeth at a pressure angle of {}°",
                wheel.pressure_angle_deg
            ),
        );
    }
    Ok(())
}

/// The axial module and lead angle a wheel asks of its worm: a worm wheel's own, or a helical
/// gear's transverse module and helix angle.
fn wheel_thread_angles(wheel: &GearSpec) -> (f64, f64) {
    match wheel.gear_type {
        GearType::WormWheel => (wheel.module, thread(wheel).lead_angle),
        _ => {
            let beta = wheel.helix_angle_deg.to_radians();
            (wheel.module / beta.cos(), beta)
        }
    }
}

/// Checks that `wheel` (a worm wheel, or a helical gear made with Create) meshes with `worm`, and
/// gives the pair's numbers. The worm comes first whichever of the two was picked.
pub fn check_worm(worm: &GearSpec, wheel: &GearSpec) -> Result<WormPair, SpecError> {
    if worm.gear_type != GearType::Worm || !matches!(wheel.gear_type, GearType::WormWheel | GearType::Helical) {
        return refuse("type", "a worm drive needs a worm and a worm wheel or helical gear");
    }
    let (m_x, beta) = wheel_thread_angles(wheel);
    if (m_x - worm.module).abs() > SAME {
        return refuse(
            "module",
            format!("the wheel's transverse module ({}) must be the worm's axial module ({})", mm(m_x), mm(worm.module)),
        );
    }
    if (wheel.pressure_angle_deg - worm.pressure_angle_deg).abs() > SAME {
        return refuse("pressure_angle", "the wheel needs the worm's pressure angle");
    }
    if wheel.hand != worm.hand {
        return refuse("hand", "the wheel's teeth must lean the way the worm's thread does: give both the same hand");
    }
    if wheel.gear_type == GearType::WormWheel {
        if wheel.worm_starts != worm.worm_starts {
            return refuse("starts", "the wheel is made for a worm of another number of starts");
        }
        if (wheel.worm_diameter - worm.worm_diameter).abs() > SAME {
            return refuse("worm_diameter", "the wheel is made for a worm of another pitch diameter");
        }
        if (wheel.thread_share - worm.thread_share).abs() > SAME {
            return refuse("thread_share", "the wheel is made for a worm of another thread share");
        }
        // The wheel is generated with its own backlash: a worm of another leaves another gap.
        if (wheel.print.backlash - worm.print.backlash).abs() > SAME {
            return refuse("backlash", "the wheel is made for a worm of another backlash: give both the same");
        }
    } else {
        let gamma = thread(worm).lead_angle;
        if (beta - gamma).abs() > SAME {
            return refuse(
                "helix_angle",
                format!(
                    "the wheel's helix angle ({}°) must be the worm's lead angle ({}°)",
                    mm(beta.to_degrees()),
                    mm(gamma.to_degrees())
                ),
            );
        }
        if cyl_dims(wheel).x.abs() > SAME {
            return refuse("gear", "a worm wheel is built without profile shift, and the picked gear has one");
        }
    }
    if (wheel.addendum - worm.addendum).abs() > SAME {
        return refuse("addendum", "the wheel needs the worm's addendum");
    }
    if (wheel.dedendum - worm.dedendum).abs() > SAME {
        return refuse("dedendum", "the wheel needs the worm's dedendum");
    }
    // A helical gear carries no worm: its worm's bound holds (judged at the mid-plane, so the
    // same for a worm and its wheel whatever the width).
    match wheel.gear_type {
        GearType::WormWheel => check_wheel_teeth(wheel)?,
        _ => check_teeth_from(wheel, least_wheel_teeth(worm))?,
    }
    let pair = worm_geometry(worm, wheel);
    if pair.tip_clearance <= SAME {
        return refuse(
            "teeth",
            format!("the tips of one part would reach into the other's root (tip clearance {:.3} mm)", pair.tip_clearance),
        );
    }
    Ok(pair)
}

/// The worm wheel of `kind` with `req.teeth` teeth that `worm` drives: the worm's module,
/// pressure angle, hand, addendum, dedendum and backlash, and the default width
/// (`default_wheel_width`) unless the request gives one.
pub fn wheel_for(worm: &GearSpec, req: &PartnerRequest, kind: WheelKind) -> Result<GearSpec, SpecError> {
    if worm.gear_type != GearType::Worm || req.gear_type.as_ref().is_some_and(|t| *t != GearType::WormWheel) {
        return refuse("type", "a worm drives a worm wheel");
    }
    let wheel = wheel_shape(worm, req, kind);
    wheel.validate()?;
    check_worm(worm, &wheel)?;
    Ok(wheel)
}

/// The wheel [`wheel_for`] makes for `worm`, before it is judged.
fn wheel_shape(worm: &GearSpec, req: &PartnerRequest, kind: WheelKind) -> GearSpec {
    let mut wheel = GearSpec {
        gear_type: GearType::WormWheel,
        teeth: req.teeth,
        face_width: req.face_width.unwrap_or_else(|| default_wheel_width(worm)),
        helix_angle_deg: thread(worm).lead_angle.to_degrees(),
        groove_width: 0.0,
        shift: ShiftMode::None,
        centre: req.centre.clone(),
        wheel_kind: kind,
        ..worm.clone()
    };
    wheel.print.bore_oversize = req.bore_oversize;
    wheel.print.tooth_chamfer = 0.0;
    wheel.print.root_fillet = req.root_fillet;
    wheel
}

/// A request of a partner of `teeth` teeth with the dialogs' defaults (no centre features).
fn default_request(teeth: u32) -> PartnerRequest {
    PartnerRequest {
        gear_type: None,
        teeth,
        face_width: None,
        centre: GearSpec::default().centre,
        bore_oversize: 0.2,
        tooth_chamfer: 0.0,
        root_fillet: true,
    }
}

/// The length of `worm` that the teeth of a wheel of `teeth` teeth made for it ([`wheel_for`])
/// reach (`WormPair::length_needed`; it does not depend on the wheel's width or kind).
pub fn length_needed_for(worm: &GearSpec, teeth: u32) -> f64 {
    worm_geometry(worm, &wheel_shape(worm, &default_request(teeth), WheelKind::Plain)).length_needed
}

/// The most teeth of a wheel made for `worm` whose teeth its length (`face_width`) covers, from
/// the fewest a wheel may have (`least_wheel_teeth`) to `WORM_WHEEL_TEETH_MAX`; None when it
/// covers not even the fewest. Mate refuses a wheel of more ("does not cover the wheel").
pub fn covered_teeth(worm: &GearSpec) -> Option<u32> {
    (least_wheel_teeth(worm)..=WORM_WHEEL_TEETH_MAX).take_while(|&z| length_needed_for(worm, z) <= worm.face_width).last()
}

/// The length a worm of `starts` starts made for `wheel` ([`worm_for`]) needs to cover it; None
/// when no worm of those starts fits the wheel, whatever its length.
pub fn worm_length_needed(wheel: &GearSpec, starts: u32) -> Option<f64> {
    let worm = worm_shape(wheel, starts, 0.0, &default_request(wheel.teeth)).ok()?;
    Some(worm_geometry(&worm, wheel).length_needed)
}

/// The worm of `starts` and `length` that drives `wheel` (a worm wheel, or a helical gear made
/// with Create): its axial module is the wheel's transverse module and its lead angle the wheel's
/// helix angle, so its pitch diameter is starts m_x / tan β; a helical gear's worm takes half the
/// pitch (share 0.5, as the wheel's standard teeth leave), a worm wheel's worm its own share. The
/// wheel's pressure angle, hand, addendum, dedendum and backlash.
pub fn worm_for(wheel: &GearSpec, starts: u32, length: f64, req: &PartnerRequest) -> Result<GearSpec, SpecError> {
    let worm = worm_shape(wheel, starts, length, req)?;
    worm.validate()?;
    check_worm(&worm, wheel)?;
    Ok(worm)
}

/// The worm [`worm_for`] makes for `wheel`, its refusals of the starts and the wheel's helix
/// made, before the worm itself is judged.
fn worm_shape(wheel: &GearSpec, starts: u32, length: f64, req: &PartnerRequest) -> Result<GearSpec, SpecError> {
    if !matches!(wheel.gear_type, GearType::WormWheel | GearType::Helical) {
        return refuse("type", "a worm drives a worm wheel or a helical gear");
    }
    if req.gear_type.as_ref().is_some_and(|t| *t != GearType::Worm) {
        return refuse("type", "a worm wheel is driven by a worm");
    }
    if !(WORM_STARTS_MIN..=WORM_STARTS_MAX).contains(&starts) {
        return refuse("starts", format!("a worm has {WORM_STARTS_MIN} to {WORM_STARTS_MAX} starts"));
    }
    if wheel.gear_type == GearType::WormWheel && starts != wheel.worm_starts {
        let n = wheel.worm_starts;
        return refuse("starts", format!("this wheel is made for a worm of {n} start{}", if n == 1 { "" } else { "s" }));
    }
    let (m_x, beta) = wheel_thread_angles(wheel);
    if beta.is_nan() || beta <= 0.0 {
        return refuse("gear", "a worm needs a wheel with a helix angle above 0");
    }
    // A worm wheel's worm is its own (its starts were checked above).
    let diameter = |z: u32| match wheel.gear_type {
        GearType::WormWheel => wheel.worm_diameter,
        _ => z as f64 * m_x / beta.tan(),
    };
    let fits = |z: u32| (WORM_DIAMETER_MODULES_MIN..=WORM_DIAMETER_MODULES_MAX).contains(&(diameter(z) / m_x));
    if !fits(starts) {
        let fitting: Vec<u32> = (WORM_STARTS_MIN..=WORM_STARTS_MAX).filter(|&z| fits(z)).collect();
        let d1 = diameter(starts);
        let given = format!(
            "at this wheel's helix angle ({}°) a worm of {starts} start{} has a pitch diameter of {} mm ({} modules), \
             and a worm's must be {WORM_DIAMETER_MODULES_MIN} to {WORM_DIAMETER_MODULES_MAX} modules",
            mm(beta.to_degrees()),
            if starts == 1 { "" } else { "s" },
            mm(d1),
            mm(d1 / m_x)
        );
        if fitting.is_empty() {
            return refuse("gear", format!("{given}; no number of starts fits: use a wheel of another helix angle"));
        }
        let list = |items: Vec<String>| match items.split_last() {
            Some((last, [])) => last.clone(),
            Some((last, rest)) => format!("{} or {last}", rest.join(", ")),
            None => String::new(),
        };
        return refuse(
            "starts",
            format!(
                "{given}: use {} starts (pitch diameter {} mm)",
                list(fitting.iter().map(|z| z.to_string()).collect()),
                list(fitting.iter().map(|&z| mm(diameter(z))).collect())
            ),
        );
    }
    let share = if wheel.gear_type == GearType::WormWheel { wheel.thread_share } else { 0.5 };
    let mut worm = GearSpec {
        gear_type: GearType::Worm,
        module: m_x,
        teeth: starts,
        face_width: length,
        helix_angle_deg: beta.to_degrees(),
        groove_width: 0.0,
        shift: ShiftMode::None,
        centre: req.centre.clone(),
        worm_diameter: diameter(starts),
        thread_share: share,
        worm_starts: starts,
        wheel_kind: WheelKind::Strong,
        ..wheel.clone()
    };
    worm.print.bore_oversize = req.bore_oversize;
    worm.print.tooth_chamfer = 0.0;
    worm.print.root_fillet = req.root_fillet;
    Ok(worm)
}

/// The width a new worm wheel gets: half its worm's tip diameter, rounded to 0.5 mm.
pub fn default_wheel_width(worm: &GearSpec) -> f64 {
    (2.0 * thread(worm).ra1).round() / 2.0
}

/// The planes a strong wheel's sections are calculated on: 3, or 5 when it is wider than
/// `WHEEL_FIVE_PLANES_WIDTH`.
pub fn plane_count(width: f64) -> usize {
    if width > WHEEL_FIVE_PLANES_WIDTH {
        5
    } else {
        3
    }
}

#[cfg(test)]
/// The turntable worm as Create makes it: module 2, 1 start, d1 20, 40 mm, 25°, share 0.45,
/// backlash 0.1.
pub(crate) fn turntable_worm(starts: u32) -> GearSpec {
    GearSpec {
        gear_type: GearType::Worm,
        module: 2.0,
        teeth: starts,
        pressure_angle_deg: 25.0,
        face_width: 40.0,
        helix_angle_deg: lead_angle(2.0, starts, 20.0).to_degrees(),
        worm_diameter: 20.0,
        thread_share: 0.45,
        worm_starts: starts,
        ..GearSpec::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spec::Centre;

    fn close(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-6, "{a} != {b}");
    }

    fn request(teeth: u32) -> PartnerRequest {
        PartnerRequest {
            gear_type: None,
            teeth,
            face_width: None,
            centre: GearSpec::default().centre,
            bore_oversize: 0.2,
            tooth_chamfer: 0.0,
            root_fillet: true,
        }
    }

    fn turntable_wheel(hand: Hand) -> (GearSpec, GearSpec) {
        let worm = GearSpec { hand, ..turntable_worm(1) };
        let wheel = wheel_for(&worm, &request(40), WheelKind::Strong).unwrap();
        (worm, wheel)
    }

    // The lead, 2π mm, is written as the other values are, to 6 decimals.
    #[allow(clippy::approx_constant)]
    #[test]
    fn turntable_thread() {
        let t = thread(&turntable_worm(1));
        close(t.lead_angle.to_degrees(), 5.710593);
        close(t.m_n, 1.990074);
        close(t.lead, 6.283185);
        close(t.ra1, 11.990074);
        close(t.rf1, 7.512407);
        close(t.tan_ax, 25.109357_f64.to_radians().tan());
        close(t.thickness, 2.777433);
        close(t.tip_land, 0.912203);
        close(t.r1, 10.0);
        assert_eq!((t.starts, t.hand), (1, 1.0));
        let t = thread(&turntable_worm(2));
        close(t.lead_angle.to_degrees(), 11.309932);
        close(t.lead, 12.566371);
        close(t.tip_land, 0.912203);
        assert_eq!(thread(&GearSpec { hand: Hand::Left, ..turntable_worm(1) }).hand, -1.0);
    }

    #[allow(clippy::approx_constant)]
    #[test]
    fn thread_section_is_the_axial_trapezoid() {
        let s = thread_section(&turntable_worm(1), 0);
        assert_eq!(s.len(), 5);
        assert_eq!(s[0], s[4]);
        close((s[1][1] + s[2][1]) / 2.0, -6.283185);
        close((s[0][1] + s[3][1]) / 2.0, -6.283185);
        close(s[1][0], 11.990074);
        close(s[2][1] - s[1][1], 0.912203);
        // the inner end lies a quarter of a normal module inside the root, and is wider by the flanks' slope
        let t = thread(&turntable_worm(1));
        close(s[0][0], 7.512407 - 0.25 * 1.990074);
        close(s[3][1] - s[0][1], t.thickness_at(s[0][0]));
        let s = thread_section(&turntable_worm(2), 1);
        close((s[1][1] + s[2][1]) / 2.0, -12.566371 + 6.283185);
    }

    #[test]
    fn stand_ins_place_the_pair() {
        for hand in [Hand::Right, Hand::Left] {
            let (worm, wheel) = turntable_wheel(hand.clone());
            let pair = crossed_geometry(&worm_as_helical(&worm), &plain_wheel(&wheel));
            close(pair.centre_distance, 50.0);
            close(pair.shaft_angle.abs().to_degrees(), 90.0);
            close(cyl_dims(&worm_as_helical(&worm)).pitch_r, 10.0);
            let plain = plain_wheel(&wheel);
            assert_eq!((plain.gear_type.clone(), plain.hand.clone(), plain.teeth), (GearType::Helical, hand.clone(), 40));
            close(plain.module, 1.990074);
            close(plain.helix_angle_deg, 5.710593);
            close(plain.face_width, 12.0);
            close(cyl_dims(&plain).pitch_r, 40.0);
            assert_eq!(plain.validate(), Ok(()));
            let helical = worm_as_helical(&worm);
            assert_eq!((helical.teeth, helical.hand), (1, hand));
            close(helical.module, 1.990074);
            close(helical.helix_angle_deg, 90.0 - 5.710593);
        }
    }

    #[test]
    fn pair_numbers() {
        let (worm, wheel) = turntable_wheel(Hand::Right);
        let pair = worm_geometry(&worm, &wheel);
        close(pair.centre_distance, 50.0);
        close(pair.ratio, 40.0);
        close(pair.lead_angle.to_degrees(), 5.710593);
        close(pair.length_needed, 35.688200);
        // (hf - ha) m_n on both sides
        close(pair.tip_clearance, 0.25 * 1.990074);
        assert_eq!(check_worm(&worm, &wheel), Ok(pair));
        close(default_wheel_width(&worm), 12.0);
        assert_eq!(plane_count(12.0), 3);
        assert_eq!(plane_count(12.01), 5);
    }

    #[test]
    fn wheel_for_the_turntable_worm() {
        let (worm, wheel) = turntable_wheel(Hand::Right);
        assert_eq!(wheel.gear_type, GearType::WormWheel);
        assert_eq!((wheel.teeth, wheel.worm_starts, wheel.wheel_kind.clone()), (40, 1, WheelKind::Strong));
        assert_eq!((wheel.module, wheel.worm_diameter, wheel.thread_share), (2.0, 20.0, 0.45));
        close(wheel.helix_angle_deg, 5.710593);
        close(wheel.face_width, 12.0);
        assert_eq!(wheel.validate(), Ok(()));
        // a width asked for is kept
        let wide = wheel_for(&worm, &PartnerRequest { face_width: Some(16.0), ..request(40) }, WheelKind::Plain).unwrap();
        assert_eq!((wide.face_width, wide.wheel_kind), (16.0, WheelKind::Plain));
        // too few teeth, a gear of another type
        assert_eq!(wheel_for(&worm, &request(11), WheelKind::Strong).unwrap_err().field, "teeth");
        assert_eq!(wheel_for(&wheel, &request(40), WheelKind::Strong).unwrap_err().field, "type");
    }

    #[test]
    fn worm_for_a_helical_wheel() {
        let gamma = 0.1_f64.atan();
        let wheel = GearSpec {
            gear_type: GearType::Helical,
            module: 2.0 * gamma.cos(),
            teeth: 40,
            pressure_angle_deg: 25.0,
            helix_angle_deg: gamma.to_degrees(),
            face_width: 12.0,
            ..GearSpec::default()
        };
        close(wheel.module, 1.990074);
        close(wheel.helix_angle_deg, 5.710593);
        let worm = worm_for(&wheel, 1, 40.0, &request(1)).unwrap();
        assert_eq!(worm.gear_type, GearType::Worm);
        close(worm.worm_diameter, 20.0);
        close(worm.module, 2.0);
        assert_eq!((worm.thread_share, worm.worm_starts, worm.teeth, worm.face_width), (0.5, 1, 1, 40.0));
        assert_eq!(worm.hand, wheel.hand);
        assert_eq!(worm.validate(), Ok(()));
        close(check_worm(&worm, &wheel).unwrap().centre_distance, 50.0);

        // helix 20°, module 2: m_x 2.128355, one start gives d1 5.847 mm (2.75 modules)
        let steep = GearSpec { module: 2.0, helix_angle_deg: 20.0, ..wheel.clone() };
        close(steep.module / 20_f64.to_radians().cos(), 2.128355);
        let e = worm_for(&steep, 1, 40.0, &request(1)).unwrap_err();
        assert_eq!(e.field, "starts");
        assert!(e.reason.contains("5.85 mm (2.75 modules)"), "{}", e.reason);
        assert!(e.reason.contains("use 3 or 4 starts (pitch diameter 17.54 or 23.39 mm)"), "{}", e.reason);
        // with 3 starts it fits
        close(worm_for(&steep, 3, 60.0, &request(3)).unwrap().worm_diameter, 3.0 * 2.0 / 20_f64.to_radians().sin());

        // a worm wheel's worm is its own
        let (turntable, strong) = turntable_wheel(Hand::Left);
        let again = worm_for(&strong, 1, 40.0, &request(1)).unwrap();
        close(again.worm_diameter, 20.0);
        assert_eq!((again.thread_share, again.hand.clone()), (0.45, Hand::Left));
        assert_eq!(GearSpec { helix_angle_deg: turntable.helix_angle_deg, ..again }, turntable);
    }

    /// The strong wheel is generated with its own backlash, so its worm must have the same.
    #[test]
    fn check_worm_refuses_another_backlash() {
        let (worm, wheel) = turntable_wheel(Hand::Right);
        let mut tight = worm.clone();
        tight.print.backlash = 0.0;
        let e = check_worm(&tight, &wheel).unwrap_err();
        assert_eq!((e.field, e.reason.as_str()), ("backlash", "the wheel is made for a worm of another backlash: give both the same"));
        tight.print.backlash = 0.1;
        assert!(check_worm(&tight, &wheel).is_ok());
    }

    /// A worm wheel's worm has the wheel's starts and pitch diameter: other starts are refused at
    /// once, without suggesting starts the wheel would refuse.
    #[test]
    fn worm_for_a_worm_wheel_keeps_its_starts() {
        let (_, wheel) = turntable_wheel(Hand::Right);
        for starts in [2, 3] {
            let e = worm_for(&wheel, starts, 40.0, &request(starts)).unwrap_err();
            assert_eq!((e.field, e.reason.as_str()), ("starts", "this wheel is made for a worm of 1 start"));
        }
        let two = wheel_for(&turntable_worm(2), &request(40), WheelKind::Plain).unwrap();
        let e = worm_for(&two, 1, 40.0, &request(1)).unwrap_err();
        assert_eq!(e.reason, "this wheel is made for a worm of 2 starts");
        close(worm_for(&two, 2, 40.0, &request(2)).unwrap().worm_diameter, 20.0);
    }

    #[test]
    fn check_worm_refuses_a_mismatch() {
        let (worm, wheel) = turntable_wheel(Hand::Right);
        let other_module = GearSpec { module: 2.5, ..wheel.clone() };
        assert_eq!(check_worm(&worm, &other_module).unwrap_err().field, "module");
        let other_hand = GearSpec { hand: Hand::Left, ..wheel.clone() };
        assert_eq!(check_worm(&worm, &other_hand).unwrap_err().field, "hand");
        let few = GearSpec { teeth: 11, ..wheel.clone() };
        assert_eq!(check_worm(&worm, &few).unwrap_err().field, "teeth");
        let other_starts = GearSpec { worm_starts: 2, ..wheel.clone() };
        assert_eq!(check_worm(&worm, &other_starts).unwrap_err().field, "starts");
        assert_eq!(check_worm(&wheel, &worm).unwrap_err().field, "type");
        // a helical gear of the worm's transverse module and another helix angle
        let helical = GearSpec { helix_angle_deg: 6.0, module: 2.0 * 6_f64.to_radians().cos(), ..plain_wheel(&wheel) };
        assert_eq!(check_worm(&worm, &helical).unwrap_err().field, "helix_angle");
        let centre = Centre { ..wheel.centre.clone() };
        assert_eq!(check_worm(&worm, &GearSpec { centre, ..wheel }).map(|p| p.ratio), Ok(40.0));
    }
}
#[cfg(test)]
mod length_tests {
    use super::*;

    /// The length a wheel's teeth reach is Mate's own rule (`worm_geometry`): the turntable worm,
    /// 40 long, covers its 40-tooth wheel (35.69 mm) and wheels up to 50 teeth; a module-3 worm of
    /// the same proportions does not cover 40 teeth at 40 mm.
    #[test]
    fn the_length_a_wheel_needs() {
        let worm = turntable_worm(1);
        let teeth = 40;
        let pair = worm_geometry(&worm, &wheel_for(&worm, &default_request(teeth), WheelKind::Strong).unwrap());
        assert!((length_needed_for(&worm, teeth) - pair.length_needed).abs() < 1e-12);
        assert!((length_needed_for(&worm, 40) - 35.688200).abs() < 1e-6);
        assert_eq!(covered_teeth(&worm), Some(50));
        assert!(length_needed_for(&worm, 51) > 40.0);
        let m3 = GearSpec { module: 3.0, worm_diameter: 30.0, helix_angle_deg: lead_angle(3.0, 1, 30.0).to_degrees(), ..turntable_worm(1) };
        assert!(length_needed_for(&m3, 40) > 40.0);
        assert_eq!(covered_teeth(&m3), Some(22));
        assert_eq!(covered_teeth(&GearSpec { face_width: 10.0, ..m3 }), None);
        // a picked wheel's worm: the length its teeth reach
        let wheel = wheel_for(&worm, &default_request(40), WheelKind::Strong).unwrap();
        assert!((worm_length_needed(&wheel, 1).unwrap() - 35.688200).abs() < 1e-6);
        assert_eq!(worm_length_needed(&wheel, 2), None);
    }
}
