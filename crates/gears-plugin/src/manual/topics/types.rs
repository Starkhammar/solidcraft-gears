//! Gear type topics: each gear seen along its axis on the left and from the side on the right (a
//! rack: across its face width and from its end). The ring gear and the rack are drawn with a
//! pinion placed as Mate places it, so their teeth never collide on the page.

use std::f64::consts::{FRAC_PI_2, TAU};

use gear_math::centre::bore_cut_diameter;
use gear_math::dims::{cyl_dims, ring_outer_radius};
use gear_math::internal::{internal_geometry, internal_phase};
use gear_math::limits::{GROOVE_WIDTH_MIN, HELIX_ANGLE_MAX, RACK_TEETH_MAX, RACK_TEETH_MIN, RING_TEETH_MAX, RING_TEETH_MIN, ROW_WIDTH_MIN};
use gear_math::limits::{THIN_THREAD_TIP, THREAD_SHARE_MAX, THREAD_SHARE_MIN, WORM_DIAMETER_MODULES_MAX, WORM_DIAMETER_MODULES_MIN};
use gear_math::limits::{WORM_STARTS_MAX, WORM_STARTS_MIN, WORM_TURNS_MAX};
use gear_math::worm::thread;
use gear_math::rack::{rack_length, rack_pitch};
use gear_math::rack_pair::{pinion_on_rack_phase, rack_geometry};
use gear_math::spec::{GearSpec, Hand, MAX_TIP_DIAMETER};
use serde_json::json;

use crate::manual::draw::{angle_dimension, arc, centred, circle, dimension, gear, label, rack, radial_dimension, read_gear, relabelled};
use crate::manual::draw::{clip_along, hatch, ring, side_view, teeth_row, worm_profile};
use crate::manual::page::{item_extent, num, Align, Item, Page, P, LABEL_HEIGHT, PICTURE};

/// The wheels are drawn this many times their size.
const SCALE: f64 = 2.2;
/// Between a gear seen along its axis and the same gear seen from the side, mm.
const GAP: f64 = 45.0;
/// Below a view to its caption's top, and from one caption line to the next, mm.
const CAPTION: f64 = 4.0;
const CAPTION_PITCH: f64 = 7.0;

fn line(points: Vec<P>, construction: bool) -> Item {
    Item::Line { points, construction }
}

/// A length along a side view's right edge, from a up to b: the dimension 6 mm out, its value
/// beside it, clear of its arrows.
fn beside(a: P, b: P, text: &str) -> Vec<Item> {
    let at = [a[0] + 6.0 + 3.0, (a[1] + b[1]) / 2.0 + LABEL_HEIGHT / 2.0];
    relabelled(dimension(a, b, -6.0, text), at, Align::Left)
}

fn spur_gear() -> Result<GearSpec, String> {
    read_gear(json!({}))
}

fn helical_gear() -> Result<GearSpec, String> {
    read_gear(json!({"type": "helical", "module": 2, "teeth": 20, "helix_angle": 20, "hand": "right", "face_width": 15}))
}

fn herringbone_gear() -> Result<GearSpec, String> {
    read_gear(json!({"type": "herringbone", "module": 2, "teeth": 20, "helix_angle": 25, "face_width": 20}))
}

fn double_helical_gear() -> Result<GearSpec, String> {
    read_gear(json!({"type": "double_helical", "module": 2, "teeth": 20, "helix_angle": 25, "face_width": 24, "groove_width": 4}))
}

/// A ring gear and its pinion as Mate places them with the pinion picked (the ring's centre at
/// `position_angle` from the pinion's, the pinion unturned): `internal_geometry`'s centre
/// distance, the ring's face turned by `internal_phase`.
pub(super) struct RingPair {
    pub ring: GearSpec,
    pub pinion: GearSpec,
    pub centre_distance: f64,
    pub position_angle: f64,
    pub ring_phase: f64,
}

pub(super) fn ring_pair() -> Result<RingPair, String> {
    let ring = read_gear(json!({"type": "ring", "module": 2, "teeth": 48, "ring_rim": 5}))?;
    let pinion = read_gear(json!({"module": 2, "teeth": 18}))?;
    let centre_distance = internal_geometry(&pinion, &ring).centre_distance;
    let position_angle = FRAC_PI_2;
    let ring_phase = internal_phase(&pinion, &ring, 0.0, position_angle);
    Ok(RingPair { ring, pinion, centre_distance, position_angle, ring_phase })
}

/// A rack and a pinion above its middle as Mate places them with the rack picked (rack_offset 0):
/// the pinion's centre `pitch_line_distance` above the reference line at `foot` along the rack,
/// its face turned by `pinion_on_rack_phase` (the rack lies along +x, so the rack is at -90° from
/// the pinion).
pub(super) struct RackPair {
    pub rack: GearSpec,
    pub pinion: GearSpec,
    pub pitch_line_distance: f64,
    pub foot: f64,
    pub pinion_phase: f64,
}

pub(super) fn rack_pair() -> Result<RackPair, String> {
    let rack = read_gear(json!({"type": "rack", "module": 2, "teeth": 12, "rack_height": 12}))?;
    let pinion = read_gear(json!({"module": 2, "teeth": 16}))?;
    let pitch_line_distance = rack_geometry(&pinion, &rack).pitch_line_distance;
    let foot = rack_length(&rack) / 2.0;
    let pinion_phase = pinion_on_rack_phase(&rack, &pinion, foot, -FRAC_PI_2);
    Ok(RackPair { rack, pinion, pitch_line_distance, foot, pinion_phase })
}

/// Every gear the gear type pages draw, by topic (a test checks them against the rules).
#[cfg(test)]
pub(super) fn drawn_gears() -> Vec<(&'static str, GearSpec)> {
    let ring = ring_pair().unwrap();
    let rack = rack_pair().unwrap();
    vec![
        ("spur", spur_gear().unwrap()),
        ("helical", helical_gear().unwrap()),
        ("herringbone", herringbone_gear().unwrap()),
        ("double_helical", double_helical_gear().unwrap()),
        ("ring", ring.ring),
        ("ring", ring.pinion),
        ("rack", rack.rack),
        ("rack", rack.pinion),
        ("worm", worm_gear().unwrap()),
    ]
}

/// A wheel seen along its axis at the origin and from the side to its right, both SCALE times
/// its size and sharing a middle height, each captioned below; the side view's second caption
/// line is `name`. Returns the items, the side view's centre x, its lower and upper face and its
/// half width.
fn wheel_views(spec: &GearSpec, first: &str, name: &str) -> (Vec<Item>, f64, f64, f64, f64) {
    let tip = cyl_dims(spec).tip_r * SCALE;
    let height = spec.face_width * SCALE;
    let (side_x, base) = (2.0 * tip + GAP, -height / 2.0);
    let mut items = vec![gear(spec, [0.0, 0.0], SCALE, 0.0), label("Seen along the axis", [0.0, -tip - CAPTION], Align::Centre)];
    items.extend(side_view(spec, [side_x, base], SCALE));
    items.push(label(first, [side_x, base - CAPTION], Align::Centre));
    items.push(label(name, [side_x, base - CAPTION - CAPTION_PITCH], Align::Centre));
    (items, side_x, base, base + height, tip)
}

/// Spur gear: the default gear, its face width dimensioned beside the side view.
pub fn spur() -> Result<Page, String> {
    let spec = spur_gear()?;
    let (mut picture, x, base, top, tip) = wheel_views(&spec, "Seen from the side", "Spur m2 z20, 2.2 times its size");
    let edge = x + tip;
    picture.extend(beside([edge, base], [edge, top], &format!("face width {} mm", num(spec.face_width))));
    Ok(Page {
        picture: centred(picture, PICTURE),
        explanation: vec![
            "Its teeth run parallel to the axis: the simplest gear, and the quickest to build.".into(),
            "It meshes with a spur gear of the same module and pressure angle on a parallel shaft.".into(),
            "Its teeth push only across the shaft, nothing along it.".into(),
        ],
        see_also: vec!["helical", "module"],
    })
}

/// Helical gear: m2 z20, 20° right hand, 15 mm wide; the helix angle dimensioned at the upper
/// face between the axis (a construction line) and the trace of tooth 0, which faces the viewer
/// there (`side_view`), carried on past the face.
pub fn helical() -> Result<Page, String> {
    const ARC: f64 = 26.0;
    let spec = helical_gear()?;
    let beta = spec.helix_angle_deg;
    let hand = if spec.hand == Hand::Right { "right" } else { "left" };
    let name = format!("Helical m2 z20, {hand} hand, 2.2 times its size");
    let (mut picture, x, base, top, _) = wheel_views(&spec, "Seen from the side; orange: its axis", &name);
    // the axis, stopping short of the caption below
    picture.push(line(vec![[x, base - 2.0], [x, top + ARC + 6.0]], true));
    // the trace leaves the upper face at beta from the axis, towards its hand
    let towards = if spec.hand == Hand::Right { -beta } else { beta };
    let dir = (90.0 + towards).to_radians();
    let reach = ARC + 6.0;
    picture.push(line(vec![[x, top], [x + reach * dir.cos(), top + reach * dir.sin()]], false));
    let (from, to) = if spec.hand == Hand::Right { (90.0 - beta, 90.0) } else { (90.0, 90.0 + beta) };
    let end = [x + ARC * dir.cos(), top + ARC * dir.sin()];
    let (dx, how) = if spec.hand == Hand::Right { (4.0, Align::Left) } else { (-4.0, Align::Right) };
    let angle = angle_dimension([x, top], from, to, ARC, &format!("helix angle {}°", num(beta)));
    picture.extend(relabelled(angle, [end[0] + dx, end[1] + LABEL_HEIGHT / 2.0], how));
    Ok(Page {
        picture: centred(picture, PICTURE),
        explanation: vec![
            "Its teeth slant round the gear at the helix angle, so more teeth touch at once:".into(),
            "it runs quieter and smoother than a spur gear, but pushes along its shaft.".into(),
            "A partner on a parallel shaft has the same angle and the opposite hand.".into(),
            format!("The helix angle is 0 to {}°.", num(HELIX_ANGLE_MAX)),
        ],
        see_also: vec!["helix", "herringbone"],
    })
}

/// Herringbone gear: m2 z20, 25°, 20 mm wide; each half's width dimensioned beside the side view.
pub fn herringbone() -> Result<Page, String> {
    let spec = herringbone_gear()?;
    let (mut picture, x, base, top, tip) = wheel_views(&spec, "Seen from the side", "Herringbone m2 z20, 2.2 times its size");
    let (edge, middle) = (x + tip, base + cyl_dims(&spec).row_width * SCALE);
    let half = format!("half {} mm", num(cyl_dims(&spec).row_width));
    picture.extend(beside([edge, base], [edge, middle], &half));
    picture.extend(beside([edge, middle], [edge, top], &half));
    Ok(Page {
        picture: centred(picture, PICTURE),
        explanation: vec![
            "Two helical halves of opposite hand meet in the middle, so their pushes along the shaft".into(),
            "cancel: the lower half has the chosen hand (right here), the upper the other. Choose it".into(),
            "for heavy loads without end thrust. The preview shows the halves; the final build joins".into(),
            "them, which takes longer: about 23 s for this gear, and as long at the dialog's 10 mm.".into(),
        ],
        see_also: vec!["double_helical"],
    })
}

/// Double helical gear: m2 z20, 25°, 24 mm wide with a 4 mm groove, dimensioned beside the side view.
pub fn double_helical() -> Result<Page, String> {
    let spec = double_helical_gear()?;
    let (mut picture, x, base, _, tip) = wheel_views(&spec, "Seen from the side", "Double helical m2 z20, 2.2 times its size");
    let row = cyl_dims(&spec).row_width;
    let (edge, lo, hi) = (x + tip, base + row * SCALE, base + (row + spec.groove_width) * SCALE);
    picture.extend(beside([edge, lo], [edge, hi], &format!("groove {} mm", num(spec.groove_width))));
    Ok(Page {
        picture: centred(picture, PICTURE),
        explanation: vec![
            "Like a herringbone gear, with a groove between its two rows of opposite hand.".into(),
            "The groove gives the plastic room where the rows meet.".into(),
            format!(
                "Each row is at least {} mm wide and the groove at least {} mm.",
                num(ROW_WIDTH_MIN),
                num(GROOVE_WIDTH_MIN)
            ),
        ],
        see_also: vec!["groove_width"],
    })
}

/// Ring gear: m2 z48, rim 5, its actual size, with a pinion z18 inside where Mate puts it. The
/// rim is ringed at the tooth space nearest the right and dimensioned in an inset beside it, the
/// outside diameter on the side view above the inset.
pub fn ring_gear() -> Result<Page, String> {
    const INSET: f64 = 2.5;
    const RIM_MARK: f64 = 9.0;
    let pair = ring_pair()?;
    let (spec, pinion) = (&pair.ring, &pair.pinion);
    let (root, outside) = (cyl_dims(spec).root_r, ring_outer_radius(spec));
    let centre = [0.0, 0.0];
    let at = pair.position_angle;
    let pinion_centre = [-pair.centre_distance * at.cos(), -pair.centre_distance * at.sin()];
    let mut picture = ring(spec, centre, 1.0, pair.ring_phase - FRAC_PI_2);
    picture.push(gear(pinion, pinion_centre, 1.0, -FRAC_PI_2));
    picture.push(label(&format!("Pinion z{}", pinion.teeth), [pinion_centre[0], pinion_centre[1] + LABEL_HEIGHT / 2.0], Align::Centre));
    picture.push(label(&format!("Ring m2 z{} seen along its axis", spec.teeth), [0.0, -outside - CAPTION], Align::Centre));
    // to the right, the rim at the tooth space nearest the right (space k at the ring's phase + k
    // pitches), ringed on the ring and drawn INSET times its size: three spaces and the rim arc
    let x = 2.0 * outside + GAP;
    let tip = cyl_dims(spec).tip_r;
    let pitch = TAU / spec.teeth as f64;
    let space = pair.ring_phase - (pair.ring_phase / pitch).round() * pitch;
    let middle = (tip + outside) / 2.0;
    let mark = [middle * space.cos(), middle * space.sin()];
    picture.push(circle(mark, RIM_MARK, false));
    let ci = [x - middle * INSET, mark[1]];
    let row = teeth_row(spec, ci, INSET, -FRAC_PI_2, -1, 1);
    let Item::Line { points, .. } = &row else { return Err("a row of teeth is one line".into()) };
    let angle = |p: &P| (p[1] - ci[1]).atan2(p[0] - ci[0]).to_degrees();
    let (from, to) = (angle(&points[points.len() - 1]), angle(&points[0]));
    let rim_arc = arc(ci, outside * INSET, from.min(to), from.max(to), false);
    let inset = item_extent(&row).union(&item_extent(&rim_arc));
    picture.push(line(vec![[mark[0] + RIM_MARK, mark[1]], [inset.min[0] - 2.0, mark[1]]], false));
    picture.push(row);
    picture.push(rim_arc);
    let rim = radial_dimension(ci, root * INSET, outside * INSET, 0.0, &format!("rim {} mm", num(spec.ring_rim)));
    picture.extend(relabelled(rim, [ci[0] + outside * INSET + 1.5, mark[1] + LABEL_HEIGHT / 2.0], Align::Left));
    picture.push(label(&format!("The ringed rim, {} times its size", num(INSET)), [x, inset.min[1] - CAPTION], Align::Centre));
    // below it, from the side: the rim's outside, the teeth hidden inside it, its diameter below
    let top = inset.min[1] - 3.0 * CAPTION - LABEL_HEIGHT;
    let (x0, x1, base) = (x - outside, x + outside, top - spec.face_width);
    picture.push(line(vec![[x0, base], [x1, base], [x1, top], [x0, top], [x0, base]], false));
    let diameter = dimension([x0, base], [x1, base], -6.0, &format!("outside diameter {} mm", num(2.0 * outside)));
    picture.extend(relabelled(diameter, [x, base - 6.0 - 3.5], Align::Centre));
    picture.push(label("Seen from the side; its teeth are inside", [x, base - 6.0 - 3.5 - LABEL_HEIGHT - CAPTION], Align::Centre));
    Ok(Page {
        picture: centred(picture, PICTURE),
        explanation: vec![
            "Teeth on the inside of a rim; a pinion inside turns the same way as the ring. Choose it".into(),
            "for a compact reduction, or for a planetary set: planets that circle a sun gear inside the".into(),
            format!("ring. A ring gear has {} to {} teeth, and no bore, hub or spokes. Tooth form: straight,", RING_TEETH_MIN, RING_TEETH_MAX),
            "helical or herringbone (a rack's: straight or helical).".into(),
        ],
        see_also: vec!["ring_rim", "pinion_in_ring"],
    })
}

/// Rack: m2 z12, 12 mm high, 1.5 times its size, seen across its face width with a pinion z16
/// above its middle where Mate puts it, and seen from its right end (the pinion above it, its
/// lower part hidden behind the rack's teeth); one pitch dimensioned left of the pinion.
pub fn rack_gear() -> Result<Page, String> {
    const RACK_SCALE: f64 = 1.5;
    let pair = rack_pair()?;
    let (spec, pinion) = (&pair.rack, &pair.pinion);
    let (d, dp) = (cyl_dims(spec), cyl_dims(pinion));
    let m = spec.module;
    let (tip_y, root_y, back_y) =
        (spec.addendum * m * RACK_SCALE, -spec.dedendum * m * RACK_SCALE, (spec.addendum * m - spec.rack_height) * RACK_SCALE);
    let length = rack_length(spec) * RACK_SCALE;
    let centre = [pair.foot * RACK_SCALE, pair.pitch_line_distance * RACK_SCALE];
    let mut picture = vec![rack(spec, [0.0, 0.0], RACK_SCALE), gear(pinion, centre, RACK_SCALE, pair.pinion_phase - FRAC_PI_2)];
    picture.push(label(&format!("Pinion z{}", pinion.teeth), [centre[0], centre[1] + LABEL_HEIGHT / 2.0], Align::Centre));
    // one pitch: from the first tooth's left tip corner to the second's, clear of the pinion
    let half_tip = d.tooth_thickness_t / 2.0 - spec.addendum * m * d.alpha_t.tan();
    let corner = |k: f64| [((k + 0.5) * rack_pitch(spec) - half_tip) * RACK_SCALE, tip_y];
    let one = dimension(corner(0.0), corner(1.0), 6.0, &format!("pitch {} mm", num(rack_pitch(spec))));
    // the value above the extension lines' ends
    picture.extend(relabelled(one, [(corner(0.0)[0] + corner(1.0)[0]) / 2.0, tip_y + 10.0 + LABEL_HEIGHT], Align::Centre));
    // both views' captions in one row, below the end view's width
    let captions = back_y - 6.0 - 3.5 - LABEL_HEIGHT - CAPTION;
    picture.push(label("Seen across its face width", [length / 2.0, captions], Align::Centre));
    picture.push(label(&format!("Rack m2 z{}, 1.5 times its size", spec.teeth), [length / 2.0, captions - CAPTION_PITCH], Align::Centre));
    // from its right end: the rack's end (its face at a space's middle, so up to the roots) and
    // the teeth behind it up to the tips; the pinion above the tips, the teeth facing the viewer
    let width = spec.face_width * RACK_SCALE;
    let x = length + GAP;
    let (x0, x1) = (x - width / 2.0, x + width / 2.0);
    picture.push(line(vec![[x0, back_y], [x1, back_y], [x1, tip_y], [x0, tip_y], [x0, back_y]], false));
    picture.push(line(vec![[x0, root_y], [x1, root_y]], false));
    let pinion_top = centre[1] + dp.tip_r * RACK_SCALE;
    picture.push(line(vec![[x0, tip_y], [x0, pinion_top], [x1, pinion_top], [x1, tip_y]], false));
    // what each band is, beside it
    for (name, lo, hi) in [("pinion", tip_y, pinion_top), ("rack's teeth", root_y, tip_y), ("rack's back", back_y, root_y)] {
        picture.push(label(name, [x1 + 3.0, (lo + hi) / 2.0 + LABEL_HEIGHT / 2.0], Align::Left));
    }
    let width = dimension([x0, back_y], [x1, back_y], -6.0, &format!("face width {} mm", num(spec.face_width)));
    picture.extend(relabelled(width, [x, back_y - 6.0 - 3.5], Align::Centre));
    picture.push(label("Seen from its end", [x, captions], Align::Centre));
    Ok(Page {
        picture: centred(picture, PICTURE),
        explanation: vec![
            "A gear of infinite size: a straight bar of teeth that turns rotation into straight motion.".into(),
            "Choose it for straight travel. It rides on a slider joint; its teeth are straight or helical.".into(),
            format!(
                "A rack has {} to {} teeth and is at most {} mm long.",
                RACK_TEETH_MIN,
                RACK_TEETH_MAX,
                num(MAX_TIP_DIAMETER)
            ),
        ],
        see_also: vec!["rack_size", "pinion_on_rack"],
    })
}

/// The worm as the Create dialog makes it with type Worm: the turntable's, m2, 1 start, pitch
/// diameter 20, 40 long, 25°, thread share 0.45.
pub(super) fn worm_gear() -> Result<GearSpec, String> {
    read_gear(json!({"type": "worm"}))
}

/// The Worm page's section is drawn this many times its size, its side view `WORM_SIDE_SCALE`.
pub(super) const WORM_SECTION_SCALE: f64 = 6.5;
pub(super) const WORM_SIDE_SCALE: f64 = 2.5;
/// The nozzle the thin tip warning is judged against: `THIN_THREAD_TIP` is two passes of it, mm.
pub(super) const NOZZLE: f64 = THIN_THREAD_TIP / 2.0;

/// Worm: the dialog's worm, on the left cut through its axis over three leads (its upper half,
/// from the bore up: `worm_profile` from `thread_section`), hatched, the tip land dimensioned on
/// the third thread and the pitch line drawn; on the right seen from the side, its outline the axial
/// section above and below the axis (half a lead apart), the thread at the pitch diameter on its
/// front, the lead between two turns of one thread below it and the lead angle at the middle.
pub fn worm() -> Result<Page, String> {
    let spec = worm_gear()?;
    let t = thread(&spec);
    let (s, k) = (WORM_SECTION_SCALE, WORM_SIDE_SCALE);
    let pitch = std::f64::consts::PI * t.m_x;
    let bore = bore_cut_diameter(&spec.centre.bore, spec.print.bore_oversize) / 2.0;
    // the section: three leads, the first thread half a pitch in
    let span = 3.0 * t.lead;
    let mut outline = vec![[0.0, bore * s]];
    outline.extend(worm_profile(&spec, pitch / 2.0, 0.0, span).iter().map(|p| [p[0] * s, p[1] * s]));
    outline.extend([[span * s, bore * s], [0.0, bore * s]]);
    let mut picture = hatch(&outline, 5.0);
    picture.push(line(outline, false));
    picture.push(line(vec![[-4.0, t.r1 * s], [span * s + 4.0, t.r1 * s]], true));
    picture.push(label(&format!("pitch diameter {} mm", num(2.0 * t.r1)), [-6.0, t.r1 * s + LABEL_HEIGHT / 2.0], Align::Right));
    let third = pitch / 2.0 + 2.0 * pitch;
    let corner = |side: f64| [(third + side * t.tip_land / 2.0) * s, t.ra1 * s];
    let tip = dimension(corner(-1.0), corner(1.0), 6.0, &format!("tip {} mm", num(t.tip_land)));
    picture.extend(relabelled(tip, [corner(1.0)[0] + 4.0, t.ra1 * s + 6.0 + LABEL_HEIGHT / 2.0], Align::Left));
    picture.push(label(&format!("Section, {} times", num(s)), [span * s / 2.0, bore * s - CAPTION], Align::Centre));
    // seen from the side: the axis at y0, the worm from x0; a thread at the front centred at
    // axial u sits at u - hand lead / 4 on top and u + hand lead / 4 below
    let length = spec.face_width;
    let (x0, y0) = (span * s + GAP, t.ra1 * s / 2.0);
    let middle = length / 2.0;
    let quarter = t.hand * t.lead / 4.0;
    let top = worm_profile(&spec, middle - quarter, 0.0, length);
    let below = worm_profile(&spec, middle + quarter, 0.0, length);
    let mut side: Vec<P> = top.iter().map(|p| [x0 + p[0] * k, y0 + p[1] * k]).collect();
    side.extend(below.iter().rev().map(|p| [x0 + p[0] * k, y0 - p[1] * k]));
    side.push(side[0]);
    picture.push(line(side, false));
    picture.push(line(vec![[x0 - 4.0, y0], [x0 + length * k + 4.0, y0]], true));
    // the thread at the pitch diameter on the front, from the top (phi = -90°) to the bottom
    let trace = |u: f64| -> Vec<P> {
        let mut points: Vec<P> = (0..=16)
            .map(|i| {
                let phi = -FRAC_PI_2 + std::f64::consts::PI * i as f64 / 16.0;
                [u + t.hand * t.lead / TAU * phi, -t.r1 * phi.sin()]
            })
            .collect();
        if t.hand < 0.0 {
            points.reverse();
        }
        clip_along(&points, 0, 0.0, length).into_iter().map(|p| [x0 + p[0] * k, y0 + p[1] * k]).collect()
    };
    let turns = (length / pitch).ceil() as i64 + 1;
    for n in -turns..=turns {
        let points = trace(middle + n as f64 * pitch);
        if points.len() > 1 {
            picture.push(line(points, false));
        }
    }
    // the lead: from one turn of the middle thread to its next, where they leave the bottom
    let low = y0 - t.r1 * k;
    let foot = |u: f64| [x0 + (u + quarter) * k, low];
    let drop = (t.ra1 - t.r1) * k + 6.0;
    let lead = dimension(foot(middle), foot(middle + t.lead), -drop, &format!("lead {} mm", num(t.lead)));
    picture.extend(relabelled(lead, [foot(middle + t.lead)[0] + 4.0, low - drop + LABEL_HEIGHT / 2.0], Align::Left));
    // the lead angle at the middle: between the square to the axis and the thread
    let vertex = [x0 + middle * k, y0];
    let gamma = t.lead_angle.to_degrees();
    let reach = t.ra1 * k + 22.0;
    let up = 90.0 + t.hand * gamma;
    // both drawn from above the worm, towards the vertex
    let from_top = t.ra1 * k + 2.0;
    let ray = |deg: f64, r: f64| [vertex[0] + r * deg.to_radians().cos(), vertex[1] + r * deg.to_radians().sin()];
    picture.push(line(vec![ray(90.0, from_top), ray(90.0, reach)], true));
    picture.push(line(vec![ray(up, from_top), ray(up, reach)], false));
    let (from, to) = if t.hand > 0.0 { (90.0, up) } else { (up, 90.0) };
    let angle = angle_dimension(vertex, from, to, reach - 5.0, &format!("lead angle {}°", num(gamma)));
    picture.extend(relabelled(angle, [vertex[0] + 3.0, vertex[1] + reach - 3.0], Align::Left));
    let bottom = extent_of(&picture).min[1];
    picture.push(label(&format!("Side view, {} times", num(k)), [x0 + middle * k, bottom - CAPTION - 2.0], Align::Centre));
    Ok(Page {
        picture: centred(picture, PICTURE),
        explanation: vec![
            format!(
                "A screw of {} to {} threads (starts); a turn moves a thread one lead: starts × thread spacing.",
                WORM_STARTS_MIN, WORM_STARTS_MAX
            ),
            format!(
                "More starts, or a smaller pitch diameter ({} to {} modules), make the lead angle steeper.",
                num(WORM_DIAMETER_MODULES_MIN),
                num(WORM_DIAMETER_MODULES_MAX)
            ),
            format!(
                "Thread share ({} to {}): how thick the thread is. Hand: as a screw's. Up to {} leads long.",
                num(THREAD_SHARE_MIN),
                num(THREAD_SHARE_MAX),
                num(WORM_TURNS_MAX)
            ),
            format!(
                "For a {} mm nozzle keep the tip {} mm or more (two passes): the m2 worm here gives {} mm.",
                num(NOZZLE),
                num(THIN_THREAD_TIP),
                num(t.tip_land)
            ),
        ],
        see_also: vec!["worm_drive", "helix"],
    })
}

/// The rectangle the items take.
fn extent_of(items: &[Item]) -> crate::manual::page::Rect {
    items.iter().map(item_extent).reduce(|a, b| a.union(&b)).unwrap_or(crate::manual::page::Rect { min: [0.0; 2], max: [0.0; 2] })
}
