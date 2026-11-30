//! Pure drawing helpers for the manual's pages: true gear outlines from `gear-math`, dimension
//! lines with arrowheads, labels and leaders. Points in page mm; turns in radians,
//! counter-clockwise.

use std::f64::consts::FRAC_PI_2;

use gear_math::mesh_check::gear_outline;
use gear_math::spec::GearSpec;
use serde_json::json;

use super::page::{Align, Item, LABEL_HEIGHT, P};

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
pub fn dialog_default() -> GearSpec {
    crate::params::read_create(&json!({})).expect("the dialog's defaults are readable").spec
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
fn arrowhead(tip: P, dir: P) -> Item {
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

#[cfg(test)]
mod tests {
    use super::*;
    use gear_math::spec::ShiftMode;

    fn spur(teeth: u32, module: f64) -> GearSpec {
        GearSpec { teeth, module, ..GearSpec::default() }
    }

    #[test]
    fn dialog_default_is_spur_m2_z20() {
        let s = dialog_default();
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
    fn angle_dimension_spans_the_angle() {
        let items = angle_dimension([0.0, 0.0], 0.0, 20.0, 30.0, "20°");
        assert!(items.contains(&Item::Arc { centre: [0.0, 0.0], radius: 30.0, from_deg: 0.0, to_deg: 20.0, construction: false }));
        assert!(items.iter().any(|i| matches!(i, Item::Text { text, .. } if text == "20°")));
    }
}
