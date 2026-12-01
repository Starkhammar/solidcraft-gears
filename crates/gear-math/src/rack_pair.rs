//! A pinion meshing with a rack: the pair's geometry, its checks, the partner of either member
//! and the phase that puts a rack tooth space under a pinion tooth. The pinion is gear 1; a rack
//! has no profile shift. Lengths in mm, angles in radians.
//!
//! In the pinion's frame, n is the direction from the pinion's centre to the rack and d = axis x n
//! the way the pitch point moves when the pinion turns positively; the rack lies with its x along
//! d and its teeth (its +y) towards the pinion, its reference line `pitch_line_distance` from the
//! pinion's centre.

use crate::dims::{cyl_dims, undercut_free_shift};
use crate::limits::{RACK_TEETH_MAX, RACK_TEETH_MIN};
use crate::mesh::{frozen_auto_shift, PartnerRequest};
use crate::mesh_check::{rack_interferes_within, RunWork, Work, MESH_SAMPLES, RACK_UNIT, RUN_WORK};
#[cfg(test)]
use crate::mesh_check::rack_interferes;
use crate::phase::{mid_twist, wrap_to_pitch};
use crate::rack::{rack_pitch, rack_shear, rack_space_x};
use crate::spec::{Form, GearSpec, GearType, Hand, Print, ShiftMode, SpecError, WheelKind};
use std::f64::consts::PI;

/// The geometry of a pinion meshing with a rack.
#[derive(Clone, Debug, PartialEq)]
pub struct RackPair {
    /// From the pinion's centre to the rack's reference line, r1 + x1 m_n, mm.
    pub pitch_line_distance: f64,
    /// How far the rack moves for one turn of the pinion, 2 pi r1, mm.
    pub travel_per_turn: f64,
    /// The rack's pitch, pi m_t, mm: its travel per pinion tooth.
    pub pitch: f64,
    /// The transverse contact ratio.
    pub contact_ratio: f64,
    /// The overlap ratio; 0 for a straight pair.
    pub overlap_ratio: f64,
}

/// Values closer than this count as the same.
const SAME: f64 = 1e-12;

/// The pair's geometry, without checking that the two can mesh (both share m_t and alpha_t). The
/// rack's tip line, its addendum above its reference line, ends the path of contact on its side.
pub fn rack_geometry(pinion: &GearSpec, rack: &GearSpec) -> RackPair {
    let d1 = cyl_dims(pinion);
    let (r1, alpha_t) = (d1.pitch_r, d1.alpha_t);
    let pitch = PI * d1.m_t;
    let path = (d1.tip_r * d1.tip_r - d1.base_r * d1.base_r).sqrt() - r1 * alpha_t.sin()
        + (rack.addendum - d1.x) * d1.m_n / alpha_t.sin();
    let row = d1.row_width.min(cyl_dims(rack).row_width);
    RackPair {
        pitch_line_distance: r1 + d1.x * d1.m_n,
        travel_per_turn: 2.0 * PI * r1,
        pitch,
        contact_ratio: path / (pitch * alpha_t.cos()),
        overlap_ratio: row * pinion.helix_rad().sin() / (PI * d1.m_n),
    }
}

fn refuse<T>(field: &'static str, reason: impl Into<String>) -> Result<T, SpecError> {
    Err(SpecError { field, reason: reason.into() })
}

/// The form of the rack a pinion of `pinion_type` meshes with, or the refusal of that type.
pub fn rack_form_for(pinion_type: &GearType) -> Result<Form, SpecError> {
    match pinion_type {
        GearType::Spur => Ok(Form::Straight),
        GearType::Helical => Ok(Form::Helical),
        GearType::Herringbone
        | GearType::DoubleHelical
        | GearType::Ring
        | GearType::Rack
        | GearType::Worm
        | GearType::WormWheel => {
            refuse("type", "only spur and helical gears mesh with a rack in this version")
        }
    }
}

/// The type rules of a rack pair, the same whichever member was picked: a pinion of
/// `pinion_type` with `rack`.
pub fn check_types(pinion_type: &GearType, rack: &GearSpec) -> Result<(), SpecError> {
    rack_form_for(pinion_type)?;
    if rack.gear_type != GearType::Rack {
        return refuse("type", "a pinion meshes beside a rack only");
    }
    if *pinion_type != rack.family() {
        return refuse("type", "a straight rack meshes only with a spur pinion, a helical rack only with a helical one");
    }
    Ok(())
}

/// Why a rack pair is refused, beside the refusal itself: the plugin decides by it which field
/// the user can change to mend it (the rack's teeth, the pinion's, or the picked gear).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RackCause {
    /// A type or tooth form that has no rack partner, or a member that is not a rack or a wheel.
    Types,
    /// The two do not share a module, pressure angle or helix angle, or have the same hand.
    Mismatch,
    /// The partner made for the pair is refused by its own rules ([`GearSpec::validate`]).
    Spec,
    /// A tip reaches into the other member's root.
    TipClearance,
    /// The contact ratio is under 1.
    ContactRatio,
    /// The tooth forms collide (the 2D check on the endless rack).
    Collision,
    /// The rack is too short to keep the pinion in mesh through one tooth.
    TooShort,
    /// The 2D check needs more work than a plugin run may spend ([`TOO_LONG_TO_CHECK`]).
    Cost,
}

/// A refused rack pair: why, and the refusal (field and reason) as [`check_rack`] gives it.
#[derive(Clone, Debug, PartialEq)]
pub struct RackRefusal {
    pub cause: RackCause,
    pub error: SpecError,
}

impl RackRefusal {
    fn new(cause: RackCause, error: SpecError) -> RackRefusal {
        RackRefusal { cause, error }
    }

    fn spec(error: SpecError) -> RackRefusal {
        RackRefusal::new(RackCause::Spec, error)
    }
}

/// [`check_rack_with_cause`] without the cause.
pub fn check_rack(pinion: &GearSpec, rack: &GearSpec) -> Result<RackPair, SpecError> {
    check_rack_with_cause(pinion, rack).map_err(|r| r.error)
}

/// Checks that `pinion` meshes with `rack`, saying why it does not ([`RackCause`]):
/// [`check_rack_within`] as the one check of a run.
pub fn check_rack_with_cause(pinion: &GearSpec, rack: &GearSpec) -> Result<RackPair, RackRefusal> {
    check_rack_within(pinion, rack, &RunWork::new())
}

/// Checks that `pinion` meshes with `rack`, saying why it does not ([`RackCause`]), as one of the
/// checks of a plugin run: its 2D check (and the second one a collision's reason may need) spends
/// [`RACK_CHECK_WORK`] or what is left of `run` (a unit weighing [`RACK_UNIT`] there), whichever is
/// less. A refusal for cost ([`RackCause::Cost`]) with `run` [`exhausted`](RunWork::exhausted)
/// is the run's: its checks together need more than a run may spend; otherwise it is this pair's
/// own. Both are judged here, whichever of them was picked:
/// their tooth forms wherever along the rack the pinion sits, and that the rack holds the pinion
/// over its middle space through one pitch of travel at any phase ([`rack_holds_pinion`] at the
/// worst shift). A pair without backlash is accepted: its flanks touch ([`crate::mesh_check`]'s
/// touching rule).
///
/// Invariant: the 2D check always runs with the picked gear at rotation 0 and the partner at
/// position angle 0, its phase worked out for that, whatever the placement `mate` then makes; so
/// the verdict, and the work the check spends against its limit, do not depend on the placement.
// `!(total >= 1.0)` is meant: it also refuses NaN.
#[allow(clippy::neg_cmp_op_on_partial_ord)]
pub fn check_rack_within(pinion: &GearSpec, rack: &GearSpec, run: &RunWork) -> Result<RackPair, RackRefusal> {
    check_types(&pinion.gear_type, rack).map_err(|e| RackRefusal::new(RackCause::Types, e))?;
    let refuse = |cause: RackCause, field: &'static str, reason: String| Err(RackRefusal::new(cause, SpecError { field, reason }));
    let same = |what: &str| format!("a rack and its pinion need the same {what}");
    if (pinion.module - rack.module).abs() > SAME {
        return refuse(RackCause::Mismatch, "module", same("module"));
    }
    if (pinion.pressure_angle_deg - rack.pressure_angle_deg).abs() > SAME {
        return refuse(RackCause::Mismatch, "pressure_angle", same("pressure angle"));
    }
    // A straight pair ignores its helix angle and hand, as a spur gear does.
    if rack.family() != GearType::Spur {
        if (pinion.helix_angle_deg - rack.helix_angle_deg).abs() > SAME {
            return refuse(RackCause::Mismatch, "helix_angle", same("helix angle"));
        }
        if pinion.hand == rack.hand {
            return refuse(RackCause::Mismatch, "hand", "a rack and its pinion have opposite hands".into());
        }
    }
    // Each member's tips clear the other's roots: (hf - ha) m on either side, whatever the shift.
    let m = rack.module;
    let tip_clearance = ((rack.dedendum - pinion.addendum) * m).min((pinion.dedendum - rack.addendum) * m);
    if tip_clearance <= 1e-9 {
        return refuse(
            RackCause::TipClearance,
            "addendum",
            format!(
                "the tips of the pinion or the rack would reach into the other's root (tip clearance {tip_clearance:.3} mm): \
                 use addenda below the other member's dedendum"
            ),
        );
    }
    let pair = rack_geometry(pinion, rack);
    let total = pair.contact_ratio + pair.overlap_ratio;
    if !(total >= 1.0) {
        return refuse(RackCause::ContactRatio, "teeth", format!("this pair would mesh with a contact ratio of {total:.2}, under 1"));
    }
    // The tooth forms are judged on a rack whose ends lie beyond the pinion's reach, so that the
    // verdict holds wherever along the rack the pinion sits: a rack's teeth repeat every pitch,
    // and one pitch of travel takes the pinion round one tooth.
    let work = run.for_check(RACK_CHECK_WORK, RACK_UNIT);
    let verdict = teeth_collide_within(pinion, rack, &work);
    let collision = (verdict == Some(true)).then(|| collision_reason(pinion, rack, &work));
    run.settle(&work, RACK_CHECK_WORK, RACK_UNIT);
    if verdict.is_none() {
        return refuse(RackCause::Cost, "teeth", TOO_LONG_TO_CHECK.into());
    }
    if let Some(reason) = collision {
        return refuse(RackCause::Collision, "teeth", reason);
    }
    if let Some(remedy) = rack_too_short(pinion, rack) {
        return refuse(RackCause::TooShort, "teeth", format!("the rack is too short to keep this pinion in mesh through one tooth: {remedy}"));
    }
    Ok(pair)
}

/// When `rack` cannot keep `pinion` in mesh through one pitch of travel at every phase (the rule
/// [`check_rack`] judges a rack's length by, wherever along it the pinion stands), what to use
/// instead: "use a rack of at least n teeth", or that no rack up to the most teeth is long enough.
/// None when it can.
pub fn rack_too_short(pinion: &GearSpec, rack: &GearSpec) -> Option<String> {
    if rack_holds_pinion_at_any_phase(pinion, rack) {
        return None;
    }
    let fits = (RACK_TEETH_MIN..=RACK_TEETH_MAX).find(|&teeth| rack_holds_pinion_at_any_phase(pinion, &GearSpec { teeth, ..rack.clone() }));
    Some(match fits {
        Some(n) => format!("use a rack of at least {n} teeth"),
        None => format!("no rack up to {RACK_TEETH_MAX} teeth is long enough"),
    })
}

/// The most work ([`Work`]) the 2D check of a rack pair may spend (and the second check a
/// collision's reason may need): what a run's whole budget holds in rack units
/// ([`RUN_WORK`] / [`RACK_UNIT`], 29.7 million). A pair that needs more is refused for cost
/// ([`TOO_LONG_TO_CHECK`]), never accepted.
///
/// Until stage 2b math fix round 5 the rack check shared the internal check's limit
/// ([`crate::internal::CHECK_WORK`], 52 million), which no input found reaches. Measured
/// through the plugin, a rack unit costs more fuel than the other checks': the costliest rack
/// pair found (spur m0.3 z400 at 25 degrees, addendum 1.5, dedendum 1.6, shift -0.6, backlash
/// 0, a gear valid only without backlash: 27.4 million; case
/// `mate-rack-m03-400-pa25-backlash-0`) passes with 1.033e10 fuel and runs out at 1.016e10, the
/// rack's build included: 374 fuel a unit (a helical pinion's 26.1 million: 367). At 52 million
/// a check would cost about 1.9e10 of the plugin's 2e10; at this limit it costs about 1.11e10,
/// a margin of 1.8.
///
/// What it refuses, as measured by `worst_cost_inputs_of_the_three_checks` (round 5; its doc
/// says what it covers): none of 39,264 valid inputs that reach the 2D check. The heaviest are
/// spur pinions of module 0.3 at 25 degrees, addendum 1.5, dedendum 1.6, without backlash: 27.4
/// million with 400 teeth (shift 0.5 or -0.6), 27.2 with 395, 27.0 with 390; then 23.6 million
/// at module 0.4, 21.6 at 0.5, 19.3 at 0.7, 17.5 at 1, 15.2 at 2, 13.1 at 5 and 6.8 at 20. Other
/// inputs were not searched.
pub const RACK_CHECK_WORK: u64 = RUN_WORK / RACK_UNIT;

/// The refusal of a rack pair whose 2D check needs more work than [`RACK_CHECK_WORK`]: a large pinion
/// of a small module without backlash, its flanks touching the rack's on every position the check
/// visits. The plugin maps it to the field the gear was picked by when that is the pinion.
pub const TOO_LONG_TO_CHECK: &str =
    "this pair takes longer to check than a plugin run may: give it some backlash or use a pinion with fewer teeth";

/// Whether the tooth forms of `pinion` and `rack` collide anywhere along the rack (the 2D check on
/// the endless rack, at the phase of rotation 0 and position angle 0: the rack repeats every
/// pitch, so every phase is one of those the pitch of travel passes through).
#[cfg(test)]
fn teeth_collide(pinion: &GearSpec, rack: &GearSpec) -> bool {
    teeth_collide_within(pinion, rack, &Work::unlimited()).unwrap_or(true)
}

/// [`teeth_collide`], counting its work into `work`: None when the check passes the limit
/// before it is done.
fn teeth_collide_within(pinion: &GearSpec, rack: &GearSpec, work: &Work) -> Option<bool> {
    let shift = rack_shift(pinion, 0.0, 0.0);
    rack_interferes_within(pinion, &rack_beyond_reach(pinion, rack, shift), 0.0, 0.0, shift, MESH_SAMPLES, true, work)
}

/// Why `pinion` and `rack` collide. An undercut pinion is told to use automatic profile shift,
/// unless the pair's tooth heights are the cause: an undercut pinion with heights other than the
/// standard addendum 1 and dedendum 1.25 (on either member), whose pair with standard heights
/// would not collide, is told the heights instead.
///
/// The second check (with standard heights) spends what is left of `work`; a check it cannot
/// finish leaves the undercut sentence.
fn collision_reason(pinion: &GearSpec, rack: &GearSpec, work: &Work) -> String {
    let plain = "the teeth of the pinion and rack would collide";
    let d1 = cyl_dims(pinion);
    let undercut = d1.x < undercut_free_shift(pinion.addendum, pinion.teeth, d1.alpha_t, pinion.helix_rad()) - 1e-9;
    if !undercut {
        return plain.to_string();
    }
    let standard = |s: &GearSpec| GearSpec { addendum: STANDARD_ADDENDUM, dedendum: STANDARD_DEDENDUM, ..s.clone() };
    let heights = [pinion.addendum, pinion.dedendum, rack.addendum, rack.dedendum];
    let (p, r) = (standard(pinion), standard(rack));
    let heights_matter = heights != [STANDARD_ADDENDUM, STANDARD_DEDENDUM, STANDARD_ADDENDUM, STANDARD_DEDENDUM]
        && p.validate().is_ok()
        && r.validate().is_ok()
        && teeth_collide_within(&p, &r, work) == Some(false);
    if heights_matter {
        let [pa, pd, ra, rd] = heights;
        return format!(
            "{plain} at these tooth heights (the pinion's addendum {pa} and dedendum {pd}, the rack's {ra} and {rd} module); \
             with addendum {STANDARD_ADDENDUM} and dedendum {STANDARD_DEDENDUM} on both they would not"
        );
    }
    format!("{plain}: the pinion has too little profile shift and is undercut; use automatic profile shift on it")
}

/// The standard tooth heights, in modules.
const STANDARD_ADDENDUM: f64 = 1.0;
const STANDARD_DEDENDUM: f64 = 1.25;

/// `rack` with as many teeth as put both its ends, over one pitch of travel with its middle space
/// at `shift`, a pitch and more beyond the chord the pinion's reach (its tip circle plus the
/// check's margin) cuts from the rack's tip line: no rack point beyond that chord can take part,
/// so within it this is the endless rack. Its teeth grow with the square root of the pinion's
/// size, not with its tooth count (a 400-tooth pinion of module 1: 28 teeth, where a rack past its
/// tip circle had 134). Not validated.
fn rack_beyond_reach(pinion: &GearSpec, rack: &GearSpec, shift: f64) -> GearSpec {
    let p = rack_pitch(rack);
    let d1 = cyl_dims(pinion);
    // The check keeps rack points within tip_r + 0.5 of the pinion's centre; 1.0 here for slack.
    let reach = d1.tip_r + 1.0;
    // Every rack point lies at least this far along n from the pinion's centre: the tip line.
    let tips = d1.pitch_r + d1.x * d1.m_n - rack.addendum * rack.module;
    let chord = if tips > 0.0 { (reach * reach - tips * tips).max(0.0).sqrt() } else { reach };
    let half = ((chord + shift.abs()) / p).ceil() as u32 + 2;
    GearSpec { teeth: 2 * half, ..rack.clone() }
}

/// How far the pinion's teeth touch the rack's flanks either way of the pitch point, along the
/// rack: the path of contact runs from the rack's tip line, (ha - x1) m_n from the rolling line,
/// to the pinion's tip circle, along a line at alpha_t to the rack; each flank has one such path,
/// the other's mirrored.
fn contact_reach(pinion: &GearSpec, rack: &GearSpec) -> f64 {
    let d1 = cyl_dims(pinion);
    let alpha_t = d1.alpha_t;
    let rack_side = (rack.addendum - d1.x) * d1.m_n / alpha_t.tan();
    let pinion_side = ((d1.tip_r * d1.tip_r - d1.base_r * d1.base_r).sqrt() - d1.pitch_r * alpha_t.sin()) * alpha_t.cos();
    rack_side.max(pinion_side).max(0.0)
}

/// Whether `rack` keeps `pinion` in mesh through one pitch of travel at every phase: with the
/// middle space anywhere within half a pitch of the pitch point, as [`rack_shift`] gives it for
/// any rotation and position angle. Each end is judged at the shift worst for it (+p/2 for the
/// end behind the travel, -p/2 for the one ahead), in closed form.
fn rack_holds_pinion_at_any_phase(pinion: &GearSpec, rack: &GearSpec) -> bool {
    let p = rack_pitch(rack);
    let (behind, _) = rack_ends(pinion, rack, p / 2.0);
    let (_, ahead) = rack_ends(pinion, rack, -p / 2.0);
    behind && ahead
}

/// Whether `rack` keeps `pinion` in mesh through the travel [`rack_mesh_gap`] samples, with its
/// middle space's centre `shift` along d from the pitch point (the rack then moving one pitch
/// along d): the path of contact, [`contact_reach`] either way of the pitch point, lies over the
/// rack's teeth from the first sample to the last and in every section from the lower face to the
/// top, where a helical rack lies up to half its shear either way of its mid-width section. The
/// rack ends in the middle of a tooth space, so every flank the path crosses is then one the rack
/// has, and the pair meshes as with an endless rack.
///
/// The plugin judges a placement with it (the shift its phase and `rack_offset` give);
/// [`check_rack`] judges the pair at the worst phase.
pub fn rack_holds_pinion(pinion: &GearSpec, rack: &GearSpec, shift: f64) -> bool {
    let (behind, ahead) = rack_ends(pinion, rack, shift);
    behind && ahead
}

/// Whether `rack` keeps `pinion` in mesh through one pitch of travel either way from the
/// placement with its middle space at `shift`: [`rack_holds_pinion`] at `shift` (the rack moving
/// one pitch along +d) and at `shift - p` (p the transverse pitch). The travel from `shift - p`
/// to `shift` passes the same positions as one pitch along -d from `shift`, and [`rack_ends`]
/// judges a travel by its two ends (the end behind at the travel's last position, the end ahead
/// at its first), so the two calls cover every position from `shift - p` to `shift + p`. A rack
/// slides both ways; the plugin judges a pinion placed on a picked rack with it.
///
/// A pair [`check_rack`] accepts holds both ways at every shift within half a pitch: for an even
/// rack the backward travel's ends are the forward travel's mirrored, for an odd rack (one more
/// pitch ahead of its middle space than behind it) the forward travel is the stricter.
pub fn rack_holds_pinion_both_ways(pinion: &GearSpec, rack: &GearSpec, shift: f64) -> bool {
    rack_holds_pinion(pinion, rack, shift) && rack_holds_pinion(pinion, rack, shift - rack_pitch(rack))
}

/// Whether the end behind the travel and the end ahead each hold the pinion's path of contact,
/// the middle space at `shift` ([`rack_holds_pinion`]).
fn rack_ends(pinion: &GearSpec, rack: &GearSpec, shift: f64) -> (bool, bool) {
    let p = rack_pitch(rack);
    let reach = contact_reach(pinion, rack);
    let slant = rack_shear(rack).abs() / 2.0;
    let (z, k) = (rack.teeth as f64, (rack.teeth / 2) as f64);
    // The end behind the travel is farthest on at its end, the one ahead nearest at its start.
    let end_behind = shift + p - k * p + slant;
    let end_ahead = shift + (z - k) * p - slant;
    (end_behind <= -reach, end_ahead >= reach)
}

/// The specification of a rack that meshes with `picked`, `rack_height` from its tips to its back.
pub fn rack_partner(picked: &GearSpec, req: &PartnerRequest, rack_height: f64) -> Result<GearSpec, SpecError> {
    rack_partner_with_cause(picked, req, rack_height).map_err(|r| r.error)
}

/// [`rack_partner`], saying why a refusal was made ([`RackCause`]).
pub fn rack_partner_with_cause(picked: &GearSpec, req: &PartnerRequest, rack_height: f64) -> Result<GearSpec, RackRefusal> {
    let form = rack_form_for(&picked.gear_type).map_err(|e| RackRefusal::new(RackCause::Types, e))?;
    let hand = match (&form, &picked.hand) {
        (Form::Straight, _) => Hand::Right,
        (_, Hand::Right) => Hand::Left,
        (_, Hand::Left) => Hand::Right,
    };
    let rack = GearSpec {
        gear_type: GearType::Rack,
        form,
        teeth: req.teeth,
        rack_height,
        face_width: req.face_width.unwrap_or(picked.face_width),
        module: picked.module,
        pressure_angle_deg: picked.pressure_angle_deg,
        helix_angle_deg: picked.helix_angle_deg,
        hand,
        addendum: picked.addendum,
        dedendum: picked.dedendum,
        groove_width: 0.0,
        shift: ShiftMode::None,
        // A rack has no centre features, whatever the request holds.
        centre: GearSpec::default().centre,
        print: Print {
            backlash: picked.print.backlash,
            bore_oversize: req.bore_oversize,
            tooth_chamfer: 0.0,
            root_fillet: false,
        },
        ring_rim: 0.0,
        worm_diameter: 0.0,
        thread_share: 0.0,
        worm_starts: 0,
        wheel_kind: WheelKind::Strong,
    };
    rack.validate().map_err(RackRefusal::spec)?;
    check_rack_with_cause(picked, &rack)?;
    Ok(rack)
}

/// The specification of a pinion that meshes with `rack`.
pub fn pinion_for_rack(rack: &GearSpec, req: &PartnerRequest) -> Result<GearSpec, SpecError> {
    pinion_for_rack_with_cause(rack, req).map_err(|r| r.error)
}

/// [`pinion_for_rack`], saying why a refusal was made ([`RackCause`]).
pub fn pinion_for_rack_with_cause(rack: &GearSpec, req: &PartnerRequest) -> Result<GearSpec, RackRefusal> {
    let gear_type = req.gear_type.clone().unwrap_or_else(|| rack.family());
    check_types(&gear_type, rack).map_err(|e| RackRefusal::new(RackCause::Types, e))?;
    let hand = match (&gear_type, &rack.hand) {
        (GearType::Spur, _) => Hand::Right,
        (_, Hand::Right) => Hand::Left,
        (_, Hand::Left) => Hand::Right,
    };
    let tooth_chamfer = if gear_type == GearType::Spur { req.tooth_chamfer } else { 0.0 };
    let mut pinion = GearSpec {
        gear_type,
        teeth: req.teeth,
        face_width: req.face_width.unwrap_or(rack.face_width),
        module: rack.module,
        pressure_angle_deg: rack.pressure_angle_deg,
        helix_angle_deg: rack.helix_angle_deg,
        hand,
        addendum: rack.addendum,
        dedendum: rack.dedendum,
        groove_width: 0.0,
        shift: ShiftMode::None,
        centre: req.centre.clone(),
        print: Print {
            backlash: rack.print.backlash,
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
    pinion.validate().map_err(RackRefusal::spec)?;
    check_rack_with_cause(&pinion, rack)?;
    Ok(pinion)
}

/// `x` brought into (-`period` / 2, `period` / 2].
pub fn wrap_half(x: f64, period: f64) -> f64 {
    let half = period / 2.0;
    let wrapped = half - (half - x).rem_euclid(period);
    // rem_euclid can round a tiny negative value up to the period itself.
    if wrapped <= -half {
        wrapped + period
    } else {
        wrapped
    }
}

/// Where along d, from the pitch point, the centre of the rack space that faces the pinion's tooth
/// on the line of centres lies at mid-width, mm, within half a pitch: the pinion turned by
/// `pinion_rotation`, the rack in direction `position_angle` (n) from its centre. A pinion turn of
/// delta moves the pitch point r1 delta along d.
pub fn rack_shift(pinion: &GearSpec, pinion_rotation: f64, position_angle: f64) -> f64 {
    let d1 = cyl_dims(pinion);
    wrap_half(d1.pitch_r * (pinion_rotation + mid_twist(pinion) - position_angle), PI * d1.m_t)
}

/// The face rotation `pinion` needs so that a pinion tooth faces a rack space on the line of
/// centres: `foot` is where that line meets the rack's reference line, in the rack's x (at its
/// mid-width the spaces are at [`rack_space_x`]), and `n_angle` the direction from the pinion's
/// centre to the rack in the pinion's reference frame.
pub fn pinion_on_rack_phase(rack: &GearSpec, pinion: &GearSpec, foot: f64, n_angle: f64) -> f64 {
    // The nearest space: the spaces repeat every pitch.
    let delta = wrap_half(rack_space_x(rack, 0) - foot, rack_pitch(rack));
    let r1 = cyl_dims(pinion).pitch_r;
    wrap_to_pitch(n_angle + delta / r1 - mid_twist(pinion), pinion.teeth)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh_check::{rack_mesh_gap, MeshGap};
    use crate::spec::{Bore, Form, GearType, Hand, ShiftMode};

    fn close_to(a: f64, b: f64, tol: f64, what: &str) {
        assert!((a - b).abs() < tol, "{what}: {a} != {b} (tolerance {tol})");
    }

    /// A pinion of module 2, backlash 0.1, with the root fillet (the dialog's default).
    fn spur(teeth: u32, shift: ShiftMode) -> GearSpec {
        let mut s = GearSpec { teeth, shift, ..GearSpec::default() };
        s.print.backlash = 0.1;
        s.print.root_fillet = true;
        s
    }

    fn helical(teeth: u32, hand: Hand, shift: ShiftMode) -> GearSpec {
        GearSpec { gear_type: GearType::Helical, helix_angle_deg: 20.0, hand, ..spur(teeth, shift) }
    }

    /// A rack of module 2, height 12, backlash 0.1, no fillet.
    fn rack(teeth: u32, form: Form, hand: Hand) -> GearSpec {
        let mut s = GearSpec { gear_type: GearType::Rack, teeth, form, hand, rack_height: 12.0, ..GearSpec::default() };
        s.print.backlash = 0.1;
        s.print.root_fillet = false;
        s
    }

    fn straight_rack(teeth: u32) -> GearSpec {
        rack(teeth, Form::Straight, Hand::Right)
    }

    fn left_rack(teeth: u32) -> GearSpec {
        rack(teeth, Form::Helical, Hand::Left)
    }

    fn module_1(s: GearSpec) -> GearSpec {
        GearSpec { module: 1.0, ..s }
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
    #[allow(clippy::approx_constant)] // 6.283185 is the expected pitch (pi m), not a stand-in for TAU
    fn rack_geometry_reference() {
        let g = rack_geometry(&spur(20, ShiftMode::None), &straight_rack(10));
        close_to(g.pitch_line_distance, 20.0, 1e-9, "z20 pitch line");
        close_to(g.travel_per_turn, 125.663706, 1e-6, "z20 travel");
        close_to(g.pitch, 6.283185, 1e-6, "z20 pitch");
        close_to(g.contact_ratio, 1.7688, 1e-4, "z20 contact ratio");
        assert_eq!(g.overlap_ratio, 0.0);

        let g = rack_geometry(&spur(10, ShiftMode::Auto), &straight_rack(10));
        close_to(g.pitch_line_distance, 10.830222, 1e-6, "z10 Auto pitch line");
        close_to(g.contact_ratio, 1.4796, 1e-4, "z10 Auto contact ratio");

        let g = rack_geometry(&helical(20, Hand::Right, ShiftMode::None), &left_rack(10));
        close_to(g.pitch_line_distance, 21.283555, 1e-6, "helical pitch line");
        close_to(g.travel_per_turn, 133.728523, 1e-6, "helical travel");
        close_to(g.pitch, 6.686426, 1e-6, "helical pitch");
        close_to(g.contact_ratio, 1.6078, 1e-4, "helical contact ratio");
        // 10 sin 20 / (2 pi): as for a parallel pair.
        close_to(g.overlap_ratio, 10.0 * 20f64.to_radians().sin() / (2.0 * PI), 1e-12, "helical overlap ratio");

        let g = rack_geometry(&module_1(spur(300, ShiftMode::None)), &module_1(straight_rack(200)));
        close_to(g.pitch_line_distance, 150.0, 1e-9, "m1 z300 pitch line");
        close_to(g.contact_ratio, 1.9572, 1e-4, "m1 z300 contact ratio");
    }

    #[test]
    fn wrap_half_lands_in_half_a_period_either_way() {
        let p = 6.0;
        for (x, expected) in [(0.0, 0.0), (3.0, 3.0), (-3.0, 3.0), (3.5, -2.5), (-2.9, -2.9), (13.0, 1.0), (-13.0, -1.0), (9.0, 3.0)] {
            close_to(wrap_half(x, p), expected, 1e-12, &format!("wrap_half({x})"));
        }
        // A hair below -p/2 comes back as a hair below p/2, never as -p/2.
        let w = wrap_half(-3.0 - 1e-17, p);
        assert!(w > -3.0 && w <= 3.0, "{w}");
    }

    #[test]
    fn rack_phases() {
        let r = |d: f64| d.to_radians();
        let z20 = spur(20, ShiftMode::None);
        let hz20 = helical(20, Hand::Right, ShiftMode::None);
        close_to(rack_shift(&z20, r(11.0), r(37.0)), -2.792527, 1e-6, "z20 11, 37");
        close_to(rack_shift(&z20, 0.0, 0.0), 0.0, 1e-12, "z20 0, 0");
        close_to(rack_shift(&hz20, 0.0, 0.0), 1.819851, 1e-6, "helical z20 0, 0");
        close_to(rack_shift(&hz20, 0.0, 0.0), cyl_dims(&hz20).pitch_r * mid_twist(&hz20), 1e-12, "r1 tau1");
        close_to(rack_shift(&hz20, r(7.0), r(200.0)), -3.009234, 1e-6, "helical z20 7, 200");

        let n_angle = r(-90.0);
        let rack10 = straight_rack(10);
        close_to(pinion_on_rack_phase(&rack10, &z20, 32.415927, n_angle).to_degrees(), 15.135211, 1e-5, "offset 1");
        close_to(pinion_on_rack_phase(&rack10, &z20, 34.415927, n_angle).to_degrees(), 9.405633, 1e-5, "offset 3");
        let phi = pinion_on_rack_phase(&left_rack(10), &hz20, 33.432131, n_angle);
        assert!(phi.abs() < 1e-6 || (phi - 2.0 * PI / 20.0).abs() < 1e-6, "helical: {}", phi.to_degrees());

        // Round trip: the pinion so turned puts the rack's space where it is.
        for (rack, pinion, foot) in [(rack10.clone(), z20.clone(), 32.415927), (rack10.clone(), z20.clone(), 34.415927), (left_rack(10), hz20.clone(), 30.0)] {
            let phi = pinion_on_rack_phase(&rack, &pinion, foot, n_angle);
            let p = rack_pitch(&rack);
            let expected = wrap_half(rack_space_x(&rack, 0) - foot, p);
            close_to(rack_shift(&pinion, phi, n_angle), expected, 1e-9, &format!("round trip foot {foot}"));
        }
        close_to(rack_shift(&z20, pinion_on_rack_phase(&rack10, &z20, 32.415927, n_angle), n_angle), -1.0, 1e-6, "first: -1");
    }

    /// The pair as `mate` places it with the pinion picked, the rack moved `extra` beyond its shift.
    fn pinion_picked_gap(pinion: &GearSpec, rack: &GearSpec, psi_deg: f64, theta_deg: f64, extra: f64) -> MeshGap {
        let (psi, theta) = (psi_deg.to_radians(), theta_deg.to_radians());
        rack_mesh_gap(pinion, rack, psi, theta, rack_shift(pinion, psi, theta) + extra, MESH_SAMPLES)
    }

    #[test]
    fn rack_gap_is_half_the_backlash() {
        let spur_half = 0.1 * 20f64.to_radians().cos() / 2.0;
        let helical_half = 0.1 * 21.172832f64.to_radians().cos() / 2.0;
        close_to(spur_half, 0.046985, 1e-6, "spur half");
        close_to(helical_half, 0.046625, 1e-6, "helical half");
        // (pinion, rack, psi, theta, expected gap)
        let cases = [
            (spur(20, ShiftMode::None), straight_rack(10), 0.0, 0.0, spur_half),
            (spur(20, ShiftMode::None), straight_rack(10), 11.0, 37.0, spur_half),
            (helical(20, Hand::Right, ShiftMode::None), left_rack(10), 0.0, 0.0, helical_half),
            (helical(20, Hand::Right, ShiftMode::None), left_rack(10), 7.0, 200.0, helical_half),
            (spur(10, ShiftMode::Auto), straight_rack(10), 0.0, 0.0, spur_half),
            (module_1(spur(300, ShiftMode::None)), module_1(straight_rack(200)), 0.0, 0.0, spur_half),
        ];
        for (pinion, rack, psi, theta, expected) in &cases {
            let g = pinion_picked_gap(pinion, rack, *psi, *theta, 0.0);
            let what = format!("{:?} z{} on rack z{} psi {psi} theta {theta}: {g:?}", pinion.gear_type, pinion.teeth, rack.teeth);
            assert!(!g.overlap, "{what}");
            close_to(g.min_gap, *expected, 0.001, &what);
            close_to(g.max_gap, *expected, 0.001, &what);
            // Half a pitch off puts a rack tooth on the pinion's.
            let g = pinion_picked_gap(pinion, rack, *psi, *theta, rack_pitch(rack) / 2.0);
            assert!(g.overlap, "half a pitch off: {what}");
        }
        // An unshifted 10 tooth pinion is undercut: the rack's tips run into its radial flank.
        let z10 = spur(10, ShiftMode::None);
        assert!(pinion_picked_gap(&z10, &straight_rack(10), 0.0, 0.0, 0.0).overlap);
        let e = check_rack(&z10, &straight_rack(10)).unwrap_err();
        assert_eq!(e.field, "teeth");
        assert!(e.reason.contains("undercut"), "{}", e.reason);
        assert_eq!(
            e.reason,
            "the teeth of the pinion and rack would collide: the pinion has too little profile shift and is undercut; \
             use automatic profile shift on it"
        );
        // 14 teeth unshifted are undercut too, a little, but clear the rack (gap 0.0388).
        let g = pinion_picked_gap(&spur(14, ShiftMode::None), &straight_rack(10), 0.0, 0.0, 0.0);
        assert!(!g.overlap && g.min_gap > 0.03, "{g:?}");
        close_to(g.min_gap, 0.0388, 0.0005, "z14 None");
    }

    #[test]
    fn check_rack_refusals() {
        let hb = GearSpec { gear_type: GearType::Herringbone, ..helical(20, Hand::Right, ShiftMode::None) };
        let dh = GearSpec { gear_type: GearType::DoubleHelical, groove_width: 3.0, ..hb.clone() };
        for pinion in [&hb, &dh] {
            let e = check_rack(pinion, &left_rack(10)).unwrap_err();
            assert_eq!((e.field, e.reason.as_str()), ("type", "only spur and helical gears mesh with a rack in this version"));
        }
        let e = check_rack(&straight_rack(10), &straight_rack(10)).unwrap_err();
        assert_eq!((e.field, e.reason.as_str()), ("type", "only spur and helical gears mesh with a rack in this version"));
        let e = check_rack(&spur(20, ShiftMode::None), &spur(20, ShiftMode::None)).unwrap_err();
        assert_eq!(e.field, "type");
        let e = check_rack(&helical(20, Hand::Right, ShiftMode::None), &rack(10, Form::Helical, Hand::Right)).unwrap_err();
        assert_eq!((e.field, e.reason.as_str()), ("hand", "a rack and its pinion have opposite hands"));
        let mixed = "a straight rack meshes only with a spur pinion, a helical rack only with a helical one";
        let e = check_rack(&spur(20, ShiftMode::None), &left_rack(10)).unwrap_err();
        assert_eq!((e.field, e.reason.as_str()), ("type", mixed));
        let e = check_rack(&helical(20, Hand::Right, ShiftMode::None), &straight_rack(10)).unwrap_err();
        assert_eq!((e.field, e.reason.as_str()), ("type", mixed));
        let z20 = spur(20, ShiftMode::None);
        let e = check_rack(&GearSpec { module: 1.0, ..z20.clone() }, &straight_rack(10)).unwrap_err();
        assert_eq!((e.field, e.reason.as_str()), ("module", "a rack and its pinion need the same module"));
        let e = check_rack(&GearSpec { pressure_angle_deg: 25.0, ..z20.clone() }, &straight_rack(10)).unwrap_err();
        assert_eq!((e.field, e.reason.as_str()), ("pressure_angle", "a rack and its pinion need the same pressure angle"));
        let steep = GearSpec { helix_angle_deg: 25.0, ..helical(20, Hand::Right, ShiftMode::None) };
        let e = check_rack(&steep, &left_rack(10)).unwrap_err();
        assert_eq!((e.field, e.reason.as_str()), ("helix_angle", "a rack and its pinion need the same helix angle"));
        // A straight pair ignores its helix angle and hand, as a spur gear does.
        let spur_other = GearSpec { helix_angle_deg: 35.0, hand: Hand::Left, ..z20.clone() };
        assert!(check_rack(&spur_other, &straight_rack(10)).is_ok());
        // Short teeth mesh under one tooth at a time.
        let short = |s: GearSpec| GearSpec { addendum: 0.3, dedendum: 0.5, ..s };
        let (p, r) = (short(z20.clone()), short(straight_rack(10)));
        let ratio = rack_geometry(&p, &r).contact_ratio;
        assert!(ratio < 1.0, "{ratio}");
        let e = check_rack(&p, &r).unwrap_err();
        assert_eq!((e.field, e.reason), ("teeth", format!("this pair would mesh with a contact ratio of {ratio:.2}, under 1")));
        assert!(check_rack(&z20, &straight_rack(10)).is_ok());
        assert!(check_rack(&helical(20, Hand::Right, ShiftMode::None), &left_rack(10)).is_ok());
        assert!(check_rack(&spur(14, ShiftMode::None), &straight_rack(10)).is_ok());
    }

    #[test]
    fn both_ends_are_judged_alike() {
        let z10 = spur(10, ShiftMode::None);
        let from_pinion = rack_partner(&z10, &request(10), 12.0).unwrap_err();
        assert_eq!(from_pinion, check_rack(&z10, &straight_rack(10)).unwrap_err());
        let pinion = pinion_for_rack(&straight_rack(10), &request(10)).unwrap();
        match pinion.shift {
            ShiftMode::Manual(x) => close_to(x, 0.415111, 1e-6, "z10 frozen shift"),
            ref other => panic!("{other:?}"),
        }
        assert!(check_rack(&pinion, &straight_rack(10)).is_ok());
        assert!(rack_partner(&pinion, &request(10), 12.0).is_ok());
        // A tooth form neither has a partner for is refused alike from both ends.
        let hb = GearSpec { gear_type: GearType::Herringbone, ..helical(20, Hand::Right, ShiftMode::None) };
        let from_pinion = rack_partner(&hb, &request(10), 12.0).unwrap_err();
        let from_rack =
            pinion_for_rack(&left_rack(10), &PartnerRequest { gear_type: Some(GearType::Herringbone), ..request(20) }).unwrap_err();
        assert_eq!(from_pinion, from_rack);
        assert_eq!(from_pinion.field, "type");
        let from_rack = pinion_for_rack(&straight_rack(10), &PartnerRequest { gear_type: Some(GearType::Helical), ..request(20) }).unwrap_err();
        assert_eq!(from_rack, check_rack(&helical(20, Hand::Left, ShiftMode::None), &straight_rack(10)).unwrap_err());
        // A rack too short for its pinion is refused alike from both ends.
        let hz20 = helical(20, Hand::Right, ShiftMode::None);
        let from_pinion = rack_partner(&hz20, &request(4), 12.0).unwrap_err();
        let from_rack = pinion_for_rack(&left_rack(4), &request(20)).unwrap_err();
        assert_eq!(from_pinion, from_rack);
        assert_eq!(from_pinion, check_rack(&hz20, &left_rack(4)).unwrap_err());
        // Both pass with a long enough rack and give the same pair.
        let made = rack_partner(&hz20, &request(10), 12.0).unwrap();
        let pinion = pinion_for_rack(&made, &request(20)).unwrap();
        assert_eq!(check_rack(&pinion, &made), check_rack(&hz20, &made));
    }

    #[test]
    fn partners_derive_hands() {
        let picked = helical(20, Hand::Right, ShiftMode::None);
        let made = rack_partner(&picked, &request(10), 12.0).unwrap();
        assert_eq!((made.gear_type.clone(), made.form.clone(), made.hand.clone()), (GearType::Rack, Form::Helical, Hand::Left));
        let made = rack_partner(&helical(20, Hand::Left, ShiftMode::None), &request(10), 12.0).unwrap();
        assert_eq!(made.hand, Hand::Right);
        let pinion = pinion_for_rack(&left_rack(10), &request(20)).unwrap();
        assert_eq!((pinion.gear_type.clone(), pinion.hand.clone()), (GearType::Helical, Hand::Right));
        let pinion = pinion_for_rack(&rack(10, Form::Helical, Hand::Right), &request(20)).unwrap();
        assert_eq!(pinion.hand, Hand::Left);
        // A spur pinion is right-handed, a straight rack too, whatever the other's hand says.
        let spur_left = GearSpec { hand: Hand::Left, ..spur(20, ShiftMode::None) };
        let made = rack_partner(&spur_left, &request(10), 12.0).unwrap();
        assert_eq!((made.form.clone(), made.hand.clone()), (Form::Straight, Hand::Right));
        let pinion = pinion_for_rack(&rack(10, Form::Straight, Hand::Left), &request(20)).unwrap();
        assert_eq!((pinion.gear_type.clone(), pinion.hand.clone()), (GearType::Spur, Hand::Right));
    }

    #[test]
    fn partners_copy_what_must_match() {
        let mut picked = GearSpec { helix_angle_deg: 25.0, addendum: 0.9, dedendum: 1.3, ..helical(24, Hand::Right, ShiftMode::None) };
        picked.print.backlash = 0.15;
        picked.centre.bore = Bore::Round { d: 5.0 };
        picked.centre.hub = Some((12.0, 5.0));
        let req = PartnerRequest { centre: picked.centre.clone(), bore_oversize: 0.3, ..request(12) };
        let made = rack_partner(&picked, &req, 14.0).unwrap();
        assert_eq!((made.teeth, made.rack_height, made.face_width), (12, 14.0, 10.0));
        assert_eq!((made.module, made.pressure_angle_deg, made.helix_angle_deg), (2.0, 20.0, 25.0));
        assert_eq!((made.addendum, made.dedendum, made.print.backlash), (0.9, 1.3, 0.15));
        assert_eq!((made.shift.clone(), made.print.root_fillet, made.print.tooth_chamfer), (ShiftMode::None, false, 0.0));
        // A rack takes no centre features whatever the request holds.
        assert_eq!(made.centre, GearSpec::default().centre);
        assert_eq!((made.groove_width, made.ring_rim), (0.0, 0.0));
        let wide = rack_partner(&picked, &PartnerRequest { face_width: Some(14.0), ..req.clone() }, 14.0).unwrap();
        assert_eq!(wide.face_width, 14.0);
        // The pinion takes the rack's tooth form and its centre and print settings from the request;
        // a chamfer only on a spur.
        let req = PartnerRequest { centre: picked.centre.clone(), tooth_chamfer: 0.2, root_fillet: false, face_width: Some(8.0), ..request(20) };
        let pinion = pinion_for_rack(&straight_rack(10), &req).unwrap();
        assert_eq!((pinion.centre.clone(), pinion.print.tooth_chamfer, pinion.print.root_fillet, pinion.face_width), (picked.centre.clone(), 0.2, false, 8.0));
        assert_eq!((pinion.shift.clone(), pinion.print.backlash), (ShiftMode::None, 0.1));
        let pinion = pinion_for_rack(&made, &req).unwrap();
        assert_eq!((pinion.helix_angle_deg, pinion.addendum, pinion.dedendum, pinion.print.backlash), (25.0, 0.9, 1.3, 0.15));
        assert_eq!(pinion.print.tooth_chamfer, 0.0);
        // A rack refused by its own rules is refused before the pair is judged.
        let e = rack_partner(&spur(20, ShiftMode::None), &request(10), 5.0).unwrap_err();
        assert_eq!(e.field, "rack_height");
    }

    #[test]
    fn the_rack_must_hold_the_pinion_through_its_travel() {
        let p = |r: &GearSpec| rack_pitch(r);
        // A spur pinion's rack space faces its tooth 0 at shift 0: four teeth hold a z20 pinion
        // over their middle at that phase (its contact runs 5.49 mm either way of the pitch point).
        let z20 = spur(20, ShiftMode::None);
        assert!(rack_holds_pinion(&z20, &straight_rack(4), 0.0));
        // Over its middle a 4 tooth rack has two pitches either side; the travel of one pitch
        // leaves one on the trailing side, enough for 5.49 mm but not with the middle space
        // half a pitch on.
        assert!(!rack_holds_pinion(&z20, &straight_rack(4), p(&straight_rack(4)) / 2.0));
        // A helical rack's sections lie up to half its shear (1.82 mm) either way, and the pinion's
        // space sits 1.82 mm on: a 4 or 5 tooth left rack is too short for the helical z20.
        let hz20 = helical(20, Hand::Right, ShiftMode::None);
        for teeth in [4, 5] {
            assert!(!rack_holds_pinion(&hz20, &left_rack(teeth), rack_shift(&hz20, 0.0, 0.0)), "z{teeth}");
            let e = check_rack(&hz20, &left_rack(teeth)).unwrap_err();
            assert_eq!(
                (e.field, e.reason.as_str()),
                ("teeth", "the rack is too short to keep this pinion in mesh through one tooth: use a rack of at least 6 teeth")
            );
        }
        assert!(check_rack(&hz20, &left_rack(6)).is_ok());
        // The rack's tip line ends the helical z20's path of contact 2 / tan(alpha_t) = 5.1636 mm
        // from the pitch point; on a 10 tooth rack (5 spaces behind the middle, pitch 6.686426,
        // slant 1.819851) the end behind the travel holds up to a shift of 5 p - p - 5.1636 -
        // 1.819851 = 19.7622, the end ahead down to 5.1636 + 1.819851 - 5 p = -26.4486.
        close_to(contact_reach(&hz20, &left_rack(10)), 2.0 / cyl_dims(&hz20).alpha_t.tan(), 1e-12, "helical reach");
        close_to(contact_reach(&hz20, &left_rack(10)), 5.1636, 1e-4, "helical reach");
        for (shift, holds) in [(19.76, true), (19.77, false), (-26.44, true), (-26.46, false)] {
            assert_eq!(rack_holds_pinion(&hz20, &left_rack(10), shift), holds, "shift {shift}");
        }
        // Near an end: the pinion over the rack's last space but one holds; over its last space,
        // its contact runs off the end.
        let r10 = straight_rack(10);
        assert!(rack_holds_pinion(&z20, &r10, -4.0 * p(&r10)));
        assert!(!rack_holds_pinion(&z20, &r10, -5.0 * p(&r10)));
        // Over the first space the rack moves on one pitch, off the pinion: it needs two behind it.
        assert!(rack_holds_pinion(&z20, &r10, 3.0 * p(&r10)));
        assert!(!rack_holds_pinion(&z20, &r10, 4.0 * p(&r10)));
        // Off the rack altogether.
        assert!(!rack_holds_pinion(&z20, &r10, 40.0 * p(&r10)));
        assert!(!rack_holds_pinion(&z20, &r10, -40.0 * p(&r10)));
    }

    #[test]
    fn the_rack_holds_the_pinion_at_any_phase() {
        // The pinion's phase (its rotation and where the rack lies) moves the rack's middle space
        // up to half a pitch either way: the pair is judged at the worst. A z20 pinion on 4 teeth
        // is held at rotation 0 but not at 4.5 degrees (shift 1.5708) nor at 9 (half a pitch).
        let z20 = spur(20, ShiftMode::None);
        let r4 = straight_rack(4);
        for psi in [4.5f64, 9.0, -9.0] {
            assert!(!rack_holds_pinion(&z20, &r4, rack_shift(&z20, psi.to_radians(), 0.0)), "psi {psi}");
        }
        let e = check_rack(&z20, &r4).unwrap_err();
        assert_eq!(
            (e.field, e.reason.as_str()),
            ("teeth", "the rack is too short to keep this pinion in mesh through one tooth: use a rack of at least 6 teeth")
        );
        assert_eq!(rack_partner(&z20, &request(4), 12.0).unwrap_err(), e);
        assert_eq!(pinion_for_rack(&r4, &request(20)).unwrap_err(), e);
        // The count it names holds the pinion at every phase; one fewer does not at some.
        for (pinion, rack) in [(z20.clone(), straight_rack(6)), (helical(20, Hand::Right, ShiftMode::None), left_rack(6)), (spur(10, ShiftMode::Auto), straight_rack(6))] {
            assert!(check_rack(&pinion, &rack).is_ok(), "z{} on {}", pinion.teeth, rack.teeth);
            let p = rack_pitch(&rack);
            for i in 0..=200 {
                let shift = -p / 2.0 + p * i as f64 / 200.0;
                assert!(rack_holds_pinion(&pinion, &rack, shift), "z{} on {} at shift {shift}", pinion.teeth, rack.teeth);
            }
            let fewer = GearSpec { teeth: rack.teeth - 1, ..rack.clone() };
            assert!((0..=200).any(|i| !rack_holds_pinion(&pinion, &fewer, -p / 2.0 + p * i as f64 / 200.0)));
            assert!(check_rack(&pinion, &fewer).is_err());
        }
    }

    #[test]
    fn pairs_without_backlash_touch_and_are_accepted() {
        // With no backlash the flanks touch: the least gap is 0 within rounding, which is
        // touching, not colliding, whichever way the rounding falls.
        let no_backlash = |s: GearSpec| {
            let mut s = s;
            s.print.backlash = 0.0;
            s
        };
        let pa = |s: GearSpec, alpha: f64| GearSpec { pressure_angle_deg: alpha, ..s };
        let pinion = no_backlash(pa(spur(19, ShiftMode::None), 25.0));
        assert!(check_rack(&pinion, &no_backlash(pa(straight_rack(20), 25.0))).is_ok());
        for teeth in (18..=60).step_by(6) {
            let pinion = no_backlash(spur(teeth, ShiftMode::None));
            assert!(check_rack(&pinion, &no_backlash(straight_rack(20))).is_ok(), "z{teeth}");
        }
        let hz20 = no_backlash(helical(20, Hand::Right, ShiftMode::None));
        assert!(check_rack(&hz20, &no_backlash(left_rack(20))).is_ok());
        // Half a pitch off is still a collision.
        let g = rack_mesh_gap(&pinion, &no_backlash(straight_rack(20)), 0.0, 0.0, rack_shift(&pinion, 0.0, 0.0) + PI, MESH_SAMPLES);
        assert!(g.overlap, "{g:?}");
    }

    #[test]
    fn a_rack_pair_s_tips_clear_the_other_s_roots() {
        // Mismatched heights: the pinion's tips reach the rack's root line, or the rack's the
        // pinion's root circle.
        let z20 = spur(20, ShiftMode::None);
        let long_pinion = GearSpec { addendum: 1.25, dedendum: 1.5, ..z20.clone() };
        let e = check_rack(&long_pinion, &straight_rack(20)).unwrap_err();
        assert_eq!(
            (e.field, e.reason.as_str()),
            ("addendum", "the tips of the pinion or the rack would reach into the other's root (tip clearance 0.000 mm): use addenda below the other member's dedendum")
        );
        let long_rack = GearSpec { addendum: 1.3, dedendum: 1.5, ..straight_rack(20) };
        let e = check_rack(&z20, &long_rack).unwrap_err();
        assert_eq!(e.field, "addendum");
        assert!(e.reason.starts_with("the tips of the pinion or the rack would reach into the other's root (tip clearance -0.100 mm)"), "{}", e.reason);
        // A little clearance is enough.
        let short_rack = GearSpec { addendum: 1.2, dedendum: 1.45, ..straight_rack(20) };
        assert!(check_rack(&z20, &short_rack).is_ok());
    }

    #[test]
    fn the_undercut_is_named_only_when_it_is_the_cause() {
        // An unshifted 14 tooth pinion is undercut a little yet clears a standard rack; a rack
        // with a longer addendum (1.5 module, the pinion's dedendum 1.6 to keep a tip clearance)
        // reaches deeper into its flank: the heights are named, not the undercut.
        let z14 = spur(14, ShiftMode::None);
        assert!(check_rack(&z14, &straight_rack(20)).is_ok());
        let deep_pinion = GearSpec { dedendum: 1.6, ..z14.clone() };
        let tall = GearSpec { addendum: 1.5, dedendum: 1.6, ..straight_rack(20) };
        let e = check_rack(&deep_pinion, &tall).unwrap_err();
        assert_eq!(
            (e.field, e.reason.as_str()),
            (
                "teeth",
                "the teeth of the pinion and rack would collide at these tooth heights (the pinion's addendum 1 and \
                 dedendum 1.6, the rack's 1.5 and 1.6 module); with addendum 1 and dedendum 1.25 on both they would not"
            )
        );
        // An undercut pinion that collides with standard heights too is told about its shift.
        let tall_pinion = GearSpec { addendum: 1.0, dedendum: 1.3, ..spur(10, ShiftMode::None) };
        let e = check_rack(&tall_pinion, &straight_rack(20)).unwrap_err();
        assert!(e.reason.ends_with("is undercut; use automatic profile shift on it"), "{}", e.reason);
    }

    #[test]
    fn the_endless_rack_needs_only_the_reach_chord() {
        // Beyond the chord the pinion's reach cuts from the rack's tip line no rack point takes
        // part: a rack of that length gives the same sections as one reaching past the tip circle
        // (to rounding: its middle space has another index).
        let m1 = |s: GearSpec| GearSpec { module: 1.0, ..s };
        let cases = [
            (spur(20, ShiftMode::None), straight_rack(10)),
            (spur(10, ShiftMode::None), straight_rack(10)),
            (helical(20, Hand::Right, ShiftMode::None), left_rack(10)),
            (m1(spur(400, ShiftMode::None)), m1(straight_rack(10))),
            (spur(400, ShiftMode::None), straight_rack(10)),
        ];
        for (pinion, rack) in &cases {
            let shift = rack_shift(pinion, 0.0, 0.0);
            let chord = rack_beyond_reach(pinion, rack, shift);
            let p = rack_pitch(rack);
            let half = ((cyl_dims(pinion).tip_r + 1.0 + shift.abs()) / p).ceil() as u32 + 2;
            let long = GearSpec { teeth: 2 * half, ..rack.clone() };
            for extra in [0.0, p / 2.0] {
                let g = |r: &GearSpec| rack_mesh_gap(pinion, r, 0.0, 0.0, shift + extra, MESH_SAMPLES);
                let (a, b) = (g(&chord), g(&long));
                let what = format!("z{} {:?}: {} teeth for {}: {a:?} != {b:?}", pinion.teeth, pinion.shift, chord.teeth, long.teeth);
                assert_eq!(a.overlap, b.overlap, "{what}");
                assert!((a.min_gap - b.min_gap).abs() < 1e-12 && (a.max_gap - b.max_gap).abs() < 1e-12, "{what}");
            }
        }
        assert_eq!(rack_beyond_reach(&cases[3].0, &cases[3].1, 0.0).teeth, 28);
    }

    #[test]
    fn a_collision_is_judged_on_teeth_beyond_the_pinion_s_reach() {
        // The collision verdict does not depend on where along the rack the pinion sits: an
        // undercut pinion on a rack of 4 teeth is refused as on one of 200.
        let z10 = spur(10, ShiftMode::None);
        for teeth in [4, 5, 10, 200] {
            let e = check_rack(&z10, &straight_rack(teeth)).unwrap_err();
            assert!(e.reason.starts_with("the teeth of the pinion and rack would collide"), "z{teeth}: {}", e.reason);
        }
        // The largest pair: a 400 tooth pinion on a 200 tooth rack, module 1 and 2.
        for m in [1.0, 2.0] {
            let pinion = GearSpec { module: m, ..spur(400, ShiftMode::None) };
            let r = GearSpec { module: m, ..straight_rack(200) };
            assert_eq!(r.validate(), Ok(()), "m{m}");
            assert!(check_rack(&pinion, &r).is_ok(), "m{m}");
            // Its path of contact (2.75 mm either way at module 1) needs 6 teeth at any phase.
            assert!(check_rack(&pinion, &GearSpec { teeth: 6, ..r.clone() }).is_ok(), "m{m} z6");
            let e = check_rack(&pinion, &GearSpec { teeth: 5, ..r }).unwrap_err();
            assert!(e.reason.ends_with("use a rack of at least 6 teeth"), "m{m}: {}", e.reason);
        }
    }

    /// The two worst inputs of the stage 2b fix round 3 review (module 0.3, 400 teeth, backlash 0),
    /// each answered within its limit: the rack pair is checked and accepted on its merits (24.3
    /// million of work, under `RACK_CHECK_WORK`; 366 ms natively before the vertex test was made
    /// cheaper, 140 ms after); the external pair needs more than `EXTERNAL_CHECK_WORK` and is
    /// refused for cost, on `teeth`, after spending that limit. A check that passes its limit never
    /// accepts. And the costliest rack pair the round 5 search found (a pinion valid only without
    /// backlash: spur m0.3 z400 at 25 degrees, addendum 1.5, dedendum 1.6, shift -0.6; 27.4
    /// million), accepted under the rack check's 29.7 million.
    #[test]
    fn the_worst_inputs_are_answered_within_the_work_limit() {
        use crate::mesh::{check_external, parallel_geometry, EXTERNAL_CHECK_WORK, TOO_LONG_TO_CHECK as EXTERNAL_TOO_LONG};
        use crate::mesh_check::external_interferes_within;
        use crate::phase::external_phase;
        let tall = |s: GearSpec| {
            let mut s = GearSpec { module: 0.3, addendum: 1.5, dedendum: 2.0, ..s };
            s.print.backlash = 0.0;
            s
        };
        let pinion = tall(GearSpec { pressure_angle_deg: 14.5, ..spur(400, ShiftMode::None) });
        let rack = GearSpec { module: 0.3, pressure_angle_deg: 14.5, addendum: 1.5, dedendum: 2.0, ..straight_rack(200) };
        let rack = GearSpec { print: Print { backlash: 0.0, ..rack.print.clone() }, ..rack };
        assert_eq!((pinion.validate(), rack.validate()), (Ok(()), Ok(())));
        let work = Work::unlimited();
        assert_eq!(teeth_collide_within(&pinion, &rack, &work), Some(false));
        assert!(work.spent() > 20_000_000 && work.spent() < RACK_CHECK_WORK, "{}", work.spent());
        assert!(check_rack(&pinion, &rack).is_ok());
        let mut worst = GearSpec { module: 0.3, pressure_angle_deg: 25.0, addendum: 1.5, dedendum: 1.6, ..spur(400, ShiftMode::Manual(-0.6)) };
        assert_eq!(worst.validate().unwrap_err().field, "profile_shift", "with backlash 0.1 it is not valid");
        worst.print.backlash = 0.0;
        let worst_rack = GearSpec { pressure_angle_deg: 25.0, dedendum: 1.6, ..rack.clone() };
        assert_eq!((worst.validate(), worst_rack.validate()), (Ok(()), Ok(())));
        let run = RunWork::new();
        assert!(check_rack_within(&worst, &worst_rack, &run).is_ok());
        let spent = run.spent() / RACK_UNIT;
        assert!(spent > 27_000_000 && spent < RACK_CHECK_WORK, "{spent}");

        // The review's external input (25 degrees, 1.5 / 2, Auto) has tooth spaces that close
        // above the root circle and is refused by `validate` (Task 8 fix round 1, M7); the pair
        // of case `mate-m03-400-backlash-0-too-long-to-check` (30 degrees, standard heights, no
        // shift) is the one that passes the limit.
        let review = tall(GearSpec { pressure_angle_deg: 25.0, ..spur(400, ShiftMode::Auto) });
        assert_eq!(review.validate().unwrap_err().field, "dedendum");
        let mut gear = GearSpec { module: 0.3, pressure_angle_deg: 30.0, ..spur(400, ShiftMode::None) };
        gear.print.backlash = 0.0;
        assert_eq!(gear.validate(), Ok(()));
        let a_w = parallel_geometry(&gear, &gear).centre_distance;
        let phi = external_phase(&gear, &gear, 0.0, 0.0);
        let work = Work::limited(EXTERNAL_CHECK_WORK);
        assert_eq!(external_interferes_within(&gear, &gear, a_w, 0.0, phi, 0.0, MESH_SAMPLES, &work), None);
        // it stops one position past the limit
        assert!(work.spent() > EXTERNAL_CHECK_WORK && work.spent() < EXTERNAL_CHECK_WORK + 400_000, "{}", work.spent());
        let e = check_external(&gear, &gear).unwrap_err();
        assert_eq!((e.field, e.reason.as_str()), ("teeth", EXTERNAL_TOO_LONG));
        // the refusal says it is one for cost
        assert_eq!(crate::mesh::check_external_with_cost(&gear, &gear).unwrap_err(), crate::mesh::PairRefusal { too_long: true, error: e });
        // Unlimited, the same check finishes (and accepts the touching pair) past the limit.
        let work = Work::unlimited();
        assert_eq!(external_interferes_within(&gear, &gear, a_w, 0.0, phi, 0.0, MESH_SAMPLES, &work), Some(false));
        assert!(work.spent() > EXTERNAL_CHECK_WORK, "{}", work.spent());

        // A limit too small for a pair that would be accepted: never an acceptance.
        let small = Work::limited(1_000);
        assert_eq!(teeth_collide_within(&pinion, &rack, &small), None);
        let small = Work::limited(1_000);
        assert_eq!(external_interferes_within(&gear, &gear, a_w, 0.0, phi, 0.0, MESH_SAMPLES, &small), None);
    }

    /// One budget for every check of a plugin run ([`RunWork`]): each check spends its own limit or
    /// what is left of the run's, each kind's unit at its weight ([`RACK_UNIT`] and its like); a check the
    /// run's budget stops refuses for cost and leaves the budget exhausted, every later check of
    /// the run gives up at once, and none of them ever accepts. A check stopped at its own limit
    /// leaves the budget alone. Ordinary pairs, with budgets a few checks large.
    #[test]
    fn the_checks_of_a_run_share_one_budget() {
        use crate::internal::{check_internal_with_cost, check_internal_within};
        use crate::mesh::{check_external_with_cost, check_external_within, EXTERNAL_CHECK_WORK};
        use crate::internal::CHECK_WORK;
        use crate::mesh_check::{EXTERNAL_UNIT, INTERNAL_UNIT};
        // One check may spend its whole limit in a fresh run, whatever its kind.
        assert_eq!((RUN_WORK, RUN_WORK, RUN_WORK / RACK_UNIT), (EXTERNAL_UNIT * EXTERNAL_CHECK_WORK, INTERNAL_UNIT * CHECK_WORK, RACK_CHECK_WORK));
        assert_eq!(RACK_CHECK_WORK, 29_714_285);
        let (z20, z40) = (spur(20, ShiftMode::None), spur(40, ShiftMode::None));
        let ring = GearSpec { gear_type: GearType::Ring, teeth: 60, ring_rim: 5.0, centre: GearSpec::default().centre, ..spur(60, ShiftMode::None) };
        let ring = GearSpec { print: Print { root_fillet: false, ..ring.print.clone() }, ..ring };
        let r10 = straight_rack(10);
        assert_eq!(ring.validate(), Ok(()));
        // What each check spends alone, at its weight.
        let run = RunWork::new();
        assert!(check_external_within(&z20, &z40, &run).is_ok());
        let external = run.spent();
        assert!(check_internal_within(&z20, &ring, &run).is_ok());
        let internal = run.spent() - external;
        assert!(check_rack_within(&z20, &r10, &run).is_ok());
        let rack = run.spent() - external - internal;
        assert!(!run.exhausted());
        let work = Work::unlimited();
        assert_eq!(teeth_collide_within(&z20, &r10, &work), Some(false));
        assert_eq!(rack, RACK_UNIT * work.spent());
        assert!(external > 100_000 && external.is_multiple_of(EXTERNAL_UNIT) && internal > 100_000 && internal.is_multiple_of(INTERNAL_UNIT), "{external} {internal} {rack}");

        // A run with work for two and a half external checks: the third is refused for cost, the
        // budget is exhausted, and after that every check gives up at once.
        let run = RunWork::limited(external * 5 / 2);
        assert!(check_external_within(&z20, &z40, &run).is_ok());
        assert!(check_external_within(&z20, &z40, &run).is_ok());
        assert!(!run.exhausted());
        let third = check_external_within(&z20, &z40, &run).unwrap_err();
        assert!(third.too_long && run.exhausted(), "{third:?}");
        assert_eq!(third, check_external_with_cost(&module_03_twin().0, &module_03_twin().1).map(|_| ()).unwrap_err(), "the cost refusal's own words");
        let spent = run.spent();
        assert!(check_external_within(&z20, &z40, &run).unwrap_err().too_long);
        assert!(check_internal_within(&z20, &ring, &run).unwrap_err().too_long);
        assert_eq!(check_rack_within(&z20, &r10, &run).unwrap_err().cause, RackCause::Cost);
        assert_eq!(run.spent(), spent, "an exhausted run spends nothing more");

        // A budget too small for any check: no check accepts, whichever comes first.
        for first in 0..3 {
            let run = RunWork::limited(1_000);
            let verdicts = [
                check_external_within(&z20, &z40, &run).map(|_| ()).map_err(|r| r.too_long),
                check_internal_within(&z20, &ring, &run).map(|_| ()).map_err(|r| r.too_long),
                check_rack_within(&z20, &r10, &run).map(|_| ()).map_err(|r| r.cause == RackCause::Cost),
            ];
            let mut order = [0, 1, 2];
            order.rotate_left(first);
            let run = RunWork::limited(1_000);
            for i in order {
                let verdict = match i {
                    0 => check_external_within(&z20, &z40, &run).map(|_| ()).map_err(|r| r.too_long),
                    1 => check_internal_within(&z20, &ring, &run).map(|_| ()).map_err(|r| r.too_long),
                    _ => check_rack_within(&z20, &r10, &run).map(|_| ()).map_err(|r| r.cause == RackCause::Cost),
                };
                assert_eq!(verdict, Err(true), "check {i} first {first}");
                assert!(run.exhausted());
            }
            assert_eq!(verdicts, [Err(true); 3]);
        }

        // Mixed kinds share it by weight: with work for the external check and half the internal
        // one, the internal check is the one refused, whichever order they come in.
        let run = RunWork::limited(external + internal / 2);
        assert!(check_external_within(&z20, &z40, &run).is_ok());
        assert!(check_internal_within(&z20, &ring, &run).unwrap_err().too_long && run.exhausted());
        let run = RunWork::limited(internal + external / 2);
        assert!(check_internal_within(&z20, &ring, &run).is_ok());
        assert!(check_external_within(&z20, &z40, &run).unwrap_err().too_long && run.exhausted());

        // A refusal that is not for cost leaves the budget usable, and a pair refused at its own
        // check's limit does not exhaust the run's (here the run's limit is far above it).
        let run = RunWork::new();
        let unfit = check_internal_within(&z20, &GearSpec { teeth: 28, ..ring.clone() }, &run).unwrap_err();
        assert!(!unfit.too_long && !run.exhausted(), "{unfit:?}");
        assert!(check_external_within(&z20, &z40, &run).is_ok());
        // The plain checks are a run of one check.
        assert!(check_internal_with_cost(&z20, &ring).is_ok());
    }

    /// Spur m0.3 z400 at 30 degrees, no backlash, and its twin: over the external check's limit
    /// (case `mate-m03-400-backlash-0-too-long-to-check`).
    fn module_03_twin() -> (GearSpec, GearSpec) {
        let mut gear = GearSpec { module: 0.3, pressure_angle_deg: 30.0, ..spur(400, ShiftMode::None) };
        gear.print.backlash = 0.0;
        (gear.clone(), gear)
    }

    /// The external check has its own limit, twice the internal and rack checks': the heaviest
    /// external pairs at module 0.7 and 1 (no backlash) are checked and accepted on their merits,
    /// and pairs over it are refused for cost, never accepted. Its derivation is at
    /// [`crate::mesh::EXTERNAL_CHECK_WORK`].
    #[test]
    fn the_external_check_has_its_own_limit() {
        use crate::internal::CHECK_WORK;
        use crate::mesh::{check_external, parallel_geometry, EXTERNAL_CHECK_WORK, TOO_LONG_TO_CHECK as EXTERNAL_TOO_LONG};
        use crate::mesh_check::external_interferes_within;
        use crate::phase::external_phase;
        assert_eq!(EXTERNAL_CHECK_WORK, 2 * CHECK_WORK);
        let gear = |module: f64, shift: ShiftMode| {
            let mut s = GearSpec { module, teeth: 400, pressure_angle_deg: 25.0, addendum: 1.5, dedendum: 1.6, shift, ..GearSpec::default() };
            s.print.backlash = 0.0;
            s
        };
        let work_of = |p: &GearSpec| {
            let a_w = parallel_geometry(p, p).centre_distance;
            let work = Work::unlimited();
            external_interferes_within(p, p, a_w, 0.0, external_phase(p, p, 0.0, 0.0), 0.0, MESH_SAMPLES, &work);
            work.spent()
        };
        // Over the internal limit, under the external one: accepted.
        for module in [0.7, 1.0] {
            let p = gear(module, ShiftMode::Manual(1.0));
            assert_eq!(p.validate(), Ok(()), "m{module}");
            let work = work_of(&p);
            assert!(work > CHECK_WORK && work < EXTERNAL_CHECK_WORK, "m{module}: {work}");
            assert!(check_external(&p, &p).is_ok(), "m{module}");
        }
        // Over the external limit: refused for cost.
        let p = gear(0.4, ShiftMode::Manual(0.5));
        assert_eq!(p.validate(), Ok(()));
        assert!(work_of(&p) > EXTERNAL_CHECK_WORK);
        let e = check_external(&p, &p).unwrap_err();
        assert_eq!((e.field, e.reason.as_str()), ("teeth", EXTERNAL_TOO_LONG));
    }

    /// Work against native time, one thread, for heavy external pairs `mate` can make (the
    /// partner from `mesh_partner`: the picked gear's values, automatic shift frozen), and for a
    /// sample of the corner search's grid (every 29th of its 400-tooth gears of modules 0.3 to 2
    /// at backlash 0 and 0.0005, with its twin and with a 360-tooth partner; the pairs that spend
    /// more than a quarter of the limit; the best of three runs each): the spread of a unit's
    /// time, against the fuel calibration pair's. Also the work of one pair by its position angle
    /// and by which gear comes first. Run alone, in release:
    /// `cargo test --release -p gear-math probe_external_units -- --ignored --nocapture`.
    #[test]
    #[ignore = "a probe: external work units against time"]
    fn probe_external_units_against_time() {
        use crate::mesh::{mesh_partner, parallel_geometry, PartnerRequest};
        use crate::mesh_check::external_interferes_within;
        use crate::phase::external_phase;
        use std::time::Instant;
        let gear = |module: f64, helix: f64, alpha: f64, ha: f64, hf: f64, shift: ShiftMode, fillet: bool| {
            let mut s = GearSpec { module, pressure_angle_deg: alpha, addendum: ha, dedendum: hf, shift, teeth: 400, ..GearSpec::default() };
            if helix > 0.0 {
                s.gear_type = GearType::Helical;
                s.helix_angle_deg = helix;
            }
            s.print.backlash = 0.0;
            s.print.root_fillet = fillet;
            s
        };
        let cases = [
            ("a m0.3 helical45 pa20 1.5/2 None + 400", gear(0.3, 45.0, 20.0, 1.5, 2.0, ShiftMode::None, true), 400),
            ("b m0.5 spur pa25 1.5/1.6 M-0.6 + 300", gear(0.5, 0.0, 25.0, 1.5, 1.6, ShiftMode::Manual(-0.6), true), 300),
            ("c m2 helical45 pa20 1/1.25 M0.5 nofillet + 200", gear(2.0, 45.0, 20.0, 1.0, 1.25, ShiftMode::Manual(0.5), false), 200),
            ("d m0.3 helical20 pa25 1.5/1.6 M-0.6 + 400", gear(0.3, 20.0, 25.0, 1.5, 1.6, ShiftMode::Manual(-0.6), true), 400),
            ("e m0.7 spur pa25 1.5/1.6 M1.0 + 400", gear(0.7, 0.0, 25.0, 1.5, 1.6, ShiftMode::Manual(1.0), true), 400),
            ("f m1 spur pa25 1.5/1.6 M1.0 + 400", gear(1.0, 0.0, 25.0, 1.5, 1.6, ShiftMode::Manual(1.0), true), 400),
            ("g m0.4 spur pa25 1.5/1.6 M0.5 + 400", gear(0.4, 0.0, 25.0, 1.5, 1.6, ShiftMode::Manual(0.5), true), 400),
            ("h m1 spur pa20 1/1.25 None + 400", gear(1.0, 0.0, 20.0, 1.0, 1.25, ShiftMode::None, true), 400),
        ];
        // The work of one pair by its position angle (the checks always use 0), and by which
        // gear comes first.
        let mut twin = GearSpec { module: 0.3, pressure_angle_deg: 30.0, ..spur(400, ShiftMode::None) };
        twin.print.backlash = 0.0;
        for angle in [0.0, 0.3] {
            let a_w = parallel_geometry(&twin, &twin).centre_distance;
            let work = Work::unlimited();
            let v = external_interferes_within(&twin, &twin, a_w, 0.0, external_phase(&twin, &twin, 0.0, angle), angle, MESH_SAMPLES, &work);
            println!("spur m0.3 z400 pa30 backlash 0 + twin at position angle {angle} rad: {v:?} work {:.1}M", work.spent() as f64 / 1e6);
        }
        let first = cases[0].1.clone();
        let second = GearSpec { hand: Hand::Left, print: Print { root_fillet: false, ..first.print.clone() }, ..first.clone() };
        for (a, b, order) in [(&first, &second, "the filleted gear first"), (&second, &first, "the other first")] {
            let a_w = parallel_geometry(a, b).centre_distance;
            let work = Work::unlimited();
            let v = external_interferes_within(a, b, a_w, 0.0, external_phase(a, b, 0.0, 0.0), 0.0, MESH_SAMPLES, &work);
            println!("helical 45 m0.3 z400 pair, one gear without its fillet, {order}: {v:?} work {:.2}M", work.spent() as f64 / 1e6);
        }
        // A unit's time over a sample of the search's grid.
        let rate = |p: &GearSpec, q: &GearSpec| {
            let once = || {
                let a_w = parallel_geometry(p, q).centre_distance;
                let work = Work::limited(crate::mesh::EXTERNAL_CHECK_WORK);
                let t = Instant::now();
                let verdict = external_interferes_within(p, q, a_w, 0.0, external_phase(p, q, 0.0, 0.0), 0.0, MESH_SAMPLES, &work);
                (work.spent(), work.spent() as f64 / (t.elapsed().as_secs_f64() * 1e6), verdict)
            };
            let (first, second, third) = (once(), once(), once());
            (first.0, first.1.max(second.1).max(third.1), first.2)
        };
        let mut sample: Vec<(f64, u64, String)> = Vec::new();
        let mut i = 0usize;
        for module in [0.3, 0.4, 0.5, 0.7, 1.0, 2.0] {
            for alpha in [14.5, 20.0, 25.0, 30.0] {
                for (ha, hf) in [(1.0, 1.25), (1.2, 1.6), (1.2, 2.0), (1.5, 1.6), (1.5, 2.0), (0.3, 0.4)] {
                    for helix in [0.0, 20.0, 45.0] {
                        for shift in [ShiftMode::None, ShiftMode::Auto, ShiftMode::Manual(0.5), ShiftMode::Manual(1.0), ShiftMode::Manual(-0.6)] {
                            for fillet in [true, false] {
                                for backlash in [0.0, 0.0005] {
                                    i += 1;
                                    if !i.is_multiple_of(29) {
                                        continue;
                                    }
                                    let mut p = gear(module, helix, alpha, ha, hf, shift.clone(), fillet);
                                    p.print.backlash = backlash;
                                    let hand = if helix > 0.0 { Hand::Left } else { Hand::Right };
                                    for q in [GearSpec { hand: hand.clone(), ..p.clone() }, GearSpec { hand: hand.clone(), teeth: 360, shift: ShiftMode::None, ..p.clone() }] {
                                        if p.validate().is_err() || q.validate().is_err() || crate::mesh::check_external(&p, &q).is_err_and(|e| !e.reason.contains("takes longer")) {
                                            continue;
                                        }
                                        let (work, thousand_a_ms, verdict) = rate(&p, &q);
                                        if verdict != Some(true) && work > crate::mesh::EXTERNAL_CHECK_WORK / 4 {
                                            let kind = if helix > 0.0 { format!("helical {helix}") } else { "spur".into() };
                                            sample.push((thousand_a_ms, work, format!("m{module} z400 {kind} pa{alpha} {ha}/{hf} {shift:?} fillet {fillet} backlash {backlash} + z{}", q.teeth)));
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        let calibration = cases[6].1.clone();
        let own = rate(&calibration, &calibration).1;
        sample.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (slowest, fastest) = (sample.first().unwrap(), sample.last().unwrap());
        println!("external units a ms on one thread, {} heavy pairs: {:.0} to {:.0} thousand; the calibration pair {own:.0} thousand", sample.len(), slowest.0, fastest.0);
        println!("   a unit costs at most {:.2} times the calibration pair's time ({}, {:.1}M)", own / slowest.0, slowest.2, slowest.1 as f64 / 1e6);
        println!("   and at least {:.2} times ({}, {:.1}M)", own / fastest.0, fastest.2, fastest.1 as f64 / 1e6);
        let near: Vec<&(f64, u64, String)> = sample.iter().filter(|s| s.1 > crate::mesh::EXTERNAL_CHECK_WORK / 10 * 9).collect();
        if let Some(s) = near.first() {
            println!("   among the {} that spend over nine tenths of the limit, at most {:.2} times ({}, {:.1}M)", near.len(), own / s.0, s.2, s.1 as f64 / 1e6);
        }
        for (what, p, z) in cases {
            if p.validate().is_err() {
                println!("{what}: invalid");
                continue;
            }
            let req = PartnerRequest { gear_type: None, teeth: z, face_width: None, centre: p.centre.clone(), bore_oversize: 0.2, tooth_chamfer: 0.0, root_fillet: true };
            let q = match mesh_partner(&p, &req) {
                Ok(q) => q,
                Err(e) => {
                    // the partner mate would make, without the check
                    println!("{what}: mate refuses: {}", e.reason);
                    continue;
                }
            };
            let a_w = parallel_geometry(&p, &q).centre_distance;
            let phi = external_phase(&p, &q, 0.0, 0.0);
            let work = Work::limited(400_000_000);
            let t = Instant::now();
            let v = external_interferes_within(&p, &q, a_w, 0.0, phi, 0.0, MESH_SAMPLES, &work);
            let ms = t.elapsed().as_secs_f64() * 1e3;
            println!("{what}: partner {:?}: {v:?} work {:.1}M in {ms:.1} ms: {:.0} thousand a ms", q.shift, work.spent() as f64 / 1e6, work.spent() as f64 / ms / 1e3);
        }
    }

    /// The work each of the three checks needs at the corners of the valid ranges, for the work
    /// limits and what they refuse. What it covers (inputs `validate` accepts only):
    /// - gears: modules 0.3, 0.4, 0.5, 0.7, 1, 2, 5 and 20; pressure angles 14.5, 20, 25 and 30;
    ///   tooth heights (addendum / dedendum) 1 / 1.25, 1.2 / 1.6, 1.2 / 2, 1.5 / 1.6, 1.5 / 2 and
    ///   0.3 / 0.4; spur, and helical at 20 and 45 degrees; shift none, automatic, 0.5, 1.0 and
    ///   -0.6; fillet on and off; backlash 0, 0.0005, 0.001 and 0.01;
    /// - tooth counts, chosen at each backlash (a gear valid only without backlash is the
    ///   heaviest kind): the most valid (400 where the size allows), and for modules up to 0.5
    ///   also 395, 390, 380 and 360 where valid;
    /// - external pairs, the larger gear first. The gear of the most teeth: with its twin, with
    ///   a partner of one tooth fewer (automatic shift), and with unshifted partners of 300 and
    ///   200 teeth and, for modules up to 1, of 395, 390, 380 and 360. A gear of fewer teeth
    ///   (modules up to 0.5): with its twin and with unshifted partners of each fewer count of
    ///   that list;
    /// - racks of 200 teeth (or the most valid) with each of those gears;
    /// - rings of 400 teeth (or the most valid; for modules up to 0.5 also 390, 380 and 360)
    ///   round pinions 5 and 8 teeth smaller, at the least ring backlash and at 0.01 more.
    ///
    /// Each check runs once, with its own limit; an input over it counts as refused for cost
    /// (how far over is not measured). An accepted external pair within 3% of the limit is also
    /// checked the other way round (the work differs a little with the order). Prints what is
    /// refused for cost by module, backlash and tooth count, and the heaviest accepted inputs
    /// (a unit's time is `probe_external_units_against_time`'s). Run alone, in release:
    /// `cargo test --release -p gear-math worst_cost -- --ignored --nocapture`.
    #[test]
    #[ignore = "a search: prints the worst-cost inputs"]
    fn worst_cost_inputs_of_the_three_checks() {
        use crate::internal::check_internal_within;
        use crate::internal::CHECK_WORK;
        use crate::mesh::{check_external_within, EXTERNAL_CHECK_WORK};
        use crate::mesh_check::{EXTERNAL_UNIT, INTERNAL_UNIT};
        use std::collections::BTreeMap;
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Mutex;
        use std::time::Instant;
        const FEWER: [u32; 4] = [395, 390, 380, 360];
        let mut bases = Vec::new();
        for module in [0.3, 0.4, 0.5, 0.7, 1.0, 2.0, 5.0, 20.0] {
            for alpha in [14.5, 20.0, 25.0, 30.0] {
                for (ha, hf) in [(1.0, 1.25), (1.2, 1.6), (1.2, 2.0), (1.5, 1.6), (1.5, 2.0), (0.3, 0.4)] {
                    for helix in [0.0, 20.0, 45.0] {
                        for shift in [ShiftMode::None, ShiftMode::Auto, ShiftMode::Manual(0.5), ShiftMode::Manual(1.0), ShiftMode::Manual(-0.6)] {
                            for fillet in [true, false] {
                                let mut s = GearSpec { module, pressure_angle_deg: alpha, addendum: ha, dedendum: hf, shift: shift.clone(), ..GearSpec::default() };
                                if helix > 0.0 {
                                    s.gear_type = GearType::Helical;
                                    s.helix_angle_deg = helix;
                                }
                                s.print.root_fillet = fillet;
                                bases.push(s);
                            }
                        }
                    }
                }
            }
        }
        struct Row {
            kind: &'static str,
            what: String,
            module: f64,
            backlash: f64,
            /// The larger gear's teeth (the pinion's for a ring pair) and the other's.
            teeth: (u32, u32),
            /// In the check's own units; the limit or more when it gave up.
            work: u64,
            ms: f64,
            verdict: String,
        }
        let describe = |p: &GearSpec| {
            let kind = if p.gear_type == GearType::Helical { format!("helical {}", p.helix_angle_deg) } else { "spur".into() };
            format!("m{} z{} {kind} pa{} {}/{} {:?} fillet {} backlash {}", p.module, p.teeth, p.pressure_angle_deg, p.addendum, p.dedendum, p.shift, p.print.root_fillet, p.print.backlash)
        };
        let unbounded = || RunWork::limited(u64::MAX);
        let search = |s: &GearSpec| {
            let mut out: Vec<Row> = Vec::new();
            let other_hand = if s.gear_type == GearType::Helical { Hand::Left } else { Hand::Right };
            let fewer: &[u32] = if s.module <= 0.5 { &FEWER } else { &[] };
            for backlash in [0.0, 0.0005, 0.001, 0.01] {
                let with = |teeth: u32| {
                    let mut p = GearSpec { teeth, ..s.clone() };
                    p.print.backlash = backlash;
                    p
                };
                // the tooth counts, chosen at this backlash
                let Some(most) = (4..=400).rev().find(|&z| with(z).validate().is_ok()) else { continue };
                let mut counts = vec![most];
                counts.extend(fewer.iter().copied().filter(|&z| z < most && with(z).validate().is_ok()));
                for &z1 in &counts {
                    let p = with(z1);
                    // external partners
                    let mut partners = vec![GearSpec { hand: other_hand.clone(), ..p.clone() }];
                    let unshifted: Vec<u32> = match (z1 == most, s.module <= 1.0) {
                        (true, true) => FEWER.into_iter().chain([300, 200]).collect(),
                        (true, false) => vec![300, 200],
                        (false, _) => FEWER.to_vec(),
                    };
                    if z1 == most && z1 > 4 {
                        partners.push(GearSpec { hand: other_hand.clone(), teeth: z1 - 1, shift: ShiftMode::Auto, ..p.clone() });
                    }
                    for z2 in unshifted.into_iter().filter(|&z2| z2 < z1) {
                        partners.push(GearSpec { hand: other_hand.clone(), teeth: z2, shift: ShiftMode::None, ..p.clone() });
                    }
                    for q in partners {
                        if q.validate().is_err() {
                            continue;
                        }
                        let run = unbounded();
                        let t = Instant::now();
                        let checked = check_external_within(&p, &q, &run);
                        let ms = t.elapsed().as_secs_f64() * 1e3;
                        let spent = run.spent() / EXTERNAL_UNIT;
                        if spent == 0 {
                            continue;
                        }
                        let cost = checked.as_ref().err().is_some_and(|r| r.too_long);
                        let mut verdict = checked.err().map(|r| r.error.reason).unwrap_or_else(|| "accepted".into());
                        // accepted near the limit: the other way round too
                        if z1 != q.teeth && verdict == "accepted" && spent > EXTERNAL_CHECK_WORK / 100 * 97 {
                            let back = unbounded();
                            let other = check_external_within(&q, &p, &back);
                            let other_cost = other.as_ref().err().is_some_and(|r| r.too_long);
                            if other_cost != cost {
                                verdict = format!("{verdict} [ORDER: the other way round {} at {:.2}M]", if other_cost { "refused for cost" } else { "not" }, (back.spent() / EXTERNAL_UNIT) as f64 / 1e6);
                            }
                        }
                        let what = format!("{} + z{} {:?}", describe(&p), q.teeth, q.shift);
                        out.push(Row { kind: "external", what, module: p.module, backlash, teeth: (z1, q.teeth), work: spent, ms, verdict });
                    }
                    // rack
                    let form = if p.gear_type == GearType::Helical { Form::Helical } else { Form::Straight };
                    let mut r = GearSpec { gear_type: GearType::Rack, form, hand: other_hand.clone(), teeth: 200, rack_height: 12.0 * p.module.max(1.0), shift: ShiftMode::None, centre: GearSpec::default().centre, ..p.clone() };
                    r.print.root_fillet = false;
                    while r.validate().is_err() && r.teeth > 4 {
                        r.teeth /= 2;
                    }
                    if r.validate().is_ok() {
                        let run = unbounded();
                        let t = Instant::now();
                        let checked = check_rack_within(&p, &r, &run);
                        let ms = t.elapsed().as_secs_f64() * 1e3;
                        if run.spent() > 0 {
                            let verdict = checked.err().map(|r| r.error.reason).unwrap_or_else(|| "accepted".into());
                            out.push(Row { kind: "rack", what: describe(&p), module: p.module, backlash, teeth: (z1, r.teeth), work: run.spent() / RACK_UNIT, ms, verdict });
                        }
                    }
                }
            }
            // internal
            let least = crate::dims::stated_least_ring_backlash(s.module);
            let form = if s.gear_type == GearType::Helical { Form::Helical } else { Form::Straight };
            for extra in [0.0, 0.01] {
                let ring_of = |teeth: u32| {
                    let mut ring = GearSpec { gear_type: GearType::Ring, form: form.clone(), teeth, ring_rim: s.module.max(5.0), shift: ShiftMode::None, centre: GearSpec::default().centre, ..s.clone() };
                    ring.print.root_fillet = false;
                    ring.print.backlash = least + extra;
                    ring
                };
                let Some(most) = (30..=400).rev().step_by(10).find(|&z| ring_of(z).validate().is_ok()) else { continue };
                let mut rings = vec![most];
                if s.module <= 0.5 {
                    rings.extend([390, 380, 360].into_iter().filter(|&z| z < most && ring_of(z).validate().is_ok()));
                }
                for z2 in rings {
                    let ring = ring_of(z2);
                    for gap in [5u32, 8] {
                        let mut p = GearSpec { teeth: z2 - gap, ..s.clone() };
                        p.print.backlash = least + extra;
                        if p.validate().is_err() {
                            continue;
                        }
                        let run = unbounded();
                        let t = Instant::now();
                        let checked = check_internal_within(&p, &ring, &run);
                        let ms = t.elapsed().as_secs_f64() * 1e3;
                        if run.spent() == 0 {
                            continue;
                        }
                        let verdict = checked.err().map(|r| r.error.reason).unwrap_or_else(|| "accepted".into());
                        let what = format!("{} in z{z2}", describe(&p));
                        out.push(Row { kind: "internal", what, module: p.module, backlash: least + extra, teeth: (p.teeth, z2), work: run.spent() / INTERNAL_UNIT, ms, verdict });
                    }
                }
            }
            out
        };
        let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).saturating_sub(1).max(1);
        let (next, rows) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
        let started = Instant::now();
        std::thread::scope(|scope| {
            for _ in 0..threads {
                scope.spawn(|| loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(base) = bases.get(i) else { break };
                    let out = search(base);
                    rows.lock().unwrap().extend(out);
                    if i % 500 == 0 {
                        println!("   .. {i} of {} gears' corners, {:.0} s", bases.len(), started.elapsed().as_secs_f64());
                    }
                });
            }
        });
        let rows = rows.into_inner().unwrap();
        let cost = |r: &Row| r.verdict.contains("takes longer");
        for (kind, limit) in [("external", EXTERNAL_CHECK_WORK), ("rack", RACK_CHECK_WORK), ("internal", CHECK_WORK)] {
            let mut of: Vec<&Row> = rows.iter().filter(|r| r.kind == kind).collect();
            of.sort_by(|a, b| b.work.cmp(&a.work).then(a.what.cmp(&b.what)));
            let over: Vec<&&Row> = of.iter().filter(|r| cost(r)).collect();
            println!("== {kind}: {} inputs checked in 2D, {} refused for cost (limit {limit})", of.len(), over.len());
            // by module and backlash: how many, and the fewest teeth among them
            let mut groups: BTreeMap<String, (usize, u32, u32, BTreeMap<u32, usize>)> = BTreeMap::new();
            for r in &over {
                let g = groups.entry(format!("m{} backlash {}", r.module, r.backlash)).or_insert((0, u32::MAX, u32::MAX, BTreeMap::new()));
                g.0 += 1;
                g.1 = g.1.min(r.teeth.0);
                g.2 = g.2.min(r.teeth.1);
                *g.3.entry(r.teeth.0).or_default() += 1;
            }
            for (group, (n, z1, z2, by)) in &groups {
                println!("   refused for cost at {group}: {n}; the fewest teeth: first gear {z1}, second {z2}; by the first gear's teeth {by:?}");
            }
            // the tried counts that were never refused for cost, by module
            let mut tried: BTreeMap<String, BTreeMap<u32, (usize, usize)>> = BTreeMap::new();
            for r in &of {
                let e = tried.entry(format!("m{}", r.module)).or_default().entry(r.teeth.0).or_default();
                e.0 += 1;
                e.1 += cost(r) as usize;
            }
            for (module, by) in &tried {
                println!("   {module}: by the first gear's teeth (inputs, refused for cost): {by:?}");
            }
            for r in over.iter().filter(|r| r.backlash > 0.0005 && kind != "internal") {
                println!("   REFUSED with backlash over 0.0005: {}", r.what);
            }
            for r in of.iter().filter(|r| r.verdict.contains("[ORDER")) {
                println!("   {} | work {:.2}M | {}", r.what, r.work as f64 / 1e6, r.verdict);
            }
            for r in of.iter().filter(|r| r.verdict == "accepted").take(8) {
                println!("   heaviest accepted: {} | work {:.1}M | {:.1} ms", r.what, r.work as f64 / 1e6, r.ms);
            }
            for module in ["m0.3", "m0.4", "m0.5", "m0.7", "m1", "m2", "m5", "m20"] {
                if let Some(r) = of.iter().find(|r| r.what.starts_with(&format!("{module} ")) && r.verdict == "accepted") {
                    println!("   heaviest accepted at {module}: {} | work {:.1}M", r.what, r.work as f64 / 1e6);
                }
            }
        }
    }

    /// The collision verdict `check_rack` accepts a pair by holds wherever `mate` then places it
    /// (stage 2b carry item): the pinion picked (turned psi, the rack at theta) or the rack picked
    /// (the pinion at a foot along it, n at theta), for marginal pairs on either side of the line:
    /// unshifted pinions near the undercut limit, zero backlash, a shifted small pinion. Turns
    /// that are not multiples of half a pitch.
    #[test]
    fn a_marginal_rack_pair_gets_one_verdict_wherever_it_is_placed() {
        let no_backlash = |s: GearSpec| {
            let mut s = s;
            s.print.backlash = 0.0;
            s
        };
        let pairs = [
            (spur(14, ShiftMode::None), straight_rack(10)),
            (spur(13, ShiftMode::None), straight_rack(10)),
            (spur(12, ShiftMode::None), straight_rack(10)),
            (spur(11, ShiftMode::None), straight_rack(10)),
            (spur(10, ShiftMode::Auto), straight_rack(10)),
            (no_backlash(spur(20, ShiftMode::None)), no_backlash(straight_rack(20))),
            (no_backlash(spur(14, ShiftMode::None)), no_backlash(straight_rack(20))),
            (no_backlash(helical(20, Hand::Right, ShiftMode::None)), no_backlash(left_rack(20))),
            (helical(12, Hand::Right, ShiftMode::None), left_rack(12)),
        ];
        let r = |d: f64| d.to_radians();
        let mut verdicts = Vec::new();
        for (pinion, rack) in &pairs {
            let accepted = !teeth_collide(pinion, rack);
            verdicts.push(accepted);
            let p = rack_pitch(rack);
            for (psi, theta, foot) in [(0.0, 0.0, 0.3), (11.0, 37.0, 1.7), (-7.5, 200.0, -2.9), (3.3, 123.4, 4.4), (91.3, 290.0, 0.0)] {
                let what = format!("z{} {:?} on z{} at psi {psi} theta {theta}", pinion.teeth, pinion.shift, rack.teeth);
                let collides = |rotation: f64, shift: f64| {
                    rack_interferes(pinion, &rack_beyond_reach(pinion, rack, shift), rotation, r(theta), shift, MESH_SAMPLES, true)
                };
                // the pinion picked
                let shift = rack_shift(pinion, r(psi), r(theta));
                assert_eq!(collides(r(psi), shift), !accepted, "pinion picked, {what}");
                // the rack picked: the pinion over the rack's middle plus `foot` (mm)
                let x = rack_space_x(rack, rack.teeth / 2) + foot + psi / 360.0 * p;
                let phi = pinion_on_rack_phase(rack, pinion, x, r(theta));
                assert_eq!(collides(phi, rack_shift(pinion, phi, r(theta))), !accepted, "rack picked, {what}");
            }
        }
        assert!(verdicts.contains(&true) && verdicts.contains(&false), "{verdicts:?}");
    }

    /// A rack slides both ways: a pinion is held at a shift when one pitch of travel along +d and
    /// one along -d both keep its contact on the teeth. A z20 pinion (reach 5.494955) on a straight
    /// z10 rack: forward alone holds from -25.920972 to 19.637786, backward alone from -19.637786
    /// to 25.920972, both from -19.637786 to 19.637786 (rack_offset is minus the shift).
    #[test]
    fn a_rack_holds_its_pinion_both_ways() {
        let z20 = spur(20, ShiftMode::None);
        let r10 = straight_rack(10);
        let p = rack_pitch(&r10);
        for (shift, forward, both) in [(19.63, true, true), (19.65, false, false), (-19.63, true, true), (-19.65, true, false), (-25.9, true, false), (-25.93, false, false)] {
            assert_eq!(rack_holds_pinion(&z20, &r10, shift), forward, "forward at {shift}");
            assert_eq!(rack_holds_pinion_both_ways(&z20, &r10, shift), both, "both ways at {shift}");
            // both ways is forward from here and forward from one pitch back
            assert_eq!(both, forward && rack_holds_pinion(&z20, &r10, shift - p), "{shift}");
        }
        // A pair check_rack accepts holds both ways wherever its phase puts the middle space
        // (within half a pitch), on even and odd racks, straight and helical, at their shortest.
        let hz20 = helical(20, Hand::Right, ShiftMode::None);
        let pairs = [
            (z20.clone(), straight_rack(6)),
            (z20.clone(), straight_rack(7)),
            (z20.clone(), straight_rack(11)),
            (hz20.clone(), left_rack(6)),
            (hz20.clone(), left_rack(7)),
            (spur(10, ShiftMode::Auto), straight_rack(5)),
            (module_1(spur(400, ShiftMode::None)), module_1(straight_rack(6))),
        ];
        for (pinion, rack) in &pairs {
            if check_rack(pinion, rack).is_err() {
                continue;
            }
            let p = rack_pitch(rack);
            for i in 0..=100 {
                let shift = -p / 2.0 + p * i as f64 / 100.0;
                assert!(rack_holds_pinion_both_ways(pinion, rack, shift), "z{} on z{} at {shift}", pinion.teeth, rack.teeth);
            }
        }
        assert!(pairs.iter().filter(|(pinion, rack)| check_rack(pinion, rack).is_ok()).count() >= 6);
    }

    /// Every refusal of a rack pair carries its cause, whichever member was picked; the field and
    /// reason are those `check_rack`, `rack_partner` and `pinion_for_rack` give.
    #[test]
    fn rack_refusals_carry_their_cause() {
        let z20 = spur(20, ShiftMode::None);
        let hb = GearSpec { gear_type: GearType::Herringbone, ..helical(20, Hand::Right, ShiftMode::None) };
        let short = |s: GearSpec| GearSpec { addendum: 0.3, dedendum: 0.5, ..s };
        let cases = [
            (check_rack_with_cause(&hb, &left_rack(10)), RackCause::Types),
            (check_rack_with_cause(&GearSpec { module: 1.0, ..z20.clone() }, &straight_rack(10)), RackCause::Mismatch),
            (check_rack_with_cause(&GearSpec { addendum: 1.25, dedendum: 1.5, ..z20.clone() }, &straight_rack(20)), RackCause::TipClearance),
            (check_rack_with_cause(&short(z20.clone()), &short(straight_rack(10))), RackCause::ContactRatio),
            (check_rack_with_cause(&spur(10, ShiftMode::None), &straight_rack(10)), RackCause::Collision),
            (check_rack_with_cause(&z20, &straight_rack(4)), RackCause::TooShort),
        ];
        for (result, cause) in cases {
            let refusal = result.unwrap_err();
            assert_eq!(refusal.cause, cause, "{refusal:?}");
        }
        let e = rack_partner_with_cause(&z20, &request(10), 5.0).unwrap_err();
        assert_eq!((e.cause, e.error.field), (RackCause::Spec, "rack_height"));
        assert_eq!(e.error, rack_partner(&z20, &request(10), 5.0).unwrap_err());
        let e = rack_partner_with_cause(&hb, &request(10), 12.0).unwrap_err();
        assert_eq!(e.cause, RackCause::Types);
        let e = pinion_for_rack_with_cause(&straight_rack(4), &request(20)).unwrap_err();
        assert_eq!((e.cause, e.error.field), (RackCause::TooShort, "teeth"));
        assert_eq!(e.error, pinion_for_rack(&straight_rack(4), &request(20)).unwrap_err());
        let e = pinion_for_rack_with_cause(&straight_rack(10), &PartnerRequest { gear_type: Some(GearType::Helical), ..request(20) }).unwrap_err();
        assert_eq!(e.cause, RackCause::Types);
        let e = pinion_for_rack_with_cause(&straight_rack(10), &request(3)).unwrap_err();
        assert_eq!(e.cause, RackCause::Spec);
    }
}
