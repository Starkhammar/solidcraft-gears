//! Where the page goes: beside the design's bodies, never over or under them. Seen from the top
//! camera the page lies on world XY, so what matters is the plan (x, y): when the page at the
//! origin, with a margin of a tenth of its width, would cover a body's plan box, it is moved just
//! clear of the bodies' box on the side that keeps it nearest the origin. An empty design keeps
//! the page at the origin.
//!
//! The bodies' plan box costs no host call for the plugin's own gears: their bounds
//! ([`crate::bounds`]) where they stand ([`crate::edit_rules::gear_frames`]), from the
//! `component.list` the manual reads anyway. Any other body (the user's own, a second placement
//! of a gear's component) is measured by bisecting with `inspect.measure {within, names_only}`,
//! which tells whether any body meets a box (commands.md, "The manual").

use serde_json::{json, Value};

use super::page::PAGE;
use crate::bounds::{bounds, Shape};
use crate::build::assembly::find_component;
use crate::edit_rules::gear_frames;
use crate::frame::Frame;
use crate::host::{Host, HostError};
use crate::store::Store;
use gear_math::spec::GearSpec;

/// An axis-aligned box in plan, world mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlanBox {
    pub min: [f64; 2],
    pub max: [f64; 2],
}

impl PlanBox {
    pub fn union(self, other: PlanBox) -> PlanBox {
        PlanBox {
            min: [self.min[0].min(other.min[0]), self.min[1].min(other.min[1])],
            max: [self.max[0].max(other.max[0]), self.max[1].max(other.max[1])],
        }
    }

    /// Whether the two share more than an edge.
    pub fn overlaps(self, other: PlanBox) -> bool {
        (0..2).all(|i| self.min[i] < other.max[i] && other.min[i] < self.max[i])
    }

    pub fn moved(self, by: [f64; 2]) -> PlanBox {
        PlanBox { min: [self.min[0] + by[0], self.min[1] + by[1]], max: [self.max[0] + by[0], self.max[1] + by[1]] }
    }

    fn of(points: impl IntoIterator<Item = [f64; 3]>) -> PlanBox {
        let mut b = PlanBox { min: [f64::INFINITY; 2], max: [f64::NEG_INFINITY; 2] };
        for p in points {
            for (i, v) in p.into_iter().take(2).enumerate() {
                b.min[i] = b.min[i].min(v);
                b.max[i] = b.max[i].max(v);
            }
        }
        b
    }
}

/// The clear space between the page and the bodies: a tenth of the page's width.
pub const MARGIN: f64 = (PAGE.max[0] - PAGE.min[0]) / 10.0;

fn at(f: &Frame, x: f64, y: f64, z: f64) -> [f64; 3] {
    [0, 1, 2].map(|i| f.origin[i] + x * f.x[i] + y * f.y[i] + z * f.z[i])
}

/// The plan box of gear `spec` standing at `frame`: a disc (a wheel's tips, a ring's outside) at
/// both ends of its height, or a rack's strip's eight corners.
pub fn gear_box(frame: &Frame, spec: &GearSpec) -> PlanBox {
    let b = bounds(spec);
    match b.shape {
        Shape::Disc { r } | Shape::Annulus { outer: r, .. } => {
            let mut boxes = [0.0, b.height].map(|z| {
                let c = at(frame, 0.0, 0.0, z);
                // a circle of radius r square to z reaches r √(1 − z_i²) along world axis i
                let reach = [0, 1].map(|i| r * (1.0 - frame.z[i] * frame.z[i]).max(0.0).sqrt());
                PlanBox { min: [c[0] - reach[0], c[1] - reach[1]], max: [c[0] + reach[0], c[1] + reach[1]] }
            });
            let [a, c] = &mut boxes;
            a.union(*c)
        }
        Shape::Strip { from, to, low, high } => {
            let corners = [from, to].into_iter().flat_map(|x| [low, high].into_iter().flat_map(move |y| [0.0, b.height].map(|z| (x, y, z))));
            PlanBox::of(corners.map(|(x, y, z)| at(frame, x, y, z)))
        }
    }
}

/// The page's plan box when drawn about the origin on `plane` (`{origin, x_dir, y_dir}`).
pub fn page_box(plane: &Value) -> PlanBox {
    let v = |k: &str| -> [f64; 3] { [0, 1, 2].map(|i| plane[k][i].as_f64().unwrap_or(0.0)) };
    let (o, x, y) = (v("origin"), v("x_dir"), v("y_dir"));
    let corners = [PAGE.min[0], PAGE.max[0]]
        .into_iter()
        .flat_map(|u| [PAGE.min[1], PAGE.max[1]].map(|w| [0, 1, 2].map(|i| o[i] + u * x[i] + w * y[i])));
    PlanBox::of(corners)
}

/// How far to move the page (world x, y) so that its plan box `page`, with [`MARGIN`] around it,
/// is clear of `bodies`: nothing when it already is; otherwise beside the bodies' box on the
/// side (right, left, above or below in plan) with the shortest move, the page's other
/// coordinate staying at the origin's.
pub fn page_offset(page: PlanBox, bodies: Option<PlanBox>) -> [f64; 2] {
    let Some(u) = bodies else { return [0.0, 0.0] };
    let grown = PlanBox { min: [page.min[0] - MARGIN, page.min[1] - MARGIN], max: [page.max[0] + MARGIN, page.max[1] + MARGIN] };
    if !grown.overlaps(u) {
        return [0.0, 0.0];
    }
    let candidates = [
        [u.max[0] + MARGIN - page.min[0], 0.0],
        [u.min[0] - MARGIN - page.max[0], 0.0],
        [0.0, u.max[1] + MARGIN - page.min[1]],
        [0.0, u.min[1] - MARGIN - page.max[1]],
    ];
    candidates.into_iter().min_by(|a, b| a[0].hypot(a[1]).total_cmp(&b[0].hypot(b[1]))).expect("four candidates")
}

/// The plan box of every body in the design, or none when it holds none. The plugin's own gears
/// from their bounds; when any other body is there (a body outside a gear's component, or a
/// component placed more than once), the whole design's box by [`queried_box`].
pub fn design_box(host: &mut dyn Host, list: &Value, store: &Store) -> Result<Option<PlanBox>, HostError> {
    let ids: Vec<String> = store.gears.keys().cloned().collect();
    let frames = gear_frames(list, store, &ids);
    let gear_components: Vec<u64> =
        frames.keys().filter_map(|id| find_component(list, id, &store.gears[id]).ok()?["id"].as_u64()).collect();
    let mut known = true;
    let mut any = false;
    for c in list["components"].as_array().into_iter().flatten() {
        let bodies = c["bodies"].as_array().is_some_and(|b| !b.is_empty());
        if !bodies {
            continue;
        }
        any = true;
        let placements = c["occurrences"].as_array().map_or(0, Vec::len);
        if !c["id"].as_u64().is_some_and(|id| gear_components.contains(&id)) || placements != 1 {
            known = false;
        }
    }
    if !any {
        return Ok(None);
    }
    if !known {
        return queried_box(host);
    }
    Ok(frames.iter().map(|(id, f)| gear_box(f, &store.gears[id].spec)).reduce(PlanBox::union))
}

/// Farther than any design reaches, mm.
const FAR: f64 = 1.0e5;
/// How finely [`queried_box`] finds each side, mm.
const STEP: f64 = 4.0;

/// Whether any body meets the plan box `b` (any height).
fn any_body(host: &mut dyn Host, b: PlanBox) -> Result<bool, HostError> {
    let reply = host.run(
        "inspect.measure",
        json!({"within": {"min": [b.min[0], b.min[1], -FAR], "max": [b.max[0], b.max[1], FAR]}, "names_only": true}),
    )?;
    Ok(reply["bodies"].as_array().is_some_and(|b| !b.is_empty()))
}

/// The plan box of all bodies, found with `inspect.measure {within, names_only}` alone: whether
/// any body is there at all, then each side by doubling away from 64 mm until the answer turns,
/// and halving back to [`STEP`] (about a dozen calls a side). It errs outwards.
pub fn queried_box(host: &mut dyn Host) -> Result<Option<PlanBox>, HostError> {
    let all = PlanBox { min: [-FAR, -FAR], max: [FAR, FAR] };
    if !any_body(host, all)? {
        return Ok(None);
    }
    let mut found = [0.0; 4];
    // side k: axis k % 2, upwards (max) when k < 2; the half-plane beyond t on that side
    for (k, side) in found.iter_mut().enumerate() {
        let (axis, up) = (k % 2, k < 2);
        let beyond = |t: f64| {
            let mut b = all;
            if up {
                b.min[axis] = t;
            } else {
                b.max[axis] = t;
            }
            b
        };
        let sign = if up { 1.0 } else { -1.0 };
        // g(s): a body lies beyond sign × s; true for small s, false for large ones. The side is
        // the boundary: found by doubling away from 64 mm either way, then halving to STEP.
        let mut g = |s: f64| any_body(host, beyond(sign * s));
        let (mut lo, mut hi);
        if g(64.0)? {
            lo = 64.0;
            hi = 128.0;
            while hi < FAR && g(hi)? {
                lo = hi;
                hi *= 2.0;
            }
        } else {
            hi = 64.0;
            let mut d = 64.0;
            lo = hi - d;
            while lo > -FAR && !g(lo)? {
                hi = lo;
                d *= 2.0;
                lo = hi - d;
            }
        }
        while hi - lo > STEP {
            let mid = (lo + hi) / 2.0;
            if g(mid)? {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        *side = sign * hi;
    }
    Ok(Some(PlanBox { min: [found[2], found[3]], max: [found[0], found[1]] }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::FakeHost;

    fn plan(min: [f64; 2], max: [f64; 2]) -> PlanBox {
        PlanBox { min, max }
    }

    #[test]
    fn a_page_clear_of_the_bodies_stays_at_the_origin() {
        let page = plan([-180.0, -112.5], [180.0, 112.5]);
        assert_eq!(page_offset(page, None), [0.0, 0.0]);
        assert_eq!(page_offset(page, Some(plan([300.0, 0.0], [320.0, 10.0]))), [0.0, 0.0]);
    }

    #[test]
    fn a_page_over_a_gear_moves_beside_it_on_the_nearest_side() {
        let page = plan([-180.0, -112.5], [180.0, 112.5]);
        // a gear of 44 mm at the origin: above or below is the shortest move (112.5 + 22 + 36)
        let gear = plan([-22.0, -22.0], [22.0, 22.0]);
        let by = page_offset(page, Some(gear));
        assert_eq!(by, [0.0, 22.0 + MARGIN + 112.5]);
        let moved = page.moved(by);
        assert!(!moved.overlaps(gear) && moved.min[1] - gear.max[1] >= MARGIN - 1e-9);
        // a long train along x: still above it
        let train = plan([-30.0, -25.0], [400.0, 25.0]);
        let by = page_offset(page, Some(train));
        assert!(by[0] == 0.0 && !page.moved(by).overlaps(train));
        // a tall column at the left: to its right
        let column = plan([-200.0, -500.0], [-150.0, 500.0]);
        let by = page_offset(page, Some(column));
        assert_eq!(by, [-150.0 + MARGIN + 180.0, 0.0]);
    }

    #[test]
    fn a_gear_box_follows_its_axis() {
        let spec = crate::params::parse_create(&json!({})).unwrap().spec;
        let flat = gear_box(&Frame::new([10.0, 0.0, 0.0], crate::frame::Axis::Z), &spec);
        assert!((flat.max[0] - 32.0).abs() < 1e-9 && (flat.min[1] + 22.0).abs() < 1e-9, "{flat:?}");
        // standing on X: its face width (and hub) along x, its tips along y
        let standing = gear_box(&Frame::new([0.0, 0.0, 0.0], crate::frame::Axis::X), &spec);
        assert!((standing.max[0] - 10.0).abs() < 1e-9 && standing.min[0].abs() < 1e-9, "{standing:?}");
        assert!((standing.max[1] - 22.0).abs() < 1e-9, "{standing:?}");
    }

    #[test]
    fn the_iso_page_has_a_wider_plan() {
        let iso = page_box(&super::super::render::page_plane(super::super::render::PageView::IsoHome));
        let top = page_box(&super::super::render::page_plane(super::super::render::PageView::TopCamera));
        assert_eq!(top, plan([-180.0, -112.5], [180.0, 112.5]));
        assert!(iso.max[0] > 150.0 && iso.max[1] > 150.0, "{iso:?}");
    }

    #[test]
    fn queried_box_finds_the_bodies_to_its_step() {
        let mut host = FakeHost::default();
        assert_eq!(queried_box(&mut host).unwrap(), None);
        host.root_bodies.push(("Plate".into(), [-41.0, -7.0, 230.0, 19.0]));
        host.root_bodies.push(("Post".into(), [500.0, 400.0, 510.0, 410.0]));
        let b = queried_box(&mut host).unwrap().unwrap();
        for (got, want) in [(b.min[0], -41.0), (b.min[1], -7.0), (b.max[0], 510.0), (b.max[1], 410.0)] {
            assert!((got - want).abs() <= STEP, "{b:?}");
        }
        // outwards: the box holds the bodies
        assert!(b.min[0] <= -41.0 && b.min[1] <= -7.0 && b.max[0] >= 510.0 && b.max[1] >= 410.0);
        assert!(host.calls.len() < 60, "{}", host.calls.len());
    }
}
