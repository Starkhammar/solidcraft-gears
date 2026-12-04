//! Mesh rules for a pair of gears on parallel axes, and the specification of a partner gear.
//! Lengths in mm, angles in radians.

use crate::dims::{cyl_dims, inv, undercut_free_shift, CylDims};
use crate::limits::{TEETH_MAX, TEETH_MIN};
use crate::mesh_check::{external_interferes_within, RunWork, EXTERNAL_UNIT, MESH_SAMPLES};
use crate::phase::external_phase;
use crate::spec::{Centre, GearSpec, GearType, Hand, ShiftMode, SpecError};
use std::f64::consts::PI;

/// The angle alpha with tan(alpha) - alpha = `target`, for `target` in [0, inv(85 deg)]; NaN for
/// any other `target`.
pub fn inv_inverse(target: f64) -> f64 {
    if !(0.0..=inv(85.0_f64.to_radians())).contains(&target) {
        return f64::NAN;
    }
    if target == 0.0 {
        return 0.0;
    }
    // Newton on f(a) = tan a - a - target, f'(a) = tan^2 a. inv(a) >= a^3 / 3, so the cube-root
    // guess is right of the root; capped below pi / 2 (inv(1.5) is above inv(85 deg)) it stays on
    // the branch of tan where f is convex and increasing, and Newton falls monotonically to the root.
    let mut alpha = (3.0 * target).cbrt().min(1.5);
    for _ in 0..50 {
        let tan = alpha.tan();
        let step = (tan - alpha - target) / (tan * tan);
        alpha -= step;
        if step.abs() < 1e-15 {
            break;
        }
    }
    alpha
}

/// The geometry of two external gears meshing on parallel axes.
#[derive(Clone, Debug, PartialEq)]
pub struct ParallelPair {
    /// The working centre distance a_w, mm.
    pub centre_distance: f64,
    /// The sum of the pitch radii, mm.
    pub standard_centre_distance: f64,
    /// The working transverse pressure angle alpha_wt, radians.
    pub working_pressure_angle: f64,
    /// The transverse contact ratio.
    pub contact_ratio: f64,
    /// The overlap ratio of one tooth row; 0 for spur gears.
    pub overlap_ratio: f64,
    /// The smaller gap between one gear's tip circle and the other's root circle, mm.
    pub tip_clearance: f64,
    /// Partner teeth / picked teeth.
    pub ratio: f64,
}

/// The pair's geometry, without checking that the two can mesh (both share m_t and alpha_t).
///
/// When no working pressure angle up to 85 degrees closes the flanks without play (profile shifts
/// too large or too negative), there is no zero-backlash distance: `working_pressure_angle`,
/// `centre_distance`, `contact_ratio` and `tip_clearance` are then NaN. Callers that place or build
/// a pair go through [`check_external`], which refuses such a pair.
pub fn parallel_geometry(picked: &GearSpec, partner: &GearSpec) -> ParallelPair {
    let d1 = cyl_dims(picked);
    let d2 = cyl_dims(partner);
    let (z1, z2) = (picked.teeth as f64, partner.teeth as f64);
    let alpha_n = picked.pressure_angle_deg.to_radians();
    let alpha_t = d1.alpha_t;
    let alpha_wt = inv_inverse(2.0 * alpha_n.tan() * (d1.x + d2.x) / (z1 + z2) + inv(alpha_t));
    let standard = d1.pitch_r + d2.pitch_r;
    let a_w = standard * alpha_t.cos() / alpha_wt.cos();
    let path = |d: &CylDims| (d.tip_r * d.tip_r - d.base_r * d.base_r).sqrt();
    let contact_ratio = (path(&d1) + path(&d2) - a_w * alpha_wt.sin()) / (PI * d1.m_t * alpha_t.cos());
    let row = d1.row_width.min(d2.row_width);
    let overlap_ratio = row * picked.helix_rad().sin() / (PI * d1.m_n);
    let tip_clearance = (a_w - d1.tip_r - d2.root_r).min(a_w - d2.tip_r - d1.root_r);
    ParallelPair {
        centre_distance: a_w,
        standard_centre_distance: standard,
        working_pressure_angle: alpha_wt,
        contact_ratio,
        overlap_ratio,
        tip_clearance,
        ratio: z2 / z1,
    }
}

fn type_name(gear_type: &GearType) -> &'static str {
    match gear_type {
        GearType::Spur => "spur",
        GearType::Helical => "helical",
        GearType::Herringbone => "herringbone",
        GearType::DoubleHelical => "double helical",
        GearType::Ring => "ring gear",
        GearType::Rack => "rack",
        GearType::Worm => "worm",
        GearType::WormWheel => "worm wheel",
    }
}

fn refuse<T>(field: &'static str, reason: impl Into<String>) -> Result<T, SpecError> {
    Err(SpecError { field, reason: reason.into() })
}

/// Values closer than this count as the same.
const SAME: f64 = 1e-12;

fn type_refusal<T>(picked: &GearType) -> Result<T, SpecError> {
    let name = type_name(picked);
    refuse("type", format!("a {name} gear meshes on a parallel axis only with another {name} gear"))
}

fn ring_or_rack_refusal<T>() -> Result<T, SpecError> {
    refuse("type", "a ring gear meshes only with a pinion inside it and a rack only with a pinion beside it")
}

fn face_width_refusal<T>() -> Result<T, SpecError> {
    refuse("face_width", "a double helical partner has the picked gear's face width and groove")
}

/// Checks that `partner` meshes externally with `picked` on a parallel axis.
///
/// Invariant: the 2D check always runs with the picked gear at rotation 0 and the partner at
/// position angle 0, its phase worked out for that, whatever the placement `mate` then makes; so
/// the verdict, and the work the check spends against its limit, do not depend on the placement
/// (the work does vary with the position angle: spur m0.3 z400 at 30 degrees without backlash,
/// with its twin, needs 146.6 million at 0 and 167.0 million at 0.3 rad). The work also differs a
/// little with which gear is given first (a pair of 400-tooth gears, one without its root
/// fillet: 88.3 million one way round, 88.9 the other), so a pair is always re-checked in the
/// order it was mated in: the picked gear first.
pub fn check_external(picked: &GearSpec, partner: &GearSpec) -> Result<ParallelPair, SpecError> {
    check_external_with_cost(picked, partner).map_err(|r| r.error)
}

/// A pair check's refusal, saying whether the check gave up at its work limit (`too_long`: the
/// pair could not be judged, as opposed to being judged unfit).
#[derive(Clone, Debug, PartialEq)]
pub struct PairRefusal {
    pub too_long: bool,
    pub error: SpecError,
}

/// [`check_external`], saying whether a refusal is one for cost ([`TOO_LONG_TO_CHECK`]).
pub fn check_external_with_cost(picked: &GearSpec, partner: &GearSpec) -> Result<ParallelPair, PairRefusal> {
    check_external_within(picked, partner, &RunWork::new())
}

/// [`check_external_with_cost`] as one of the checks of a plugin run, its 2D check spending
/// [`EXTERNAL_CHECK_WORK`] or what is left of `run`, whichever is less. A refusal for cost
/// (`too_long`) with `run` [`exhausted`](RunWork::exhausted) is the run's: its checks together
/// need more than a run may spend; otherwise it is this pair's own.
pub fn check_external_within(picked: &GearSpec, partner: &GearSpec, run: &RunWork) -> Result<ParallelPair, PairRefusal> {
    let mut too_long = false;
    external_check(picked, partner, run, &mut too_long).map_err(|error| PairRefusal { too_long, error })
}

/// The body of [`check_external`]; sets `too_long` when the 2D check gives up at its limit or
/// at `run`'s.
// `!(total >= 1.0)` is meant: it also refuses NaN.
#[allow(clippy::neg_cmp_op_on_partial_ord)]
fn external_check(picked: &GearSpec, partner: &GearSpec, run: &RunWork, too_long: &mut bool) -> Result<ParallelPair, SpecError> {
    if [picked, partner].iter().any(|s| matches!(s.gear_type, GearType::Ring | GearType::Rack)) {
        return ring_or_rack_refusal();
    }
    if picked.gear_type != partner.gear_type {
        return type_refusal(&picked.gear_type);
    }
    if (picked.module - partner.module).abs() > SAME {
        return refuse("module", "a partner on a parallel axis needs the picked gear's module");
    }
    if (picked.pressure_angle_deg - partner.pressure_angle_deg).abs() > SAME {
        return refuse("pressure_angle", "a partner on a parallel axis needs the picked gear's pressure angle");
    }
    if picked.gear_type != GearType::Spur {
        if (picked.helix_angle_deg - partner.helix_angle_deg).abs() > SAME {
            return refuse("helix_angle", "a partner on a parallel axis needs the picked gear's helix angle");
        }
        if picked.hand == partner.hand {
            return refuse("hand", "a partner on a parallel axis needs the opposite hand");
        }
    }
    if picked.gear_type == GearType::DoubleHelical
        && ((picked.groove_width - partner.groove_width).abs() > SAME
            || (picked.face_width - partner.face_width).abs() > SAME)
    {
        return face_width_refusal();
    }
    let pair = parallel_geometry(picked, partner);
    if pair.working_pressure_angle.is_nan() {
        // No working pressure angle in [0, 85 deg] makes the flanks touch without play.
        let reason = if cyl_dims(picked).x + cyl_dims(partner).x < 0.0 {
            "these profile shifts leave the teeth too thin to mesh without play: use less negative shift"
        } else {
            "these profile shifts are too large to mesh without play: use less shift"
        };
        return refuse("profile_shift", reason);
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
    let total = pair.contact_ratio + pair.overlap_ratio;
    if !(total >= 1.0) {
        return refuse(
            "teeth",
            format!(
                "this pair would mesh with a contact ratio of {total:.2}, under 1: use more teeth or less profile shift"
            ),
        );
    }
    // The rules above can miss a collision; the sections through one pitch cannot.
    let partner_rotation = external_phase(picked, partner, 0.0, 0.0);
    let work = run.for_check(EXTERNAL_CHECK_WORK, EXTERNAL_UNIT);
    let verdict = external_interferes_within(picked, partner, pair.centre_distance, 0.0, partner_rotation, 0.0, MESH_SAMPLES, &work);
    run.settle(&work, EXTERNAL_CHECK_WORK, EXTERNAL_UNIT);
    match verdict {
        None => {
            *too_long = true;
            refuse("teeth", TOO_LONG_TO_CHECK)
        }
        Some(true) => collision_refusal(picked, partner),
        Some(false) => Ok(pair),
    }
}

/// The most work ([`crate::mesh_check::Work`]) the external 2D check may spend; a pair that needs
/// more is refused for cost ([`TOO_LONG_TO_CHECK`]), never accepted. Twice the internal check's
/// [`crate::internal::CHECK_WORK`]: an external unit costs less fuel. It is also all a plugin
/// run's checks may spend together ([`crate::mesh_check::RUN_WORK`]).
///
/// Derivation. The external check counts its work as the internal and rack checks do and, unlike
/// them, also the sorts of its pieces (n log2 n each), so that its count follows its time.
/// Through the plugin (`plugin test` with the fuel lowered until the run runs out), a refusal
/// that spends this limit (spur m0.4 z400 at 25 degrees, addendum 1.5, dedendum 1.6, shift 0.5,
/// backlash 0, with its 400-tooth partner; case `mate-m04-400-too-long-to-check`) passes with
/// 8.19e9 fuel and runs out at 8.13e9: 78 fuel a unit, a margin of 2.4 under the plugin's 2e10.
/// A unit's time varies with the pair. Natively, on one thread (`rack_pair`'s
/// `probe_external_units_against_time`: 301 pairs that spend over a quarter of the limit, a
/// sample of the search's 400-tooth gears of modules 0.3 to 2 at backlash 0 and 0.0005), units
/// run at 413 to 775 thousand a millisecond, the calibration pair's at 577: a unit costs up to
/// 1.40 times the calibration pair's time (a pair that needs 75.5 million), and among the 29
/// pairs of the sample that spend over nine tenths of the limit up to 1.12 times. In fuel, a run
/// that spends the limit on a spur m0.5 pair (case `edit-too-many-large-partners`) passes with
/// 9.22e9 and runs out at 8.98e9: 87 fuel a unit, 1.12 times the calibration pair's. Were a pair
/// at the limit 1.40 times dearer, it would cost 1.14e10: a margin of 1.75. The heaviest accepted
/// pair of the round 4 search (helical m0.3 z400 at 20 degrees, helix 45, addendum 1.5,
/// dedendum 2, no shift, backlash 0, with its 400-tooth partner: 103.8 million; case
/// `mate-helical-m03-400-hx45-backlash-0`) passes with 8.52e9 and runs out at 8.28e9, the
/// partner's build included.
///
/// What it refuses, as measured by `rack_pair`'s `worst_cost_inputs_of_the_three_checks` (stage
/// 2b math fix round 5; its doc says what it covers: 161,312 valid external inputs that reach
/// the 2D check, their tooth counts chosen at each backlash): 4,196, every one at module 0.3,
/// 0.4 or 0.5 with gears of 360 to 400 teeth (360 is the fewest the search tried as the larger
/// gear; partners down to 200 teeth at module 0.3 and to 300 at 0.4 and 0.5):
/// - module 0.3: 2,681 at backlash 0 (1,144 with a 400-tooth gear, 625 with 395, 465 with 390,
///   305 with 380, 142 with 360 as the larger), 11 at backlash 0.001 (helical 20 degrees at 14.5
///   degrees, shift 1.0, 380 to 400 teeth) and 4 at 0.01 (helical, twins of 360, 395 and 400
///   teeth); none at backlash 0.0005;
/// - module 0.4: 1,270, all at backlash 0 (526, 316, 228, 140 and 60 by the same tooth counts);
/// - module 0.5: 230, all at backlash 0 (99, 56, 41, 24 and 10).
///
/// None at module 0.7 or more, where only the gear of the most teeth was searched (the heaviest
/// accepted there: 98.6 million at module 0.7, 87.1 at 1, 73.0 at 2, 60.7 at 5, 22.6 at 20, all
/// without backlash). The heaviest accepted at modules 0.3 to 0.5 come within 0.1 million of the
/// limit, so the limit, not the inputs, bounds the cost. For six accepted pairs within 3% of the
/// limit the verdict depends on which gear is given first (103.55 to 103.92 million with the
/// larger gear first; over the limit the other way round): a pair is always re-checked in the
/// order it was mated in. Other inputs were not searched.
pub const EXTERNAL_CHECK_WORK: u64 = 104_000_000;

/// The refusal of a pair whose 2D check needs more work than [`EXTERNAL_CHECK_WORK`]: large gears
/// (360 teeth or more in the search, the fewest it tried) of a small module (0.5 or less in the
/// search), nearly always without backlash, their flanks touching on every position the check
/// visits.
pub const TOO_LONG_TO_CHECK: &str =
    "this pair takes longer to check than a plugin run may: give it some backlash or use gears with fewer teeth";

/// The refusal of a pair the 2D guard finds colliding.
fn collision_refusal<T>(picked: &GearSpec, partner: &GearSpec) -> Result<T, SpecError> {
    // An undercut pinion is the usual cause: its flank below the base circle is a radial line here,
    // not the undercut a cutter would leave, and the partner's tips run into it.
    let undercut = |s: &GearSpec| {
        let d = cyl_dims(s);
        d.x < undercut_free_shift(s.addendum, s.teeth, d.alpha_t, s.helix_rad()) - 1e-9
    };
    let plain = "the teeth of this pair would collide";
    let reason = match (undercut(picked), undercut(partner)) {
        (false, false) => plain.to_string(),
        (true, true) => format!(
            "{plain}: both gears ({} and {} teeth) have too little profile shift and are undercut; \
             use automatic profile shift on both",
            picked.teeth, partner.teeth
        ),
        (one, _) => {
            // With one tooth count for both, the count would not say which gear is meant.
            let gear = match (picked.teeth == partner.teeth, one) {
                (true, true) => "the picked gear".to_string(),
                (true, false) => "the partner".to_string(),
                (false, _) => format!("the {}-tooth gear", if one { picked.teeth } else { partner.teeth }),
            };
            format!(
                "{plain}: {gear} has too little profile shift and is undercut; \
                 use automatic profile shift on {gear}"
            )
        }
    };
    refuse("teeth", reason)
}

/// What the user asks of a partner gear; the rest comes from the picked gear.
#[derive(Clone, Debug, PartialEq)]
pub struct PartnerRequest {
    /// None: the picked gear's type.
    pub gear_type: Option<GearType>,
    pub teeth: u32,
    /// None: the picked gear's face width.
    pub face_width: Option<f64>,
    pub centre: Centre,
    pub bore_oversize: f64,
    /// Used for a spur partner only.
    pub tooth_chamfer: f64,
    pub root_fillet: bool,
}

/// The type rules of a partner of `gear_type` (None: the picked gear's) meshing beside `picked` on
/// a parallel axis, which [`mesh_partner`] applies first: a ring gear or a rack has its own
/// partners, and the two gears are of one type. They read only the types, so a dialog can offer
/// only the partner types that pass them.
pub fn mesh_types(picked: &GearSpec, gear_type: Option<&GearType>) -> Result<(), SpecError> {
    if matches!(picked.gear_type, GearType::Ring | GearType::Rack) {
        return ring_or_rack_refusal();
    }
    if gear_type.is_some_and(|t| *t != picked.gear_type) {
        return type_refusal(&picked.gear_type);
    }
    Ok(())
}

/// The specification of a gear that meshes externally with `picked` on a parallel axis.
pub fn mesh_partner(picked: &GearSpec, req: &PartnerRequest) -> Result<GearSpec, SpecError> {
    // The type rule speaks before any ring or rack rule of a partner made in a ring's or a rack's image.
    mesh_types(picked, req.gear_type.as_ref())?;
    let gear_type = req.gear_type.clone().unwrap_or_else(|| picked.gear_type.clone());
    let face_width = req.face_width.unwrap_or(picked.face_width);
    if gear_type == GearType::DoubleHelical && (face_width - picked.face_width).abs() > SAME {
        return face_width_refusal();
    }
    let family = GearSpec { gear_type: gear_type.clone(), ..picked.clone() }.family();
    let hand = match (&family, &picked.hand) {
        (GearType::Spur, _) => Hand::Right,
        (_, Hand::Right) => Hand::Left,
        (_, Hand::Left) => Hand::Right,
    };
    let tooth_chamfer = if gear_type == GearType::Spur { req.tooth_chamfer } else { 0.0 };
    let mut partner = GearSpec {
        gear_type,
        teeth: req.teeth,
        face_width,
        hand,
        centre: req.centre.clone(),
        ..picked.clone()
    };
    partner.print.bore_oversize = req.bore_oversize;
    partner.print.tooth_chamfer = tooth_chamfer;
    partner.print.root_fillet = req.root_fillet;
    partner.shift = frozen_auto_shift(&partner);
    partner.validate()?;
    check_external(picked, &partner)?;
    Ok(partner)
}

/// The shift the Auto rule gives `spec`, frozen: `Manual(x)` when x > 0, else `None`.
pub fn frozen_auto_shift(spec: &GearSpec) -> ShiftMode {
    let x = cyl_dims(&GearSpec { shift: ShiftMode::Auto, ..spec.clone() }).x;
    if x > 0.0 {
        ShiftMode::Manual(x)
    } else {
        ShiftMode::None
    }
}

/// The tooth counts a partner sized by ratio may have, from `fewest` to `most`, and how a
/// refusal says so (`needs`: "the partner needs 4 to 400 teeth").
#[derive(Clone, Debug, PartialEq)]
pub struct PartnerTeeth {
    pub fewest: u32,
    pub most: u32,
    pub needs: String,
}

impl PartnerTeeth {
    /// A wheel's: `TEETH_MIN` to `TEETH_MAX`.
    pub fn wheel() -> Self {
        PartnerTeeth { fewest: TEETH_MIN, most: TEETH_MAX, needs: format!("the partner needs {TEETH_MIN} to {TEETH_MAX} teeth") }
    }
}

/// The decimals a ratio to a gear of `z1` teeth is quoted with: enough that a quoted ratio gives
/// its tooth count within the 0.01 tooth `teeth_for_ratio` accepts (at least 4).
fn ratio_decimals(z1: f64) -> usize {
    let mut d = 4;
    while 10f64.powi(d as i32) < 100.0 * z1 {
        d += 1;
    }
    d
}

/// `r` with `d` decimals, rounded up or down (`up`), trailing zeros removed.
fn ratio_text(r: f64, d: usize, up: Option<bool>) -> String {
    let scale = 10f64.powi(d as i32);
    let r = match up {
        Some(true) => (r * scale - 1e-9).ceil() / scale,
        Some(false) => (r * scale + 1e-9).floor() / scale,
        None => r,
    };
    let s = format!("{r:.d$}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// The partner's tooth count for `ratio` = partner teeth / picked teeth, accepted within 0.01 tooth
/// of a whole number, for a wheel partner ([`PartnerTeeth::wheel`]).
pub fn teeth_for_ratio(picked_teeth: u32, ratio: f64) -> Result<u32, SpecError> {
    teeth_for_ratio_in(picked_teeth, ratio, &PartnerTeeth::wheel())
}

/// [`teeth_for_ratio`] for a partner of `partner.fewest` to `partner.most` teeth: a ratio that
/// gives a count outside them is refused with the ratios that give them (each end rounded
/// inwards, so that it is accepted).
pub fn teeth_for_ratio_in(picked_teeth: u32, ratio: f64, partner: &PartnerTeeth) -> Result<u32, SpecError> {
    let z1 = picked_teeth as f64;
    let d = ratio_decimals(z1);
    let (fewest, most) = (f64::from(partner.fewest), f64::from(partner.most));
    let n = ratio * z1;
    // a tooth count as a refusal quotes it: to 0.1, or to 4 significant decimals when smaller
    let count = |teeth: f64| {
        if teeth.abs() >= 1e6 {
            format_ratio(teeth)
        } else if teeth.abs() >= 0.1 || teeth == 0.0 {
            format!("{teeth:.1}").trim_end_matches(".0").to_string()
        } else {
            format!("{teeth:.1e}")
        }
    };
    if !(ratio.is_finite() && ratio > 0.0) || !(n + 0.01 >= fewest && n - 0.01 <= most) {
        let too = if ratio > 0.0 && n > most { "large" } else { "small" };
        let gives = if ratio.is_finite() && ratio > 0.0 { format!("it gives {} teeth; ", count(n)) } else { String::new() };
        return refuse(
            "ratio",
            format!(
                "Ratio {} is too {too}: use {} to {} ({gives}{}).",
                format_ratio(ratio),
                ratio_text(fewest / z1, d, Some(true)),
                ratio_text(most / z1, d, Some(false)),
                partner.needs
            ),
        );
    }
    let whole = n.round();
    if (n - whole).abs() > 0.01 {
        let given = format!("a ratio of {} gives", format_ratio(ratio));
        let near = |t: f64| ratio_text(t / z1, d, None);
        let neighbours: Vec<f64> = [n.floor(), n.ceil()].into_iter().filter(|&t| (fewest..=most).contains(&t)).collect();
        let suggestion = match neighbours[..] {
            [floor, ceil] => format!("the nearest ratios with whole teeth are {} ({floor} teeth) and {} ({ceil} teeth)", near(floor), near(ceil)),
            [one] => format!("the nearest ratio with a whole tooth count from {} to {} is {} ({one} teeth)", partner.fewest, partner.most, near(one)),
            _ => unreachable!("a count within the range has a whole neighbour in it"),
        };
        return refuse("ratio", format!("{given} {} teeth; {suggestion}", count(n)));
    }
    Ok(whole as u32)
}

/// `r` with at most 4 decimals, trailing zeros removed; from a million up, as `1.2346e7`.
pub fn format_ratio(r: f64) -> String {
    let trim = |s: &str| s.trim_end_matches('0').trim_end_matches('.').to_string();
    if r.abs() < 1e6 {
        return trim(&format!("{r:.4}"));
    }
    let s = format!("{r:.4e}");
    let (mantissa, exponent) = s.split_once('e').unwrap_or((&s, "0"));
    format!("{}e{exponent}", trim(mantissa))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dims::inv;
    use crate::spec::{Centre, GearSpec, GearType, Hand, ShiftMode};

    fn close_to(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() < tol, "{a} != {b} (tolerance {tol})");
    }

    fn close(a: f64, b: f64) {
        close_to(a, b, 1e-6);
    }

    fn spur(teeth: u32, shift: ShiftMode) -> GearSpec {
        let mut s = GearSpec { teeth, shift, ..GearSpec::default() };
        s.print.root_fillet = false;
        s
    }

    fn helical(teeth: u32, hand: Hand, shift: ShiftMode) -> GearSpec {
        GearSpec { gear_type: GearType::Helical, helix_angle_deg: 20.0, hand, ..spur(teeth, shift) }
    }

    fn request(teeth: u32, centre: Centre) -> PartnerRequest {
        PartnerRequest {
            gear_type: None,
            teeth,
            face_width: None,
            centre,
            bore_oversize: 0.2,
            tooth_chamfer: 0.0,
            root_fillet: false,
        }
    }

    #[test]
    fn inv_inverse_round_trips() {
        for deg in 1..=85 {
            let alpha = (deg as f64).to_radians();
            let back = inv_inverse(inv(alpha));
            assert!((back - alpha).abs() < 1e-12, "{deg} deg: {back} != {alpha}");
        }
        assert_eq!(inv_inverse(0.0), 0.0);
    }

    #[test]
    fn inv_inverse_is_nan_outside_its_domain() {
        assert!(inv_inverse(-1e-9).is_nan());
        assert!(inv_inverse(inv(85.0_f64.to_radians()) * (1.0 + 1e-9)).is_nan());
        assert!(inv_inverse(f64::NAN).is_nan());
        assert!(inv_inverse(f64::INFINITY).is_nan());
        let tiny = inv_inverse(1e-12);
        assert!(tiny > 0.0 && tiny < 1e-3, "{tiny}");
    }

    #[test]
    fn shifts_too_negative_for_a_tight_mesh_are_refused() {
        let thin = spur(20, ShiftMode::Manual(-0.6));
        assert!(thin.validate().is_ok());
        let e = check_external(&thin, &thin).unwrap_err();
        assert_eq!(e.field, "profile_shift");
        assert_eq!(e.reason, "these profile shifts leave the teeth too thin to mesh without play: use less negative shift");

        let picked = GearSpec { pressure_angle_deg: 14.5, ..spur(12, ShiftMode::Manual(-0.6)) };
        assert!(picked.validate().is_ok());
        let e = mesh_partner(&picked, &request(40, picked.centre.clone())).unwrap_err();
        assert_eq!(e.field, "profile_shift");
    }

    #[test]
    fn shifts_too_large_for_a_tight_mesh_are_refused() {
        // Unvalidated: no working pressure angle up to 85 degrees closes the flanks of these.
        let fat = spur(4, ShiftMode::Manual(60.0));
        assert!(parallel_geometry(&fat, &fat).working_pressure_angle.is_nan());
        let e = check_external(&fat, &fat).unwrap_err();
        assert_eq!(e.field, "profile_shift");
        assert_eq!(e.reason, "these profile shifts are too large to mesh without play: use less shift");
        assert!(!e.reason.contains("NaN"), "{}", e.reason);
    }

    #[test]
    fn shifts_at_the_tight_mesh_limit_still_have_a_geometry() {
        // inv(alpha_t) + 2 tan(alpha_n) (x1 + x2) / (z1 + z2) = 0 at x = -inv(20 deg) 40 / (4 tan 20 deg) each.
        let alpha = 20.0_f64.to_radians();
        let limit = -inv(alpha) * 40.0 / (4.0 * alpha.tan());
        for x in [limit * (1.0 - 1e-12), limit * 0.999] {
            let s = spur(20, ShiftMode::Manual(x));
            let p = parallel_geometry(&s, &s);
            assert!(p.working_pressure_angle >= 0.0 && p.working_pressure_angle < 0.05, "{x}: {p:?}");
            assert!(p.centre_distance.is_finite() && p.contact_ratio.is_finite(), "{x}: {p:?}");
            // Refused, if at all, by another rule.
            if let Err(e) = check_external(&s, &s) {
                assert_ne!(e.field, "profile_shift", "{x}: {e:?}");
            }
        }
    }

    #[test]
    fn standard_pair_keeps_the_standard_centre_distance() {
        let p = parallel_geometry(&spur(20, ShiftMode::None), &spur(40, ShiftMode::None));
        close(p.centre_distance, 60.0);
        close(p.standard_centre_distance, 60.0);
        close(p.working_pressure_angle.to_degrees(), 20.0);
        close_to(p.contact_ratio, 1.6352, 1e-4);
        close(p.overlap_ratio, 0.0);
        close(p.tip_clearance, 0.5);
        close(p.ratio, 2.0);
    }

    #[test]
    fn shifted_pairs_use_the_working_centre_distance() {
        // (picked, partner, a_w, alpha_wt in degrees, contact ratio, tip clearance)
        let cases = [
            (spur(10, ShiftMode::Auto), spur(20, ShiftMode::Auto), 30.762747, 23.595607, 1.3310, 0.432524),
            (spur(10, ShiftMode::Auto), spur(10, ShiftMode::Auto), 21.369035, 28.419098, 1.2366, 0.208591),
            (spur(20, ShiftMode::Manual(0.5)), spur(20, ShiftMode::None), 40.925057, 23.299171, 1.4410, 0.425057),
            (
                helical(12, Hand::Right, ShiftMode::Auto),
                helical(30, Hand::Left, ShiftMode::Auto),
                45.021806,
                22.220400,
                1.3687,
                0.492239,
            ),
            (
                helical(20, Hand::Right, ShiftMode::None),
                helical(30, Hand::Left, ShiftMode::None),
                53.208889,
                21.172832,
                1.4796,
                0.5,
            ),
        ];
        for (picked, partner, a_w, alpha_wt, eps, clearance) in cases {
            let p = parallel_geometry(&picked, &partner);
            close(p.centre_distance, a_w);
            close(p.working_pressure_angle.to_degrees(), alpha_wt);
            close_to(p.contact_ratio, eps, 1e-4);
            close(p.tip_clearance, clearance);
        }
        let p = parallel_geometry(
            &helical(12, Hand::Right, ShiftMode::Auto),
            &helical(30, Hand::Left, ShiftMode::Auto),
        );
        close(p.standard_centre_distance, 44.695466);
        let p = parallel_geometry(
            &helical(20, Hand::Right, ShiftMode::None),
            &helical(30, Hand::Left, ShiftMode::None),
        );
        // 10 sin 20 / (2 pi)
        close(p.overlap_ratio, 0.544342);
        close(p.ratio, 1.5);
    }

    #[test]
    fn check_external_refusals() {
        let spur20 = spur(20, ShiftMode::None);
        let e = check_external(&spur20, &helical(30, Hand::Left, ShiftMode::None)).unwrap_err();
        assert_eq!(e.field, "type");
        assert!(e.reason.contains("spur"), "{}", e.reason);
        assert_eq!(e.reason, "a spur gear meshes on a parallel axis only with another spur gear");

        let e = check_external(&helical(20, Hand::Right, ShiftMode::None), &helical(30, Hand::Right, ShiftMode::None))
            .unwrap_err();
        assert_eq!(e.field, "hand");

        // a_w 43.217159, tips at 24, roots at 19.5
        let x1 = spur(20, ShiftMode::Manual(1.0));
        close(parallel_geometry(&x1, &x1).centre_distance, 43.217159);
        let e = check_external(&x1, &x1).unwrap_err();
        assert_eq!(e.field, "teeth");
        assert!(e.reason.contains("tip clearance -0.283"), "{}", e.reason);

        let short = GearSpec { addendum: 0.4, dedendum: 0.6, ..spur(20, ShiftMode::None) };
        let e = check_external(&short, &short).unwrap_err();
        assert_eq!(e.field, "teeth");
        assert!(e.reason.contains("contact ratio"), "{}", e.reason);

        assert!(check_external(&spur20, &spur(40, ShiftMode::None)).is_ok());
    }

    #[test]
    fn a_collision_of_an_undercut_pinion_names_the_remedy() {
        // An unshifted 7 tooth pinion is undercut (undercut-free shift 0.59): the guard catches it.
        let pinion = spur(7, ShiftMode::None);
        for (picked, partner) in [(pinion.clone(), spur(20, ShiftMode::None)), (spur(30, ShiftMode::None), pinion.clone())] {
            let e = check_external(&picked, &partner).unwrap_err();
            assert_eq!(e.field, "teeth");
            assert_eq!(
                e.reason,
                "the teeth of this pair would collide: the 7-tooth gear has too little profile shift and is undercut; \
                 use automatic profile shift on the 7-tooth gear"
            );
        }
        // A manual shift below the undercut-free one is undercut too.
        let e = check_external(&spur(7, ShiftMode::Manual(0.1)), &spur(20, ShiftMode::None)).unwrap_err();
        assert!(e.reason.contains("use automatic profile shift on the 7-tooth gear"), "{}", e.reason);
        let e = check_external(&pinion, &spur(10, ShiftMode::None)).unwrap_err();
        assert_eq!(e.field, "teeth");
        assert_eq!(
            e.reason,
            "the teeth of this pair would collide: both gears (7 and 10 teeth) have too little profile shift and are \
             undercut; use automatic profile shift on both"
        );
    }

    #[test]
    fn an_undercut_gear_of_a_pair_with_one_tooth_count_is_named_by_its_role() {
        let (undercut, shifted) = (spur(7, ShiftMode::None), spur(7, ShiftMode::Auto));
        let e = collision_refusal::<()>(&undercut, &shifted).unwrap_err();
        assert_eq!(e.field, "teeth");
        assert_eq!(
            e.reason,
            "the teeth of this pair would collide: the picked gear has too little profile shift and is undercut; \
             use automatic profile shift on the picked gear"
        );
        let e = collision_refusal::<()>(&shifted, &undercut).unwrap_err();
        assert_eq!(e.field, "teeth");
        assert_eq!(
            e.reason,
            "the teeth of this pair would collide: the partner has too little profile shift and is undercut; \
             use automatic profile shift on the partner"
        );
    }

    #[test]
    fn a_collision_without_undercut_keeps_the_plain_reason() {
        // No pair of gears without undercut collides after the rules (Appendix B's sweep), so the
        // wording is checked on the refusal itself.
        for (picked, partner) in [
            (spur(20, ShiftMode::None), spur(40, ShiftMode::None)),
            (spur(10, ShiftMode::Auto), spur(12, ShiftMode::Manual(0.5))),
            (helical(12, Hand::Right, ShiftMode::Auto), helical(30, Hand::Left, ShiftMode::None)),
        ] {
            let e = collision_refusal::<()>(&picked, &partner).unwrap_err();
            assert_eq!(e.field, "teeth");
            assert_eq!(e.reason, "the teeth of this pair would collide");
        }
    }

    #[test]
    fn check_external_refuses_what_must_match() {
        let picked = helical(20, Hand::Right, ShiftMode::None);
        let partner = helical(30, Hand::Left, ShiftMode::None);
        let field = |p: GearSpec| check_external(&picked, &p).unwrap_err().field;
        assert_eq!(field(GearSpec { module: 2.5, ..partner.clone() }), "module");
        assert_eq!(field(GearSpec { pressure_angle_deg: 25.0, ..partner.clone() }), "pressure_angle");
        assert_eq!(field(GearSpec { helix_angle_deg: 25.0, ..partner.clone() }), "helix_angle");
        let dh = |s: &GearSpec, width: f64, groove: f64| GearSpec {
            gear_type: GearType::DoubleHelical,
            face_width: width,
            groove_width: groove,
            ..s.clone()
        };
        let e = check_external(&dh(&picked, 10.0, 3.0), &dh(&partner, 10.0, 2.0)).unwrap_err();
        assert_eq!(e.field, "face_width");
        assert_eq!(e.reason, "a double helical partner has the picked gear's face width and groove");
        assert_eq!(check_external(&dh(&picked, 10.0, 3.0), &dh(&partner, 12.0, 3.0)).unwrap_err().field, "face_width");
        assert!(check_external(&dh(&picked, 10.0, 3.0), &dh(&partner, 10.0, 3.0)).is_ok());
    }

    #[test]
    fn mesh_partner_derives_what_must_match() {
        let picked = GearSpec {
            module: 1.5,
            pressure_angle_deg: 25.0,
            addendum: 0.9,
            dedendum: 1.2,
            face_width: 8.0,
            ..helical(20, Hand::Right, ShiftMode::None)
        };
        let mut picked = picked;
        picked.print.backlash = 0.2;
        let partner = mesh_partner(&picked, &request(30, picked.centre.clone())).unwrap();
        assert_eq!(partner.gear_type, GearType::Helical);
        assert_eq!(partner.teeth, 30);
        assert_eq!(partner.module, 1.5);
        assert_eq!(partner.pressure_angle_deg, 25.0);
        assert_eq!(partner.helix_angle_deg, 20.0);
        assert_eq!(partner.hand, Hand::Left);
        assert_eq!(partner.addendum, 0.9);
        assert_eq!(partner.dedendum, 1.2);
        assert_eq!(partner.print.backlash, 0.2);
        assert_eq!(partner.face_width, 8.0);
        assert_eq!(partner.shift, ShiftMode::None);

        let picked = spur(20, ShiftMode::None);
        let partner = mesh_partner(&picked, &request(10, picked.centre.clone())).unwrap();
        assert_eq!(partner.hand, Hand::Right);
        match partner.shift {
            ShiftMode::Manual(x) => close(x, 0.415111),
            other => panic!("expected a manual shift, got {other:?}"),
        }
    }

    #[test]
    fn mesh_partner_takes_the_request_print_settings() {
        let picked = spur(20, ShiftMode::None);
        let req = PartnerRequest { tooth_chamfer: 0.3, bore_oversize: 0.4, root_fillet: true, ..request(40, picked.centre.clone()) };
        let partner = mesh_partner(&picked, &req).unwrap();
        assert_eq!(partner.print.tooth_chamfer, 0.3);
        assert_eq!(partner.print.bore_oversize, 0.4);
        assert!(partner.print.root_fillet);
        let picked = helical(20, Hand::Left, ShiftMode::None);
        let partner = mesh_partner(&picked, &PartnerRequest { tooth_chamfer: 0.3, ..request(30, picked.centre.clone()) }).unwrap();
        assert_eq!(partner.print.tooth_chamfer, 0.0);
        assert_eq!(partner.hand, Hand::Right);
    }

    #[test]
    fn mesh_partner_of_double_helical_keeps_width_and_groove() {
        let picked = GearSpec {
            gear_type: GearType::DoubleHelical,
            groove_width: 3.0,
            face_width: 10.0,
            ..helical(20, Hand::Right, ShiftMode::None)
        };
        let partner = mesh_partner(&picked, &request(30, picked.centre.clone())).unwrap();
        assert_eq!(partner.gear_type, GearType::DoubleHelical);
        assert_eq!(partner.groove_width, 3.0);
        assert_eq!(partner.face_width, 10.0);
        let e = mesh_partner(&picked, &PartnerRequest { face_width: Some(12.0), ..request(30, picked.centre.clone()) })
            .unwrap_err();
        assert_eq!(e.field, "face_width");
        // The same width to rounding, as check_external allows it.
        let req = PartnerRequest { face_width: Some(10.0 + 1e-13), ..request(30, picked.centre.clone()) };
        assert!(mesh_partner(&picked, &req).is_ok());
    }

    #[test]
    fn mesh_partner_refuses_another_family() {
        let picked = spur(20, ShiftMode::None);
        let req = PartnerRequest { gear_type: Some(GearType::Helical), ..request(30, picked.centre.clone()) };
        assert_eq!(mesh_partner(&picked, &req).unwrap_err().field, "type");
    }

    #[test]
    fn frozen_auto_shift_is_manual_only_when_positive() {
        assert_eq!(frozen_auto_shift(&spur(20, ShiftMode::Auto)), ShiftMode::None);
        assert_eq!(frozen_auto_shift(&spur(30, ShiftMode::Manual(0.5))), ShiftMode::None);
        match frozen_auto_shift(&spur(10, ShiftMode::None)) {
            ShiftMode::Manual(x) => close(x, 0.415111),
            other => panic!("expected a manual shift, got {other:?}"),
        }
    }

    #[test]
    fn teeth_for_ratio_rounds_only_near_whole() {
        assert_eq!(teeth_for_ratio(20, 1.5), Ok(30));
        assert_eq!(teeth_for_ratio(20, 1.5004), Ok(30));
        assert_eq!(teeth_for_ratio(15, 1.3333), Ok(20));
        let e = teeth_for_ratio(20, 1.53).unwrap_err();
        assert_eq!(e.field, "ratio");
        assert_eq!(
            e.reason,
            "a ratio of 1.53 gives 30.6 teeth; the nearest ratios with whole teeth are 1.5 (30 teeth) and 1.55 (31 teeth)"
        );
        let e = teeth_for_ratio(20, 0.1).unwrap_err();
        assert_eq!(e.field, "ratio");
        assert!(e.reason.contains("2 teeth"), "{}", e.reason);
        let e = teeth_for_ratio(20, 25.0).unwrap_err();
        assert_eq!(e.field, "ratio");
        assert!(e.reason.contains("500 teeth"), "{}", e.reason);
        assert_eq!(teeth_for_ratio(20, -1.0).unwrap_err().field, "ratio");
        assert_eq!(teeth_for_ratio(20, f64::NAN).unwrap_err().field, "ratio");
        assert_eq!(teeth_for_ratio(20, 0.0).unwrap_err().field, "ratio");
    }

    #[test]
    fn teeth_for_ratio_suggests_only_tooth_counts_from_4_to_400() {
        let reason = |z1: u32, ratio: f64| {
            let e = teeth_for_ratio(z1, ratio).unwrap_err();
            assert_eq!(e.field, "ratio");
            e.reason
        };
        assert_eq!(
            reason(20, 0.19),
            "Ratio 0.19 is too small: use 0.2 to 20 (it gives 3.8 teeth; the partner needs 4 to 400 teeth)."
        );
        assert_eq!(
            reason(20, 20.03),
            "Ratio 20.03 is too large: use 0.2 to 20 (it gives 400.6 teeth; the partner needs 4 to 400 teeth)."
        );
        assert_eq!(
            reason(20, 0.01),
            "Ratio 0.01 is too small: use 0.2 to 20 (it gives 0.2 teeth; the partner needs 4 to 400 teeth)."
        );
        assert_eq!(
            reason(20, 25.03),
            "Ratio 25.03 is too large: use 0.2 to 20 (it gives 500.6 teeth; the partner needs 4 to 400 teeth)."
        );
        assert_eq!(
            reason(7, 1.123456789),
            "a ratio of 1.1235 gives 7.9 teeth; the nearest ratios with whole teeth are 1 (7 teeth) and 1.1429 (8 teeth)"
        );
        assert_eq!(reason(20, 25.0), "Ratio 25 is too large: use 0.2 to 20 (it gives 500 teeth; the partner needs 4 to 400 teeth).");
        assert_eq!(
            reason(20, 20.53),
            "Ratio 20.53 is too large: use 0.2 to 20 (it gives 410.6 teeth; the partner needs 4 to 400 teeth)."
        );
        assert_eq!(
            reason(20, 1e300),
            "Ratio 1e300 is too large: use 0.2 to 20 (it gives 2e301 teeth; the partner needs 4 to 400 teeth)."
        );
        assert_eq!(
            reason(20, 1.234567e7),
            "Ratio 1.2346e7 is too large: use 0.2 to 20 (it gives 2.4691e8 teeth; the partner needs 4 to 400 teeth)."
        );
    }

    /// Both ends of the range a refusal quotes are accepted, for every picked tooth count and the
    /// partner ranges Mate sizes by ratio (a wheel's, and narrower ones), and the ratio of every
    /// count a refusal suggests gives that count.
    #[test]
    fn the_quoted_ratios_are_accepted() {
        let quoted = |reason: &str| -> (f64, f64) {
            let range = reason.split(": use ").nth(1).unwrap().split(" (").next().unwrap();
            let (low, high) = range.split_once(" to ").unwrap();
            (low.parse().unwrap(), high.parse().unwrap())
        };
        for z1 in TEETH_MIN..=TEETH_MAX {
            for partner in [PartnerTeeth::wheel(), PartnerTeeth { fewest: 12, most: 80, needs: "a worm wheel needs 12 to 80 teeth".into() }] {
                let (low, high) = quoted(&teeth_for_ratio_in(z1, 1e6, &partner).unwrap_err().reason);
                assert_eq!(teeth_for_ratio_in(z1, low, &partner), Ok(partner.fewest), "{z1}: {low}");
                assert_eq!(teeth_for_ratio_in(z1, high, &partner), Ok(partner.most), "{z1}: {high}");
                assert_eq!(quoted(&teeth_for_ratio_in(z1, 0.0, &partner).unwrap_err().reason), (low, high));
            }
            // the nearest ratios suggested give their counts
            let e = teeth_for_ratio(z1, (f64::from(TEETH_MIN) + 0.5) / f64::from(z1)).unwrap_err();
            for part in e.reason.split(" are ").nth(1).unwrap_or("").split(" and ") {
                let (r, teeth) = part.split_once(" (").unwrap();
                let teeth: u32 = teeth.split(' ').next().unwrap().parse().unwrap();
                assert_eq!(teeth_for_ratio(z1, r.parse().unwrap()), Ok(teeth), "{z1}: {}", e.reason);
            }
        }
        // a worm wheel's range for a 2-start worm: 6 to 40
        let wheel = PartnerTeeth { fewest: 12, most: 80, needs: "a worm wheel needs 12 to 80 teeth".into() };
        assert_eq!(
            teeth_for_ratio_in(2, 50.0, &wheel).unwrap_err().reason,
            "Ratio 50 is too large: use 6 to 40 (it gives 100 teeth; a worm wheel needs 12 to 80 teeth)."
        );
        // a very small ratio gives a count shown to its first digits
        assert!(teeth_for_ratio(20, 1e-6).unwrap_err().reason.contains("it gives 2.0e-5 teeth"));
    }

    #[test]
    fn format_ratio_keeps_at_most_four_decimals() {
        assert_eq!(format_ratio(1.5), "1.5");
        assert_eq!(format_ratio(1.55), "1.55");
        assert_eq!(format_ratio(2.0), "2");
        assert_eq!(format_ratio(4.0 / 3.0), "1.3333");
        assert_eq!(format_ratio(999_999.0), "999999");
        assert_eq!(format_ratio(1e6), "1e6");
        assert_eq!(format_ratio(1.5e300), "1.5e300");
    }

    #[test]
    fn check_external_refuses_rings_and_racks() {
        let spur = spur(20, ShiftMode::None);
        let ring = GearSpec { gear_type: GearType::Ring, teeth: 60, ring_rim: 5.0, ..spur.clone() };
        let rack = GearSpec { gear_type: GearType::Rack, teeth: 10, rack_height: 12.0, ..spur.clone() };
        let reason = "a ring gear meshes only with a pinion inside it and a rack only with a pinion beside it";
        for (picked, partner) in [(&spur, &ring), (&ring, &spur), (&spur, &rack), (&rack, &spur), (&ring, &ring), (&rack, &rack)] {
            let e = check_external(picked, partner).unwrap_err();
            assert_eq!((e.field, e.reason.as_str()), ("type", reason), "{:?} + {:?}", picked.gear_type, partner.gear_type);
        }
    }

    /// A picked ring or rack is refused by the type rule before its partner is validated, so no
    /// ring or rack rule (here a rim, a height or a tooth count a ring or rack cannot have)
    /// speaks first, whatever type is asked for.
    #[test]
    fn mesh_partner_refuses_a_picked_ring_or_rack_by_its_type() {
        let reason = "a ring gear meshes only with a pinion inside it and a rack only with a pinion beside it";
        let ring = GearSpec { gear_type: GearType::Ring, teeth: 60, ring_rim: 5.0, ..spur(20, ShiftMode::None) };
        let rack = GearSpec { gear_type: GearType::Rack, teeth: 10, rack_height: 12.0, ..spur(20, ShiftMode::None) };
        for picked in [ring, rack] {
            for (teeth, gear_type) in [(4, None), (500, None), (30, Some(GearType::Spur)), (30, None)] {
                let req = PartnerRequest { gear_type: gear_type.clone(), ..request(teeth, picked.centre.clone()) };
                let e = mesh_partner(&picked, &req).unwrap_err();
                assert_eq!((e.field, e.reason.as_str()), ("type", reason), "{:?} z{teeth} {gear_type:?}", picked.gear_type);
            }
        }
    }
}
