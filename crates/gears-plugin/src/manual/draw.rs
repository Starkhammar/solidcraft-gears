//! Pure drawing helpers for the manual's pages: true gear outlines from `gear-math`, dimension
//! lines with arrowheads, labels and leaders. Points in page mm; turns in radians,
//! counter-clockwise.

use std::f64::consts::{FRAC_PI_2, TAU};

use gear_math::dims::{cyl_dims, ring_outer_radius};
use gear_math::mesh_check::gear_outline;
use gear_math::rack::rack_points;
use gear_math::spec::{GearSpec, GearType};
use gear_math::wheel_sections::{space_zero_angle, wheel_sections};
use gear_math::worm::{thread, thread_section};
use serde_json::json;

use super::page::{Align, Item, Rect, LABEL_HEIGHT, P};

/// The most points of one drawn outline (one `sketch.line` call each).
pub const MAX_OUTLINE_POINTS: usize = 1500;
/// Arrowheads: two lines this long at ±20° to the dimension line.
pub const ARROW_LENGTH: f64 = 2.5;
const ARROW_ANGLE_DEG: f64 = 20.0;
/// The gap between a line and its label, mm.
const LABEL_GAP: f64 = 1.5;
/// How far extension lines run past the dimension line, mm.
const EXTENSION_PAST: f64 = 1.5;
/// A gap dimension: how far its tails run beyond the arrowheads, and the radius of its mark, mm.
const GAP_TAIL: f64 = 4.0;
const GAP_MARK: f64 = 3.5;

/// The gear the Create dialog makes with its defaults (spur m2 z20, Auto shift, root fillet, 5 mm bore).
pub fn dialog_default() -> Result<GearSpec, String> {
    dialog(json!({}))
}

/// The gear the Create dialog makes with `params` and its defaults for the rest, or why it cannot
/// be read: a page reached from a preview returns the error rather than panic.
pub fn dialog(params: serde_json::Value) -> Result<GearSpec, String> {
    read_gear(params)
}

/// Every one of `gears`, or the first error.
pub fn all_read<const N: usize>(gears: [Result<GearSpec, String>; N]) -> Result<[GearSpec; N], String> {
    let read: Vec<GearSpec> = gears.into_iter().collect::<Result<_, _>>()?;
    read.try_into().map_err(|_| "a page's gears were miscounted".to_string())
}

/// The gear the Create dialog makes with `params` and its defaults for the rest, or why it cannot
/// be read: for a page that must not panic in a preview.
pub fn read_gear(params: serde_json::Value) -> Result<GearSpec, String> {
    crate::params::read_create(&params).map(|p| p.spec).map_err(|e| format!("{}: {}", e.field, e.reason))
}

/// A dimension's items with its label moved: its top at `to`, aligned by `how`.
pub fn relabelled(items: Vec<Item>, to: P, how: Align) -> Vec<Item> {
    items
        .into_iter()
        .map(|item| match item {
            Item::Text { text, height, .. } => Item::Text { text, at: to, height, align: how },
            other => other,
        })
        .collect()
}

/// The items moved together so that the rectangle they take is centred in `frame`.
pub fn centred(items: Vec<Item>, frame: Rect) -> Vec<Item> {
    let Some(all) = items.iter().map(super::page::item_extent).reduce(|a, b| a.union(&b)) else { return items };
    let by = [0, 1].map(|i| (frame.min[i] + frame.max[i]) / 2.0 - (all.min[i] + all.max[i]) / 2.0);
    items.into_iter().map(|i| moved(i, by)).collect()
}

/// An item moved by `by`.
pub fn moved(item: Item, by: P) -> Item {
    match item {
        Item::Line { points, construction } => Item::Line { points: points.iter().map(|p| add(*p, by)).collect(), construction },
        Item::Arc { centre, radius, from_deg, to_deg, construction } => {
            Item::Arc { centre: add(centre, by), radius, from_deg, to_deg, construction }
        }
        Item::Circle { centre, radius, construction } => Item::Circle { centre: add(centre, by), radius, construction },
        Item::Text { text, at, height, align } => Item::Text { text, at: add(at, by), height, align },
    }
}

/// An item turned by `turn` (radians, counter-clockwise) about `centre`. A text keeps its
/// horizontal writing: only its anchor moves.
pub fn turned_about(item: Item, centre: P, turn: f64) -> Item {
    let about = |p: P| add(turned([p[0] - centre[0], p[1] - centre[1]], turn), centre);
    let deg = turn.to_degrees();
    match item {
        Item::Line { points, construction } => Item::Line { points: points.into_iter().map(about).collect(), construction },
        Item::Arc { centre: c, radius, from_deg, to_deg, construction } => {
            Item::Arc { centre: about(c), radius, from_deg: from_deg + deg, to_deg: to_deg + deg, construction }
        }
        Item::Circle { centre: c, radius, construction } => Item::Circle { centre: about(c), radius, construction },
        Item::Text { text, at, height, align } => Item::Text { text, at: about(at), height, align },
    }
}

/// The lines left as they are seen behind the convex polygon `front` (closed, either way round):
/// each polyline's stretches inside it taken out, the rest kept as polylines. Other items are
/// kept whole.
pub fn hidden_behind(items: Vec<Item>, front: &[P]) -> Vec<Item> {
    // the polygon's edges with their inward normals
    let area: f64 = front.windows(2).map(|e| e[0][0] * e[1][1] - e[1][0] * e[0][1]).sum();
    let inward = |a: P, b: P| if area > 0.0 { [a[1] - b[1], b[0] - a[0]] } else { [b[1] - a[1], a[0] - b[0]] };
    // the stretch (t0, t1) of a → b inside the polygon, if any (Cyrus-Beck)
    let inside = |a: P, b: P| -> Option<(f64, f64)> {
        let (mut t0, mut t1) = (0.0f64, 1.0f64);
        for e in front.windows(2) {
            let n = inward(e[0], e[1]);
            let num = n[0] * (a[0] - e[0][0]) + n[1] * (a[1] - e[0][1]);
            let den = n[0] * (b[0] - a[0]) + n[1] * (b[1] - a[1]);
            if den.abs() < 1e-15 {
                if num < 0.0 {
                    return None;
                }
            } else if den > 0.0 {
                t0 = t0.max(-num / den);
            } else {
                t1 = t1.min(-num / den);
            }
        }
        (t1 - t0 > 1e-12).then_some((t0, t1))
    };
    let mut out = Vec::new();
    for item in items {
        let Item::Line { points, construction } = item else {
            out.push(item);
            continue;
        };
        let mut run: Vec<P> = Vec::new();
        for w in points.windows(2) {
            let (a, b) = (w[0], w[1]);
            let at = |t: f64| [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])];
            match inside(a, b) {
                None => {
                    if run.is_empty() {
                        run.push(a);
                    }
                    run.push(b);
                }
                Some((t0, t1)) => {
                    if t0 > 1e-12 {
                        if run.is_empty() {
                            run.push(a);
                        }
                        run.push(at(t0));
                    }
                    if run.len() > 1 {
                        out.push(Item::Line { points: std::mem::take(&mut run), construction });
                    }
                    run.clear();
                    if t1 < 1.0 - 1e-12 {
                        run = vec![at(t1), b];
                    }
                }
            }
        }
        if run.len() > 1 {
            out.push(Item::Line { points: run, construction });
        }
    }
    out
}

/// Which way a gear turns: an arc of `radius` about `centre` from `from_deg` to `to_deg` (either
/// way round) with an arrowhead at its `to_deg` end, pointing along the turn.
pub fn turn_arrow(centre: P, radius: f64, from_deg: f64, to_deg: f64) -> Vec<Item> {
    let ccw = to_deg > from_deg;
    let (lo, hi) = if ccw { (from_deg, to_deg) } else { (to_deg, from_deg) };
    let tangent = polar(1.0, to_deg + if ccw { 90.0 } else { -90.0 });
    vec![arc(centre, radius, lo, hi, false), arrowhead(add(centre, polar(radius, to_deg)), tangent)]
}

fn add(a: P, b: P) -> P {
    [a[0] + b[0], a[1] + b[1]]
}

fn scaled(a: P, k: f64) -> P {
    [a[0] * k, a[1] * k]
}

fn polar(r: f64, deg: f64) -> P {
    let a = deg.to_radians();
    [r * a.cos(), r * a.sin()]
}

fn turned(p: P, turn: f64) -> P {
    let (s, c) = turn.sin_cos();
    [p[0] * c - p[1] * s, p[0] * s + p[1] * c]
}

/// Each point scaled, then turned about the origin, then moved to `centre`.
pub fn transform(points: &[P], scale: f64, turn: f64, centre: P) -> Vec<P> {
    points.iter().map(|p| add(turned(scaled(*p, scale), turn), centre)).collect()
}

/// The whole transverse outline (a ring: its hole) as one closed polyline, thinned evenly to at most
/// MAX_OUTLINE_POINTS (every k-th point, the first point repeated last). Tooth 0 (a ring: space 0)
/// is centred on +y before `turn`.
pub fn gear(spec: &GearSpec, centre: P, scale: f64, turn: f64) -> Item {
    let all = gear_outline(spec).points;
    let k = all.len().div_ceil(MAX_OUTLINE_POINTS - 1).max(1);
    let mut points: Vec<P> = all.iter().step_by(k).copied().collect();
    points.push(points[0]);
    Item::Line { points: transform(&points, scale, FRAC_PI_2 + turn, centre), construction: false }
}

/// Teeth `from..=to` (0 is the tooth centred on +y before `turn`) as one open polyline: from the
/// root right of tooth `from` (seen from outside) to the root left of tooth `to`, with the root
/// between them.
pub fn teeth_row(spec: &GearSpec, centre: P, scale: f64, turn: f64, from: i32, to: i32) -> Item {
    let all = gear_outline(spec).points;
    // gear_outline holds the same tooth `teeth` times, each from the root right of it to just
    // before the next one's start: its flanks, then the root between the two.
    let per = all.len() / spec.teeth as usize;
    let tooth = &all[..per];
    // where the tooth's own outline ends: its left root point, the mirror of its first point
    let first = tooth[0];
    let end = (0..per)
        .min_by(|&a, &b| {
            let d = |i: usize| (tooth[i][0] - first[0]).hypot(tooth[i][1] + first[1]);
            d(a).total_cmp(&d(b))
        })
        .unwrap_or(per - 1);
    let pitch = std::f64::consts::TAU / spec.teeth as f64;
    let mut points = Vec::new();
    for k in from..=to {
        let part = if k == to { &tooth[..=end] } else { tooth };
        points.extend(transform(part, scale, FRAC_PI_2 + turn + k as f64 * pitch, centre));
    }
    Item::Line { points, construction: false }
}

/// Points along a helical tooth trace (a straight one needs only its two ends).
const TRACE_SAMPLES: usize = 24;

/// The gear seen from the side, square to its axis, the axis upright (+y) and the lower face at
/// `base.y`, centred on `base.x`, `scale` times its size. The outline is a rectangle tip diameter ×
/// face width; a double helical gear's is one per row, with the groove (a root-diameter cylinder)
/// between them, so that the groove's edges are drawn. On it, the tooth traces of the teeth that
/// face the viewer, at the pitch radius: a tooth at angle a (from the viewer, counter-clockwise seen
/// from above) is seen at x = pitch_r · sin(a) while cos(a) > 0, and its angle turns by row twist ·
/// h / row width along the height h, so that a right hand rises to the right; a herringbone's upper
/// half and a double helical gear's upper row turn back the other way, and the groove has none.
/// Tooth 0 faces the viewer where the lower row ends: at a helical gear's upper face, a
/// herringbone's mid-plane, a double helical gear's groove. The traces are open polylines, the
/// outline closed.
pub fn side_view(spec: &GearSpec, base: P, scale: f64) -> Vec<Item> {
    side_view_at(spec, base, scale, -cyl_dims(spec).row_twist_rad)
}

/// [`side_view`] of the gear turned so that tooth 0 is at `lower` (radians, counter-clockwise seen
/// from above) from the viewer at its lower face: a fresh gear (tooth 0 on its frame's +x at the
/// lower face) seen along its frame's -x has `lower` 0.
pub fn side_view_at(spec: &GearSpec, base: P, scale: f64, lower: f64) -> Vec<Item> {
    let d = cyl_dims(spec);
    let (tip, pitch) = (d.tip_r * scale, d.pitch_r * scale);
    let (width, row) = (spec.face_width, d.row_width);
    let rect = |y0: f64, y1: f64| Item::Line {
        points: vec![[base[0] - tip, y0], [base[0] + tip, y0], [base[0] + tip, y1], [base[0] - tip, y1], [base[0] - tip, y0]],
        construction: false,
    };
    let y = |h: f64| base[1] + h * scale;
    let mut items = Vec::new();
    // each row: its heights and the tooth's angle at each end, tooth 0 at 0 where the lower row ends
    let mut rows = vec![(0.0, row, -d.row_twist_rad, 0.0)];
    match spec.gear_type {
        GearType::DoubleHelical => {
            items.push(rect(y(0.0), y(row)));
            items.push(rect(y(width - row), y(width)));
            let root = d.root_r * scale;
            for x in [base[0] - root, base[0] + root] {
                items.push(Item::Line { points: vec![[x, y(row)], [x, y(width - row)]], construction: false });
            }
            rows.push((width - row, width, 0.0, -d.row_twist_rad));
        }
        GearType::Herringbone => {
            items.push(rect(y(0.0), y(width)));
            rows.push((row, width, 0.0, -d.row_twist_rad));
        }
        _ => items.push(rect(y(0.0), y(width))),
    }
    let tooth = TAU / spec.teeth as f64;
    // the rows above hold tooth 0 at -row twist at the lower face
    let turn = lower + d.row_twist_rad;
    let x = |a: f64| base[0] + pitch * a.sin();
    for &(h0, h1, a0, a1) in &rows {
        for k in 0..spec.teeth {
            let (b0, b1) = (turn + a0 + k as f64 * tooth, turn + a1 + k as f64 * tooth);
            if b0 == b1 {
                // a straight tooth: seen whole or not at all
                if b0.cos() > 1e-9 {
                    items.push(Item::Line { points: vec![[x(b0), y(h0)], [x(b0), y(h1)]], construction: false });
                }
                continue;
            }
            // the angle runs linearly from b0 at h0 to b1 at h1; the tooth faces the viewer while
            // |a - n·2π| < π/2 for some whole n
            let (lo, hi) = (b0.min(b1), b0.max(b1));
            let height = |a: f64| h0 + (h1 - h0) * (a - b0) / (b1 - b0);
            for n in ((lo - FRAC_PI_2) / TAU).ceil() as i64..=((hi + FRAC_PI_2) / TAU).floor() as i64 {
                let centre = n as f64 * TAU;
                let (from, to) = (lo.max(centre - FRAC_PI_2), hi.min(centre + FRAC_PI_2));
                if to - from <= 1e-9 {
                    continue;
                }
                let (ha, hb) = (height(from).min(height(to)), height(from).max(height(to)));
                let points = (0..=TRACE_SAMPLES)
                    .map(|i| {
                        let h = ha + (hb - ha) * i as f64 / TRACE_SAMPLES as f64;
                        [x(b0 + (b1 - b0) * (h - h0) / (h1 - h0)), y(h)]
                    })
                    .collect();
                items.push(Item::Line { points, construction: false });
            }
        }
    }
    items
}

/// A ring gear seen along its axis: its hole (`gear` of the ring) and its rim circle.
pub fn ring(spec: &GearSpec, centre: P, scale: f64, turn: f64) -> Vec<Item> {
    vec![gear(spec, centre, scale, turn), circle(centre, ring_outer_radius(spec) * scale, false)]
}

/// A rack in its own frame (teeth up, reference line y = 0, from x = 0), scaled and moved by `origin`.
pub fn rack(spec: &GearSpec, origin: P, scale: f64) -> Item {
    let points = rack_points(spec);
    Item::Line { points: transform(&points, scale, 0.0, origin), construction: false }
}

pub fn circle(centre: P, radius: f64, construction: bool) -> Item {
    Item::Circle { centre, radius, construction }
}

pub fn arc(centre: P, radius: f64, from_deg: f64, to_deg: f64, construction: bool) -> Item {
    Item::Arc { centre, radius, from_deg, to_deg, construction }
}

/// A label of LABEL_HEIGHT whose top meets `at` on its alignment edge.
pub fn label(text: &str, at: P, align: Align) -> Item {
    Item::Text { text: text.to_string(), at, height: LABEL_HEIGHT, align }
}

/// A label set `LABEL_GAP` away from `spot` in the direction `out` (a unit vector), placed so that
/// it grows away from the spot.
fn label_beside(text: &str, spot: P, out: P) -> Item {
    let at = add(spot, scaled(out, LABEL_GAP));
    if out[0].abs() > out[1].abs() {
        let align = if out[0] > 0.0 { Align::Left } else { Align::Right };
        label(text, [at[0], at[1] + LABEL_HEIGHT / 2.0], align)
    } else if out[1] > 0.0 {
        label(text, [at[0], at[1] + LABEL_HEIGHT], Align::Centre)
    } else {
        label(text, at, Align::Centre)
    }
}

/// An arrowhead at `tip` pointing along the unit vector `dir`.
pub fn arrowhead(tip: P, dir: P) -> Item {
    let back = scaled(dir, -ARROW_LENGTH);
    let a = ARROW_ANGLE_DEG.to_radians();
    Item::Line { points: vec![add(tip, turned(back, a)), tip, add(tip, turned(back, -a))], construction: false }
}

fn unit(a: P, b: P) -> P {
    let len = (b[0] - a[0]).hypot(b[1] - a[1]);
    [(b[0] - a[0]) / len, (b[1] - a[1]) / len]
}

/// A linear dimension between a and b, drawn `offset` to the left of a→b: two extension lines,
/// the dimension line with an arrowhead at each end, the label centred beside its middle (horizontal text).
pub fn dimension(a: P, b: P, offset: f64, label: &str) -> Vec<Item> {
    let u = unit(a, b);
    let n = [-u[1], u[0]];
    let (da, db) = (add(a, scaled(n, offset)), add(b, scaled(n, offset)));
    let past = scaled(n, EXTENSION_PAST * offset.signum());
    let side = if offset < 0.0 { scaled(n, -1.0) } else { n };
    vec![
        Item::Line { points: vec![a, add(da, past)], construction: false },
        Item::Line { points: vec![b, add(db, past)], construction: false },
        Item::Line { points: vec![da, db], construction: false },
        arrowhead(da, scaled(u, -1.0)),
        arrowhead(db, u),
        label_beside(label, scaled(add(da, db), 0.5), side),
    ]
}

/// A radius or a radial depth: from `from_r` to `to_r` along `angle_deg` about `centre`, one arrowhead at each end.
pub fn radial_dimension(centre: P, from_r: f64, to_r: f64, angle_deg: f64, label: &str) -> Vec<Item> {
    let (a, b) = (add(centre, polar(from_r, angle_deg)), add(centre, polar(to_r, angle_deg)));
    let u = unit(a, b);
    let n = [-u[1], u[0]];
    // the label on the upper side of the line, or on the right of a vertical one
    let side = if n[1] < -1e-9 || (n[1].abs() <= 1e-9 && n[0] < 0.0) { scaled(n, -1.0) } else { n };
    vec![
        Item::Line { points: vec![a, b], construction: false },
        arrowhead(a, scaled(u, -1.0)),
        arrowhead(b, u),
        label_beside(label, scaled(add(a, b), 0.5), side),
    ]
}

/// An angle at `vertex` from `from_deg` to `to_deg` (an arc of `radius` with arrowheads) and its label.
pub fn angle_dimension(vertex: P, from_deg: f64, to_deg: f64, radius: f64, label: &str) -> Vec<Item> {
    let sweep = (to_deg - from_deg).rem_euclid(360.0);
    let mid = from_deg + sweep / 2.0;
    // arrowheads along the arc's tangent at each end, pointing outwards
    let tangent = |deg: f64| polar(1.0, deg + 90.0);
    let start = add(vertex, polar(radius, from_deg));
    let end = add(vertex, polar(radius, to_deg));
    let out = polar(1.0, mid);
    vec![
        arc(vertex, radius, from_deg, to_deg, false),
        arrowhead(start, scaled(tangent(from_deg), -1.0)),
        arrowhead(end, tangent(to_deg)),
        label_beside(label, add(vertex, polar(radius, mid)), out),
    ]
}

/// A gap too narrow for arrows inside it (backlash): an arrow at each end pointing in along a→b,
/// each on a long tail outside the gap, a small circle round the gap that marks it, and a leader
/// from that circle to `to`, with the label centred below `to`.
pub fn gap_dimension(a: P, b: P, text: &str, to: P) -> Vec<Item> {
    let u = unit(a, b);
    let tail = ARROW_LENGTH + GAP_TAIL;
    let middle = scaled(add(a, b), 0.5);
    let start = add(middle, scaled(unit(middle, to), GAP_MARK));
    vec![
        Item::Line { points: vec![add(a, scaled(u, -tail)), a], construction: false },
        arrowhead(a, u),
        Item::Line { points: vec![b, add(b, scaled(u, tail))], construction: false },
        arrowhead(b, scaled(u, -1.0)),
        circle(middle, GAP_MARK, false),
        Item::Line { points: vec![start, to], construction: false },
        label(text, [to[0], to[1] - LABEL_GAP], Align::Centre),
    ]
}

/// A length too short for arrows inside it, from a to b: an arrowhead at each end pointing in from
/// outside, the one at a on a tail of ARROW_LENGTH + GAP_TAIL before it, the one at b on a tail
/// `past` long beyond it, and the label beside that tail's end (onward from a to b). Nothing is
/// drawn between a and b, so the value sits at its arrow without a ring.
pub fn narrow_dimension(a: P, b: P, past: f64, text: &str) -> Vec<Item> {
    let u = unit(a, b);
    let end = add(b, scaled(u, past));
    vec![
        Item::Line { points: vec![add(a, scaled(u, -(ARROW_LENGTH + GAP_TAIL))), a], construction: false },
        arrowhead(a, u),
        Item::Line { points: vec![b, end], construction: false },
        arrowhead(b, scaled(u, -1.0)),
        label_beside(text, end, u),
    ]
}

/// Section hatching: lines at 45° (rising to the right) `spacing` apart, clipped to the closed
/// outline (any polygon, convex or not), one line per stretch inside it.
pub fn hatch(outline: &[P], spacing: f64) -> Vec<Item> {
    let r = 0.5f64.sqrt();
    let (d, n) = ([r, r], [-r, r]);
    let s = |p: &P| p[0] * n[0] + p[1] * n[1];
    let t = |p: &P| p[0] * d[0] + p[1] * d[1];
    let (lo, hi) = outline.iter().map(s).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
    let mut items = Vec::new();
    let mut k = lo + spacing / 2.0;
    while k < hi {
        // where the line s = k crosses each edge (an edge holds its lower end, not its upper)
        let mut ts: Vec<f64> = outline
            .windows(2)
            .filter_map(|e| {
                let (sa, sb) = (s(&e[0]), s(&e[1]));
                if (sa <= k && k < sb) || (sb <= k && k < sa) {
                    let f = (k - sa) / (sb - sa);
                    Some(t(&e[0]) + f * (t(&e[1]) - t(&e[0])))
                } else {
                    None
                }
            })
            .collect();
        ts.sort_by(f64::total_cmp);
        for [from, to] in ts.as_chunks::<2>().0 {
            let at = |t: f64| [t * d[0] + k * n[0], t * d[1] + k * n[1]];
            items.push(Item::Line { points: vec![at(*from), at(*to)], construction: false });
        }
        k += spacing;
    }
    items
}

/// Two-point lines with the stretches inside any of `rects` taken out (hatching kept off labels).
pub fn cleared(lines: Vec<Item>, rects: &[Rect]) -> Vec<Item> {
    let mut out = lines;
    for r in rects {
        out = out
            .into_iter()
            .flat_map(|item| {
                let Item::Line { points, construction } = &item else { return vec![item] };
                let [a, b] = points.as_slice() else { return vec![item] };
                // where the line a + t (b - a) is inside r (Liang-Barsky)
                let (mut t0, mut t1) = (0.0f64, 1.0f64);
                for i in 0..2 {
                    let d = b[i] - a[i];
                    if d.abs() < 1e-12 {
                        if a[i] < r.min[i] || a[i] > r.max[i] {
                            return vec![item.clone()];
                        }
                    } else {
                        let (u, v) = ((r.min[i] - a[i]) / d, (r.max[i] - a[i]) / d);
                        t0 = t0.max(u.min(v));
                        t1 = t1.min(u.max(v));
                    }
                }
                if t0 >= t1 {
                    return vec![item.clone()];
                }
                let at = |t: f64| [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])];
                [(0.0, t0), (t1, 1.0)]
                    .into_iter()
                    .filter(|(u, v)| v - u > 1e-9)
                    .map(|(u, v)| Item::Line { points: vec![at(u), at(v)], construction: *construction })
                    .collect()
            })
            .collect();
    }
    out
}

/// A leader line from the named spot to the label.
pub fn leader(spot: P, at: P, text: &str, align: Align) -> Vec<Item> {
    let shift = match align {
        Align::Left => LABEL_GAP,
        Align::Right => -LABEL_GAP,
        Align::Centre => 0.0,
    };
    vec![
        Item::Line { points: vec![spot, at], construction: false },
        label(text, [at[0] + shift, at[1] + LABEL_HEIGHT / 2.0], align),
    ]
}

/// The part of a polyline whose points run on (never back) along coordinate `i` that lies from
/// `lo` to `hi` along it, with the points where it crosses `lo` and `hi`.
pub fn clip_along(points: &[P], i: usize, lo: f64, hi: f64) -> Vec<P> {
    let at = |a: P, b: P, x: f64| {
        let f = (x - a[i]) / (b[i] - a[i]);
        [a[0] + f * (b[0] - a[0]), a[1] + f * (b[1] - a[1])]
    };
    let mut out = Vec::new();
    for (k, p) in points.iter().enumerate() {
        if k > 0 {
            let a = points[k - 1];
            if a[i] < lo && p[i] > lo {
                out.push(at(a, *p, lo));
            }
            if a[i] < hi && p[i] > hi {
                out.push(at(a, *p, hi));
            }
        }
        if (lo..=hi).contains(&p[i]) {
            out.push(*p);
        }
    }
    out
}

/// One side of a worm's axial section from `from` to `to` along its axis, as (axial, radial)
/// points: the root line at r_f1 between the threads, and each thread's flanks and tip as
/// `thread_section` gives them (cut where they leave the root), a thread centred at `centre` and
/// one every axial pitch from it.
pub fn worm_profile(spec: &GearSpec, centre: f64, from: f64, to: f64) -> Vec<P> {
    let t = thread(spec);
    let s = thread_section(spec, 0);
    // the section's points (radial, axial): inner left, tip left, tip right, inner right
    let middle = (s[0][1] + s[3][1]) / 2.0;
    let at_root = |a: [f64; 2], b: [f64; 2]| a[1] + (t.rf1 - a[0]) / (b[0] - a[0]) * (b[1] - a[1]) - middle;
    let (root_l, root_r) = (at_root(s[0], s[1]), at_root(s[3], s[2]));
    let (tip_l, tip_r) = (s[1][1] - middle, s[2][1] - middle);
    let pitch = std::f64::consts::PI * t.m_x;
    let first = ((from - centre) / pitch).floor() as i64 - 1;
    let last = ((to - centre) / pitch).ceil() as i64 + 1;
    let mut points = Vec::new();
    for k in first..=last {
        let c = centre + k as f64 * pitch;
        points.extend([[c + root_l, t.rf1], [c + tip_l, s[1][0]], [c + tip_r, s[2][0]], [c + root_r, t.rf1]]);
    }
    clip_along(&points, 0, from, to)
}

/// The strong worm wheel's outline in its mid-plane (`wheel_sections`' plane at h = 0) as one
/// closed polyline in its frame, turned so that tooth space 0 is centred on +x: per tooth space its
/// sides from `wheel_sections` (every other point) up to the plane's tip radius, the root arc
/// between them and the tip arc to the next space.
pub fn wheel_mid_plane(wheel: &GearSpec) -> Result<Vec<P>, String> {
    let sections = wheel_sections(wheel);
    let s = sections.iter().find(|s| s.h.abs() < 1e-9).ok_or("the wheel has no mid-plane section")?;
    let back = -space_zero_angle(wheel);
    // (radius, angle) of a section point, space 0 turned onto +x
    let polar_of = |p: &[f64; 2]| {
        let a = p[1].atan2(p[0]) + back;
        (p[0].hypot(p[1]), a.sin().atan2(a.cos()))
    };
    let flank = |side: &[[f64; 2]]| -> Vec<(f64, f64)> {
        let pts: Vec<(f64, f64)> = side.iter().map(polar_of).collect();
        let mut out = vec![pts[0]];
        for (k, w) in pts.windows(2).enumerate() {
            let (a, b) = (w[0], w[1]);
            if b.0 >= s.r_tip {
                let f = (s.r_tip - a.0) / (b.0 - a.0);
                out.push((s.r_tip, a.1 + f * (b.1 - a.1)));
                break;
            }
            if k % 2 == 1 {
                out.push(b);
            }
        }
        out
    };
    let (left, right) = (flank(&s.left), flank(&s.right));
    let (root_from, root_to) = (left[0].1, right[0].1);
    let (tip_left, tip_right) = (left[left.len() - 1].1, right[right.len() - 1].1);
    let pitch = TAU / wheel.teeth as f64;
    let at = |r: f64, a: f64| [r * a.cos(), r * a.sin()];
    let mut points = Vec::new();
    for k in 0..wheel.teeth {
        let c = k as f64 * pitch;
        points.extend(left.iter().rev().map(|(r, a)| at(*r, a + c)));
        if root_to - root_from > 1e-9 {
            points.extend((1..3).map(|i| at(s.r_root, c + root_from + (root_to - root_from) * i as f64 / 3.0)));
        }
        points.extend(right.iter().map(|(r, a)| at(*r, a + c)));
        points.extend((1..4).map(|i| at(s.r_tip, c + tip_right + (tip_left + pitch - tip_right) * i as f64 / 4.0)));
    }
    points.push(points[0]);
    Ok(points)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gear_math::spec::{Hand, ShiftMode};

    fn spur(teeth: u32, module: f64) -> GearSpec {
        GearSpec { teeth, module, ..GearSpec::default() }
    }

    #[test]
    fn dialog_default_is_spur_m2_z20() {
        let s = dialog_default().unwrap();
        assert_eq!((s.module, s.teeth, s.shift.clone(), s.print.root_fillet), (2.0, 20, ShiftMode::Auto, true));
    }

    #[test]
    fn gear_is_one_closed_thinned_polyline() {
        let Item::Line { points, construction } = gear(&spur(20, 2.0), [10.0, 5.0], 1.0, 0.0) else { panic!() };
        assert!(!construction);
        assert_eq!(points.first(), points.last());
        assert!(points.len() <= MAX_OUTLINE_POINTS);
        for p in &points {
            assert!((p[0] - 10.0).hypot(p[1] - 5.0) <= 22.0 + 1e-9, "{p:?}");
        }
        let Item::Line { points, .. } = gear(&spur(400, 1.0), [0.0, 0.0], 1.0, 0.0) else { panic!() };
        assert!(points.len() <= MAX_OUTLINE_POINTS && points.len() > 1000, "{}", points.len());
        assert_eq!(points.first(), points.last());
    }

    #[test]
    fn teeth_row_is_centred_on_plus_y() {
        let spec = GearSpec { shift: ShiftMode::None, ..spur(18, 10.0) };
        let Item::Line { points, .. } = teeth_row(&spec, [3.0, -4.0], 1.0, 0.0, -1, 1) else { panic!() };
        assert_ne!(points.first(), points.last());
        // mirrored about x = 3 and read backwards, the row is itself
        for (p, q) in points.iter().zip(points.iter().rev()) {
            assert!((p[0] - 3.0 + (q[0] - 3.0)).abs() < 1e-6 && (p[1] - q[1]).abs() < 1e-6, "{p:?} {q:?}");
        }
        let top = points.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max);
        assert!((top - (-4.0 + 100.0)).abs() < 1e-6, "{top}");
    }

    #[test]
    fn dimension_has_arrows_and_a_label() {
        let items = dimension([0.0, 0.0], [40.0, 0.0], 10.0, "40 mm");
        let lines: Vec<&Vec<P>> = items
            .iter()
            .filter_map(|i| match i {
                Item::Line { points, .. } => Some(points),
                _ => None,
            })
            .collect();
        assert_eq!(lines.len(), 5);
        assert!(lines.contains(&&vec![[0.0, 10.0], [40.0, 10.0]]));
        assert_eq!(lines.iter().filter(|l| l.len() == 3).count(), 2);
        let texts: Vec<&Item> = items.iter().filter(|i| matches!(i, Item::Text { .. })).collect();
        assert_eq!(texts.len(), 1);
        let Item::Text { text, at, align, .. } = texts[0] else { panic!() };
        assert_eq!((text.as_str(), *align), ("40 mm", Align::Centre));
        assert!((at[0] - 20.0).abs() < 1e-9 && at[1] > 10.0 + LABEL_HEIGHT, "{at:?}");
    }

    #[test]
    fn gap_dimension_points_in_from_outside() {
        let items = gap_dimension([0.0, 0.0], [1.0, 0.0], "0.1 mm", [0.5, -20.0]);
        let arrows: Vec<&Vec<P>> = items
            .iter()
            .filter_map(|i| match i {
                Item::Line { points, .. } if points.len() == 3 => Some(points),
                _ => None,
            })
            .collect();
        assert_eq!(arrows.len(), 2);
        // the arrow at a comes from the left, the one at b from the right
        assert_eq!(arrows[0][1], [0.0, 0.0]);
        assert!(arrows[0][0][0] < 0.0 && arrows[0][2][0] < 0.0);
        assert_eq!(arrows[1][1], [1.0, 0.0]);
        assert!(arrows[1][0][0] > 1.0 && arrows[1][2][0] > 1.0);
        // the gap is ringed, and the leader leaves the ring towards the label, centred below its end
        assert!(items.contains(&circle([0.5, 0.0], GAP_MARK, false)));
        assert!(items.contains(&Item::Line { points: vec![[0.5, -GAP_MARK], [0.5, -20.0]], construction: false }));
        let Some(Item::Text { text, at, align, .. }) = items.iter().find(|i| matches!(i, Item::Text { .. })) else { panic!() };
        assert_eq!((text.as_str(), *align), ("0.1 mm", Align::Centre));
        assert!((at[0] - 0.5).abs() < 1e-12 && at[1] < -20.0, "{at:?}");
    }

    #[test]
    fn narrow_dimension_points_in_from_outside_and_labels_its_far_tail() {
        let items = narrow_dimension([0.0, 0.0], [0.0, 2.0], 9.0, "rim 2 mm");
        let lines: Vec<&Vec<P>> = items
            .iter()
            .filter_map(|i| match i {
                Item::Line { points, .. } => Some(points),
                _ => None,
            })
            .collect();
        // nothing between the two ends: the tails lie below a and above b
        assert!(lines.iter().flat_map(|l| l.iter()).all(|p| p[1] <= 0.0 + 1e-12 || p[1] >= 2.0 - 1e-12), "{lines:?}");
        assert!(lines.contains(&&vec![[0.0, 2.0], [0.0, 11.0]]));
        // the arrow at a points up from below, the one at b down from above
        assert!(lines[1][0][1] < 0.0 && lines[1][1] == [0.0, 0.0]);
        assert!(lines[3][0][1] > 2.0 && lines[3][1] == [0.0, 2.0]);
        let Some(Item::Text { text, at, align, .. }) = items.last() else { panic!() };
        assert_eq!((text.as_str(), *align), ("rim 2 mm", Align::Centre));
        assert!(at[1] > 11.0, "{at:?}");
    }

    #[test]
    fn hatch_fills_the_outline_and_only_it() {
        // an L: a 20 x 10 block with a 10 x 10 block on its left half
        let outline = [[0.0, 0.0], [20.0, 0.0], [20.0, 10.0], [10.0, 10.0], [10.0, 20.0], [0.0, 20.0], [0.0, 0.0]];
        let lines = hatch(&outline, 2.0);
        assert!(lines.len() > 10, "{}", lines.len());
        let within = |v: f64, hi: f64| (-1e-9..=hi + 1e-9).contains(&v);
        let inside = |p: &P| within(p[0], 20.0) && within(p[1], 10.0) || within(p[0], 10.0) && within(p[1], 20.0);
        for l in &lines {
            let Item::Line { points, .. } = l else { panic!() };
            assert_eq!(points.len(), 2);
            // at 45°, rising to the right, its middle and ends inside the L
            assert!(((points[1][1] - points[0][1]) - (points[1][0] - points[0][0])).abs() < 1e-9, "{points:?}");
            let mid = [(points[0][0] + points[1][0]) / 2.0, (points[0][1] + points[1][1]) / 2.0];
            assert!(points.iter().all(inside) && inside(&mid), "{points:?}");
        }
    }

    #[test]
    fn cleared_takes_the_stretch_inside_out() {
        let r = Rect { min: [2.0, -1.0], max: [4.0, 1.0] };
        let line = |a: P, b: P| Item::Line { points: vec![a, b], construction: false };
        assert_eq!(cleared(vec![line([0.0, 0.0], [10.0, 0.0])], &[r]), vec![line([0.0, 0.0], [2.0, 0.0]), line([4.0, 0.0], [10.0, 0.0])]);
        // a line that misses the rectangle, and one wholly inside it
        assert_eq!(cleared(vec![line([0.0, 5.0], [10.0, 5.0])], &[r]), vec![line([0.0, 5.0], [10.0, 5.0])]);
        assert!(cleared(vec![line([2.5, 0.0], [3.5, 0.0])], &[r]).is_empty());
    }

    fn of_type(gear_type: GearType) -> GearSpec {
        GearSpec { gear_type, ..GearSpec::default() }
    }

    /// The open polylines of a side view: its tooth traces (the outline is closed).
    fn traces(items: &[Item]) -> Vec<Vec<P>> {
        items
            .iter()
            .filter_map(|i| match i {
                Item::Line { points, .. } if points.first() != points.last() && points.len() > 1 => Some(points.clone()),
                _ => None,
            })
            .collect()
    }

    fn lowest_and_highest(points: &[P]) -> (P, P) {
        let low = *points.iter().min_by(|a, b| a[1].total_cmp(&b[1])).unwrap();
        let high = *points.iter().max_by(|a, b| a[1].total_cmp(&b[1])).unwrap();
        (low, high)
    }

    #[test]
    fn side_view_of_a_spur_gear_has_straight_traces() {
        let items = side_view(&spur(20, 2.0), [5.0, -3.0], 2.0);
        let traces = traces(&items);
        assert!(traces.len() >= 5, "{}", traces.len());
        for t in &traces {
            assert!(t.iter().all(|p| (p[0] - t[0][0]).abs() < 1e-9), "{t:?}");
            // on the pitch cylinder, from the lower face to the upper
            assert!((t[0][0] - 5.0).abs() <= 2.0 * 20.0 + 1e-9);
            let (low, high) = lowest_and_highest(t);
            assert!((low[1] + 3.0).abs() < 1e-9 && (high[1] - 17.0).abs() < 1e-9, "{t:?}");
        }
        // the outline: tip diameter wide, face width high
        assert!(items.contains(&Item::Line {
            points: vec![[-39.0, -3.0], [49.0, -3.0], [49.0, 17.0], [-39.0, 17.0], [-39.0, -3.0]],
            construction: false
        }));
    }

    #[test]
    fn side_view_of_a_right_hand_gear_rises_to_the_right() {
        for (hand, rises) in [(Hand::Right, true), (Hand::Left, false)] {
            let spec = GearSpec { hand, ..of_type(GearType::Helical) };
            let traces = traces(&side_view(&spec, [0.0, 0.0], 1.0));
            assert!(traces.len() >= 5);
            for t in &traces {
                let (low, high) = lowest_and_highest(t);
                assert_eq!(high[0] > low[0], rises, "{t:?}");
                // a trace is seen only where its tooth faces the viewer
                assert!(t.iter().all(|p| p[0].abs() <= cyl_dims(&spec).pitch_r + 1e-9));
            }
        }
    }

    #[test]
    fn side_view_of_a_double_helical_gear_leaves_the_groove_empty() {
        let spec = GearSpec { face_width: 24.0, groove_width: 3.0, ..of_type(GearType::DoubleHelical) };
        let items = side_view(&spec, [0.0, 0.0], 1.0);
        let traces = traces(&items);
        assert!(traces.iter().flatten().all(|p| !(p[1] > 10.5 + 1e-9 && p[1] < 13.5 - 1e-9)));
        // traces in both rows, the upper row turning back
        assert!(traces.iter().flatten().any(|p| p[1] < 10.5) && traces.iter().flatten().any(|p| p[1] > 13.5));
        // the groove's edges are drawn
        let ys: Vec<f64> =
            items.iter().filter_map(|i| if let Item::Line { points, .. } = i { Some(points) } else { None }).flatten().map(|p| p[1]).collect();
        assert!(ys.iter().any(|y| (y - 10.5).abs() < 1e-9) && ys.iter().any(|y| (y - 13.5).abs() < 1e-9));
    }

    #[test]
    fn ring_is_a_hole_and_a_rim() {
        let spec = GearSpec { gear_type: GearType::Ring, teeth: 40, ring_rim: 5.0, ..GearSpec::default() };
        let items = ring(&spec, [1.0, 2.0], 1.0, 0.0);
        assert!(items.iter().any(|i| matches!(i, Item::Line { points, .. } if points.len() > 50 && points.first() == points.last())));
        assert!(items.contains(&circle([1.0, 2.0], ring_outer_radius(&spec), false)));
    }

    #[test]
    fn rack_is_its_points() {
        let spec = GearSpec { gear_type: GearType::Rack, teeth: 10, rack_height: 12.0, ..GearSpec::default() };
        let Item::Line { points, construction: false } = rack(&spec, [3.0, 4.0], 1.5) else { panic!() };
        assert_eq!(points.len(), 45);
        let first = rack_points(&spec)[0];
        assert_eq!(points[0], [3.0 + 1.5 * first[0], 4.0 + 1.5 * first[1]]);
        assert_eq!(points.first(), points.last());
    }

    #[test]
    fn side_view_at_turns_the_teeth() {
        let spec = of_type(GearType::Helical);
        // side_view is side_view_at with tooth 0 at minus the twist at the lower face
        assert_eq!(side_view(&spec, [1.0, 2.0], 1.5), side_view_at(&spec, [1.0, 2.0], 1.5, -cyl_dims(&spec).row_twist_rad));
        // a spur gear turned by a quarter pitch shows its traces where an unturned one shows none
        let spur = spur(20, 2.0);
        let xs = |lower: f64| -> Vec<f64> { traces(&side_view_at(&spur, [0.0, 0.0], 1.0, lower)).iter().map(|t| t[0][0]).collect() };
        let pitch_r = cyl_dims(&spur).pitch_r;
        assert!(xs(0.0).iter().any(|x| x.abs() < 1e-9));
        let quarter = TAU / 20.0 / 4.0;
        assert!(xs(quarter).iter().any(|x| (x - pitch_r * quarter.sin()).abs() < 1e-9));
        assert!(xs(quarter).iter().all(|x| x.abs() > 1e-6));
    }

    #[test]
    fn turned_about_turns_round_the_centre() {
        let line = Item::Line { points: vec![[2.0, 1.0], [3.0, 1.0]], construction: true };
        let Item::Line { points, construction: true } = turned_about(line, [1.0, 1.0], FRAC_PI_2) else { panic!() };
        assert!((points[0][0] - 1.0).abs() < 1e-12 && (points[0][1] - 2.0).abs() < 1e-12, "{points:?}");
        assert!((points[1][0] - 1.0).abs() < 1e-12 && (points[1][1] - 3.0).abs() < 1e-12, "{points:?}");
        let a = turned_about(arc([0.0, 0.0], 1.0, 0.0, 30.0, false), [0.0, 0.0], FRAC_PI_2);
        assert_eq!(a, arc([0.0, 0.0], 1.0, 90.0, 120.0, false));
    }

    #[test]
    fn hidden_behind_takes_out_what_the_front_covers() {
        // a diamond in front of a horizontal line and of a polyline that passes behind it twice
        let front = [[0.0, -1.0], [1.0, 0.0], [0.0, 1.0], [-1.0, 0.0], [0.0, -1.0]];
        let line = Item::Line { points: vec![[-3.0, 0.0], [3.0, 0.0]], construction: false };
        let kept = hidden_behind(vec![line], &front);
        assert_eq!(
            kept,
            vec![
                Item::Line { points: vec![[-3.0, 0.0], [-1.0, 0.0]], construction: false },
                Item::Line { points: vec![[1.0, 0.0], [3.0, 0.0]], construction: false }
            ]
        );
        let zigzag = Item::Line { points: vec![[-2.0, 0.5], [0.0, 0.5], [0.0, 2.0], [0.5, 2.0]], construction: false };
        let kept = hidden_behind(vec![zigzag, label("x", [0.0, 0.0], Align::Left)], &front);
        assert_eq!(kept.len(), 3, "{kept:?}");
        let Item::Line { points, .. } = &kept[0] else { panic!() };
        assert_eq!(points, &vec![[-2.0, 0.5], [-0.5, 0.5]]);
        let Item::Line { points, .. } = &kept[1] else { panic!() };
        assert_eq!(points, &vec![[0.0, 1.0], [0.0, 2.0], [0.5, 2.0]]);
        assert!(matches!(kept[2], Item::Text { .. }));
        // either way round
        let back: Vec<P> = front.iter().rev().copied().collect();
        assert_eq!(hidden_behind(vec![Item::Line { points: vec![[-3.0, 0.0], [3.0, 0.0]], construction: false }], &back).len(), 2);
    }

    #[test]
    fn turn_arrow_points_along_the_turn() {
        for (from, to) in [(0.0, 90.0), (90.0, 0.0)] {
            let items = turn_arrow([0.0, 0.0], 10.0, from, to);
            assert_eq!(items[0], arc([0.0, 0.0], 10.0, 0.0, 90.0, false));
            let Item::Line { points, .. } = &items[1] else { panic!() };
            let tip = polar(10.0, to);
            assert!((points[1][0] - tip[0]).abs() < 1e-9 && (points[1][1] - tip[1]).abs() < 1e-9);
            // the barbs trail behind the tip, back along the arc
            let back = polar(10.0, (from + to) / 2.0);
            let d = |p: P| (p[0] - back[0]).hypot(p[1] - back[1]);
            assert!(d(points[0]) < d(points[1]) && d(points[2]) < d(points[1]));
        }
    }

    #[test]
    fn angle_dimension_spans_the_angle() {
        let items = angle_dimension([0.0, 0.0], 0.0, 20.0, 30.0, "20°");
        assert!(items.contains(&Item::Arc { centre: [0.0, 0.0], radius: 30.0, from_deg: 0.0, to_deg: 20.0, construction: false }));
        assert!(items.iter().any(|i| matches!(i, Item::Text { text, .. } if text == "20°")));
    }
}
