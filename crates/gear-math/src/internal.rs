//! A pinion meshing inside a ring gear on a parallel axis: the pair's geometry, its checks, the
//! partner of either gear and the phase that puts a pinion tooth into a ring space. The pinion is
//! gear 1, the ring gear 2; a ring has no profile shift (x2 = 0). Lengths in mm, angles in radians.

use crate::dims::{cyl_dims, inv, ring_backlash_suffices, ring_flank_fit, ring_outer_radius, stated_least_ring_backlash, undercut_free_shift};
use crate::limits::RING_TEETH_MAX;
use crate::mesh::{frozen_auto_shift, inv_inverse, PairRefusal, PartnerRequest};
use crate::mesh_check::{internal_interferes_within, RunWork, Work, INTERNAL_UNIT, MESH_SAMPLES};
use crate::phase::{mid_twist, wrap_to_pitch};
use crate::spec::{Form, GearSpec, GearType, Hand, Print, ShiftMode, SpecError, WheelKind, MAX_TIP_DIAMETER};
use std::f64::consts::PI;

/// The geometry of a pinion meshing inside a ring gear.
#[derive(Clone, Debug, PartialEq)]
pub struct InternalPair {
    /// The working centre distance a_w, mm.
    pub centre_distance: f64,
    /// The working transverse pressure angle alpha_wt, radians.
    pub working_pressure_angle: f64,
    /// The transverse contact ratio.
    pub contact_ratio: f64,
    /// The overlap ratio of one tooth row; 0 for a straight pair.
    pub overlap_ratio: f64,
    /// The smaller gap between one gear's tip circle and the other's root circle, mm.
    pub tip_clearance: f64,
    /// Ring teeth / pinion teeth.
    pub ratio: f64,
}

/// Values closer than this count as the same.
const SAME: f64 = 1e-12;

/// The pair's geometry, without checking that the two can mesh (both share m_t and alpha_t).
///
/// When no working pressure angle up to 85 degrees closes the flanks without play (the pinion's
/// shift too large for the tooth difference), `working_pressure_angle`, `centre_distance`,
/// `contact_ratio` and `tip_clearance` are NaN, as [`crate::mesh::parallel_geometry`] gives them.
pub fn internal_geometry(pinion: &GearSpec, ring: &GearSpec) -> InternalPair {
    let (d1, d2) = (cyl_dims(pinion), cyl_dims(ring));
    let (z1, z2) = (pinion.teeth as f64, ring.teeth as f64);
    let alpha_n = pinion.pressure_angle_deg.to_radians();
    let alpha_t = d1.alpha_t;
    // The ring has no shift: x2 = 0.
    let alpha_wt = inv_inverse(2.0 * alpha_n.tan() * (0.0 - d1.x) / (z2 - z1) + inv(alpha_t));
    let a_w = (d2.pitch_r - d1.pitch_r) * alpha_t.cos() / alpha_wt.cos();
    // The ring's path of contact ends at its tip circle, or at its base circle when its tips lie
    // inside it (its flanks are not involutes there).
    let path1 = (d1.tip_r * d1.tip_r - d1.base_r * d1.base_r).sqrt();
    let ring_end = d2.tip_r.max(d2.base_r);
    let path2 = (ring_end * ring_end - d2.base_r * d2.base_r).sqrt();
    let contact_ratio = (path1 - path2 + a_w * alpha_wt.sin()) / (PI * d1.m_t * alpha_t.cos());
    let row = d1.row_width.min(d2.row_width);
    let overlap_ratio = row * pinion.helix_rad().sin() / (PI * d1.m_n);
    // The ring's tip circle is its inner one, its root circle its outer one.
    let tip_clearance = (d2.root_r - (a_w + d1.tip_r)).min(d2.tip_r - a_w - d1.root_r);
    InternalPair {
        centre_distance: a_w,
        working_pressure_angle: alpha_wt,
        contact_ratio,
        overlap_ratio,
        tip_clearance,
        ratio: z2 / z1,
    }
}

fn refuse<T>(field: &'static str, reason: impl Into<String>) -> Result<T, SpecError> {
    Err(SpecError { field, reason: reason.into() })
}

fn family_name(family: &GearType) -> &'static str {
    match family {
        GearType::Helical => "helical",
        GearType::Herringbone => "herringbone",
        _ => "spur",
    }
}

fn form_name(form: &Form) -> &'static str {
    match form {
        Form::Straight => "straight",
        Form::Helical => "helical",
        Form::Herringbone => "herringbone",
    }
}

/// The form of the ring gear a pinion of `pinion_type` meshes inside, or the refusal of that type.
pub fn ring_form_for(pinion_type: &GearType) -> Result<Form, SpecError> {
    match pinion_type {
        GearType::Spur => Ok(Form::Straight),
        GearType::Helical => Ok(Form::Helical),
        GearType::Herringbone => Ok(Form::Herringbone),
        GearType::DoubleHelical => refuse("type", "a double helical gear has no ring partner in this version"),
        GearType::Ring | GearType::Rack | GearType::Worm | GearType::WormWheel => {
            refuse("type", "a ring gear meshes with a spur, helical or herringbone pinion inside it")
        }
    }
}

/// The type rules of an internal pair, the same whichever gear was picked: a pinion of
/// `pinion_type` inside `ring`.
pub fn check_types(pinion_type: &GearType, ring: &GearSpec) -> Result<(), SpecError> {
    ring_form_for(pinion_type)?;
    if ring.gear_type != GearType::Ring {
        return refuse("type", "a pinion meshes inside a ring gear only");
    }
    if *pinion_type != ring.family() {
        return refuse(
            "type",
            format!(
                "a {} ring gear meshes only with a {} pinion",
                form_name(&ring.form),
                family_name(&ring.family())
            ),
        );
    }
    Ok(())
}

/// Checks that `pinion` meshes inside `ring` on a parallel axis. Both gears are judged here,
/// whichever of them was picked.
///
/// Invariant: the 2D check always runs with the pinion at rotation 0 and the ring at position
/// angle 0, its phase worked out for that, whatever the placement `mate` then makes; so the
/// verdict, and the work spent against [`CHECK_WORK`], do not depend on the placement.
pub fn check_internal(pinion: &GearSpec, ring: &GearSpec) -> Result<InternalPair, SpecError> {
    check_internal_with_cost(pinion, ring).map_err(|r| r.error)
}

/// [`check_internal`], saying whether a refusal is one for cost (the 2D check gave up at
/// [`CHECK_WORK`]).
pub fn check_internal_with_cost(pinion: &GearSpec, ring: &GearSpec) -> Result<InternalPair, PairRefusal> {
    check_internal_within(pinion, ring, &RunWork::new())
}

/// [`check_internal_with_cost`] as one of the checks of a plugin run: the 2D check, and the
/// search for a remedy when it refuses, spend [`CHECK_WORK`] or what is left of `run` (a unit
/// weighing [`INTERNAL_UNIT`] there), whichever is less. A refusal for cost (`too_long`) with `run`
/// [`exhausted`](RunWork::exhausted) is the run's; otherwise it is this pair's own.
pub fn check_internal_within(pinion: &GearSpec, ring: &GearSpec, run: &RunWork) -> Result<InternalPair, PairRefusal> {
    let mut too_long = false;
    internal_check(pinion, ring, run, &mut too_long).map_err(|error| PairRefusal { too_long, error })
}

/// The body of [`check_internal`]; sets `too_long` when the 2D check gives up at its limit or
/// at `run`'s.
fn internal_check(pinion: &GearSpec, ring: &GearSpec, run: &RunWork, too_long: &mut bool) -> Result<InternalPair, SpecError> {
    check_types(&pinion.gear_type, ring)?;
    let same = |what: &str| format!("a ring gear and its pinion need the same {what}");
    if (pinion.module - ring.module).abs() > SAME {
        return refuse("module", same("module"));
    }
    if (pinion.pressure_angle_deg - ring.pressure_angle_deg).abs() > SAME {
        return refuse("pressure_angle", same("pressure angle"));
    }
    // A straight pair ignores its helix angle and hand, as a spur gear does.
    if ring.family() != GearType::Spur {
        if (pinion.helix_angle_deg - ring.helix_angle_deg).abs() > SAME {
            return refuse("helix_angle", same("helix angle"));
        }
        if pinion.hand != ring.hand {
            return refuse("hand", "a ring gear and its pinion have the same hand");
        }
    }
    // The built ring is a little fuller than its exact outline: a pair with less backlash than
    // four times that may bind, whatever its teeth.
    if !ring_backlash_suffices(ring.module, pinion.print.backlash) || !ring_backlash_suffices(ring.module, ring.print.backlash) {
        let least = stated_least_ring_backlash(ring.module);
        return refuse(
            "backlash",
            format!(
                "a ring gear and its pinion need a backlash of at least {least:.3} mm: \
                 the ring's built flanks may lie up to {} mm outside their exact shape",
                up_to_hundred_thousandths(ring_flank_fit(ring.module))
            ),
        );
    }
    let pair = internal_geometry(pinion, ring);
    // What the check spent counts against the search for a remedy when it refuses.
    let work = run.for_check(CHECK_WORK, INTERNAL_UNIT);
    let fit = fit_failure(pinion, ring, &pair, &work);
    run.settle(&work, CHECK_WORK, INTERNAL_UNIT);
    match fit {
        Ok(None) => Ok(pair),
        Ok(Some(misfit)) => {
            // The search for the remedy is work of the run too.
            let most = REFUSAL_WORK.saturating_sub(work.spent());
            let search = run.for_check(most, INTERNAL_UNIT);
            let refusal = fit_refusal(pinion, ring, misfit, &search);
            run.settle(&search, most, INTERNAL_UNIT);
            Err(refusal)
        }
        Err(GaveUp) => {
            *too_long = true;
            refuse(
                "teeth",
                format!(
                    "a {}-tooth pinion this close in size to a {}-tooth ring takes longer to check than a plugin run may: \
                     use a ring with more teeth or a pinion with fewer",
                    pinion.teeth, ring.teeth
                ),
            )
        }
    }
}

/// The most work ([`Work`]) the 2D check of an internal pair may spend; the external check has
/// its own limit, [`crate::mesh::EXTERNAL_CHECK_WORK`], and the rack check
/// [`crate::rack_pair::RACK_CHECK_WORK`]. The checks count outline points made, segments looked
/// at and placed, pairs of pieces compared, and the vertex test's vertices and pieces looked at.
/// A pair whose check needs more is refused as too long to check, never accepted.
///
/// The plugin's fuel is 2e10 (raised from 5e9 in the stage 2b math fix round; SolidCraft's
/// ceiling is 1e11); this limit and [`REFUSAL_WORK`] are four times stage 2b Task 7's. Through
/// the plugin (`plugin test` with the fuel lowered until the run runs out), an internal check
/// that spends this limit (case `mate-ring-too-close-to-check`) passes with 1.156e10 fuel and
/// runs out at 1.125e10: 219 fuel a unit, a margin of 1.73 (natively about 175 thousand units a
/// millisecond). It is the dearest a run's checks can be ([`crate::mesh_check::RUN_WORK`]).
/// Nearly every pair needs far less (z20 in z60 0.3 million, m1 z300 in z400 2.4 million, m1
/// z392 in z400 8.8 million).
///
/// What it refuses, as measured by `rack_pair`'s `worst_cost_inputs_of_the_three_checks` (stage
/// 2b math fix round 5; its doc says what it covers: 24,100 valid inputs that reach the 2D check,
/// pinions 5 and 8 teeth smaller than their ring, at the least ring backlash and 0.01 more): 509,
/// with rings of every size tried at modules 0.3 to 0.5 (360, 380, 390 and 400 teeth): 371 at
/// module 0.3 (341 at the least backlash 0.004, 30 at 0.014), 92 at 0.4 (60 and 32), 42 at 0.5
/// (26 and 16), and 4 at module 2 (helical 45 degrees at 30 degrees, addendum 0.3, backlash 0.022,
/// pinions of 392 and 395 teeth in a 400-tooth ring). None at module 0.7, 1, 5 or 20, where only the largest ring was searched (the
/// heaviest accepted there: 28.8 million at module 0.7, 24.2 at 1, 14.5 at 5, 2.5 at 20; 17.6 at
/// module 2). The heaviest accepted comes within 0.05 million of the limit (m0.3 z375 in z380
/// at 14.5 degrees). Other inputs were not searched.
pub const CHECK_WORK: u64 = 52_000_000;

/// The most work a refusal of an internal pair may spend, its own check included, before it
/// gives up naming the smallest ring and only says the ring is too small (the search checks one
/// ring after another: m1 z300 in z304 spends 7.8 million in all and names 308, z300 in z301
/// 9.5 million; m1 z386 in z387 at 25 degrees gives up).
pub const REFUSAL_WORK: u64 = 36_000_000;

/// A search that passed its work limit before it was done.
#[derive(Clone, Copy, Debug, PartialEq)]
struct GaveUp;

/// Why a pinion does not fit inside a ring.
enum Misfit {
    /// A rule of the pair's geometry, said in these words.
    Rule(String),
    /// The outlines cross or touch.
    Interferes,
}

/// `mm` rounded up to 0.00001 mm, without trailing zeros: an upper bound stated so that it is
/// never below the value (the flank fit of module 1.7 is 0.00255 mm).
fn up_to_hundred_thousandths(mm: f64) -> String {
    let up = ((mm - 1e-12) * 1e5).ceil() / 1e5;
    format!("{up:.5}").trim_end_matches('0').trim_end_matches('.').to_string()
}

/// The refusal of a pinion that does not fit inside a ring, with its remedy (the pair has at least
/// the least backlash: [`check_internal`] refuses less first). An undercut pinion is told first
/// to use automatic profile shift, the ring being the other remedy.
///
/// The search for that ring spends `work`: [`REFUSAL_WORK`] less what the check that refused
/// spent, or what is left of the run's budget. Past it the refusal says only that the ring is
/// too small (no input may run the plugin out of fuel: a large near-equal pinion and ring cost
/// the most).
fn fit_refusal(pinion: &GearSpec, ring: &GearSpec, misfit: Misfit, work: &Work) -> SpecError {
    let smallest = || smallest_ring_within(pinion, ring, work);
    let larger = "this ring is too small for this pinion: use a ring with more teeth".to_string();
    let (why, remedy) = match misfit {
        Misfit::Rule(why) => {
            let remedy = match smallest() {
                Ok(Some(n)) => format!("this pinion needs a ring of at least {n} teeth"),
                Ok(None) => format!("no ring up to {RING_TEETH_MAX} teeth fits this pinion"),
                Err(GaveUp) => larger,
            };
            (why, remedy)
        }
        Misfit::Interferes => {
            let d1 = cyl_dims(pinion);
            let undercut = d1.x < undercut_free_shift(pinion.addendum, pinion.teeth, d1.alpha_t, pinion.helix_rad()) - 1e-9;
            let remedy = match (undercut, smallest()) {
                (true, Ok(Some(n))) => format!(
                    "the pinion has too little profile shift and is undercut; use automatic profile shift on it, \
                     or a ring of at least {n} teeth"
                ),
                (true, Ok(None)) => "the pinion has too little profile shift and is undercut; use automatic profile shift on it".into(),
                (true, Err(GaveUp)) => "the pinion has too little profile shift and is undercut; use automatic profile shift on it, \
                                        or a ring with more teeth"
                    .to_string(),
                (false, Ok(Some(n))) => format!("this pinion needs a ring of at least {n} teeth"),
                (false, Ok(None)) => format!("no ring up to {RING_TEETH_MAX} teeth fits this pinion"),
                (false, Err(GaveUp)) => larger,
            };
            ("the pinion and ring would interfere".to_string(), remedy)
        }
    };
    SpecError { field: "teeth", reason: format!("{why}: {remedy}") }
}

/// Why `pinion` does not fit inside `ring` (the rules that depend on the ring's tooth count), or
/// None when it fits. Trimming (assembly by moving the pinion radially) is not checked: the
/// pinion goes in along its axis.
///
/// The 2D check counts its work into `work` and gives up when it passes its limit.
// `!(total >= 1.0)` is meant: it also refuses NaN.
#[allow(clippy::neg_cmp_op_on_partial_ord)]
fn fit_failure(pinion: &GearSpec, ring: &GearSpec, pair: &InternalPair, work: &Work) -> Result<Option<Misfit>, GaveUp> {
    let rule = |why: String| Ok(Some(Misfit::Rule(why)));
    if ring.teeth <= pinion.teeth {
        return rule("the ring needs more teeth than the pinion".into());
    }
    if pair.working_pressure_angle.is_nan() {
        return rule("the pinion's profile shift leaves no working pressure angle in this ring".into());
    }
    if pair.tip_clearance <= 1e-9 {
        return rule(format!(
            "the tips of one gear would reach into the other's root (tip clearance {:.3} mm)",
            pair.tip_clearance
        ));
    }
    let total = pair.contact_ratio + pair.overlap_ratio;
    if !(total >= 1.0) {
        return rule(format!("this pair would mesh with a contact ratio of {total:.2}, under 1"));
    }
    // The closed-form interference conditions are replaced by the outlines actually built.
    let ring_rotation = internal_phase(pinion, ring, 0.0, 0.0);
    match internal_interferes_within(pinion, ring, pair.centre_distance, 0.0, ring_rotation, 0.0, MESH_SAMPLES, work) {
        Some(true) => Ok(Some(Misfit::Interferes)),
        Some(false) => Ok(None),
        None => Err(GaveUp),
    }
}

/// Whether `pinion` fits inside `ring`: the ring is valid and the fit rules pass.
#[cfg(test)]
fn fits(pinion: &GearSpec, ring: &GearSpec) -> bool {
    fits_within(pinion, ring, &Work::unlimited()) == Ok(true)
}

/// [`fits`], its work counted into `work`.
fn fits_within(pinion: &GearSpec, ring: &GearSpec, work: &Work) -> Result<bool, GaveUp> {
    if ring.validate().is_err() {
        return Ok(false);
    }
    Ok(fit_failure(pinion, ring, &internal_geometry(pinion, ring), work)?.is_none())
}

/// The least tooth count above both `ring`'s and `pinion`'s, up to 400, with which `ring` (only
/// its teeth changed) fits `pinion`; None when there is none.
///
/// The fit is monotone in the ring's teeth (Appendix B's sweep), so the count is found by
/// bisection, after steps that grow from the given count: one tooth at a time for the first
/// [`ONE_BY_ONE`] counts, then doubling. The answer is usually a few teeth above the given count,
/// and a ring that does not fit is usually refused at its first colliding sample while one that
/// fits takes every sample: stepping one by one meets the first ring that fits as the only one
/// checked in full. The size rule is the one rule that refuses the larger rings, so the search
/// ends at the largest ring that is not over 2000 mm across: with module 5 a ring of 400 teeth is
/// too large, and smaller ones fit.
pub fn smallest_ring(pinion: &GearSpec, ring: &GearSpec) -> Option<u32> {
    smallest_ring_within(pinion, ring, &Work::unlimited()).unwrap_or(None)
}

/// The counts above the given one that [`smallest_ring`] tries one by one before doubling.
const ONE_BY_ONE: u32 = 8;

/// [`smallest_ring`], its work counted into `work`: gives up when it passes the limit.
fn smallest_ring_within(pinion: &GearSpec, ring: &GearSpec, work: &Work) -> Result<Option<u32>, GaveUp> {
    let with = |teeth: u32| GearSpec { teeth, ..ring.clone() };
    let fits_with = |teeth: u32| fits_within(pinion, &with(teeth), work);
    // Counts up to `lo` are not candidates (or do not fit).
    let mut lo = ring.teeth.max(pinion.teeth);
    let Some(last) = largest_not_too_large(ring, lo) else { return Ok(None) };
    // The first step that fits, or `last`.
    let (start, mut step) = (lo, 1);
    let mut hi = loop {
        let candidate = (lo + step).min(last);
        if fits_with(candidate)? {
            break candidate;
        }
        if candidate == last {
            return Ok(None);
        }
        lo = candidate;
        if lo - start >= ONE_BY_ONE {
            step *= 2;
        }
    };
    // lo does not fit, hi fits.
    while hi - lo > 1 {
        let mid = lo + (hi - lo) / 2;
        if fits_with(mid)? {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    Ok(Some(hi))
}

/// The largest tooth count in (`lo`, 400] whose ring (`ring` with only its teeth changed) is not
/// over 2000 mm across, or None; too large only grows with the teeth.
fn largest_not_too_large(ring: &GearSpec, lo: u32) -> Option<u32> {
    let too_large = |teeth: u32| 2.0 * ring_outer_radius(&GearSpec { teeth, ..ring.clone() }) > MAX_TIP_DIAMETER;
    if lo >= RING_TEETH_MAX {
        return None;
    }
    if !too_large(RING_TEETH_MAX) {
        return Some(RING_TEETH_MAX);
    }
    // small is not too large (or is lo), large is.
    let (mut small, mut large) = (lo, RING_TEETH_MAX);
    while large - small > 1 {
        let mid = small + (large - small) / 2;
        if too_large(mid) {
            large = mid;
        } else {
            small = mid;
        }
    }
    (small > lo).then_some(small)
}

/// The specification of a ring gear that meshes with `picked` inside it, its rim `ring_rim` thick.
pub fn ring_partner(picked: &GearSpec, req: &PartnerRequest, ring_rim: f64) -> Result<GearSpec, SpecError> {
    let ring = GearSpec {
        gear_type: GearType::Ring,
        form: ring_form_for(&picked.gear_type)?,
        teeth: req.teeth,
        ring_rim,
        face_width: req.face_width.unwrap_or(picked.face_width),
        module: picked.module,
        pressure_angle_deg: picked.pressure_angle_deg,
        helix_angle_deg: picked.helix_angle_deg,
        hand: picked.hand.clone(),
        addendum: picked.addendum,
        dedendum: picked.dedendum,
        groove_width: 0.0,
        shift: ShiftMode::None,
        // A ring has no centre features, whatever the request holds.
        centre: GearSpec::default().centre,
        print: Print {
            backlash: picked.print.backlash,
            bore_oversize: req.bore_oversize,
            tooth_chamfer: 0.0,
            root_fillet: false,
        },
        rack_height: 0.0,
        worm_diameter: 0.0,
        thread_share: 0.0,
        worm_starts: 0,
        wheel_kind: WheelKind::Strong,
    };
    ring.validate()?;
    check_internal(picked, &ring)?;
    Ok(ring)
}

/// The specification of a pinion that meshes inside `ring`.
pub fn pinion_for_ring(ring: &GearSpec, req: &PartnerRequest) -> Result<GearSpec, SpecError> {
    let gear_type = req.gear_type.clone().unwrap_or_else(|| ring.family());
    check_types(&gear_type, ring)?;
    let hand = if gear_type == GearType::Spur { Hand::Right } else { ring.hand.clone() };
    let tooth_chamfer = if gear_type == GearType::Spur { req.tooth_chamfer } else { 0.0 };
    let mut pinion = GearSpec {
        gear_type,
        teeth: req.teeth,
        face_width: req.face_width.unwrap_or(ring.face_width),
        module: ring.module,
        pressure_angle_deg: ring.pressure_angle_deg,
        helix_angle_deg: ring.helix_angle_deg,
        hand,
        addendum: ring.addendum,
        dedendum: ring.dedendum,
        groove_width: 0.0,
        shift: ShiftMode::None,
        centre: req.centre.clone(),
        print: Print {
            backlash: ring.print.backlash,
            bore_oversize: req.bore_oversize,
            tooth_chamfer,
            root_fillet: req.root_fillet,
        },
        form: Form::Straight,
        ring_rim: 0.0,
        rack_height: 0.0,
        worm_diameter: 0.0,
        thread_share: 0.0,
        worm_starts: 0,
        wheel_kind: WheelKind::Strong,
    };
    pinion.shift = frozen_auto_shift(&pinion);
    pinion.validate()?;
    check_internal(&pinion, ring)?;
    Ok(pinion)
}

/// The face rotation `ring` needs, with its centre at `position_angle` from the pinion's, so that
/// a ring space faces the pinion tooth on the line of centres when the pinion has turned by
/// `pinion_rotation`. The ring turns the same way as the pinion, z1 / z2 as fast; both mid-planes
/// are coplanar.
pub fn internal_phase(pinion: &GearSpec, ring: &GearSpec, pinion_rotation: f64, position_angle: f64) -> f64 {
    let (z1, z2) = (pinion.teeth as f64, ring.teeth as f64);
    // The pinion meshes on the side away from the ring's centre.
    let towards_mesh = position_angle + PI;
    let u1 = pinion_rotation + mid_twist(pinion) - towards_mesh;
    wrap_to_pitch(towards_mesh + (z1 / z2) * u1 - mid_twist(ring), ring.teeth)
}

/// The face rotation `pinion` needs, with its centre at `position_angle` from the ring's, so that
/// a pinion tooth faces a ring space on the line of centres when the ring has turned by
/// `ring_rotation`.
pub fn pinion_phase_in_ring(ring: &GearSpec, pinion: &GearSpec, ring_rotation: f64, position_angle: f64) -> f64 {
    let (z1, z2) = (pinion.teeth as f64, ring.teeth as f64);
    let u_r = ring_rotation + mid_twist(ring) - position_angle;
    wrap_to_pitch(position_angle + (z2 / z1) * u_r - mid_twist(pinion), pinion.teeth)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dims::cyl_dims;
    use crate::mesh_check::{internal_mesh_gap, MeshGap, MESH_SAMPLES};
    use crate::spec::{Bore, Form, GearType, Hand, ShiftMode};
    use std::f64::consts::PI;

    fn close_to(a: f64, b: f64, tol: f64, what: &str) {
        assert!((a - b).abs() < tol, "{what}: {a} != {b} (tolerance {tol})");
    }

    /// A pinion of module 2, backlash 0.1, with or without the root fillet.
    fn spur(teeth: u32, shift: ShiftMode, fillet: bool) -> GearSpec {
        let mut s = GearSpec { teeth, shift, ..GearSpec::default() };
        s.print.backlash = 0.1;
        s.print.root_fillet = fillet;
        s
    }

    fn helical(teeth: u32, hand: Hand, shift: ShiftMode, fillet: bool) -> GearSpec {
        GearSpec { gear_type: GearType::Helical, helix_angle_deg: 20.0, hand, ..spur(teeth, shift, fillet) }
    }

    /// A ring gear of module 2, rim 5, backlash 0.1, no fillet.
    fn ring(teeth: u32, form: Form, hand: Hand) -> GearSpec {
        let mut s = GearSpec { gear_type: GearType::Ring, teeth, form, hand, ring_rim: 5.0, ..GearSpec::default() };
        s.print.backlash = 0.1;
        s.print.root_fillet = false;
        s
    }

    fn straight_ring(teeth: u32) -> GearSpec {
        ring(teeth, Form::Straight, Hand::Right)
    }

    fn module_1(s: GearSpec) -> GearSpec {
        GearSpec { module: 1.0, ..s }
    }

    fn deg(rad: f64) -> f64 {
        rad.to_degrees()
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

    #[test]
    fn internal_geometry_reference() {
        let p = internal_geometry(&spur(20, ShiftMode::None, true), &straight_ring(60));
        close_to(p.centre_distance, 40.0, 1e-9, "z20 + z60 a");
        close_to(deg(p.working_pressure_angle), 20.0, 1e-9, "z20 + z60 alpha_wt");
        close_to(p.contact_ratio, 1.9497, 1e-4, "z20 + z60 contact ratio");
        close_to(p.tip_clearance, 0.5, 1e-9, "z20 + z60 tip clearance");
        close_to(p.ratio, 3.0, 1e-12, "z20 + z60 ratio");
        assert_eq!(p.overlap_ratio, 0.0);

        let pinion = spur(12, ShiftMode::Auto, true);
        close_to(cyl_dims(&pinion).x, 0.298133, 1e-6, "z12 Auto x");
        let p = internal_geometry(&pinion, &straight_ring(40));
        close_to(p.centre_distance, 27.339115, 1e-6, "z12 Auto + z40 a");
        close_to(deg(p.working_pressure_angle), 15.759891, 1e-6, "z12 Auto + z40 alpha_wt");
        close_to(p.contact_ratio, 1.8819, 1e-4, "z12 Auto + z40 contact ratio");
        close_to(p.tip_clearance, 0.564618, 1e-6, "z12 Auto + z40 tip clearance");

        let p = internal_geometry(
            &helical(20, Hand::Right, ShiftMode::None, true),
            &GearSpec { helix_angle_deg: 20.0, ..ring(60, Form::Helical, Hand::Right) },
        );
        close_to(p.centre_distance, 42.567111, 1e-6, "helical z20 + z60 a");
        close_to(deg(p.working_pressure_angle), 21.172832, 1e-6, "helical alpha_wt");
        close_to(p.contact_ratio, 1.7326, 1e-4, "helical contact ratio");
        close_to(p.overlap_ratio, 0.544342, 1e-6, "helical overlap ratio");

        let p = internal_geometry(&module_1(spur(300, ShiftMode::None, true)), &module_1(straight_ring(400)));
        close_to(p.centre_distance, 50.0, 1e-9, "m1 z300 + z400 a");
        close_to(p.contact_ratio, 1.9768, 1e-4, "m1 z300 + z400 contact ratio");
        close_to(p.tip_clearance, 0.25, 1e-9, "m1 z300 + z400 tip clearance");
    }

    #[test]
    fn internal_geometry_has_no_working_angle_for_too_much_shift() {
        // A pinion shifted so far that no working pressure angle closes the flanks: NaN, as
        // parallel_geometry gives.
        let p = internal_geometry(&spur(20, ShiftMode::Manual(1.0), true), &straight_ring(21));
        assert!(p.working_pressure_angle.is_nan() && p.centre_distance.is_nan(), "{p:?}");
    }

    #[test]
    fn internal_phases() {
        let r = |d: f64| d.to_radians();
        let cases = [
            (spur(20, ShiftMode::None, true), straight_ring(60), 11.0, 37.0, 4.333333),
            (spur(20, ShiftMode::None, true), straight_ring(50), 11.0, 37.0, 5.0),
            (
                helical(18, Hand::Right, ShiftMode::Auto, true),
                GearSpec { helix_angle_deg: 20.0, ..ring(45, Form::Helical, Hand::Right) },
                11.0,
                0.0,
                0.4,
            ),
            (spur(12, ShiftMode::Auto, true), straight_ring(40), 0.0, 0.0, 0.0),
        ];
        for (pinion, ring, psi, theta, expected) in cases {
            let phi = internal_phase(&pinion, &ring, r(psi), r(theta));
            close_to(deg(phi), expected, 1e-6, &format!("z{} in z{} psi {psi} theta {theta}", pinion.teeth, ring.teeth));
        }
        let z20 = spur(20, ShiftMode::None, true);
        close_to(deg(pinion_phase_in_ring(&straight_ring(60), &z20, r(2.0), r(90.0))), 6.0, 1e-6, "ring 2, 90");
        close_to(deg(pinion_phase_in_ring(&straight_ring(60), &z20, r(3.0), r(70.0))), 13.0, 1e-6, "ring 3, 70");
    }

    /// The pair placed as `mate` will place it with the pinion picked.
    fn pinion_picked_gap(pinion: &GearSpec, ring: &GearSpec, psi_deg: f64, theta_deg: f64, extra: f64) -> MeshGap {
        let (psi, theta) = (psi_deg.to_radians(), theta_deg.to_radians());
        let a = internal_geometry(pinion, ring).centre_distance;
        let phi = internal_phase(pinion, ring, psi, theta) + extra;
        internal_mesh_gap(pinion, ring, a, psi, phi, theta, MESH_SAMPLES)
    }

    #[test]
    fn internal_gap_is_half_the_backlash() {
        let spur_half = 0.1 * 20f64.to_radians().cos() / 2.0;
        let helical_half = 0.1 * 21.172832f64.to_radians().cos() / 2.0;
        close_to(spur_half, 0.046985, 1e-6, "spur half");
        close_to(helical_half, 0.046625, 1e-6, "helical half");
        let helical_ring = |form| GearSpec { helix_angle_deg: 20.0, ..ring(60, form, Hand::Right) };
        let herringbone = |teeth| GearSpec { gear_type: GearType::Herringbone, ..helical(teeth, Hand::Right, ShiftMode::None, true) };
        // (pinion, ring, psi, theta, expected gap)
        let cases = [
            (spur(20, ShiftMode::None, true), straight_ring(60), 0.0, 0.0, spur_half),
            (spur(20, ShiftMode::None, true), straight_ring(60), 11.0, 37.0, spur_half),
            (helical(20, Hand::Right, ShiftMode::None, true), helical_ring(Form::Helical), 0.0, 0.0, helical_half),
            (herringbone(20), helical_ring(Form::Herringbone), 7.0, 0.0, helical_half),
        ];
        for (pinion, ring, psi, theta, expected) in &cases {
            let g = pinion_picked_gap(pinion, ring, *psi, *theta, 0.0);
            let what = format!("{:?} z{} in z{} psi {psi} theta {theta}: {g:?}", pinion.gear_type, pinion.teeth, ring.teeth);
            assert!(!g.overlap, "{what}");
            close_to(g.min_gap, *expected, 0.001, &what);
            close_to(g.max_gap, *expected, 0.001, &what);
            // Half a ring pitch off puts a ring tooth on the pinion's.
            let g = pinion_picked_gap(pinion, ring, *psi, *theta, PI / ring.teeth as f64);
            assert!(g.overlap, "half a pitch off: {what}");
        }
        // The ring picked, turned 3 degrees, the pinion at 70 degrees from its centre: the ring's
        // centre lies at 250 degrees from the pinion's.
        let (z60, z20) = (straight_ring(60), spur(20, ShiftMode::None, true));
        let (psi_r, theta) = (3f64.to_radians(), 70f64.to_radians());
        let phi = pinion_phase_in_ring(&z60, &z20, psi_r, theta);
        let a = internal_geometry(&z20, &z60).centre_distance;
        let g = internal_mesh_gap(&z20, &z60, a, phi, psi_r, theta + PI, MESH_SAMPLES);
        assert!(!g.overlap, "{g:?}");
        close_to(g.min_gap, spur_half, 0.001, "ring picked");
        close_to(g.max_gap, spur_half, 0.001, "ring picked");
    }

    #[test]
    fn smallest_ring_for_common_pinions() {
        let helical_ring = GearSpec { helix_angle_deg: 20.0, ..ring(10, Form::Helical, Hand::Right) };
        // (pinion, a ring of no more teeth than it, the smallest ring)
        let cases = [
            (spur(20, ShiftMode::None, true), straight_ring(10), Some(29)),
            (spur(30, ShiftMode::None, true), straight_ring(10), Some(38)),
            (spur(10, ShiftMode::Auto, true), straight_ring(10), Some(31)),
            (spur(12, ShiftMode::Auto, true), straight_ring(10), Some(30)),
            (spur(17, ShiftMode::Auto, true), straight_ring(10), Some(32)),
            (spur(50, ShiftMode::None, true), straight_ring(10), Some(58)),
            (helical(20, Hand::Right, ShiftMode::None, true), helical_ring.clone(), Some(27)),
            (helical(12, Hand::Right, ShiftMode::Auto, true), helical_ring, Some(27)),
            (module_1(spur(300, ShiftMode::None, true)), module_1(straight_ring(304)), Some(308)),
            (module_1(spur(392, ShiftMode::None, true)), module_1(straight_ring(10)), Some(400)),
            (module_1(spur(393, ShiftMode::None, true)), module_1(straight_ring(10)), None),
        ];
        for (pinion, ring, expected) in &cases {
            assert_eq!(smallest_ring(pinion, ring), *expected, "{:?} z{} {:?}", pinion.gear_type, pinion.teeth, pinion.shift);
        }
        // The fit is monotone in the ring's teeth, so bisection finds what a scan finds.
        for (pinion, ring, expected) in &cases[..4] {
            let z1 = pinion.teeth;
            let fit: Vec<bool> = (z1 + 1..=z1 + 40).map(|z| fits(pinion, &GearSpec { teeth: z, ..ring.clone() })).collect();
            let first = fit.iter().position(|&f| f).map(|i| z1 + 1 + i as u32);
            assert_eq!(first, *expected, "z{z1}: scan");
            assert!(fit.windows(2).all(|w| w[0] <= w[1]), "z{z1}: not monotone {fit:?}");
        }
    }

    #[test]
    fn smallest_ring_of_a_large_module_is_not_capped_by_the_ring_size() {
        // Module 5, rim 5: a ring of 400 teeth is over 2000 mm across, so "does z400 fit" is no
        // test of whether any ring fits; the least ring that fits is found by a scan.
        let pinion = GearSpec { module: 5.0, ..spur(20, ShiftMode::None, true) };
        let base = GearSpec { module: 5.0, ..straight_ring(10) };
        assert!(GearSpec { teeth: 400, ..base.clone() }.validate().is_err());
        let scan = (21..=400).find(|&z| fits(&pinion, &GearSpec { teeth: z, ..base.clone() }));
        // 34, not module 2's 29: the backlash is 0.1 mm whatever the module.
        assert_eq!(scan, Some(34));
        assert_eq!(smallest_ring(&pinion, &base), scan);
        let e = check_internal(&pinion, &GearSpec { teeth: 28, ..base }).unwrap_err();
        assert_eq!(e.reason, "the pinion and ring would interfere: this pinion needs a ring of at least 34 teeth");
    }

    #[test]
    fn check_internal_refusals() {
        let z20 = spur(20, ShiftMode::None, true);
        let e = check_internal(&z20, &straight_ring(28)).unwrap_err();
        assert_eq!((e.field, e.reason.as_str()), ("teeth", "the pinion and ring would interfere: this pinion needs a ring of at least 29 teeth"));
        let e = check_internal(&z20, &straight_ring(20)).unwrap_err();
        assert_eq!(e.field, "teeth");
        assert!(e.reason.starts_with("the ring needs more teeth than the pinion: "), "{}", e.reason);

        let helical_ring = |hand| GearSpec { helix_angle_deg: 20.0, ..ring(60, Form::Helical, hand) };
        let e = check_internal(&z20, &helical_ring(Hand::Right)).unwrap_err();
        assert_eq!((e.field, e.reason.as_str()), ("type", "a helical ring gear meshes only with a helical pinion"));
        let e = check_internal(&helical(20, Hand::Right, ShiftMode::None, true), &helical_ring(Hand::Left)).unwrap_err();
        assert_eq!((e.field, e.reason.as_str()), ("hand", "a ring gear and its pinion have the same hand"));
        let dh = GearSpec { gear_type: GearType::DoubleHelical, groove_width: 3.0, ..helical(20, Hand::Right, ShiftMode::None, true) };
        let e = check_internal(&dh, &helical_ring(Hand::Right)).unwrap_err();
        assert_eq!((e.field, e.reason.as_str()), ("type", "a double helical gear has no ring partner in this version"));
        let e = check_internal(&straight_ring(30), &straight_ring(60)).unwrap_err();
        assert_eq!((e.field, e.reason.as_str()), ("type", "a ring gear meshes with a spur, helical or herringbone pinion inside it"));
        let e = check_internal(&z20, &spur(60, ShiftMode::None, false)).unwrap_err();
        assert_eq!(e.field, "type");
        let e = check_internal(&GearSpec { module: 1.0, ..z20.clone() }, &straight_ring(60)).unwrap_err();
        assert_eq!((e.field, e.reason.as_str()), ("module", "a ring gear and its pinion need the same module"));
        let e = check_internal(&GearSpec { pressure_angle_deg: 25.0, ..z20.clone() }, &straight_ring(60)).unwrap_err();
        assert_eq!((e.field, e.reason.as_str()), ("pressure_angle", "a ring gear and its pinion need the same pressure angle"));
        let e = check_internal(&GearSpec { helix_angle_deg: 25.0, ..helical(20, Hand::Right, ShiftMode::None, true) }, &helical_ring(Hand::Right))
            .unwrap_err();
        assert_eq!((e.field, e.reason.as_str()), ("helix_angle", "a ring gear and its pinion need the same helix angle"));
        // A straight pair ignores its helix angle and hand, as a spur gear does.
        let spur_other = GearSpec { helix_angle_deg: 35.0, hand: Hand::Left, ..z20.clone() };
        assert!(check_internal(&spur_other, &straight_ring(60)).is_ok());
        let e = check_internal(&spur(20, ShiftMode::Manual(1.0), true), &straight_ring(21)).unwrap_err();
        assert_eq!(e.field, "teeth");
        assert!(e.reason.starts_with("the ring needs more teeth than the pinion") || e.reason.starts_with("the pinion's profile shift"), "{}", e.reason);

        let e = check_internal(&module_1(spur(393, ShiftMode::None, true)), &module_1(straight_ring(400))).unwrap_err();
        assert_eq!(e.field, "teeth");
        assert!(e.reason.ends_with(": no ring up to 400 teeth fits this pinion"), "{}", e.reason);
        assert!(check_internal(&module_1(spur(392, ShiftMode::None, true)), &module_1(straight_ring(400))).is_ok());
        assert!(check_internal(&z20, &straight_ring(29)).is_ok());
    }

    #[test]
    fn the_fit_reasons() {
        let z20 = spur(20, ShiftMode::None, true);
        // A pinion shift too large for this ring leaves no working pressure angle.
        let e = check_internal(&spur(20, ShiftMode::Manual(1.0), true), &straight_ring(22)).unwrap_err();
        assert!(e.reason.starts_with("the pinion's profile shift leaves no working pressure angle in this ring: "), "{}", e.reason);
        // Long ring teeth reach into the pinion's root.
        let long = GearSpec { addendum: 1.5, dedendum: 1.75, ..straight_ring(60) };
        let pair = internal_geometry(&z20, &long);
        assert!(pair.tip_clearance <= 0.0, "{pair:?}");
        let e = check_internal(&z20, &long).unwrap_err();
        assert!(e.reason.starts_with("the tips of one gear would reach into the other's root (tip clearance -0.500 mm): "), "{}", e.reason);
        // Short teeth on both mesh under one tooth at a time.
        let short = |s: GearSpec| GearSpec { addendum: 0.3, dedendum: 0.5, ..s };
        let (p, r) = (short(z20), short(straight_ring(60)));
        let pair = internal_geometry(&p, &r);
        assert!(pair.contact_ratio < 1.0, "{pair:?}");
        let e = check_internal(&p, &r).unwrap_err();
        assert!(e.reason.starts_with(&format!("this pair would mesh with a contact ratio of {:.2}, under 1: ", pair.contact_ratio)), "{}", e.reason);
    }

    /// A pinion of module 2 at `alpha` degrees, with the default fillet and backlash 0.1, inside a
    /// ring of `z2` teeth of its family and hand.
    fn at_angle(pinion: GearSpec, alpha: f64, z2: u32) -> (GearSpec, GearSpec) {
        let pinion = GearSpec { pressure_angle_deg: alpha, ..pinion };
        let form = if pinion.gear_type == GearType::Helical { Form::Helical } else { Form::Straight };
        let ring = GearSpec { pressure_angle_deg: alpha, helix_angle_deg: pinion.helix_angle_deg, ..ring(z2, form, pinion.hand.clone()) };
        (pinion, ring)
    }

    #[test]
    fn collisions_between_samples_are_refused() {
        // Each collides at 4800 samples a pitch, yet is clear at every one of the 48 regular
        // samples (z25 in z33: least gap 0.00108 mm there); the refinement about small gaps finds it.
        let colliding = [
            at_angle(spur(25, ShiftMode::None, true), 20.0, 33),
            at_angle(helical(18, Hand::Right, ShiftMode::None, true), 20.0, 25),
            at_angle(spur(54, ShiftMode::None, true), 14.5, 68),
            at_angle(spur(37, ShiftMode::None, true), 14.5, 52),
            at_angle(spur(30, ShiftMode::Auto, true), 14.5, 53),
            at_angle(helical(41, Hand::Right, ShiftMode::None, true), 14.5, 53),
        ];
        for (pinion, ring) in &colliding {
            let what = format!("{:?} {} z{} {:?} in z{}", pinion.gear_type, pinion.pressure_angle_deg, pinion.teeth, pinion.shift, ring.teeth);
            assert_eq!((pinion.validate(), ring.validate()), (Ok(()), Ok(())), "{what}");
            let a = internal_geometry(pinion, ring).centre_distance;
            let g = internal_mesh_gap(pinion, ring, a, 0.0, internal_phase(pinion, ring, 0.0, 0.0), 0.0, MESH_SAMPLES);
            assert!(!g.overlap && g.min_gap > 0.0, "{what}: the regular samples step over it: {g:?}");
            let e = check_internal(pinion, ring).unwrap_err();
            assert_eq!(e.field, "teeth", "{what}");
            assert!(e.reason.starts_with("the pinion and ring would interfere: "), "{what}: {}", e.reason);
        }
        // Clear at 4800 samples, and still accepted (least gaps 0.0084, 0.0021, 0.0032).
        for (pinion, z2) in [(spur(20, ShiftMode::None, true), 29), (spur(12, ShiftMode::Auto, true), 30), (spur(17, ShiftMode::Auto, true), 32)] {
            assert!(check_internal(&pinion, &straight_ring(z2)).is_ok(), "z{} in z{z2}", pinion.teeth);
        }
    }

    /// Both members' backlash set to `b`.
    fn with_backlash(s: &GearSpec, b: f64) -> GearSpec {
        let mut s = s.clone();
        s.print.backlash = b;
        s
    }

    #[test]
    fn a_ring_pair_without_enough_backlash_is_refused_on_backlash() {
        // The built ring is a little fuller than its exact outline: below four times its flank
        // fit (0.012 mm at module 2) any backlash is refused, before the fit is checked.
        assert_eq!((crate::dims::ring_flank_fit(2.0), crate::dims::least_ring_backlash(2.0)), (0.003, 0.012));
        assert_eq!((crate::dims::ring_flank_fit(0.3), crate::dims::ring_flank_fit(20.0)), (0.001, 0.0075));
        let (z20, z60) = (spur(20, ShiftMode::None, true), straight_ring(60));
        let reason = "a ring gear and its pinion need a backlash of at least 0.012 mm: \
                      the ring's built flanks may lie up to 0.003 mm outside their exact shape";
        for b in [0.0, 0.001, 0.005, 0.008, 0.011] {
            let e = check_internal(&with_backlash(&z20, b), &with_backlash(&z60, b)).unwrap_err();
            assert_eq!((e.field, e.reason.as_str()), ("backlash", reason), "backlash {b}");
            // Either member's backlash counts.
            let e = check_internal(&z20, &with_backlash(&z60, b)).unwrap_err();
            assert_eq!(e.field, "backlash", "ring backlash {b}");
        }
        assert!(check_internal(&with_backlash(&z20, 0.012), &with_backlash(&z60, 0.012)).is_ok());
        // At module 20 the fit is capped at 0.0075 mm.
        let big = |s: &GearSpec| GearSpec { module: 20.0, ..with_backlash(s, 0.0) };
        let e = check_internal(&big(&z20), &GearSpec { ring_rim: 20.0, ..big(&straight_ring(60)) }).unwrap_err();
        assert_eq!(e.field, "backlash", "{}", e.reason);
        assert!(e.reason.starts_with("a ring gear and its pinion need a backlash of at least 0.030 mm"), "{}", e.reason);
        // A ring too small is refused on its backlash first, without a search.
        let e = check_internal(&with_backlash(&z20, 0.0), &with_backlash(&straight_ring(28), 0.0)).unwrap_err();
        assert_eq!((e.field, e.reason.as_str()), ("backlash", reason));
        // Both ends judged alike.
        let from_ring = pinion_for_ring(&with_backlash(&z60, 0.0), &request(20)).unwrap_err();
        assert_eq!((from_ring.field, from_ring.reason.as_str()), ("backlash", reason));
        let from_pinion = ring_partner(&with_backlash(&z20, 0.005), &request(60), 5.0).unwrap_err();
        assert_eq!((from_pinion.field, from_pinion.reason.as_str()), ("backlash", reason));
    }

    #[test]
    fn the_stated_least_backlash_is_accepted_at_every_module() {
        // The refusal states the least backlash; entering exactly that figure is enough, at every
        // module from 0.3 to 20 (rounded down or a hair of float noise used to refuse it).
        for tenths in 3..=200 {
            let module = tenths as f64 / 10.0;
            let with = |b: f64| {
                let p = GearSpec { module, ..with_backlash(&spur(20, ShiftMode::None, true), b) };
                let r = GearSpec { module, ring_rim: module.max(5.0), ..with_backlash(&straight_ring(60), b) };
                (p, r)
            };
            let (p, r) = with(0.0);
            let e = check_internal(&p, &r).unwrap_err();
            assert_eq!(e.field, "backlash", "module {module}: {}", e.reason);
            let figure: f64 = e.reason["a ring gear and its pinion need a backlash of at least ".len()..]
                .split(' ')
                .next()
                .unwrap()
                .parse()
                .unwrap_or_else(|_| panic!("module {module}: {}", e.reason));
            let (p, r) = with(figure);
            if let Err(e) = check_internal(&p, &r) {
                assert_ne!(e.field, "backlash", "module {module}: {figure} is refused: {}", e.reason);
            }
            // The figure is the least rounded up to 0.001 mm: a thousandth less is refused.
            if figure > 0.001 + 1e-12 {
                let (p, r) = with(figure - 0.001);
                assert_eq!(check_internal(&p, &r).unwrap_err().field, "backlash", "module {module}: {figure} - 0.001");
            }
        }
    }

    #[test]
    fn the_flank_fit_is_stated_without_rounding_it_down() {
        // Module 1.7 fits its flanks to 0.00255 mm: not "0.003" (rounded) nor anything below it.
        let reason = |module: f64| {
            let p = GearSpec { module, ..with_backlash(&spur(20, ShiftMode::None, true), 0.0) };
            let r = GearSpec { module, ring_rim: module.max(5.0), ..with_backlash(&straight_ring(60), 0.0) };
            check_internal(&p, &r).unwrap_err().reason
        };
        for (module, fit) in [(1.7, "0.00255"), (2.0, "0.003"), (0.3, "0.001"), (20.0, "0.0075"), (1.3, "0.00195")] {
            let text = reason(module);
            assert!(text.ends_with(&format!("the ring's built flanks may lie up to {fit} mm outside their exact shape")), "module {module}: {text}");
        }
    }

    #[test]
    fn an_undercut_pinion_is_told_to_use_profile_shift_first() {
        let z12 = spur(12, ShiftMode::None, true);
        let n = smallest_ring(&z12, &straight_ring(30)).unwrap();
        assert_eq!(n, 62);
        let e = check_internal(&z12, &straight_ring(30)).unwrap_err();
        assert_eq!(
            (e.field, e.reason.as_str()),
            (
                "teeth",
                "the pinion and ring would interfere: the pinion has too little profile shift and is undercut; \
                 use automatic profile shift on it, or a ring of at least 62 teeth"
            )
        );
        assert!(check_internal(&spur(12, ShiftMode::Auto, true), &straight_ring(30)).is_ok());
    }

    #[test]
    fn both_ends_are_judged_alike() {
        let z20 = spur(20, ShiftMode::None, true);
        let from_pinion = ring_partner(&z20, &request(28), 5.0).unwrap_err();
        let from_ring = pinion_for_ring(&straight_ring(28), &request(20)).unwrap_err();
        assert_eq!(from_pinion, from_ring);
        assert_eq!(from_pinion.field, "teeth");
        // A tooth form neither has a partner for is refused alike from both ends.
        let dh = GearSpec { gear_type: GearType::DoubleHelical, groove_width: 3.0, ..helical(20, Hand::Right, ShiftMode::None, true) };
        let from_pinion = ring_partner(&dh, &request(60), 5.0).unwrap_err();
        let from_ring =
            pinion_for_ring(&straight_ring(60), &PartnerRequest { gear_type: Some(GearType::DoubleHelical), ..request(20) }).unwrap_err();
        assert_eq!((from_pinion.field, from_ring.field), ("type", "type"));
        assert_eq!(from_pinion, from_ring);
        let from_ring =
            pinion_for_ring(&straight_ring(60), &PartnerRequest { gear_type: Some(GearType::Helical), ..request(20) }).unwrap_err();
        assert_eq!((from_ring.field, from_ring.reason.as_str()), ("type", "a straight ring gear meshes only with a spur pinion"));
        // Both pass when the ring is large enough, and give the same pair.
        let ring = ring_partner(&z20, &request(60), 5.0).unwrap();
        let pinion = pinion_for_ring(&ring, &request(20)).unwrap();
        assert_eq!(check_internal(&pinion, &ring), check_internal(&z20, &ring));
    }

    #[test]
    fn partners_derive_what_must_match() {
        let picked = GearSpec { helix_angle_deg: 20.0, ..helical(20, Hand::Right, ShiftMode::None, true) };
        let made = ring_partner(&picked, &request(60), 5.0).unwrap();
        assert_eq!((made.gear_type.clone(), made.form.clone(), made.hand.clone()), (GearType::Ring, Form::Helical, Hand::Right));
        assert_eq!((made.teeth, made.ring_rim, made.helix_angle_deg, made.face_width), (60, 5.0, 20.0, 10.0));
        assert_eq!((made.shift.clone(), made.print.root_fillet, made.print.tooth_chamfer), (ShiftMode::None, false, 0.0));
        let herringbone = GearSpec { gear_type: GearType::Herringbone, ..picked.clone() };
        assert_eq!(ring_partner(&herringbone, &request(60), 5.0).unwrap().form, Form::Herringbone);
        assert_eq!(ring_partner(&spur(20, ShiftMode::None, true), &request(60), 5.0).unwrap().form, Form::Straight);
        let wide = ring_partner(&picked, &PartnerRequest { face_width: Some(14.0), ..request(60) }, 6.0).unwrap();
        assert_eq!((wide.face_width, wide.ring_rim), (14.0, 6.0));

        // A ring takes no centre features whatever the request holds.
        let mut bored = spur(20, ShiftMode::None, true);
        bored.centre.bore = Bore::Round { d: 5.0 };
        bored.centre.hub = Some((12.0, 5.0));
        let req = PartnerRequest { centre: bored.centre.clone(), ..request(60) };
        let bare = ring_partner(&bored, &req, 5.0).unwrap();
        assert_eq!(bare.centre.bore, Bore::None);
        assert_eq!(bare.centre.hub, None);
        assert_eq!(bare.centre, GearSpec::default().centre);

        let helical_ring = GearSpec { helix_angle_deg: 20.0, ..ring(60, Form::Helical, Hand::Right) };
        let pinion = pinion_for_ring(&helical_ring, &request(20)).unwrap();
        assert_eq!((pinion.gear_type.clone(), pinion.hand.clone(), pinion.shift.clone()), (GearType::Helical, Hand::Right, ShiftMode::None));
        assert_eq!((pinion.helix_angle_deg, pinion.face_width, pinion.print.backlash), (20.0, 10.0, 0.1));
        let pinion = pinion_for_ring(&straight_ring(60), &request(12)).unwrap();
        assert_eq!((pinion.gear_type.clone(), pinion.hand.clone()), (GearType::Spur, Hand::Right));
        match pinion.shift {
            ShiftMode::Manual(x) => close_to(x, 0.298133, 1e-6, "z12 frozen shift"),
            other => panic!("{other:?}"),
        }
        // The pinion takes its centre and print settings from the request; a chamfer only on a spur.
        let req = PartnerRequest { centre: bored.centre.clone(), tooth_chamfer: 0.2, root_fillet: false, face_width: Some(8.0), ..request(20) };
        let pinion = pinion_for_ring(&straight_ring(60), &req).unwrap();
        assert_eq!((pinion.centre.clone(), pinion.print.tooth_chamfer, pinion.print.root_fillet, pinion.face_width), (bored.centre.clone(), 0.2, false, 8.0));
        let pinion = pinion_for_ring(&helical_ring, &req).unwrap();
        assert_eq!(pinion.print.tooth_chamfer, 0.0);
        let left = GearSpec { hand: Hand::Left, ..helical_ring };
        assert_eq!(pinion_for_ring(&left, &request(20)).unwrap().hand, Hand::Left);
    }

    /// The verdict that accepts or refuses a marginal pair is the verdict of the check at the
    /// place and turn `mate` puts it, with either gear picked: the refinement about small gaps
    /// finds the same collisions (or none) whatever the position angle and rotations (Task 5's
    /// review; its marginal pairs: least gaps of a few microns, or collisions shorter than a
    /// regular sample step).
    #[test]
    fn a_marginal_pair_gets_one_verdict_wherever_it_is_placed() {
        use crate::mesh_check::internal_interferes;
        let pairs = [
            at_angle(spur(25, ShiftMode::None, true), 20.0, 33),
            at_angle(helical(18, Hand::Right, ShiftMode::None, true), 20.0, 25),
            at_angle(spur(30, ShiftMode::Auto, true), 14.5, 53),
            (spur(20, ShiftMode::None, true), straight_ring(29)),
            (spur(12, ShiftMode::Auto, true), straight_ring(30)),
            (spur(17, ShiftMode::Auto, true), straight_ring(32)),
        ];
        let r = |d: f64| d.to_radians();
        for (pinion, ring) in &pairs {
            let accepted = check_internal(pinion, ring).is_ok();
            let a = internal_geometry(pinion, ring).centre_distance;
            for (psi, theta) in [(0.0, 0.0), (11.0, 37.0), (-7.5, 200.0), (3.3, 123.4), (91.3, 290.0)] {
                let what = format!("z{} {:?} in z{} at psi {psi} theta {theta}", pinion.teeth, pinion.shift, ring.teeth);
                // the pinion picked
                let phi = internal_phase(pinion, ring, r(psi), r(theta));
                assert_eq!(internal_interferes(pinion, ring, a, r(psi), phi, r(theta), MESH_SAMPLES), !accepted, "pinion picked, {what}");
                // the ring picked: the pinion at theta from the ring's centre
                let phi = pinion_phase_in_ring(ring, pinion, r(psi), r(theta));
                assert_eq!(internal_interferes(pinion, ring, a, phi, r(psi), r(theta) + PI, MESH_SAMPLES), !accepted, "ring picked, {what}");
            }
        }
    }

    /// A refusal's search for the smallest ring is bounded: past [`REFUSAL_WORK`] (less what the
    /// refusing check spent) it gives up and the refusal says only that the ring is too small, so
    /// no pair can run the plugin out of fuel. A search with the work left finds the ring.
    #[test]
    fn a_refusal_stops_searching_past_its_work() {
        let (p300, r301) = (module_1(spur(300, ShiftMode::None, true)), module_1(straight_ring(301)));
        let work = Work::limited(5_000_000);
        assert_eq!(smallest_ring_within(&p300, &r301, &work), Err(GaveUp));
        // it stops within one check's outlines and one sample past the limit
        assert!(work.spent() > 5_000_000 && work.spent() < 5_100_000, "{}", work.spent());
        // z300 in z301 (9.5 million in all) names its ring within the limit
        let e = check_internal(&p300, &r301).unwrap_err();
        assert_eq!(e.reason, "the pinion and ring would interfere: this pinion needs a ring of at least 308 teeth");
        assert_eq!(smallest_ring(&p300, &r301), Some(308));
        // m1 z386 in z387 at 25 degrees gives up: its search passes the limit
        let at_25 = |s: GearSpec| GearSpec { pressure_angle_deg: 25.0, ..module_1(s) };
        let e = check_internal(&at_25(spur(386, ShiftMode::None, true)), &at_25(straight_ring(387))).unwrap_err();
        assert_eq!(e.reason, "the pinion and ring would interfere: this ring is too small for this pinion: use a ring with more teeth");
        assert_eq!(
            fit_refusal(&p300, &r301, Misfit::Interferes, &Work::limited(0)).reason,
            "the pinion and ring would interfere: this ring is too small for this pinion: use a ring with more teeth"
        );
        assert_eq!(
            fit_refusal(&p300, &r301, Misfit::Rule("the ring needs more teeth than the pinion".into()), &Work::limited(0)).reason,
            "the ring needs more teeth than the pinion: this ring is too small for this pinion: use a ring with more teeth"
        );
        let z12 = spur(12, ShiftMode::None, true);
        assert_eq!(
            fit_refusal(&z12, &straight_ring(30), Misfit::Interferes, &Work::limited(0)).reason,
            "the pinion and ring would interfere: the pinion has too little profile shift and is undercut; \
             use automatic profile shift on it, or a ring with more teeth"
        );
        // The heaviest refusal the plugin pins (z300 in z304) names its ring within the work:
        // its check and the search, which meets 308 as the one ring it checks in full.
        let e = check_internal(&p300, &module_1(straight_ring(304))).unwrap_err();
        assert_eq!(e.reason, "the pinion and ring would interfere: this pinion needs a ring of at least 308 teeth");
        // And the largest pair accepted (392 in 400) costs less than a refusal may.
        let (p392, r400) = (module_1(spur(392, ShiftMode::None, true)), module_1(straight_ring(400)));
        let work = Work::unlimited();
        assert_eq!(fit_failure(&p392, &r400, &internal_geometry(&p392, &r400), &work).map(|m| m.is_none()), Ok(true));
        assert!(work.spent() < CHECK_WORK, "{}", work.spent());
    }

    /// A pair whose check needs more than [`CHECK_WORK`] is refused as too long to check, from
    /// either end, rather than running the plugin out of fuel (m1 z398 in z400 at 25 degrees with
    /// a 20 degree helix and short teeth needs 372 million); the heaviest spur pairs at the
    /// dialog's angles are checked and accepted (m1 z395 in z400 at 25 degrees: 47 million).
    #[test]
    fn a_pair_too_long_to_check_is_refused() {
        let at_25 = |s: GearSpec| GearSpec { pressure_angle_deg: 25.0, ..module_1(s) };
        let short = |s: GearSpec| GearSpec { addendum: 0.5, dedendum: 0.75, ..at_25(s) };
        let r400 = short(ring(400, Form::Helical, Hand::Right));
        let z398 = short(helical(398, Hand::Right, ShiftMode::None, true));
        assert_eq!((z398.validate(), r400.validate()), (Ok(()), Ok(())));
        let e = check_internal(&z398, &r400).unwrap_err();
        assert_eq!(
            (e.field, e.reason.as_str()),
            (
                "teeth",
                "a 398-tooth pinion this close in size to a 400-tooth ring takes longer to check than a plugin run may: \
                 use a ring with more teeth or a pinion with fewer"
            )
        );
        assert_eq!(ring_partner(&z398, &request(400), 5.0).unwrap_err(), e);
        // the refusal says it is one for cost; a refusal of a pair judged unfit does not
        assert_eq!(check_internal_with_cost(&z398, &r400).unwrap_err(), PairRefusal { too_long: true, error: e });
        let unfit = check_internal_with_cost(&spur(20, ShiftMode::None, true), &straight_ring(28)).unwrap_err();
        assert!(!unfit.too_long, "{unfit:?}");
        // One tooth fewer is checked and accepted.
        assert!(check_internal(&short(helical(397, Hand::Right, ShiftMode::None, true)), &r400).is_ok());
        let r400 = at_25(straight_ring(400));
        let z395 = at_25(spur(395, ShiftMode::None, true));
        assert!(check_internal(&z395, &r400).is_ok());
        let work = Work::unlimited();
        assert_eq!(fit_failure(&z395, &r400, &internal_geometry(&z395, &r400), &work).map(|m| m.is_none()), Ok(true));
        assert!(work.spent() > 40_000_000 && work.spent() < CHECK_WORK, "{}", work.spent());
    }

    /// The work of the plugin's pinned worst cases, for `CHECK_WORK`'s and commands.md's tables.
    #[test]
    #[ignore = "prints numbers; run with --ignored --nocapture"]
    fn print_the_work_of_the_worst_cases() {
        let at_25 = |s: GearSpec| GearSpec { pressure_angle_deg: 25.0, ..module_1(s) };
        let accepted = |p: &GearSpec, r: &GearSpec| {
            let work = Work::unlimited();
            let fits = fit_failure(p, r, &internal_geometry(p, r), &work).map(|m| m.is_none());
            (fits, work.spent())
        };
        for (what, p, r) in [
            ("m1 z392 in z400", module_1(spur(392, ShiftMode::None, true)), module_1(straight_ring(400))),
            ("m1 z394 in z400 pa25", at_25(spur(394, ShiftMode::None, true)), at_25(straight_ring(400))),
            ("m1 z395 in z400 pa25", at_25(spur(395, ShiftMode::None, true)), at_25(straight_ring(400))),
            ("m1 z386 in z391 pa25", at_25(spur(386, ShiftMode::None, true)), at_25(straight_ring(391))),
            ("m1 z385 in z390 pa25", at_25(spur(385, ShiftMode::None, true)), at_25(straight_ring(390))),
        ] {
            println!("{what}: {:?}", accepted(&p, &r));
        }
        for (what, p, r) in [
            ("m1 z300 in z301", module_1(spur(300, ShiftMode::None, true)), module_1(straight_ring(301))),
            ("m1 z300 in z306", module_1(spur(300, ShiftMode::None, true)), module_1(straight_ring(306))),
            ("m1 z386 in z387 pa25", at_25(spur(386, ShiftMode::None, true)), at_25(straight_ring(387))),
        ] {
            let work = Work::unlimited();
            let check = fit_failure(&p, &r, &internal_geometry(&p, &r), &work);
            let spent = work.spent();
            let search = Work::unlimited();
            let n = smallest_ring_within(&p, &r, &search);
            println!("{what}: check refuses {:?} {spent}, search {n:?} {}, in all {}", check.map(|m| m.is_some()), search.spent(), spent + search.spent());
        }
    }
}
