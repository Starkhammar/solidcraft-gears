//! Centre topics: the bore, the keyway, the hub with its set screw and nut trap, and the body
//! between hub and rim. Every centre shape on these pages is the builder's own: `build_centre`
//! runs against a host that only records, and its sketch and cylinder calls become the drawing.

use std::collections::HashMap;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

use gear_math::centre::bore_cut_diameter;
use gear_math::dims::cyl_dims;
use gear_math::limits::{BODY_COUNT_MAX, BODY_COUNT_MIN, BORE_OVERSIZE_MAX, HUB_OVER_BORE, KEYWAY_HUB_MARGIN};
use gear_math::limits::{NUT_WALL_EXTRA, SET_SCREW_HUB_EXTRA};
use gear_math::pockets::MIN_HOLE_DIAMETER;
use gear_math::spec::{BodyStyle, Bore, GearSpec, SetScrew};
use serde_json::{json, Value};

use crate::build::centre::build_centre;
use crate::build::teeth::Built;
use crate::frame::{Axis, Frame};
use crate::host::{Host, HostError};
use crate::manual::draw::{all_read, arc, arrowhead, circle, dialog, dialog_default, dimension, gear, label, narrow_dimension};
use crate::manual::draw::{cleared, hatch, radial_dimension, relabelled, transform};
use crate::manual::page::{item_extent, num, Align, Item, Page, Rect, P, LABEL_HEIGHT};

/// Where two variants stand side by side.
const TWO: [f64; 2] = [-85.0, 85.0];

fn line(points: Vec<P>) -> Item {
    Item::Line { points, construction: false }
}

fn on(centre: P, radius: f64, deg: f64) -> P {
    let a = deg.to_radians();
    [centre[0] + radius * a.cos(), centre[1] + radius * a.sin()]
}

/// A host that keeps every call and answers each with one new curve, as SolidCraft's sketch
/// commands do.
#[derive(Default)]
struct Recorder {
    calls: Vec<(String, Value)>,
}

impl Host for Recorder {
    fn run(&mut self, command: &str, params: Value) -> Result<Value, HostError> {
        self.calls.push((command.to_string(), params));
        Ok(json!({"created": {"curves": [format!("e{}", self.calls.len())]}}))
    }

    fn open_form(&mut self, _entry: &str, _params: Value) -> Result<(), HostError> {
        Ok(())
    }
}

/// The centre of a gear as `build_centre` makes it, in the gear's own mm: x along the set screw,
/// z along the axis from the face opposite the hub (the hub stands on z = face width).
#[derive(Default)]
struct Shapes {
    /// The bore seen along the axis, from +z: closed outlines and circles.
    bore: Vec<Item>,
    /// The pockets of spokes or holes, the same way.
    pockets: Vec<Item>,
    /// The hub's diameter and height.
    hub: Option<(f64, f64)>,
    /// The set screw hole's diameter and the height of its axis.
    screw: Option<(f64, f64)>,
    /// The nut trap's slot on the plane through the axis and the screw: its corners (x, z), the
    /// lower and the upper.
    nut: Option<[P; 2]>,
}

/// A sketch entity as drawn: a path (a line, or an arc as points) or a circle.
#[derive(Clone)]
enum Entity {
    Path(Vec<P>),
    Round(P, f64),
}

fn point(v: &Value) -> Result<P, String> {
    match (v[0].as_f64(), v[1].as_f64()) {
        (Some(x), Some(y)) => Ok([x, y]),
        _ => Err(format!("{v} is not a point")),
    }
}

fn number(v: &Value) -> Result<f64, String> {
    v.as_f64().ok_or_else(|| format!("{v} is not a number"))
}

fn points(v: &Value) -> Result<Vec<P>, String> {
    v.as_array().ok_or_else(|| format!("{v} is not a list of points"))?.iter().map(point).collect()
}

/// Points along the arc about `c`, counter-clockwise from `start` to `end`, every 3° or less.
fn arc_points(c: P, start: P, end: P) -> Vec<P> {
    let r = (start[0] - c[0]).hypot(start[1] - c[1]);
    let a0 = (start[1] - c[1]).atan2(start[0] - c[0]);
    let sweep = ((end[1] - c[1]).atan2(end[0] - c[0]) - a0).rem_euclid(TAU);
    let n = (sweep.to_degrees() / 3.0).ceil().max(1.0) as usize;
    let mut points = vec![start];
    points.extend((1..n).map(|i| {
        let a = a0 + sweep * i as f64 / n as f64;
        [c[0] + r * a.cos(), c[1] + r * a.sin()]
    }));
    points.push(end);
    points
}

/// The outline `sketch.polygon.circumscribed` draws: `sides` sides round a circle of `diameter`
/// (across flats), the first side's middle towards `angle_deg`.
fn polygon_points(c: P, diameter: f64, sides: u32, angle_deg: f64) -> Vec<P> {
    let corner = diameter / 2.0 / (PI / sides as f64).cos();
    (0..=sides).map(|k| on(c, corner, angle_deg + 180.0 / sides as f64 + 360.0 * k as f64 / sides as f64)).collect()
}

fn turned_about_origin(e: &Entity, turn: f64) -> Entity {
    match e {
        Entity::Path(points) => Entity::Path(transform(points, 1.0, turn, [0.0, 0.0])),
        Entity::Round(c, r) => Entity::Round(transform(&[*c], 1.0, turn, [0.0, 0.0])[0], *r),
    }
}

/// Paths that meet end to end joined into one polyline each (one host call per outline); a path
/// without points is an error.
fn chained(mut paths: Vec<Vec<P>>) -> Result<Vec<Vec<P>>, String> {
    if paths.iter().any(Vec::is_empty) {
        return Err("the builder drew a line without points".into());
    }
    let meet = |a: P, b: P| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6;
    let mut out = Vec::new();
    while !paths.is_empty() {
        let mut outline = paths.remove(0);
        // no path is empty (checked above), so every outline has a last point
        while let Some(&end) = outline.last() {
            if outline.len() > 2 && meet(end, outline[0]) {
                break;
            }
            let Some(k) = paths.iter().position(|p| meet(p[0], end) || meet(p[p.len() - 1], end)) else { break };
            let mut next = paths.remove(k);
            if !meet(next[0], end) {
                next.reverse();
            }
            outline.extend(next.into_iter().skip(1));
        }
        out.push(outline);
    }
    Ok(out)
}

fn drawn(entities: &[Entity]) -> Result<Vec<Item>, String> {
    let paths = entities.iter().filter_map(|e| if let Entity::Path(p) = e { Some(p.clone()) } else { None }).collect();
    let mut items: Vec<Item> = chained(paths)?.into_iter().map(line).collect();
    items.extend(entities.iter().filter_map(|e| if let Entity::Round(c, r) = e { Some(circle(*c, *r, false)) } else { None }));
    Ok(items)
}

/// What `build_centre` makes of `spec` (kept, not previewed, so with its set screw, nut trap and
/// pockets), read back from its calls. An error names a call these pages cannot draw, or a
/// feature the spec has that the calls did not make.
fn shapes(spec: &GearSpec) -> Result<Shapes, String> {
    let mut host = Recorder::default();
    let mut built = Built { body: "Gear".into(), extra_bodies: Vec::new(), features: Vec::new(), sketches: Vec::new(), notes: Vec::new() };
    let frame = Frame::new([0.0; 3], Axis::Z);
    build_centre(&mut host, "m", spec, &cyl_dims(spec), &frame, &mut built, false).map_err(|e| e.message)?;
    checked(spec, read(&host.calls)?)
}

/// `shapes`, or an error naming a feature `spec` has that they lack.
fn checked(spec: &GearSpec, shapes: Shapes) -> Result<Shapes, String> {
    let c = &spec.centre;
    let missing = [
        (c.bore != Bore::None && shapes.bore.is_empty(), "bore"),
        (c.body != BodyStyle::Solid && shapes.pockets.is_empty(), "pockets"),
        (c.hub.is_some() && shapes.hub.is_none(), "hub"),
        (c.hub.is_some() && c.set_screw != SetScrew::None && shapes.screw.is_none(), "set screw"),
        (c.nut_trap && shapes.nut.is_none(), "nut trap"),
    ];
    match missing.iter().find(|(gone, _)| *gone) {
        Some((_, what)) => Err(format!("the builder made no {what}")),
        None => Ok(shapes),
    }
}

/// The sketches `build_centre` makes, by the end of their names, and the cylinders it adds.
const SKETCHES: [&str; 3] = [" Bore", " Pockets", " Nut Trap Profile"];
const CYLINDERS: [&str; 2] = [" Hub", " Set Screw"];
/// The most sides of a polygon and the most copies of a pattern the reader draws (the builder
/// makes a hexagon and at most `BODY_COUNT_MAX` pockets): past them a call is an error, so that no
/// number in a call can make the reader draw without end.
const MOST_SIDES: f64 = 64.0;

/// The shapes of `build_centre`'s calls. Every call is drawn or known to need no drawing
/// (`solid.extrude` cuts what a sketch drew); any other is an error, so that a shape the builder
/// starts to make another way cannot drop off the page unseen.
fn read(calls: &[(String, Value)]) -> Result<Shapes, String> {
    let mut shapes = Shapes::default();
    let (mut sketch, mut entities, mut ids): (String, Vec<Entity>, HashMap<String, usize>) = (String::new(), Vec::new(), HashMap::new());
    for (i, (command, params)) in calls.iter().enumerate() {
        let made = match command.as_str() {
            "sketch.create" => {
                let name = params["name"].as_str().unwrap_or_default();
                if !SKETCHES.iter().any(|end| name.ends_with(end)) {
                    return Err(format!("the builder made a sketch these pages do not know: {name:?}"));
                }
                sketch = name.to_string();
                // a new sketch: the ids of the last one's entities name nothing in it
                entities.clear();
                ids.clear();
                None
            }
            "sketch.finish" => {
                if sketch.ends_with(SKETCHES[0]) {
                    shapes.bore = drawn(&entities)?;
                } else if sketch.ends_with(SKETCHES[1]) {
                    shapes.pockets = drawn(&entities)?;
                } else {
                    let [Entity::Path(points)] = entities.as_slice() else { return Err("the nut trap is not one outline".into()) };
                    let (lo, hi) = points.iter().fold(([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]), |(lo, hi), p| {
                        ([lo[0].min(p[0]), lo[1].min(p[1])], [hi[0].max(p[0]), hi[1].max(p[1])])
                    });
                    shapes.nut = Some([lo, hi]);
                }
                None
            }
            "sketch.line" => Some(Entity::Path(points(&params["points"])?)),
            "sketch.arc.center_point" => {
                Some(Entity::Path(arc_points(point(&params["center"])?, point(&params["start"])?, point(&params["end"])?)))
            }
            "sketch.circle.center" => Some(Entity::Round(point(&params["center"])?, number(&params["diameter"])? / 2.0)),
            "sketch.polygon.circumscribed" => {
                let sides = number(&params["sides"])?;
                if !(3.0..=MOST_SIDES).contains(&sides) {
                    return Err(format!("the builder drew a polygon of {sides} sides, which these pages do not draw"));
                }
                Some(Entity::Path(polygon_points(point(&params["center"])?, number(&params["diameter"])?, sides as u32, number(&params["angle"])?)))
            }
            "sketch.pattern.circular" => {
                let count = number(&params["count"])?;
                if !(1.0..=f64::from(BODY_COUNT_MAX)).contains(&count) {
                    return Err(format!("the builder made a pattern of {count}, which these pages do not draw"));
                }
                let count = count as u32;
                let mut originals = Vec::new();
                for id in params["entities"].as_array().ok_or("a pattern without entities")? {
                    let entity = id.as_str().and_then(|id| ids.get(id)).and_then(|k| entities.get(*k));
                    originals.push(entity.ok_or_else(|| format!("a pattern of {id}, which this sketch did not make"))?.clone());
                }
                for k in 1..count {
                    for e in &originals {
                        entities.push(turned_about_origin(e, TAU * k as f64 / count as f64));
                    }
                }
                None
            }
            "solid.cylinder" => {
                let name = params["name"].as_str().unwrap_or_default();
                let size = (number(&params["diameter"])?, number(&params["height"])?);
                if name.ends_with(CYLINDERS[0]) {
                    shapes.hub = Some(size);
                } else if name.ends_with(CYLINDERS[1]) {
                    shapes.screw = Some((size.0, number(&params["base"][2])?));
                } else {
                    return Err(format!("the builder made a cylinder these pages do not know: {name:?}"));
                }
                None
            }
            "solid.extrude" => None,
            other => return Err(format!("the builder called {other}, which these pages do not draw")),
        };
        if let Some(entity) = made {
            ids.insert(format!("e{}", i + 1), entities.len());
            entities.push(entity);
        }
    }
    Ok(shapes)
}

/// A shape of `shapes` drawn `scale` times its size, turned by `turn` and moved to `centre`.
fn placed(item: &Item, scale: f64, turn: f64, centre: P) -> Item {
    match item {
        Item::Line { points, construction } => Item::Line { points: transform(points, scale, turn, centre), construction: *construction },
        Item::Circle { centre: c, radius, construction } => {
            Item::Circle { centre: transform(&[*c], scale, turn, centre)[0], radius: radius * scale, construction: *construction }
        }
        other => other.clone(),
    }
}

fn bore_gears() -> Result<[GearSpec; 3], String> {
    all_read([json!({}), json!({"bore_type": "d", "d_flat_depth": 0.5}), json!({"bore_type": "hex"})].map(dialog))
}

fn keyway_gears() -> Result<[GearSpec; 2], String> {
    all_read([json!({}), json!({"keyway": true})].map(dialog))
}

/// The brief's hub of 12 mm is refused with a nut trap: its wall round the 5 mm bore is 3.5 mm,
/// and an M3 nut needs 2.4 + 2 mm. 14 mm is the next whole size that passes.
fn hub_gear() -> Result<GearSpec, String> {
    dialog(json!({"hub": true, "hub_diameter": 14, "hub_height": 6, "set_screw": "M3", "nut_trap": true}))
}

fn body_gears() -> Result<[GearSpec; 3], String> {
    all_read(["solid", "spokes", "holes"].map(|style| dialog(json!({"teeth": 40, "body_style": style, "body_count": 5, "rim_thickness": 3}))))
}

/// Every gear the centre pages draw, by topic (a test checks them against the rules).
#[cfg(test)]
pub(super) fn drawn_gears() -> Vec<(&'static str, GearSpec)> {
    let mut all = Vec::new();
    let mut add = |id: &'static str, specs: &[GearSpec]| all.extend(specs.iter().map(|s| (id, s.clone())));
    add("bore", &bore_gears().unwrap());
    add("keyway", &keyway_gears().unwrap());
    add("hub", &[hub_gear().unwrap()]);
    add("body", &body_gears().unwrap());
    all
}

/// Bore: the default gear twice its size with a round bore, a D bore (turned a quarter, so that
/// its flat is on top) and a hex bore, each as the builder cuts it; each size dimensioned with
/// arrows from outside and its value below the bore. Beside them the round bore ten times its
/// size: the size as typed (orange) and as cut, each with its own dimension.
pub fn bore() -> Result<Page, String> {
    const SCALE: f64 = 2.0;
    const Y: f64 = 32.0;
    const XS: [f64; 3] = [-125.0, -35.0, 55.0];
    const INSET: f64 = 10.0;
    let mut picture = Vec::new();
    let tip = cyl_dims(&dialog_default()?).tip_r * SCALE;
    let oversize = dialog_default()?.print.bore_oversize;
    for (spec, x) in bore_gears()?.into_iter().zip(XS) {
        let c = [x, Y];
        let turn = if matches!(spec.centre.bore, Bore::D { .. }) { FRAC_PI_2 } else { 0.0 };
        picture.push(gear(&spec, c, SCALE, turn));
        picture.extend(shapes(&spec)?.bore.iter().map(|i| placed(i, SCALE, turn, c)));
        let cut = bore_cut_diameter(&spec.centre.bore, spec.print.bore_oversize) / 2.0 * SCALE;
        let (across, below, value, name) = match spec.centre.bore {
            Bore::Round { d } => (cut, cut, format!("diameter {} mm", num(d)), "Round".to_string()),
            Bore::D { d, flat_depth } => {
                // the flat, named from above
                let flat = [x, Y + cut - flat_depth * SCALE];
                picture.push(line(vec![flat, [x, Y + 14.0]]));
                picture.push(label("flat", [x, Y + 15.5 + LABEL_HEIGHT], Align::Centre));
                (cut, cut, format!("diameter {} mm", num(d)), format!("D, its flat {} mm deep", num(flat_depth)))
            }
            Bore::Hex { across_flats } => {
                ((across_flats + spec.print.bore_oversize) / 2.0 * SCALE, cut, format!("{} mm across flats", num(across_flats)), "Hexagon".to_string())
            }
            Bore::None => return Err("a bore page gear has no bore".into()),
        };
        let size = narrow_dimension([x - across, Y], [x + across, Y], 6.5, &value);
        picture.extend(relabelled(size, [x, Y - below - 1.5], Align::Centre));
        picture.push(label(&name, [x, Y - tip - 3.0], Align::Centre));
    }
    // the round bore enlarged: as typed (orange, dimensioned across its middle) and as cut
    // (dimensioned below, its extension lines tangent to it)
    let round = &bore_gears()?[0];
    let Bore::Round { d } = round.centre.bore else { return Err("the first bore page gear is not round".into()) };
    let i = [140.0, Y + 4.0];
    let (typed, cut) = (d / 2.0 * INSET, bore_cut_diameter(&round.centre.bore, round.print.bore_oversize) / 2.0 * INSET);
    picture.extend(shapes(round)?.bore.iter().map(|item| placed(item, INSET, 0.0, i)));
    picture.push(circle(i, typed, true));
    picture.extend(radial_dimension(i, -typed, typed, 0.0, &format!("typed {} mm", num(d))));
    picture.extend(dimension([i[0] - cut, i[1]], [i[0] + cut, i[1]], -(cut + 6.0), &format!("cut {} mm", num(2.0 * cut / INSET))));
    picture.push(label("Round bore, 10 times", [i[0], i[1] + cut + 3.0 + LABEL_HEIGHT], Align::Centre));
    picture.push(label(
        &format!("Spur m2 z20 seen along its axis, twice its size; bores drawn as cut, {} mm larger; orange: as typed", num(oversize)),
        [0.0, Y - tip - 11.0],
        Align::Centre,
    ));
    Ok(Page {
        picture,
        explanation: vec![
            "The shaft's hole: round, D (a flat stops it slipping) or a hexagon, sized across flats.".into(),
            format!(
                "Printed holes come out small, so it is cut larger by the bore oversize: {} mm, 0 to {} mm.",
                num(oversize),
                num(BORE_OVERSIZE_MAX)
            ),
            "A bore must leave at least one module of material below the tooth roots.".into(),
        ],
        see_also: vec!["keyway", "hub"],
    })
}

/// Keyway: a round bore of 5 mm eight times its size, inside a construction circle of 7 mm radius
/// that stands for the gear, without and with the default keyway (turned a quarter, so that it
/// points up). The bore's circle is carried across the keyway's mouth as construction: the depth
/// is measured from it. The width is dimensioned above the keyway, the depth along its middle with
/// its value in the bore.
pub fn keyway() -> Result<Page, String> {
    const SCALE: f64 = 8.0;
    const Y: f64 = 27.0;
    const GEAR_R: f64 = 7.0;
    let turn = -FRAC_PI_2;
    let mut picture = Vec::new();
    for (spec, x) in keyway_gears()?.into_iter().zip(TWO) {
        let c = [x, Y];
        let r = bore_cut_diameter(&spec.centre.bore, spec.print.bore_oversize) / 2.0;
        picture.push(circle(c, GEAR_R * SCALE, true));
        picture.extend(shapes(&spec)?.bore.iter().map(|i| placed(i, SCALE, turn, c)));
        let name = match spec.centre.keyway {
            None => "No keyway".to_string(),
            Some((width, depth)) => {
                let half = width / 2.0;
                let mouth = (half / r).asin().to_degrees();
                picture.push(arc(c, r * SCALE, 90.0 - mouth, 90.0 + mouth, true));
                let end = Y + (r + depth) * SCALE;
                let side = half * SCALE;
                let across = dimension([x - side, end], [x + side, end], 8.0, &format!("width {} mm", num(width)));
                picture.extend(relabelled(across, [x, end + 11.0 + LABEL_HEIGHT], Align::Centre));
                // depth: from the bore's circle to the keyway's end, its line carried on down into
                // the bore to its value
                let deep = radial_dimension(c, r * SCALE, (r + depth) * SCALE, 90.0, &format!("depth {} mm", num(depth)));
                picture.extend(relabelled(deep, [x, Y + 9.0], Align::Centre));
                picture.push(line(vec![[x, Y + r * SCALE], [x, Y + 10.5]]));
                format!("Keyway {} × {} mm", num(width), num(depth))
            }
        };
        picture.push(label(&name, [x, Y - r * SCALE - 6.0], Align::Centre));
    }
    picture.push(label("Round bore 5 mm seen along its axis, 8 times its size", [0.0, Y - GEAR_R * SCALE - 2.0], Align::Centre));
    picture.push(label(
        "Orange circle: the gear round the bore. Orange arc: the bore's circle, where the depth starts",
        [0.0, Y - GEAR_R * SCALE - 9.0],
        Align::Centre,
    ));
    Ok(Page {
        picture,
        explanation: vec![
            "A slot along a round bore for a key that locks gear and shaft together.".into(),
            "Only a round bore takes one. With a hub, the keyway must end at least".into(),
            format!(
                "{} mm inside the hub; without one, at least one module below the tooth roots.",
                num(KEYWAY_HUB_MARGIN)
            ),
        ],
        see_also: vec!["bore"],
    })
}

/// The gear cut through its axis and the set screw, x along the screw and z up the axis from the
/// face opposite the hub: the material on each side of the bore, as closed outlines.
fn section(spec: &GearSpec, shapes: &Shapes) -> Result<Vec<Vec<P>>, String> {
    let tip = cyl_dims(spec).tip_r;
    let w = spec.face_width;
    let rb = shapes
        .bore
        .iter()
        .find_map(|i| if let Item::Circle { radius, .. } = i { Some(*radius) } else { None })
        .ok_or("the hub page's bore is not round")?;
    let (hub_d, hub_h) = shapes.hub.ok_or("the hub page's gear has no hub")?;
    let (hub, top) = (hub_d / 2.0, w + hub_h);
    let (hole_d, z) = shapes.screw.ok_or("the hub page's gear has no set screw")?;
    let (lo, hi) = (z - hole_d / 2.0, z + hole_d / 2.0);
    let [[x0, y0], [x1, y1]] = shapes.nut.ok_or("the hub page's gear has no nut trap")?;
    // the arrangement drawn: the slot inside the hub wall, from below the screw hole up through
    // the hub's top; the hole in the hub, through its wall
    if !(rb < x0 && x1 < hub && y0 < lo && w < lo && hi < top && y1 >= top) {
        return Err(format!("the hub page cannot draw this hub: {shapes:?}"));
    }
    Ok(vec![
        vec![[-rb, 0.0], [-rb, top], [-hub, top], [-hub, w], [-tip, w], [-tip, 0.0], [-rb, 0.0]],
        vec![[rb, 0.0], [tip, 0.0], [tip, w], [hub, w], [hub, lo], [x1, lo], [x1, y0], [x0, y0], [x0, lo], [rb, lo], [rb, 0.0]],
        vec![[rb, hi], [x0, hi], [x0, top], [rb, top], [rb, hi]],
        vec![[x1, hi], [hub, hi], [hub, top], [x1, top], [x1, hi]],
    ])
}

impl std::fmt::Debug for Shapes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "hub {:?}, screw {:?}, nut {:?}", self.hub, self.screw, self.nut)
    }
}

/// A label's room, with a margin round it, for keeping hatching off it.
fn room(item: &Item) -> Rect {
    let r = item_extent(item);
    Rect { min: [r.min[0] - 1.5, r.min[1] - 1.5], max: [r.max[0] + 1.5, r.max[1] + 1.5] }
}

/// Hub, set screw and nut trap: the default gear with a hub 14 × 6, an M3 set screw and a nut
/// trap, cut through its axis and the screw, 4.5 times its size (at 3, the brief's, the hub wall
/// left beside the screw hole and the nut trap was under 3 mm and read as loose specks), the cut
/// hatched; its parts named; beside it the gear from above with the cut's line.
pub fn hub() -> Result<Page, String> {
    const SCALE: f64 = 4.5;
    const BASE: f64 = -14.0;
    const HATCH: f64 = 4.0;
    const PLAN: f64 = 1.2;
    let spec = hub_gear()?;
    let built = shapes(&spec)?;
    let (hub_d, hub_h) = built.hub.ok_or("the hub page's gear has no hub")?;
    let w = spec.face_width;
    let tip = cyl_dims(&spec).tip_r * SCALE;
    let rb = bore_cut_diameter(&spec.centre.bore, spec.print.bore_oversize) / 2.0 * SCALE;
    let (hub, top, face) = (hub_d / 2.0 * SCALE, BASE + (w + hub_h) * SCALE, BASE + w * SCALE);
    // the parts named inside the left half, the hatching kept off their names
    let names = [
        label("Gear", [-(tip + hub) / 2.0, (BASE + face) / 2.0 + LABEL_HEIGHT / 2.0], Align::Centre),
        label("Hub", [-(rb + hub) / 2.0, (face + top) / 2.0 + LABEL_HEIGHT / 2.0], Align::Centre),
    ];
    let clear: Vec<Rect> = names.iter().map(room).collect();
    let at = |p: P| [p[0] * SCALE, BASE + p[1] * SCALE];
    let mut picture = Vec::new();
    for outline in section(&spec, &built)? {
        let outline: Vec<P> = outline.into_iter().map(at).collect();
        picture.extend(cleared(hatch(&outline, HATCH), &clear));
        picture.push(line(outline));
    }
    picture.extend(names);
    picture.push(Item::Line { points: vec![[0.0, BASE - 4.0], [0.0, top + 3.0]], construction: true });
    // the bore, named below from its left wall
    picture.push(line(vec![[-rb, BASE + 10.0], [-6.0, BASE - 5.0]]));
    picture.push(label("Bore", [-6.0, BASE - 6.5], Align::Centre));
    // the hub's diameter above it
    picture.extend(dimension([-hub, top], [hub, top], 18.0, &format!("diameter {} mm", num(hub_d))));
    // its height on the left, from the gear's face (the arrow on it) to the hub's top
    let hx = -hub - 9.0;
    picture.push(line(vec![[-hub, top], [hx - 1.5, top]]));
    picture.push(line(vec![[hx, face], [hx, top]]));
    picture.push(arrowhead([hx, face], [0.0, -1.0]));
    picture.push(arrowhead([hx, top], [0.0, 1.0]));
    picture.push(label(&format!("hub height {} mm", num(hub_h)), [hx - 1.5, (face + top) / 2.0 + LABEL_HEIGHT / 2.0], Align::Right));
    // the screw hole, named out along its own axis
    let (_, screw_z) = built.screw.ok_or("the hub page's gear has no set screw")?;
    let sy = BASE + screw_z * SCALE;
    picture.push(line(vec![[hub - 3.0, sy], [hub + 14.0, sy]]));
    picture.push(label("Set screw hole, M3", [hub + 15.5, sy + LABEL_HEIGHT / 2.0], Align::Left));
    // the nut trap, named from its outer wall, up out of its open top, then left below the
    // diameter's line
    let [[x0, _], [x1, _]] = built.nut.ok_or("the hub page's gear has no nut trap")?;
    let nx = (x0 + x1) / 2.0 * SCALE;
    picture.push(line(vec![[x1 * SCALE, top - 2.0], [nx, top + 8.0], [6.0, top + 8.0]]));
    picture.push(label("Nut trap", [4.5, top + 8.0 + LABEL_HEIGHT / 2.0], Align::Right));
    // where the cut is: the gear from above (the hub's side), the cut's line through the screw,
    // arrows the way the section is seen
    let m = [140.0, 40.0];
    let reach = cyl_dims(&spec).tip_r * PLAN + 4.0;
    picture.push(gear(&spec, m, PLAN, 0.0));
    picture.push(circle(m, hub_d / 2.0 * PLAN, false));
    picture.extend(built.bore.iter().map(|i| placed(i, PLAN, 0.0, m)));
    picture.push(line(vec![[m[0] - reach, m[1]], [m[0] + reach, m[1]]]));
    for x in [m[0] - reach, m[0] + reach] {
        picture.push(line(vec![[x, m[1]], [x, m[1] + 6.0]]));
        picture.push(arrowhead([x, m[1] + 6.0], [0.0, 1.0]));
    }
    picture.push(label("The cut, from above", [m[0], m[1] - reach + 2.0], Align::Centre));
    picture.push(label(
        "Spur m2 z20 cut through its axis and set screw, 4.5 times its size",
        [0.0, BASE - 14.0],
        Align::Centre,
    ));
    picture.push(label("Hatched: the cut faces. Orange: the axis", [0.0, BASE - 21.0], Align::Centre));
    Ok(Page {
        picture,
        explanation: vec![
            "A collar on one face that lengthens the bore's grip. A set screw in it presses on the shaft;".into(),
            format!(
                "a nut trap holds its nut. The hub is more than {} mm wider than the bore, at least {} mm taller",
                num(HUB_OVER_BORE),
                num(SET_SCREW_HUB_EXTRA)
            ),
            format!("than the screw is wide, and with a nut trap its wall is at least {} mm thicker than the nut.", num(NUT_WALL_EXTRA)),
        ],
        see_also: vec!["bore"],
    })
}

/// Body: m2 z40 seen along its axis 1.2 times its size, solid, with 5 spokes and with 5 holes,
/// rim 3 mm; the spoked gear's rim dimensioned on top, through a tooth space, with arrows from
/// outside, and its web (0 here: the pockets go through) named in a pocket. Each pocket is one
/// outline.
pub fn body() -> Result<Page, String> {
    const SCALE: f64 = 1.2;
    const Y: f64 = 22.0;
    const XS: [f64; 3] = [-116.0, 0.0, 116.0];
    let mut picture = Vec::new();
    for (spec, x) in body_gears()?.into_iter().zip(XS) {
        let d = cyl_dims(&spec);
        let c = [x, Y];
        let built = shapes(&spec)?;
        // a tooth space on top; the pocket (between the spokes at 0 and one step on) or the hole
        // (at 0) turned to the top too
        picture.push(gear(&spec, c, SCALE, PI / spec.teeth as f64));
        picture.extend(built.bore.iter().map(|i| placed(i, SCALE, 0.0, c)));
        let (pocket_turn, name) = match spec.centre.body {
            BodyStyle::Solid => (0.0, "Solid".to_string()),
            BodyStyle::Spokes { count } => (FRAC_PI_2 - PI / count as f64, format!("{count} spokes")),
            BodyStyle::Holes { count } => (FRAC_PI_2, format!("{count} holes")),
        };
        picture.extend(built.pockets.iter().map(|i| placed(i, SCALE, pocket_turn, c)));
        if let BodyStyle::Spokes { .. } = spec.centre.body {
            let rim = spec.centre.rim_thickness;
            let (inner, root) = ((d.root_r - rim) * SCALE, d.root_r * SCALE);
            let past = (d.tip_r - d.root_r) * SCALE + 4.0;
            picture.extend(narrow_dimension([x, Y + inner], [x, Y + root], past, &format!("rim {} mm", num(rim))));
            // the web, named in the pocket right of the top one, clear of its spokes
            let mid = on(c, 24.0, 14.0);
            picture.push(label(&format!("web {} mm", num(spec.centre.web_thickness)), [mid[0], mid[1] + LABEL_HEIGHT / 2.0], Align::Centre));
        }
        picture.push(label(&name, [x, Y - d.tip_r * SCALE - 3.0], Align::Centre));
    }
    let tip = cyl_dims(&body_gears()?[0]).tip_r * SCALE;
    picture.push(label("Spur m2 z40 seen along its axis, 1.2 times its size", [0.0, Y - tip - 11.0], Align::Centre));
    Ok(Page {
        picture,
        explanation: vec![
            "What fills the gear inside its rim. Spokes and holes save material and print time.".into(),
            "The rim is the solid ring under the teeth; the web, a floor left under the pockets (0: none).".into(),
            format!(
                "{} to {} spokes or holes; the rim at least one module; holes at least {} mm across.",
                BODY_COUNT_MIN,
                BODY_COUNT_MAX,
                num(MIN_HOLE_DIAMETER)
            ),
        ],
        see_also: vec!["module"],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shapes_are_the_builders() {
        // a hex bore: six corners at the corner radius the size rules use, a side facing +x
        let hex = shapes(&bore_gears().unwrap()[2]).unwrap();
        let Item::Line { points, .. } = &hex.bore[0] else { panic!() };
        assert_eq!(points.len(), 7);
        let corner = gear_math::centre::hex_corner_radius(5.0, 0.2);
        assert!(points.iter().all(|p| (p[0].hypot(p[1]) - corner).abs() < 1e-9));
        assert!(points.iter().filter(|p| p[0] > 1.0).all(|p| (p[0] - 2.6).abs() < 1e-9));
        // a keyway bore and five spoke pockets are one closed outline each
        let keyway = shapes(&keyway_gears().unwrap()[1]).unwrap();
        assert_eq!(keyway.bore.len(), 1);
        let spokes = shapes(&body_gears().unwrap()[1]).unwrap();
        assert_eq!(spokes.pockets.len(), 5);
        for p in &spokes.pockets {
            let Item::Line { points, .. } = p else { panic!() };
            assert!((points[0][0] - points[points.len() - 1][0]).hypot(points[0][1] - points[points.len() - 1][1]) < 1e-6);
        }
        // the hub's set screw and nut trap as built
        let hub = shapes(&hub_gear().unwrap()).unwrap();
        assert_eq!(hub.hub, Some((14.0, 6.0)));
        assert_eq!(hub.screw, Some((2.8, 13.0)));
        let slot = gear_math::centre::nut_slot(&gear_math::centre::screw(&SetScrew::M3).unwrap(), 2.6, 7.0);
        let [lo, hi] = hub.nut.unwrap();
        assert!((lo[0] - slot.inner).abs() < 1e-12 && (hi[0] - slot.outer).abs() < 1e-12);
    }

    /// Every centre spec the pages draw is read whole: each feature it has is found, each with the
    /// number of outlines the builder makes of it.
    #[test]
    fn every_centre_spec_is_read_whole() {
        for (id, spec) in drawn_gears() {
            let s = shapes(&spec).unwrap_or_else(|e| panic!("{id}: {e}"));
            let c = &spec.centre;
            let bores = usize::from(c.bore != Bore::None);
            let pockets = match c.body {
                BodyStyle::Solid => 0,
                BodyStyle::Spokes { count } | BodyStyle::Holes { count } => count as usize,
            };
            assert_eq!((s.bore.len(), s.pockets.len()), (bores, pockets), "{id}: {spec:?}");
            assert_eq!((s.hub.is_some(), s.screw.is_some(), s.nut.is_some()), (c.hub.is_some(), c.set_screw != SetScrew::None, c.nut_trap), "{id}");
        }
        // and every bore type, whatever page draws it
        for bore in ["round", "d", "hex"] {
            assert_eq!(shapes(&dialog(json!({"bore_type": bore})).unwrap()).unwrap().bore.len(), 1, "{bore}");
        }
        assert!(section(&hub_gear().unwrap(), &shapes(&hub_gear().unwrap()).unwrap()).is_ok());
    }

    #[test]
    fn a_call_the_pages_cannot_draw_is_an_error() {
        let calls = |extra: (&str, Value)| {
            let mut host = Recorder::default();
            let spec = hub_gear().unwrap();
            let mut built = Built { body: "Gear".into(), extra_bodies: Vec::new(), features: Vec::new(), sketches: Vec::new(), notes: Vec::new() };
            build_centre(&mut host, "m", &spec, &cyl_dims(&spec), &Frame::new([0.0; 3], Axis::Z), &mut built, false).unwrap();
            host.calls.insert(1, (extra.0.to_string(), extra.1));
            host.calls
        };
        // a command not drawn, a sketch or a cylinder of a name not known
        for extra in [
            ("sketch.rectangle", json!({"corner": [0, 0], "size": [1, 1]})),
            ("sketch.create", json!({"name": "m Slot"})),
            ("solid.cylinder", json!({"name": "m Boss", "diameter": 1, "height": 1})),
            ("solid.mirror", json!({})),
        ] {
            assert!(read(&calls(extra.clone())).is_err(), "{extra:?}");
        }
        // a feature the spec has that the calls did not make (a renamed sketch reads as none)
        for spec in drawn_gears().into_iter().map(|(_, s)| s).filter(|s| s.centre.bore != Bore::None) {
            assert!(checked(&spec, Shapes::default()).is_err(), "{spec:?}");
        }
        assert!(checked(&body_gears().unwrap()[0], Shapes { bore: shapes(&body_gears().unwrap()[0]).unwrap().bore, ..Shapes::default() }).is_ok());
        // and a hub the section cannot draw is an error, not a panic
        let bad = Shapes { hub: Some((14.0, 6.0)), ..Shapes::default() };
        assert!(section(&hub_gear().unwrap(), &bad).is_err());
        // calls no builder makes today are errors too, never a panic or a reading without end: a
        // line without points, a pattern of an entity of the sketch before, a pattern or a
        // polygon of a count past what the builder draws
        let sketch = |name: &str| ("sketch.create".to_string(), json!({"name": name}));
        let finish = || ("sketch.finish".to_string(), json!({}));
        let circle = ("sketch.circle.center".to_string(), json!({"center": [10, 0], "diameter": 2}));
        let pattern = |entity: &str, count: f64| ("sketch.pattern.circular".to_string(), json!({"entities": [entity], "count": count}));
        let polygon = |sides: f64| ("sketch.polygon.circumscribed".to_string(), json!({"center": [0, 0], "diameter": 5, "sides": sides, "angle": 0}));
        for bad in [
            vec![sketch("m Bore"), ("sketch.line".to_string(), json!({"points": []})), finish()],
            vec![sketch("m Bore"), circle.clone(), finish(), sketch("m Pockets"), pattern("e2", 5.0), finish()],
            vec![sketch("m Pockets"), circle.clone(), pattern("e2", 1e9), finish()],
            vec![sketch("m Pockets"), circle.clone(), pattern("e2", f64::NAN), finish()],
            vec![sketch("m Bore"), polygon(1e9), finish()],
        ] {
            assert!(read(&bad).is_err(), "{bad:?}");
        }
        assert!(read(&[sketch("m Pockets"), circle, pattern("e2", 5.0), finish()]).is_ok());
    }
}
