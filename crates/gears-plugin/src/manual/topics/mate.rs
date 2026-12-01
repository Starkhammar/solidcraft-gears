//! Working together: what Mate makes and how linked gears may be edited. Every pair is made by the
//! functions Mate uses (`mesh_partner`, `crossed_partner`, `ring_partner`, `pinion_for_rack`) from
//! the Mate dialog's defaults, and placed and turned as Mate places it, so that its teeth never
//! collide on the page.

use std::f64::consts::FRAC_PI_2;

use gear_math::centre::bore_cut_diameter;
use gear_math::crossed::{crossed_geometry, crossed_partner};
use gear_math::dims::{cyl_dims, ring_outer_radius, stated_least_ring_backlash};
use gear_math::internal::{internal_geometry, internal_phase, ring_partner, smallest_ring};
use gear_math::limits::{SELF_HOLDING_LEAD_ANGLE, STRONG_WHEEL_SECONDS_BASE, STRONG_WHEEL_SECONDS_PER_TOOTH, STRONG_WHEEL_STARTS_MAX, WORM_WHEEL_TEETH_MAX};
use gear_math::mesh::{mesh_partner, parallel_geometry};
use gear_math::phase::external_phase;
use gear_math::rack::{rack_length, rack_space_x};
use gear_math::rack_pair::{pinion_for_rack, pinion_on_rack_phase, rack_geometry, rack_holds_pinion_both_ways};
use gear_math::spec::{GearSpec, SpecError, WheelKind};
use gear_math::wheel_sections::{blank_profile, strong_wheel_seconds, wheel_tip_radius};
use gear_math::worm::{thread, wheel_for, worm_geometry, WormPair};
use serde_json::{json, Value};

use crate::manual::draw::{angle_dimension, arrowhead, centred, dimension, gear, hidden_behind, label, narrow_dimension, rack};
use crate::manual::draw::{radial_dimension, read_gear, relabelled, ring, side_view, side_view_at, turn_arrow, turned_about};
use crate::manual::draw::{arc, circle, hatch, wheel_mid_plane, worm_profile};
use crate::manual::page::{item_extent, num, Align, Item, Page, Rect, P, LABEL_HEIGHT, PICTURE};
use crate::mate_params::{parse_mate, MateParams, Size};

/// From one caption line to the next, mm.
const CAPTION_PITCH: f64 = 7.0;

fn line(points: Vec<P>, construction: bool) -> Item {
    Item::Line { points, construction }
}

fn why(e: SpecError) -> String {
    format!("{}: {}", e.field, e.reason)
}

/// The Mate dialog with `params` and its defaults for the rest, a gear picked as g1.
fn mate_dialog(params: Value) -> Result<MateParams, String> {
    let mut all = json!({"gear_id": "g1"});
    if let (Some(to), Some(from)) = (all.as_object_mut(), params.as_object()) {
        to.extend(from.clone());
    }
    parse_mate(&all).map_err(why)
}

/// Left-aligned lines from `at` down, one label each.
fn caption_block(lines: &[&str], at: P) -> Vec<Item> {
    lines.iter().enumerate().map(|(k, t)| label(t, [at[0], at[1] - k as f64 * CAPTION_PITCH], Align::Left)).collect()
}

/// The rectangle the items take.
fn extent(items: &[Item]) -> Rect {
    items.iter().map(item_extent).reduce(|a, b| a.union(&b)).unwrap_or(Rect { min: [0.0; 2], max: [0.0; 2] })
}

// ---------------------------------------------------------------------------------------------
// The pairs

/// A gear and the partner Mate makes for it on a parallel axis: the partner's centre at the
/// position angle from the picked gear's x direction, `parallel_geometry`'s centre distance away,
/// its face turned by `external_phase` (the picked gear unturned).
pub(super) struct MeshPair {
    pub picked: GearSpec,
    pub partner: GearSpec,
    pub centre_distance: f64,
    pub position_angle: f64,
    pub partner_phase: f64,
}

pub(super) fn mesh_pair() -> Result<MeshPair, String> {
    let picked = read_gear(json!({"module": 3, "teeth": 18}))?;
    let dialog = mate_dialog(json!({"size_by": "teeth", "teeth": 24, "angle": 30}))?;
    let partner = mesh_partner(&picked, &dialog.request(&picked, 24)).map_err(why)?;
    let centre_distance = parallel_geometry(&picked, &partner).centre_distance;
    let position_angle = dialog.angle_deg.to_radians();
    let partner_phase = external_phase(&picked, &partner, 0.0, position_angle);
    Ok(MeshPair { picked, partner, centre_distance, position_angle, partner_phase })
}

/// A helical gear and the crossed partner Mate makes for it (the dialog's helix angle and hand),
/// at position angle 0: the partner's face turned by `external_phase`, its axis turned by the
/// signed shaft angle about the line of centres.
pub(super) struct CrossedPair {
    pub picked: GearSpec,
    pub partner: GearSpec,
    pub shaft_angle: f64,
    pub partner_phase: f64,
}

pub(super) fn crossed_pair() -> Result<CrossedPair, String> {
    let picked = read_gear(json!({"type": "helical", "module": 2, "teeth": 20, "helix_angle": 20, "hand": "right", "face_width": 12}))?;
    let dialog = mate_dialog(json!({"relation": "crossed", "size_by": "teeth", "teeth": 20, "helix_angle": 20, "hand": "right"}))?;
    let partner = crossed_partner(&picked, &dialog.request(&picked, 20), dialog.helix_angle_deg, dialog.hand.clone()).map_err(why)?;
    let shaft_angle = crossed_geometry(&picked, &partner).shaft_angle;
    let partner_phase = external_phase(&picked, &partner, 0.0, 0.0);
    Ok(CrossedPair { picked, partner, shaft_angle, partner_phase })
}

/// A pinion and the ring Mate makes around it (the dialog's rim), the ring's centre at the position
/// angle from the pinion's, its face turned by `internal_phase` (the pinion unturned).
pub(super) struct RingMate {
    pub pinion: GearSpec,
    pub ring: GearSpec,
    pub centre_distance: f64,
    pub position_angle: f64,
    pub ring_phase: f64,
}

pub(super) fn ring_mate() -> Result<RingMate, String> {
    let pinion = read_gear(json!({"module": 2, "teeth": 18}))?;
    let dialog = mate_dialog(json!({"type": "ring", "size_by": "teeth", "teeth": 48, "angle": 4}))?;
    let ring = ring_partner(&pinion, &dialog.request(&pinion, 48), dialog.ring_rim).map_err(why)?;
    let centre_distance = internal_geometry(&pinion, &ring).centre_distance;
    let position_angle = dialog.angle_deg.to_radians();
    let ring_phase = internal_phase(&pinion, &ring, 0.0, position_angle);
    Ok(RingMate { pinion, ring, centre_distance, position_angle, ring_phase })
}

/// A rack and the pinion Mate makes for it with `rack_offset`: over the rack's middle plus the
/// offset (`foot` along the rack), `pitch_line_distance` above its reference line, its face
/// turned by `pinion_on_rack_phase`. An offset whose pinion would not stay over the rack, as
/// Mate judges it, is an error.
pub(super) struct RackMate {
    pub rack: GearSpec,
    pub pinion: GearSpec,
    pub rack_offset: f64,
    pub foot: f64,
    pub pitch_line_distance: f64,
    pub travel_per_turn: f64,
    pub pinion_phase: f64,
}

pub(super) fn rack_mate() -> Result<RackMate, String> {
    let rack = read_gear(json!({"type": "rack", "module": 2, "teeth": 12, "rack_height": 12}))?;
    let dialog = mate_dialog(json!({"size_by": "teeth", "teeth": 16, "rack_offset": 10}))?;
    let pinion = pinion_for_rack(&rack, &dialog.request(&rack, 16)).map_err(why)?;
    let foot = rack_length(&rack) / 2.0 + dialog.rack_offset;
    if !rack_holds_pinion_both_ways(&pinion, &rack, rack_space_x(&rack, rack.teeth / 2) - foot) {
        return Err(format!("rack_offset {} would leave the pinion off the rack", dialog.rack_offset));
    }
    let pair = rack_geometry(&pinion, &rack);
    let pinion_phase = pinion_on_rack_phase(&rack, &pinion, foot, -FRAC_PI_2);
    Ok(RackMate {
        rack,
        pinion,
        rack_offset: dialog.rack_offset,
        foot,
        pitch_line_distance: pair.pitch_line_distance,
        travel_per_turn: pair.travel_per_turn,
        pinion_phase,
    })
}

/// The gear stacked on the default gear's shaft: Side above, with this gap.
const SHAFT_GAP: f64 = 2.0;

fn shaft_gears() -> Result<(GearSpec, GearSpec), String> {
    Ok((read_gear(json!({"hub": true}))?, read_gear(json!({"module": 1.5, "teeth": 30}))?))
}

/// Every gear the working together pages draw, by topic (a test checks them against the rules).
#[cfg(test)]
pub(super) fn drawn_gears() -> Vec<(&'static str, GearSpec)> {
    let m = mesh_pair().unwrap();
    let c = crossed_pair().unwrap();
    let r = ring_mate().unwrap();
    let k = rack_mate().unwrap();
    let (below, above) = shaft_gears().unwrap();
    let w = worm_mate().unwrap();
    vec![
        ("worm_drive", w.worm),
        ("worm_drive", w.wheel),
        ("meshing", m.picked.clone()),
        ("meshing", m.partner.clone()),
        ("editing_linked", m.picked),
        ("editing_linked", m.partner),
        ("same_shaft", below),
        ("same_shaft", above),
        ("crossed", c.picked),
        ("crossed", c.partner),
        ("pinion_in_ring", r.pinion),
        ("pinion_in_ring", r.ring),
        ("pinion_on_rack", k.rack),
        ("pinion_on_rack", k.pinion),
    ]
}

/// The worm the Create dialog makes and the wheel Mate makes for it with the dialog's defaults
/// (relation Worm drive: 40 teeth, the strong wheel) as the design keeps it, and the pair's numbers.
pub(super) struct WormMate {
    pub worm: GearSpec,
    pub wheel: GearSpec,
    pub pair: WormPair,
}

pub(super) fn worm_mate() -> Result<WormMate, String> {
    let worm = read_gear(json!({"type": "worm"}))?;
    let dialog = mate_dialog(json!({"relation": "worm_drive"}))?;
    let Size::Teeth(teeth) = dialog.size else { return Err("the worm drive's dialog sizes by teeth".into()) };
    let wheel = wheel_for(&worm, &dialog.request(&worm, teeth), dialog.wheel_kind.clone()).map_err(why)?;
    // as the design keeps it: its Create parameters, read back (a strong wheel has no root fillet)
    let at = crate::params::read_create(&json!({})).map_err(why)?.placement;
    let wheel = read_gear(crate::params::to_params(&wheel, &at, None))?;
    if wheel.wheel_kind != WheelKind::Strong {
        return Err("the worm drive's dialog makes the strong wheel".into());
    }
    let pair = worm_geometry(&worm, &wheel);
    Ok(WormMate { worm, wheel, pair })
}

// ---------------------------------------------------------------------------------------------
// The pages

/// The meshing pair seen along its axes, `scale` times its size, the picked gear's centre at the
/// origin (unturned: tooth 0 on its x direction, page +x): both outlines and the line of centres
/// (construction). Returns the items and the partner's centre.
fn mesh_picture(pair: &MeshPair, scale: f64) -> (Vec<Item>, P) {
    let a = pair.centre_distance * scale;
    let to = [a * pair.position_angle.cos(), a * pair.position_angle.sin()];
    let items = vec![
        gear(&pair.picked, [0.0, 0.0], scale, -FRAC_PI_2),
        gear(&pair.partner, to, scale, pair.partner_phase - FRAC_PI_2),
        line(vec![[0.0, 0.0], to], true),
    ];
    (items, to)
}

/// Meshing side by side: spur m3 z16 picked, the z24 partner Mate makes at angle 30°, their actual
/// size; the angle from the picked gear's x direction and the centre distance dimensioned.
pub fn meshing() -> Result<Page, String> {
    let pair = mesh_pair()?;
    let (p1, p2) = (cyl_dims(&pair.picked), cyl_dims(&pair.partner));
    let (mut picture, to) = mesh_picture(&pair, 1.0);
    let theta = pair.position_angle.to_degrees();
    // the picked gear's x direction, inside it; the angle from it, its value below it
    picture.push(line(vec![[0.0, 0.0], [p1.root_r - 2.0, 0.0]], true));
    let angle = angle_dimension([0.0, 0.0], 0.0, theta, 16.0, &format!("angle {}°", num(theta)));
    picture.extend(relabelled(angle, [0.0, -3.0], Align::Centre));
    // the centre distance on the free side of the line of centres, its value clear of its line
    let a = pair.centre_distance;
    let out = 4.0 + p2.tip_r;
    let normal = [-pair.position_angle.sin(), pair.position_angle.cos()];
    let mid = [to[0] / 2.0 + normal[0] * (out + 6.0), to[1] / 2.0 + normal[1] * (out + 6.0)];
    // unshifted gears: the module times the half sum of the teeth
    let sum = format!("{} × ({} + {}) / 2", num(pair.picked.module), pair.picked.teeth, pair.partner.teeth);
    let distance = dimension([0.0, 0.0], to, out, &format!("centre distance {sum} = {} mm", num(a)));
    picture.extend(relabelled(distance, mid, Align::Right));
    // which way each turns
    picture.extend(turn_arrow([0.0, 0.0], p1.tip_r + 4.0, 150.0, 190.0));
    picture.extend(turn_arrow(to, p2.tip_r + 4.0, 35.0, -5.0));
    picture.push(label(&format!("picked z{}", pair.picked.teeth), [0.0, -p1.tip_r - 4.0], Align::Centre));
    picture.push(label(&format!("partner z{}", pair.partner.teeth), [to[0], to[1] + p2.tip_r + 4.0 + LABEL_HEIGHT], Align::Centre));
    let right = extent(&picture).max[0] + 12.0;
    picture.extend(caption_block(
        &["Seen along the axes, actual size", "Orange: x and the line of centres", "Arrows: they turn opposite ways"],
        [right, 10.0],
    ));
    Ok(Page {
        picture: centred(picture, PICTURE),
        explanation: vec![
            "For parallel shafts, Mate builds a partner linked to turn the other way.".into(),
            "Size it by teeth or ratio; the field shows the pair and train ratio as you type.".into(),
            "Angle turns it anticlockwise from the picked gear's x axis. It copies module, pressure".into(),
            "angle, addendum, dedendum and backlash: meshing gears share them.".into(),
        ],
        see_also: vec!["teeth", "same_shaft"],
    })
}

/// Same shaft: the default gear (picked) and a gear m1.5 z30 stacked above it with a 2 mm gap,
/// seen from the side twice their size on their shared axis (construction).
pub fn same_shaft() -> Result<Page, String> {
    const SCALE: f64 = 2.5;
    let (below, above) = shaft_gears()?;
    let (t1, t2) = (cyl_dims(&below).tip_r * SCALE, cyl_dims(&above).tip_r * SCALE);
    // Mate's offset for Side above: the picked gear's width, its hub and the gap, so the gap runs
    // from the top of the picked gear's hub to the new gear's lower face
    let hub = crate::mate::hub_height(&below);
    let offset = below.face_width + hub + SHAFT_GAP;
    let (top1, base2) = ((below.face_width + hub) * SCALE, offset * SCALE);
    let top2 = base2 + above.face_width * SCALE;
    let mut picture = side_view(&below, [0.0, 0.0], SCALE);
    let hub_r = below.centre.hub.map_or(0.0, |(d, _)| d / 2.0) * SCALE;
    let face1 = below.face_width * SCALE;
    if hub > 0.0 {
        picture.push(line(vec![[-hub_r, face1], [-hub_r, top1], [hub_r, top1], [hub_r, face1]], false));
        picture.push(label("hub", [hub_r + 3.0, (face1 + top1) / 2.0 + LABEL_HEIGHT / 2.0], Align::Left));
    }
    picture.extend(side_view(&above, [0.0, base2], SCALE));
    picture.push(line(vec![[0.0, -8.0], [0.0, top2 + 8.0]], true));
    picture.push(label("Above: the new gear, m1.5 z30", [-t2 - 5.0, (base2 + top2) / 2.0 + LABEL_HEIGHT / 2.0], Align::Right));
    picture.push(label("Below: the picked gear, m2 z20", [-t2 - 5.0, face1 / 2.0 + LABEL_HEIGHT / 2.0], Align::Right));
    // the gap, from the top of the hub (the picked gear's face without one) to the new gear's face
    let x = t2 + 6.0;
    let from = if hub > 0.0 { hub_r } else { t1 };
    picture.push(line(vec![[from, top1], [x + 1.5, top1]], false));
    picture.push(line(vec![[t2, base2], [x + 1.5, base2]], false));
    let gap = narrow_dimension([x, top1], [x, base2], 6.0, &format!("gap {} mm", num(SHAFT_GAP)));
    picture.extend(relabelled(gap, [x + 3.0, (top1 + base2) / 2.0 + LABEL_HEIGHT / 2.0], Align::Left));
    picture.push(label("Seen from the side, 2.5 times their size; orange: their shared axis", [0.0, -12.0], Align::Centre));
    Ok(Page {
        picture: centred(picture, PICTURE),
        explanation: vec![
            "Stacks a gear on the picked gear's axis, locked to it, so that both turn together.".into(),
            "They do not mesh, so its teeth are free: any wheel type, size or module. Choose it for".into(),
            "a compound train, where one shaft carries two gears. Side puts it above or below".into(),
            "the picked gear; Gap is the space between them, from the hub if there is one.".into(),
        ],
        see_also: vec!["meshing"],
    })
}

/// Crossed helical gears: helical m2 z20 20° right hand and the same partner on a crossed axis,
/// seen along the line of centres twice their size, the partner in front (the picked gear hidden
/// behind it), its axis turned by the shaft angle; the angle between the axes dimensioned.
pub fn crossed() -> Result<Page, String> {
    const SCALE: f64 = 2.0;
    const AXIS: f64 = 44.0;
    let pair = crossed_pair()?;
    let (w1, w2) = (pair.picked.face_width * SCALE, pair.partner.face_width * SCALE);
    let tip2 = cyl_dims(&pair.partner).tip_r * SCALE;
    // Seen from the partner's side along the line of centres n: the picked gear's teeth facing the
    // viewer are those at angle 0 from n (it is unturned, n its x); the partner's front faces the
    // viewer too, turned by its phase, then the whole partner turned about n by the shaft angle.
    let front: Vec<Item> = side_view_at(&pair.partner, [0.0, -w2 / 2.0], SCALE, pair.partner_phase);
    let front: Vec<Item> = front.into_iter().map(|i| turned_about(i, [0.0, 0.0], pair.shaft_angle)).collect();
    let outline: Vec<P> = [[-tip2, -w2 / 2.0], [tip2, -w2 / 2.0], [tip2, w2 / 2.0], [-tip2, w2 / 2.0], [-tip2, -w2 / 2.0]]
        .into_iter()
        .map(|p| {
            let (s, c) = pair.shaft_angle.sin_cos();
            [p[0] * c - p[1] * s, p[0] * s + p[1] * c]
        })
        .collect();
    let mut picture = hidden_behind(side_view_at(&pair.picked, [0.0, -w1 / 2.0], SCALE, 0.0), &outline);
    picture.extend(front);
    // both axes, and the angle between them above the gears
    let up = 90.0;
    let tilted = up + pair.shaft_angle.to_degrees();
    for deg in [up, tilted] {
        let a = deg.to_radians();
        picture.push(line(vec![[-AXIS * a.cos(), -AXIS * a.sin()], [AXIS * a.cos(), AXIS * a.sin()]], true));
    }
    let sigma = pair.shaft_angle.to_degrees().abs();
    let (from, to) = (up.min(tilted), up.max(tilted));
    let angle = angle_dimension([0.0, 0.0], from, to, AXIS - 6.0, &format!("shaft angle {}°", num(sigma)));
    let mid = ((from + to) / 2.0).to_radians();
    picture.extend(relabelled(angle, [(AXIS + 8.0) * mid.cos(), (AXIS + 8.0) * mid.sin() + LABEL_HEIGHT], Align::Centre));
    let tip1 = cyl_dims(&pair.picked).tip_r * SCALE;
    picture.push(label("picked", [-tip1 - 4.0, LABEL_HEIGHT / 2.0], Align::Right));
    let corner = outline[1];
    picture.push(label("partner, in front", [corner[0] + 4.0, corner[1]], Align::Left));
    let low = extent(&picture).min[1];
    picture.push(label("Seen along the line of centres, twice their size; orange: the axes", [0.0, low - 5.0], Align::Centre));
    Ok(Page {
        picture: centred(picture, PICTURE),
        explanation: vec![
            "Helical gears whose axes cross without meeting, to turn a shaft at an angle. Mate's Helix".into(),
            "angle and Hand give the partner's, and with the picked gear's they set the shaft angle:".into(),
            format!(
                "the same hand adds them (right {}° and right {}° make {}°), opposite hands subtract.",
                num(pair.picked.helix_angle_deg),
                num(pair.partner.helix_angle_deg),
                num(sigma)
            ),
            "Point contact, light loads; no profile shift, so each needs enough teeth not to be undercut.".into(),
        ],
        see_also: vec!["helix"],
    })
}

/// Pinion in a ring gear: the m2 z18 pinion and the z48 ring (rim 5) Mate makes around it, their
/// actual size, the centre distance dimensioned below.
pub fn pinion_in_ring() -> Result<Page, String> {
    let pair = ring_mate()?;
    let (ring_spec, pinion) = (&pair.ring, &pair.pinion);
    let outside = ring_outer_radius(ring_spec);
    let at = pair.position_angle;
    let pc = [-pair.centre_distance * at.cos(), -pair.centre_distance * at.sin()];
    let mut picture = ring(ring_spec, [0.0, 0.0], 1.0, pair.ring_phase - FRAC_PI_2);
    picture.push(gear(pinion, pc, 1.0, -FRAC_PI_2));
    // the centre distance below the ring; at angle 4 both extension lines cross the ring's teeth
    // on a flank, not on a tip or a space's middle
    let out = outside + 6.0;
    let below = [at.sin() * (out + 3.5) + pc[0] / 2.0, -at.cos() * (out + 3.5) + pc[1] / 2.0];
    let distance = dimension(pc, [0.0, 0.0], -out, &format!("centre distance {} mm", num(pair.centre_distance)));
    picture.extend(relabelled(distance, below, Align::Centre));
    picture.push(label("pinion", [pc[0], pc[1] + 7.0], Align::Centre));
    picture.push(label("ring", [0.0, cyl_dims(ring_spec).tip_r - 6.0], Align::Centre));
    // the ring's rim (Mate's Rim thickness): from its root circle out, lower right, its label
    // beyond the outer end
    let rim_at = -40.0f64;
    let rim = radial_dimension([0.0, 0.0], cyl_dims(ring_spec).root_r, outside, rim_at, &format!("rim {} mm", num(ring_spec.ring_rim)));
    let end = [outside * rim_at.to_radians().cos() + 1.5, outside * rim_at.to_radians().sin() - LABEL_HEIGHT / 2.0];
    picture.extend(relabelled(rim, [end[0], end[1] + LABEL_HEIGHT / 2.0], Align::Left));
    picture.extend(turn_arrow(pc, 10.0, 200.0, 245.0));
    picture.extend(turn_arrow([0.0, 0.0], 38.0, -25.0, 25.0));
    picture.extend(caption_block(
        &[&format!("Pinion m2 z{} in a z{} ring,", pinion.teeth, ring_spec.teeth), "seen along their axes,", "actual size.", "Arrows: both turn", "the same way."],
        [outside + 12.0, 2.0 * CAPTION_PITCH],
    ));
    let least = smallest_ring(pinion, &GearSpec { teeth: pinion.teeth, ..ring_spec.clone() })
        .ok_or("no ring fits the pinion")?;
    Ok(Page {
        picture: centred(picture, PICTURE),
        explanation: vec![
            "A pinion in a ring turns the same way as the ring: choose it for a compact reduction. They".into(),
            "share module, pressure angle and hand. Too few ring teeth and the tips collide: Mate names".into(),
            format!("the fewest (here z{least}) when it can. That ring only just clears; for printing add teeth"),
            format!("or backlash. A ring pair needs at least {:.3} mm backlash at module 2.", stated_least_ring_backlash(2.0)),
        ],
        see_also: vec!["ring", "backlash"],
    })
}

/// Pinion on a rack: rack m2 z12, 12 mm high, and the z16 pinion Mate makes for it at offset 10,
/// 1.5 times their size; the rack's middle and the pinion's centre marked (construction), the
/// offset dimensioned between them, and the travel of one turn.
pub fn pinion_on_rack() -> Result<Page, String> {
    const SCALE: f64 = 1.5;
    let pair = rack_mate()?;
    let (spec, pinion) = (&pair.rack, &pair.pinion);
    let tip = cyl_dims(pinion).tip_r * SCALE;
    let m = spec.module;
    let back_y = (spec.addendum * m - spec.rack_height) * SCALE;
    let centre = [pair.foot * SCALE, pair.pitch_line_distance * SCALE];
    let middle = rack_length(spec) / 2.0 * SCALE;
    let mut picture = vec![rack(spec, [0.0, 0.0], SCALE), gear(pinion, centre, SCALE, pair.pinion_phase - FRAC_PI_2)];
    // the rack's middle and the pinion's centre, the offset between them above the pinion
    let top = centre[1] + tip + 6.0;
    picture.push(line(vec![[middle, back_y - 4.0], [middle, top + 2.0]], true));
    picture.push(line(vec![centre, [centre[0], top + 2.0]], true));
    picture.push(line(vec![[middle, top], [centre[0], top]], false));
    picture.push(arrowhead([middle, top], [-1.0, 0.0]));
    picture.push(arrowhead([centre[0], top], [1.0, 0.0]));
    picture.push(label(&format!("offset {} mm", num(pair.rack_offset)), [centre[0] + 3.0, top + LABEL_HEIGHT / 2.0], Align::Left));
    picture.push(label("rack's middle", [middle - 3.0, top + LABEL_HEIGHT / 2.0], Align::Right));
    picture.push(label(&format!("pinion z{}", pinion.teeth), [centre[0], centre[1] - 5.0], Align::Centre));
    // one turn of the pinion counter-clockwise moves the rack this far to the right
    picture.extend(turn_arrow(centre, 12.0, 0.0, 60.0));
    let below = back_y - 8.0;
    // a direction, not a length: one turn moves the rack further than it is long
    let (x0, x1) = (middle - 50.0, middle - 35.0);
    picture.push(line(vec![[x0, below], [x1, below]], false));
    picture.push(arrowhead([x1, below], [1.0, 0.0]));
    let travel = format!("one turn moves the rack {} mm", num(pair.travel_per_turn));
    picture.push(label(&travel, [x1 + 3.0, below + LABEL_HEIGHT / 2.0], Align::Left));
    let low = below - 2.0 - LABEL_HEIGHT;
    picture.push(label("Seen across the rack's face width, 1.5 times their size", [middle, low - 5.0], Align::Centre));
    picture.push(label("Orange: the rack's middle and the pinion's centre", [middle, low - 5.0 - CAPTION_PITCH], Align::Centre));
    Ok(Page {
        picture: centred(picture, PICTURE),
        explanation: vec![
            "Turns rotation into straight motion: one turn of the pinion moves the rack by the length".into(),
            "of its pitch circle, and the rack rides on a slider joint. With a rack picked, Offset along".into(),
            "the rack sets the pinion's place from the rack's middle. Choose it for straight travel.".into(),
            "A helical rack and its pinion have opposite hands.".into(),
        ],
        see_also: vec!["rack"],
    })
}

/// What Edit keeps on a gear that meshes (`edit_rules::locked_change`): the dialog's words and the
/// rule's field, every field the rule locks; and what it may change. A test ties both to the rule.
pub(super) const LOCKED: [(&str, &str); 10] = [
    ("type", "type"),
    ("tooth form", "form"),
    ("module", "module"),
    ("pressure angle", "pressure_angle"),
    ("helix angle", "helix_angle"),
    ("hand", "hand"),
    ("addendum", "addendum"),
    ("dedendum", "dedendum"),
    ("backlash", "backlash"),
    ("groove width", "groove_width"),
];
pub(super) const FREE: [&str; 6] = ["face width", "bore", "hub", "body", "root fillet", "tooth chamfer"];
/// What a meshing gear may change with its partners moving to fit (`edit_rules::MOVING_FIELDS`).
pub(super) const MOVING: [(&str, &str); 2] = [("teeth", "teeth"), ("profile shift", "profile_shift")];

/// Editing linked gears: the Meshing pair at 0.8 times its size, linked, with what Edit keeps
/// while they mesh and what it may change if the checks pass.
pub fn editing_linked() -> Result<Page, String> {
    const SCALE: f64 = 0.8;
    let pair = mesh_pair()?;
    let (mut picture, to) = mesh_picture(&pair, SCALE);
    let low = extent(&picture).min[1];
    picture.push(label("Orange: link", [to[0] / 2.0, low - 5.0], Align::Centre));
    let x = extent(&picture).max[0] + 16.0;
    let words: Vec<&str> = LOCKED.iter().map(|(w, _)| *w).collect();
    let locked = [words[..4].join(", ") + ",", words[4..7].join(", ") + ",", words[7..].join(", ")];
    let free = (FREE[..4].join(", ") + ",", FREE[4..].join(", "));
    let moving = MOVING.iter().map(|(w, _)| *w).collect::<Vec<_>>().join(", ");
    picture.extend(caption_block(&["Locked:", &locked[0], &locked[1], &locked[2]], [x, 38.0]));
    picture.extend(caption_block(&["Free, checked:", &free.0, &free.1], [x, 38.0 - 5.0 * CAPTION_PITCH]));
    picture.extend(caption_block(&["Partners move:", &moving], [x, 38.0 - 9.0 * CAPTION_PITCH]));
    Ok(Page {
        picture: centred(picture, PICTURE),
        explanation: vec![
            "Partners move to the new centre distance and turn to mesh, with the gears beyond (not on".into(),
            "crossed axes); herringbone and double helical keep their width; a worm's new diameter or".into(),
            "starts rebuilds its wheel. Each change is checked as by Mate.".into(),
        ],
        see_also: vec!["meshing"],
    })
}

/// The worm drive page's views are drawn this many times their size.
pub(super) const WORM_DRIVE_SCALE: f64 = 1.3;
/// The wheel's rim round the worm is drawn this many times its size.
pub(super) const RIM_SCALE: f64 = 3.0;
/// The motor speed of the worm drive page's example, revolutions a minute.
pub(super) const EXAMPLE_MOTOR_RPM: f64 = 60.0;

/// The longest a strong wheel is said to take, whole minutes: the most teeth at 5 planes.
pub(super) fn strong_wheel_minutes() -> f64 {
    ((STRONG_WHEEL_SECONDS_BASE[1] + STRONG_WHEEL_SECONDS_PER_TOOTH[1] * WORM_WHEEL_TEETH_MAX as f64) / 60.0).round()
}

/// Worm drive: the dialog's worm and the strong wheel Mate makes for it, WORM_DRIVE_SCALE times
/// their size. On the left the wheel's mid-plane (`wheel_mid_plane`, tooth space 0 facing the
/// worm) and the worm cut through its axis, which lies in that plane, at the centre distance:
/// its thread centred in space 0 as the generating thread is (`wheel_sections`). On the right
/// the wheel's rim cut through its axis and the worm's (`blank_profile`): its hollowed tops round
/// the worm, seen end on (its root circle; its tip circle in construction).
pub fn worm_drive() -> Result<Page, String> {
    let s = WORM_DRIVE_SCALE;
    let WormMate { worm, wheel, pair } = worm_mate()?;
    let t = thread(&worm);
    let a = pair.centre_distance;
    let tip = wheel_tip_radius(&wheel, 0.0);
    let scaled = |p: &P| [p[0] * s, p[1] * s];
    let mut picture = vec![line(wheel_mid_plane(&wheel)?.iter().map(scaled).collect(), false)];
    let wheel_bore = bore_cut_diameter(&wheel.centre.bore, wheel.print.bore_oversize) / 2.0;
    if wheel_bore > 0.0 {
        picture.push(circle([0.0, 0.0], wheel_bore * s, false));
    }
    // the worm along +y at x = a, its middle on the wheel's mid-plane, a thread centred on y = 0
    // on the side that faces the wheel; the far side half a lead on
    let half = worm.face_width / 2.0;
    let worm_bore = bore_cut_diameter(&worm.centre.bore, worm.print.bore_oversize) / 2.0;
    for (centre, out) in [(0.0, -1.0), (t.lead / 2.0, 1.0)] {
        let profile = worm_profile(&worm, centre, -half, half);
        let mut points: Vec<P> = vec![[a + out * worm_bore, -half]];
        points.extend(profile.iter().map(|p| [a + out * p[1], p[0]]));
        points.extend([[a + out * worm_bore, half], [a + out * worm_bore, -half]]);
        let points: Vec<P> = points.iter().map(scaled).collect();
        picture.extend(hatch(&points, 2.5));
        picture.push(line(points, false));
    }
    picture.push(line(vec![[a * s, -(half * s + 4.0)], [a * s, half * s + 4.0]], true));
    picture.push(label("worm, axial cut", [(a - t.ra1) * s, half * s + 4.0 + LABEL_HEIGHT + 3.5], Align::Left));
    let distance = dimension([0.0, 0.0], [a * s, 0.0], -(tip * s + 6.0), &format!("centre distance {} mm", num(a)));
    picture.extend(distance);
    picture.push(label(&format!("wheel z{}, mid-plane, {} times", wheel.teeth, num(s)), [-0.62 * tip * s, tip * s - 2.0], Align::Right));
    // the rim cut through the wheel's axis: r across, its lower face at the bottom, RIM_SCALE
    // times its size; the worm end on
    let s = RIM_SCALE;
    let x0 = (a + t.ra1) * WORM_DRIVE_SCALE + 50.0;
    let r_in = (a - t.ra1 - 2.0 * wheel.module).max(wheel_bore);
    let profile = blank_profile(&wheel, r_in);
    let w = wheel.face_width;
    let at = |p: &[f64; 2]| [x0 + (p[0] - r_in) * s, (p[1] - w / 2.0) * s];
    // the section as one polygon (the throat in 12 steps) for its hatching
    let mut rim: Vec<P> = profile.before.iter().map(at).collect();
    picture.push(line(rim.clone(), false));
    if let Some(throat) = &profile.throat {
        let (c, from, to) = (at(&throat.centre), at(&throat.from), at(&throat.to));
        let deg = |p: P| (p[1] - c[1]).atan2(p[0] - c[0]).to_degrees();
        let (lo, hi) = (deg(to), deg(from) + 360.0 * f64::from(deg(from) < deg(to)));
        let radius = (from[0] - c[0]).hypot(from[1] - c[1]);
        picture.push(arc(c, radius, lo, hi, false));
        let after: Vec<P> = profile.after.iter().map(at).collect();
        picture.push(line(after.clone(), false));
        rim.extend((1..12).map(|i| {
            let d = (hi - (hi - lo) * i as f64 / 12.0).to_radians();
            [c[0] + radius * d.cos(), c[1] + radius * d.sin()]
        }));
        rim.extend(after);
    }
    picture.extend(hatch(&rim, 2.5));
    let worm_centre = at(&[a, w / 2.0]);
    picture.push(circle(worm_centre, t.rf1 * s, false));
    picture.push(circle(worm_centre, t.ra1 * s, true));
    let middle = (x0 + worm_centre[0] + t.ra1 * s) / 2.0;
    picture.push(label(&format!("rim cut, worm end on, {} times", num(s)), [middle, -(t.ra1 * s) - 4.0], Align::Centre));
    picture.push(label("orange: worm tips", [middle, -(t.ra1 * s) - 4.0 - CAPTION_PITCH], Align::Centre));
    let seconds = strong_wheel_seconds(&wheel);
    Ok(Page {
        picture: centred(picture, PICTURE),
        explanation: vec![
            format!(
                "Ratio = wheel teeth : starts, here {} : {}: a {} rpm motor gives the wheel {} turns a minute.",
                wheel.teeth,
                t.starts,
                num(EXAMPLE_MOTOR_RPM),
                num(EXAMPLE_MOTOR_RPM / pair.ratio)
            ),
            format!(
                "Strong wheel ({}-start worms): teeth fit the thread across their width; Run: about {} s here,",
                STRONG_WHEEL_STARTS_MAX, seconds
            ),
            format!(
                "up to {} min. Plain wheel: quick, touches only near its middle, more play; previews show it.",
                num(strong_wheel_minutes())
            ),
            format!(
                "Under {}° lead angle (here {}°) it often self-locks: never rely on it for safety.",
                num(SELF_HOLDING_LEAD_ANGLE),
                num(pair.lead_angle.to_degrees())
            ),
        ],
        see_also: vec!["worm", "editing_linked"],
    })
}
