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
use gear_math::spec::{BodyStyle, Bore, GearSpec};
use serde_json::{json, Value};

use crate::build::centre::build_centre;
use crate::build::teeth::Built;
use crate::frame::{Axis, Frame};
use crate::host::{Host, HostError};
use crate::manual::draw::{arc, arrowhead, circle, dialog, dialog_default, dimension, gear, label, narrow_dimension};
use crate::manual::draw::{hatch, transform};
use crate::manual::page::{num, Align, Item, Page, P, LABEL_HEIGHT};

/// Where three variants stand side by side, and where two do.
const THREE: [f64; 3] = [-115.0, 0.0, 115.0];
const TWO: [f64; 2] = [-85.0, 85.0];

fn line(points: Vec<P>) -> Item {
    Item::Line { points, construction: false }
}

fn on(centre: P, radius: f64, deg: f64) -> P {
    let a = deg.to_radians();
    [centre[0] + radius * a.cos(), centre[1] + radius * a.sin()]
}

/// A dimension's items with its label moved: its top at `to`, aligned by `how`.
fn relabelled(items: Vec<Item>, to: P, how: Align) -> Vec<Item> {
    items
        .into_iter()
        .map(|item| match item {
            Item::Text { text, height, .. } => Item::Text { text, at: to, height, align: how },
            other => other,
        })
        .collect()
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

fn point(v: &Value) -> P {
    [v[0].as_f64().expect("x"), v[1].as_f64().expect("y")]
}

fn number(v: &Value) -> f64 {
    v.as_f64().expect("a number")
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

/// Paths that meet end to end joined into one polyline each (one host call per outline).
fn chained(mut paths: Vec<Vec<P>>) -> Vec<Vec<P>> {
    let meet = |a: P, b: P| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6;
    let mut out = Vec::new();
    while !paths.is_empty() {
        let mut outline = paths.remove(0);
        loop {
            let end = *outline.last().expect("a path has points");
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
    out
}

fn drawn(entities: &[Entity]) -> Vec<Item> {
    let paths = entities.iter().filter_map(|e| if let Entity::Path(p) = e { Some(p.clone()) } else { None }).collect();
    let mut items: Vec<Item> = chained(paths).into_iter().map(line).collect();
    items.extend(entities.iter().filter_map(|e| if let Entity::Round(c, r) = e { Some(circle(*c, *r, false)) } else { None }));
    items
}

/// What `build_centre` makes of `spec` (kept, not previewed, so with its set screw, nut trap and
/// pockets), read back from its calls.
fn shapes(spec: &GearSpec) -> Shapes {
    let mut host = Recorder::default();
    let mut built = Built { body: "Gear".into(), extra_bodies: Vec::new(), features: Vec::new(), sketches: Vec::new() };
    let frame = Frame::new([0.0; 3], Axis::Z);
    build_centre(&mut host, "m", spec, &cyl_dims(spec), &frame, &mut built, false).expect("the recorder takes every call");
    let mut shapes = Shapes::default();
    let (mut sketch, mut entities, mut ids) = (String::new(), Vec::new(), HashMap::new());
    for (i, (command, params)) in host.calls.iter().enumerate() {
        let made = match command.as_str() {
            "sketch.create" => {
                sketch = params["name"].as_str().expect("a named sketch").to_string();
                entities.clear();
                None
            }
            "sketch.finish" => {
                if sketch.ends_with(" Bore") {
                    shapes.bore = drawn(&entities);
                } else if sketch.ends_with(" Pockets") {
                    shapes.pockets = drawn(&entities);
                } else if sketch.ends_with(" Nut Trap Profile") {
                    let Some(Entity::Path(points)) = entities.first() else { panic!("the nut trap is one outline") };
                    let (lo, hi) = points.iter().fold(([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]), |(lo, hi), p| {
                        ([lo[0].min(p[0]), lo[1].min(p[1])], [hi[0].max(p[0]), hi[1].max(p[1])])
                    });
                    shapes.nut = Some([lo, hi]);
                }
                None
            }
            "sketch.line" => Some(Entity::Path(params["points"].as_array().expect("points").iter().map(point).collect())),
            "sketch.arc.center_point" => {
                Some(Entity::Path(arc_points(point(&params["center"]), point(&params["start"]), point(&params["end"]))))
            }
            "sketch.circle.center" => Some(Entity::Round(point(&params["center"]), number(&params["diameter"]) / 2.0)),
            "sketch.polygon.circumscribed" => Some(Entity::Path(polygon_points(
                point(&params["center"]),
                number(&params["diameter"]),
                params["sides"].as_u64().expect("sides") as u32,
                number(&params["angle"]),
            ))),
            "sketch.pattern.circular" => {
                let count = params["count"].as_u64().expect("count") as u32;
                let originals: Vec<Entity> =
                    params["entities"].as_array().expect("entities").iter().map(|id| ids[id.as_str().expect("an id")]).map(|k: usize| entities[k].clone()).collect();
                for k in 1..count {
                    for e in &originals {
                        entities.push(turned_about_origin(e, TAU * k as f64 / count as f64));
                    }
                }
                None
            }
            "solid.cylinder" => {
                let name = params["name"].as_str().unwrap_or_default();
                let size = (number(&params["diameter"]), number(&params["height"]));
                if name.ends_with(" Hub") {
                    shapes.hub = Some(size);
                } else if name.ends_with(" Set Screw") {
                    shapes.screw = Some((size.0, number(&params["base"][2])));
                }
                None
            }
            _ => None,
        };
        if let Some(entity) = made {
            ids.insert(format!("e{}", i + 1), entities.len());
            entities.push(entity);
        }
    }
    shapes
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

fn bore_gears() -> [GearSpec; 3] {
    [json!({}), json!({"bore_type": "d", "d_flat_depth": 0.5}), json!({"bore_type": "hex"})].map(dialog)
}

fn keyway_gears() -> [GearSpec; 2] {
    [json!({}), json!({"keyway": true})].map(dialog)
}

/// The brief's hub of 12 mm is refused with a nut trap: its wall round the 5 mm bore is 3.5 mm,
/// and an M3 nut needs 2.4 + 2 mm. 14 mm is the next whole size that passes.
fn hub_gear() -> GearSpec {
    dialog(json!({"hub": true, "hub_diameter": 14, "hub_height": 6, "set_screw": "M3", "nut_trap": true}))
}

fn body_gears() -> [GearSpec; 3] {
    ["solid", "spokes", "holes"].map(|style| dialog(json!({"teeth": 40, "body_style": style, "body_count": 5, "rim_thickness": 3})))
}

/// Every gear the centre pages draw, by topic (a test checks them against the rules).
#[cfg(test)]
pub(super) fn drawn_gears() -> Vec<(&'static str, GearSpec)> {
    let mut all = Vec::new();
    let mut add = |id: &'static str, specs: &[GearSpec]| all.extend(specs.iter().map(|s| (id, s.clone())));
    add("bore", &bore_gears());
    add("keyway", &keyway_gears());
    add("hub", &[hub_gear()]);
    add("body", &body_gears());
    all
}

/// Bore: the default gear twice its size with a round bore, a D bore (turned a quarter, so that
/// its flat is on top) and a hex bore, each as the builder cuts it; each size dimensioned with
/// arrows from outside and its value below the bore.
pub fn bore() -> Page {
    const SCALE: f64 = 2.0;
    const Y: f64 = 32.0;
    let mut picture = Vec::new();
    let tip = cyl_dims(&dialog_default()).tip_r * SCALE;
    let oversize = dialog_default().print.bore_oversize;
    for (spec, x) in bore_gears().into_iter().zip(THREE) {
        let c = [x, Y];
        let turn = if matches!(spec.centre.bore, Bore::D { .. }) { FRAC_PI_2 } else { 0.0 };
        picture.push(gear(&spec, c, SCALE, turn));
        picture.extend(shapes(&spec).bore.iter().map(|i| placed(i, SCALE, turn, c)));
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
            Bore::None => unreachable!("every bore page gear has a bore"),
        };
        let size = narrow_dimension([x - across, Y], [x + across, Y], 6.5, &value);
        picture.extend(relabelled(size, [x, Y - below - 1.5], Align::Centre));
        picture.push(label(&name, [x, Y - tip - 3.0], Align::Centre));
    }
    picture.push(label(
        &format!("Spur m2 z20 seen along its axis, twice its size; each bore drawn as cut, {} mm larger", num(oversize)),
        [0.0, Y - tip - 11.0],
        Align::Centre,
    ));
    Page {
        picture,
        explanation: vec![
            "The hole for the shaft: round, D (a flat stops it slipping) or a hexagon, sized across flats.".into(),
            format!(
                "Printed holes come out small, so it is cut larger by the bore oversize: {} mm, 0 to {} mm.",
                num(oversize),
                num(BORE_OVERSIZE_MAX)
            ),
            "A bore must leave at least one module of material below the tooth roots.".into(),
        ],
        see_also: vec!["keyway", "hub"],
    }
}

/// Keyway: a round bore of 5 mm six times its size, inside a construction circle of 10 mm radius
/// that stands for the gear, without and with the default keyway (turned a quarter, so that it
/// points up). The bore's circle is carried across the keyway's mouth as construction: the depth
/// is measured from it.
pub fn keyway() -> Page {
    const SCALE: f64 = 6.0;
    const Y: f64 = 24.0;
    const GEAR_R: f64 = 10.0;
    let turn = -FRAC_PI_2;
    let mut picture = Vec::new();
    for (spec, x) in keyway_gears().into_iter().zip(TWO) {
        let c = [x, Y];
        let r = bore_cut_diameter(&spec.centre.bore, spec.print.bore_oversize) / 2.0;
        picture.push(circle(c, GEAR_R * SCALE, true));
        picture.extend(shapes(&spec).bore.iter().map(|i| placed(i, SCALE, turn, c)));
        let name = match spec.centre.keyway {
            None => "No keyway".to_string(),
            Some((width, depth)) => {
                let half = width / 2.0;
                let mouth = (half / r).asin().to_degrees();
                picture.push(arc(c, r * SCALE, 90.0 - mouth, 90.0 + mouth, true));
                // depth: from the bore's circle to the keyway's end, arrows from outside, the value above
                let end = Y + (r + depth) * SCALE;
                picture.extend(narrow_dimension([x, Y + r * SCALE], [x, end], 6.5, &format!("depth {} mm", num(depth))));
                // width: across the keyway near its end, the value beside its right side
                let (y, side) = (end - 3.0, half * SCALE);
                picture.push(line(vec![[x - side, y], [x + side, y]]));
                picture.push(arrowhead([x - side, y], [-1.0, 0.0]));
                picture.push(arrowhead([x + side, y], [1.0, 0.0]));
                picture.push(label(&format!("width {} mm", num(width)), [x + side + 1.5, y + LABEL_HEIGHT / 2.0], Align::Left));
                format!("Keyway {} × {} mm", num(width), num(depth))
            }
        };
        picture.push(label(&name, [x, Y - r * SCALE - 8.0], Align::Centre));
    }
    picture.push(label(
        "Round bore 5 mm seen along its axis, 6 times its size. Orange: the gear, the bore's circle",
        [0.0, Y - GEAR_R * SCALE - 2.0],
        Align::Centre,
    ));
    Page {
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
    }
}

/// The gear cut through its axis and the set screw, x along the screw and z up the axis from the
/// face opposite the hub: the material on each side of the bore, as closed outlines.
fn section(spec: &GearSpec, shapes: &Shapes) -> Vec<Vec<P>> {
    let tip = cyl_dims(spec).tip_r;
    let w = spec.face_width;
    let rb = shapes
        .bore
        .iter()
        .find_map(|i| if let Item::Circle { radius, .. } = i { Some(*radius) } else { None })
        .expect("a round bore");
    let (hub_d, hub_h) = shapes.hub.expect("a hub");
    let (hub, top) = (hub_d / 2.0, w + hub_h);
    let (hole_d, z) = shapes.screw.expect("a set screw");
    let (lo, hi) = (z - hole_d / 2.0, z + hole_d / 2.0);
    let [[x0, y0], [x1, y1]] = shapes.nut.expect("a nut trap");
    // the arrangement drawn: the slot inside the hub wall, from below the screw hole up through
    // the hub's top; the hole in the hub, through its wall
    assert!(rb < x0 && x1 < hub && y0 < lo && w < lo && hi < top && y1 >= top, "{shapes:?}");
    vec![
        vec![[-rb, 0.0], [-rb, top], [-hub, top], [-hub, w], [-tip, w], [-tip, 0.0], [-rb, 0.0]],
        vec![[rb, 0.0], [tip, 0.0], [tip, w], [hub, w], [hub, lo], [x1, lo], [x1, y0], [x0, y0], [x0, lo], [rb, lo], [rb, 0.0]],
        vec![[rb, hi], [x0, hi], [x0, top], [rb, top], [rb, hi]],
        vec![[x1, hi], [hub, hi], [hub, top], [x1, top], [x1, hi]],
    ]
}

impl std::fmt::Debug for Shapes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "hub {:?}, screw {:?}, nut {:?}", self.hub, self.screw, self.nut)
    }
}

/// Hub, set screw and nut trap: the default gear with a hub 14 × 6, an M3 set screw and a nut
/// trap, cut through its axis and the screw, 4.5 times its size (at 3, the brief's, the hub wall
/// left beside the screw hole and the nut trap was under 3 mm and read as loose specks), the cut
/// hatched.
pub fn hub() -> Page {
    const SCALE: f64 = 4.5;
    const BASE: f64 = -26.0;
    const HATCH: f64 = 4.0;
    let spec = hub_gear();
    let built = shapes(&spec);
    let at = |p: P| [p[0] * SCALE, BASE + p[1] * SCALE];
    let mut picture = Vec::new();
    for outline in section(&spec, &built) {
        let outline: Vec<P> = outline.into_iter().map(at).collect();
        picture.extend(hatch(&outline, HATCH));
        picture.push(line(outline));
    }
    let (hub_d, hub_h) = built.hub.expect("a hub");
    let w = spec.face_width;
    let (hub, top, face) = (hub_d / 2.0 * SCALE, BASE + (w + hub_h) * SCALE, BASE + w * SCALE);
    picture.push(Item::Line { points: vec![[0.0, BASE - 4.0], [0.0, top + 3.0]], construction: true });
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
    let (_, screw_z) = built.screw.expect("a set screw");
    let sy = BASE + screw_z * SCALE;
    picture.push(line(vec![[hub - 3.0, sy], [hub + 14.0, sy]]));
    picture.push(label("Set screw hole, M3", [hub + 15.5, sy + LABEL_HEIGHT / 2.0], Align::Left));
    // the nut trap, named up out of its open top, then left below the diameter's line
    let [[x0, _], [x1, _]] = built.nut.expect("a nut trap");
    let nx = (x0 + x1) / 2.0 * SCALE;
    picture.push(line(vec![[nx, top - 3.0], [nx, top + 8.0], [6.0, top + 8.0]]));
    picture.push(label("Nut trap", [4.5, top + 8.0 + LABEL_HEIGHT / 2.0], Align::Right));
    picture.push(label(
        "Spur m2 z20 cut through its axis and set screw, 4.5 times its size",
        [0.0, BASE - 7.0],
        Align::Centre,
    ));
    picture.push(label("Hatched: the cut faces. Orange: the axis", [0.0, BASE - 14.0], Align::Centre));
    Page {
        picture,
        explanation: vec![
            "A collar on one face that gives the bore a longer grip on the shaft. A set screw in it".into(),
            "presses on the shaft, and a nut trap holds the screw's nut. The hub must be more than".into(),
            format!(
                "{} mm wider than the bore and at least {} mm taller than the screw is wide; with a nut trap,",
                num(HUB_OVER_BORE),
                num(SET_SCREW_HUB_EXTRA)
            ),
            format!("its wall must be at least {} mm thicker than the nut.", num(NUT_WALL_EXTRA)),
        ],
        see_also: vec!["bore"],
    }
}

/// Body: m2 z40 seen along its axis 1.2 times its size, solid, with 5 spokes and with 5 holes,
/// rim 3 mm; the spoked gear's rim dimensioned on top, through a tooth space, with arrows from
/// outside. Each pocket is one outline.
pub fn body() -> Page {
    const SCALE: f64 = 1.2;
    const Y: f64 = 22.0;
    const XS: [f64; 3] = [-116.0, 0.0, 116.0];
    let mut picture = Vec::new();
    for (spec, x) in body_gears().into_iter().zip(XS) {
        let d = cyl_dims(&spec);
        let c = [x, Y];
        let built = shapes(&spec);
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
        }
        picture.push(label(&name, [x, Y - d.tip_r * SCALE - 3.0], Align::Centre));
    }
    let tip = cyl_dims(&body_gears()[0]).tip_r * SCALE;
    picture.push(label("Spur m2 z40 seen along its axis, 1.2 times its size", [0.0, Y - tip - 11.0], Align::Centre));
    Page {
        picture,
        explanation: vec![
            "What fills the gear between hub and rim. Spokes and holes save material and print time.".into(),
            "The rim is the solid ring under the teeth; the web, a floor left under the pockets (0: none).".into(),
            format!(
                "{} to {} spokes or holes; the rim at least one module; holes at least {} mm across.",
                BODY_COUNT_MIN,
                BODY_COUNT_MAX,
                num(MIN_HOLE_DIAMETER)
            ),
        ],
        see_also: vec!["module"],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shapes_are_the_builders() {
        // a hex bore: six corners at the corner radius the size rules use, a side facing +x
        let hex = shapes(&bore_gears()[2]);
        let Item::Line { points, .. } = &hex.bore[0] else { panic!() };
        assert_eq!(points.len(), 7);
        let corner = gear_math::centre::hex_corner_radius(5.0, 0.2);
        assert!(points.iter().all(|p| (p[0].hypot(p[1]) - corner).abs() < 1e-9));
        assert!(points.iter().filter(|p| p[0] > 1.0).all(|p| (p[0] - 2.6).abs() < 1e-9));
        // a keyway bore and five spoke pockets are one closed outline each
        let keyway = shapes(&keyway_gears()[1]);
        assert_eq!(keyway.bore.len(), 1);
        let spokes = shapes(&body_gears()[1]);
        assert_eq!(spokes.pockets.len(), 5);
        for p in &spokes.pockets {
            let Item::Line { points, .. } = p else { panic!() };
            assert!((points[0][0] - points[points.len() - 1][0]).hypot(points[0][1] - points[points.len() - 1][1]) < 1e-6);
        }
        // the hub's set screw and nut trap as built
        let hub = shapes(&hub_gear());
        assert_eq!(hub.hub, Some((14.0, 6.0)));
        assert_eq!(hub.screw, Some((2.8, 13.0)));
        let slot = gear_math::centre::nut_slot(&gear_math::centre::screw(&gear_math::spec::SetScrew::M3).unwrap(), 2.6, 7.0);
        let [lo, hi] = hub.nut.unwrap();
        assert!((lo[0] - slot.inner).abs() < 1e-12 && (hi[0] - slot.outer).abs() < 1e-12);
    }
}
