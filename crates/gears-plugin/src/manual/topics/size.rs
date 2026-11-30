//! Size and shape topics. A gear's width, helix, groove and position are seen from the side
//! (`draw::side_view`): each page says which view it shows.

use gear_math::dims::{cyl_dims, ring_outer_radius};
use gear_math::limits::{FACE_WIDTH_MAX, GROOVE_WIDTH_MIN, HELIX_ANGLE_MAX, ROW_WIDTH_MIN, THIN_FACE};
use gear_math::limits::{RACK_OVER_TEETH, RACK_TEETH_MAX, RACK_TEETH_MIN};
use gear_math::rack::{rack_length, rack_pitch};
use gear_math::spec::{GearSpec, Hand, MAX_TIP_DIAMETER, MAX_TWIST_TURNS};
use serde_json::json;

use crate::manual::draw::{all_read, angle_dimension, arrowhead, dialog, dialog_default, dimension, gap_dimension, gear, label, leader};
use crate::manual::draw::{arc, moved, relabelled, teeth_row};
use crate::manual::draw::{radial_dimension, rack, ring, side_view, ARROW_LENGTH};
use crate::manual::page::{item_extent, num, Align, Item, Page, P, LABEL_HEIGHT};

fn line(points: Vec<P>, construction: bool) -> Item {
    Item::Line { points, construction }
}

fn face_width_gears() -> Result<[GearSpec; 3], String> {
    let base = dialog_default()?;
    Ok([5.0, 10.0, 20.0].map(|face_width| GearSpec { face_width, ..base.clone() }))
}

fn helix_gears() -> Result<[GearSpec; 3], String> {
    all_read([(20, "right"), (20, "left"), (40, "right")].map(|(helix, hand)| {
        dialog(json!({"type": "helical", "module": 3, "teeth": 20, "face_width": 30, "helix_angle": helix, "hand": hand}))
    }))
}

fn groove_width_gears() -> Result<[GearSpec; 2], String> {
    all_read([3, 10].map(|groove| dialog(json!({"type": "double_helical", "module": 3, "teeth": 20, "face_width": 24, "groove_width": groove}))))
}

/// The least rim (one module) and a thicker one.
fn ring_rim_gears() -> Result<[GearSpec; 2], String> {
    all_read([2, 8].map(|rim| dialog(json!({"type": "ring", "module": 2, "teeth": 40, "ring_rim": rim}))))
}

fn rack_size_gear() -> Result<GearSpec, String> {
    dialog(json!({"type": "rack", "module": 3, "teeth": 8, "rack_height": 18}))
}

/// Every gear the size and shape pages draw, by topic (a test checks them against the rules).
#[cfg(test)]
pub(super) fn drawn_gears() -> Vec<(&'static str, GearSpec)> {
    let mut all = Vec::new();
    let mut add = |id: &'static str, specs: &[GearSpec]| all.extend(specs.iter().map(|s| (id, s.clone())));
    add("face_width", &face_width_gears().unwrap());
    add("helix", &helix_gears().unwrap());
    add("groove_width", &groove_width_gears().unwrap());
    add("ring_rim", &ring_rim_gears().unwrap());
    add("rack_size", &[rack_size_gear().unwrap()]);
    add("position", &[dialog_default().unwrap()]);
    all
}

/// Face width: the default gear seen from the side twice its size, 5, 10 and 20 mm wide, each
/// width dimensioned at its right, its value above the dimension's upper end.
pub fn face_width() -> Result<Page, String> {
    const SCALE: f64 = 2.0;
    const BASE: f64 = -2.0;
    let mut views = Vec::new();
    for (spec, x) in face_width_gears()?.into_iter().zip([-110.0, 0.0, 110.0]) {
        let tip = cyl_dims(&spec).tip_r * SCALE;
        let top = BASE + spec.face_width * SCALE;
        views.extend(side_view(&spec, [x, BASE], SCALE));
        let width = dimension([x + tip, BASE], [x + tip, top], -5.0, &format!("{} mm", num(spec.face_width)));
        views.extend(relabelled(width, [x + tip + 5.0, top + 3.5 + LABEL_HEIGHT], Align::Centre));
    }
    // the views with their dimensions centred on the page (each dimension stands on its view's right)
    let (lo, hi) = views.iter().map(item_extent).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), r| (lo.min(r.min[0]), hi.max(r.max[0])));
    let mut picture: Vec<Item> = views.into_iter().map(|i| moved(i, [-(lo + hi) / 2.0, 0.0])).collect();
    picture.push(label("Spur m2 z20 seen from the side, its axis upright, twice its size", [0.0, BASE - 7.0], Align::Centre));
    picture.push(label("The lines on it: teeth", [0.0, BASE - 14.0], Align::Centre));
    Ok(Page {
        picture,
        explanation: vec![
            "How thick the gear is along its axis. Wider teeth carry more load and wear more slowly.".into(),
            format!("Gears that mesh usually have the same face width. The default is {} mm.", num(dialog_default()?.face_width)),
            format!(
                "At most {} mm; across it a helical gear's teeth may turn at most {} times.",
                num(FACE_WIDTH_MAX),
                num(MAX_TWIST_TURNS)
            ),
            format!("A width under {} mm is warned of: it is thinner than a print line.", num(THIN_FACE)),
        ],
        see_also: vec!["helix", "tooth_chamfer"],
    })
}

/// Helix angle and hand: helical m3 z20, 30 mm wide, seen from the side 1.25 times its size, with
/// 20° right, 20° left and 40° right. Each angle is dimensioned at the upper face between the axis
/// (a construction line) and the trace of tooth 0, which faces the viewer there, carried on past
/// the face.
pub fn helix() -> Result<Page, String> {
    const SCALE: f64 = 1.25;
    const BASE: f64 = -6.0;
    const ARC: f64 = 20.0;
    let mut picture = Vec::new();
    for (k, (spec, x)) in helix_gears()?.into_iter().zip([-118.0, -8.0, 112.0]).enumerate() {
        let beta = spec.helix_angle_deg;
        let top = BASE + spec.face_width * SCALE;
        picture.extend(side_view(&spec, [x, BASE], SCALE));
        picture.push(line(vec![[x, BASE - 7.0], [x, top + ARC + 6.0]], true));
        // the trace leaves the upper face at beta from the axis, towards its hand
        let towards = if spec.hand == Hand::Right { -beta } else { beta };
        let dir = (90.0 + towards).to_radians();
        let reach = ARC + 6.0;
        picture.push(line(vec![[x, top], [x + reach * dir.cos(), top + reach * dir.sin()]], false));
        let (from, to) = if spec.hand == Hand::Right { (90.0 - beta, 90.0) } else { (90.0, 90.0 + beta) };
        // the value beside the arc's end on the trace, outside the angle, clear of both lines
        let end = [x + ARC * dir.cos(), top + ARC * dir.sin()];
        let (dx, how) = if spec.hand == Hand::Right { (4.0, Align::Left) } else { (-4.0, Align::Right) };
        let angle = angle_dimension([x, top], from, to, ARC, &format!("{}°", num(beta)));
        picture.extend(relabelled(angle, [end[0] + dx, end[1] + LABEL_HEIGHT / 2.0], how));
        let hand = if spec.hand == Hand::Right { "Right hand" } else { "Left hand" };
        picture.push(label(hand, [x, top + ARC + 16.0], Align::Centre));
        if k == 0 {
            picture.push(label("Axis", [x, BASE - 8.5], Align::Centre));
        }
    }
    picture.push(label(
        "Helical m3 z20 seen from the side; each line is a tooth",
        [0.0, BASE - 18.0],
        Align::Centre,
    ));
    Ok(Page {
        picture,
        explanation: vec![
            "How far the teeth slant from the axis. A right hand rises to the right, like a screw thread.".into(),
            "Meshing on parallel shafts needs the same angle: two helical gears take opposite hands,".into(),
            "a ring gear and its pinion the same hand, a helical rack and its pinion opposite hands.".into(),
            format!(
                "A larger angle runs smoother but pushes harder along the shaft. 0 to {}°, default {}°.",
                num(HELIX_ANGLE_MAX),
                num(dialog(json!({"type": "helical"}))?.helix_angle_deg)
            ),
        ],
        see_also: vec!["helical", "crossed"],
    })
}

/// Groove width: double helical m3 z20, 24 mm wide, seen from the side 1.5 times its size, with
/// grooves of 3 and 10 mm; the lower row and the groove dimensioned one above the other on the
/// outer side. A groove too narrow for arrows inside is marked with a ring and a leader.
pub fn groove_width() -> Result<Page, String> {
    const SCALE: f64 = 1.5;
    const BASE: f64 = -2.0;
    let mut picture = Vec::new();
    for (spec, x) in groove_width_gears()?.into_iter().zip([-75.0, 75.0]) {
        let d = cyl_dims(&spec);
        let tip = d.tip_r * SCALE;
        let (lo, hi) = (BASE + d.row_width * SCALE, BASE + (spec.face_width - d.row_width) * SCALE);
        picture.extend(side_view(&spec, [x, BASE], SCALE));
        // outward: left of the left gear, right of the right one
        let side = x.signum();
        let edge = x + side * tip;
        let top = BASE + spec.face_width * SCALE;
        let row = dimension([edge, hi], [edge, top], -6.0 * side, &format!("row {} mm", num(d.row_width)));
        picture.extend(row);
        let groove = format!("groove {} mm", num(spec.groove_width));
        if hi - lo < 2.5 * ARROW_LENGTH {
            let at = edge + side * 6.0;
            for y in [lo, hi] {
                picture.push(line(vec![[edge, y], [at + side * 1.5, y]], false));
            }
            // the leader runs down and out, below the lower row, which has no dimension
            picture.extend(gap_dimension([at, lo], [at, hi], &groove, [at + side * 12.0, BASE - 2.0]));
        } else {
            picture.extend(dimension([edge, lo], [edge, hi], -6.0 * side, &groove));
        }
    }
    picture.push(label("Double helical m3 z20, face width 24 mm, seen from the side", [0.0, BASE - 7.0], Align::Centre));
    Ok(Page {
        picture,
        explanation: vec![
            "A double helical gear has two rows of teeth of opposite hand with a groove between them.".into(),
            "The face width is the total: each row gets half of what the groove leaves.".into(),
            format!(
                "The groove is at least {} mm wide, each row at least {} mm. The default groove is {} mm.",
                num(GROOVE_WIDTH_MIN),
                num(ROW_WIDTH_MIN),
                num(dialog(json!({"type": "double_helical"}))?.groove_width)
            ),
        ],
        see_also: vec!["face_width", "helix", "double_helical"],
    })
}

/// Ring rim: ring gears m2 z40 seen along their axis, with a rim of one module (2 mm, the least)
/// and of 8 mm. The thick rim is dimensioned from the roots outwards through a tooth space at 0°;
/// the thin one, too narrow to read at this size, in an inset between the rings: three of its
/// tooth spaces at the top, 3.5 times larger, the rim dimensioned through the middle one.
pub fn ring_rim() -> Result<Page, String> {
    const SCALE: f64 = 1.0;
    const Y: f64 = 16.0;
    const INSET: f64 = 3.5;
    let mut picture = Vec::new();
    for ((spec, name), x) in ring_rim_gears()?.into_iter().zip(["The least: one module", "A thicker, stiffer rim"]).zip([-85.0, 85.0]) {
        let d = cyl_dims(&spec);
        let c = [x, Y];
        let (root, outside) = (d.root_r * SCALE, ring_outer_radius(&spec) * SCALE);
        picture.extend(ring(&spec, c, SCALE, 0.0));
        let text = format!("rim {} mm", num(spec.ring_rim));
        if outside - root < 2.5 * ARROW_LENGTH {
            // the inset: the ring's top (space 0 is on +y), its centre far below
            let top = [-3.0, 52.0];
            let ci = [top[0], top[1] - outside * INSET];
            let row = teeth_row(&spec, ci, INSET, 0.0, -1, 1);
            let Item::Line { points, .. } = &row else { unreachable!("a row is a line") };
            let angle = |p: &P| (p[1] - ci[1]).atan2(p[0] - ci[0]).to_degrees();
            let (from, to) = (angle(&points[points.len() - 1]), angle(&points[0]));
            picture.push(row);
            picture.push(arc(ci, outside * INSET, from.min(to), from.max(to), false));
            let rim = radial_dimension(ci, root * INSET, outside * INSET, 90.0, &text);
            picture.extend(relabelled(rim, [top[0], top[1] + 2.0 + LABEL_HEIGHT], Align::Centre));
            picture.push(label("Left rim, 3.5 times", [top[0], ci[1] + d.tip_r * INSET - 10.0], Align::Centre));
        } else {
            let rim = radial_dimension(c, root, outside, 0.0, &text);
            picture.extend(relabelled(rim, [x + outside + 1.5, Y + LABEL_HEIGHT / 2.0], Align::Left));
        }
        picture.push(label(name, [x, Y + outside + 4.0 + LABEL_HEIGHT], Align::Centre));
    }
    picture.push(label("Ring gears m2 z40 seen along their axis", [0.0, Y - 58.0], Align::Centre));
    Ok(Page {
        picture,
        explanation: vec![
            format!(
                "The solid ring outside a ring gear's tooth roots. Thicker is stiffer; the default is {} mm.",
                num(dialog(json!({"type": "ring"}))?.ring_rim)
            ),
            format!("The rim must be at least one module thick, and the ring at most {} mm across.", num(MAX_TIP_DIAMETER)),
        ],
        see_also: vec!["ring"],
    })
}

/// Rack height and length: a rack m3 z8, 18 mm high, twice its size (1.2 left it small), with its length, its
/// height and one pitch dimensioned and its reference line drawn as construction.
pub fn rack_size() -> Result<Page, String> {
    const SCALE: f64 = 2.0;
    let spec = rack_size_gear()?;
    let length = rack_length(&spec) * SCALE;
    let origin = [-length / 2.0, 30.0];
    let (tip, back) = (origin[1] + spec.addendum * spec.module * SCALE, origin[1] + (spec.addendum * spec.module - spec.rack_height) * SCALE);
    let (x0, x1) = (origin[0], origin[0] + length);
    let mut picture = vec![rack(&spec, origin, SCALE)];
    picture.push(line(vec![[x0 - 10.0, origin[1]], [x1 + 10.0, origin[1]]], true));
    picture.extend(leader([x0 - 10.0, origin[1]], [x0 - 18.0, origin[1] + 10.0], "Reference line", Align::Right));
    picture.extend(dimension([x0, back], [x1, back], -7.0, &format!("length {} mm", num(rack_length(&spec)))));
    picture.extend(dimension([x1, back], [x1, tip], -10.0, &format!("height {} mm", num(spec.rack_height))));
    // one pitch: from a tooth's left tip corner to the next one's
    let d = cyl_dims(&spec);
    let half_tip = d.tooth_thickness_t / 2.0 - spec.addendum * spec.module * d.alpha_t.tan();
    let corner = |k: f64| [x0 + ((k + 0.5) * rack_pitch(&spec) - half_tip) * SCALE, tip];
    let one = dimension(corner(3.0), corner(4.0), 6.0, &format!("pitch {} mm", num(rack_pitch(&spec))));
    picture.extend(relabelled(one, [(corner(3.0)[0] + corner(4.0)[0]) / 2.0, tip + 11.0 + LABEL_HEIGHT], Align::Centre));
    picture.push(label(&format!("Rack m3 z{} seen across its face width, twice its size", spec.teeth), [0.0, back - 20.0], Align::Centre));
    Ok(Page {
        picture,
        explanation: vec![
            "Each tooth adds one pitch, about 3.14 times the module, to the rack's length.".into(),
            format!(
                "The height runs from the tooth tips to the back: at least {} mm more than the teeth are tall.",
                num(RACK_OVER_TEETH)
            ),
            format!(
                "A rack has {} to {} teeth and is at most {} mm long. The reference line is its pitch line,",
                RACK_TEETH_MIN,
                RACK_TEETH_MAX,
                num(MAX_TIP_DIAMETER)
            ),
            "where the gear's pitch circle rolls.".into(),
        ],
        see_also: vec!["rack"],
    })
}

/// Position and axis. Left, seen from above: the X and Y axes (construction) through [-90, -20],
/// the default gear with its centre 40 and 25 mm from them, its centre lines (construction) and
/// the two distances. Right, seen from the front: the gear on each axis, its axis a construction line.
pub fn position() -> Result<Page, String> {
    let spec = dialog_default()?;
    let tip = cyl_dims(&spec).tip_r;
    let o = [-90.0, -12.0];
    let c = [o[0] + 40.0, o[1] + 25.0];
    let reach = tip + 6.0;
    let mut picture = vec![
        line(vec![o, [o[0] + 105.0, o[1]]], true),
        line(vec![o, [o[0], c[1] + reach + 14.0]], true),
        gear(&spec, c, 1.0, 0.0),
        line(vec![[c[0], c[1] - reach], [c[0], c[1] + reach]], true),
        line(vec![[c[0] - reach, c[1]], [c[0] + reach, c[1]]], true),
    ];
    // arrowheads at the axes' ends, and their names
    picture.push(arrowhead([o[0] + 105.0, o[1]], [1.0, 0.0]));
    picture.push(arrowhead([o[0], c[1] + reach + 14.0], [0.0, 1.0]));
    picture.push(label("X", [o[0] + 108.0, o[1] + LABEL_HEIGHT / 2.0], Align::Left));
    picture.push(label("Y", [o[0], c[1] + reach + 15.5 + LABEL_HEIGHT], Align::Centre));
    // the distances, from each axis to the centre line
    picture.extend(radial_dimension([o[0], c[1] + reach - 2.0], 0.0, 40.0, 0.0, "X 40 mm"));
    let y = radial_dimension([c[0] + reach - 2.0, o[1]], 0.0, 25.0, 90.0, "Y 25 mm");
    picture.extend(y);
    picture.push(label("Seen from above", [c[0], o[1] - 8.0], Align::Centre));

    // seen from the front (X right, Z up): lying flat (axis Z), on its side (axis X), facing the viewer (axis Y)
    let ground = o[1] + 26.0;
    let flat = side_view(&spec, [48.0, ground], 1.0);
    picture.extend(flat);
    picture.push(line(vec![[48.0, ground - 6.0], [48.0, ground + spec.face_width + 6.0]], true));
    let on_side: Vec<Item> = side_view(&spec, [0.0, 0.0], 1.0).into_iter().map(|i| quarter_turn(i, [103.0 - spec.face_width / 2.0, ground + tip])).collect();
    picture.extend(on_side);
    picture.push(line(vec![[103.0 - spec.face_width / 2.0 - 6.0, ground + tip], [103.0 + spec.face_width / 2.0 + 6.0, ground + tip]], true));
    let facing = [148.0, ground + tip];
    picture.push(gear(&spec, facing, 1.0, 0.0));
    picture.push(line(vec![[facing[0], facing[1] - 4.0], [facing[0], facing[1] + 4.0]], true));
    picture.push(line(vec![[facing[0] - 4.0, facing[1]], [facing[0] + 4.0, facing[1]]], true));
    for (name, x) in [("Axis Z", 48.0), ("Axis X", 103.0), ("Axis Y", 148.0)] {
        picture.push(label(name, [x, ground - 8.0], Align::Centre));
    }
    picture.push(label("Seen from the front, X right and Z up", [98.0, o[1] - 8.0], Align::Centre));
    // both halves with their captions centred on the page, then the caption that names the orange
    let (lo, hi) = picture.iter().map(item_extent).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), r| (lo.min(r.min[0]), hi.max(r.max[0])));
    let mut picture: Vec<Item> = picture.into_iter().map(|i| moved(i, [-(lo + hi) / 2.0, 0.0])).collect();
    picture.push(label("Orange: the X and Y axes, and each gear's centre and axis", [0.0, o[1] - 17.0], Align::Centre));
    Ok(Page {
        picture,
        explanation: vec![
            "Position X, Y and Z put the centre of the gear's lower face; Z is its height.".into(),
            "Axis is the way the gear's axis points: the gear turns about it on its joint.".into(),
            "A rebuild keeps where the gear stands and ignores these fields.".into(),
            "Mate places a partner by itself.".into(),
        ],
        see_also: vec!["meshing"],
    })
}

/// A side view's item turned a quarter clockwise about its lower face's centre (the origin), then
/// moved to `to`: the axis points along +x.
fn quarter_turn(item: Item, to: P) -> Item {
    let turn = |p: &P| [to[0] + p[1], to[1] - p[0]];
    match item {
        Item::Line { points, construction } => Item::Line { points: points.iter().map(turn).collect(), construction },
        other => other,
    }
}
