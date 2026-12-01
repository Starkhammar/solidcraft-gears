//! The space each gear takes, for the warning that a new or rebuilt gear overlaps another: a
//! shape across its axis and a height along it, both in the gear's frame.

use crate::frame::{cross, dot, Frame};
use crate::mate::hub_height;
use gear_math::dims::{cyl_dims, ring_outer_radius};
use gear_math::rack::{rack_length, rack_shear};
use gear_math::spec::{GearSpec, GearType, WheelKind};
use gear_math::wheel_sections::outer_radius;
use gear_math::worm::{plain_wheel, thread};

/// A gear's shape across its axis, in its frame's x and y.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// A wheel: the disc of its tip circle about the origin.
    Disc { r: f64 },
    /// A ring gear: from the circle of its tooth tips to its outside radius.
    Annulus { inner: f64, outer: f64 },
    /// A rack: x from `from` to `to`, y from its back (`low`) to its tooth tips (`high`).
    Strip { from: f64, to: f64, low: f64, high: f64 },
}

/// A gear's bounds in its frame: `shape` across its z, `height` along it from its lower face up.
#[derive(Clone, Debug, PartialEq)]
pub struct Bounds {
    pub shape: Shape,
    pub height: f64,
}

/// The bounds of `spec`: a wheel's tip disc, as high as its face width and hub; a ring's annulus
/// from its tooth tips to its rim, its face width high; a rack's strip along its length from its
/// back (ha·m − H) to its tips (ha·m), its face width high; a helical rack's teeth lean along x by
/// its shear over the width, so its strip runs from min(0, shear) to length + max(0, shear). A
/// worm's disc is its thread's tip radius r_a1, as long as the worm (and its hub); a worm wheel's
/// its outer radius r_e (strong) or its tip radius (plain), its face width (and hub) high.
pub fn bounds(spec: &GearSpec) -> Bounds {
    match spec.gear_type {
        GearType::Ring => Bounds {
            shape: Shape::Annulus { inner: cyl_dims(spec).tip_r, outer: ring_outer_radius(spec) },
            height: spec.face_width,
        },
        GearType::Rack => {
            let tips = spec.addendum * spec.module;
            let shear = rack_shear(spec);
            let (from, to) = (shear.min(0.0), rack_length(spec) + shear.max(0.0));
            Bounds { shape: Shape::Strip { from, to, low: tips - spec.rack_height, high: tips }, height: spec.face_width }
        }
        // A worm: its thread's tip radius, as long as the worm and its hub.
        GearType::Worm => Bounds { shape: Shape::Disc { r: thread(spec).ra1 }, height: spec.face_width + hub_height(spec) },
        // A strong wheel reaches out to its outer radius r_e, a plain one to its tips.
        GearType::WormWheel => {
            let r = match spec.wheel_kind {
                WheelKind::Strong => outer_radius(spec),
                WheelKind::Plain => cyl_dims(&plain_wheel(spec)).tip_r,
            };
            Bounds { shape: Shape::Disc { r }, height: spec.face_width + hub_height(spec) }
        }
        GearType::Spur | GearType::Helical | GearType::Herringbone | GearType::DoubleHelical => {
            Bounds { shape: Shape::Disc { r: cyl_dims(spec).tip_r }, height: spec.face_width + hub_height(spec) }
        }
    }
}

/// Lengths closer than this do not count as overlapping, mm.
const TOUCH: f64 = 1e-6;

/// Whether the bounds of gear `a` at `fa` and gear `b` at `fb` overlap. Parallel axes (|fa.z ×
/// fb.z| ≤ 1e-9): their spans along the axis overlap and their shapes meet in the plane across
/// it, closer than 1e-6 not counting (two wheels: the tip discs closer than the radii summed;
/// a disc or annulus and an annulus: d < r + outer and d + r > inner, each way; a strip against a
/// disc or annulus when the rectangle comes within its outer radius and a corner lies beyond its
/// inner one; two strips when no edge direction of either separates the rectangles). Other
/// axes: their bounding spheres meet, which never misses an overlap.
pub fn shapes_overlap(fa: &Frame, a: &GearSpec, fb: &Frame, b: &GearSpec) -> bool {
    let (ba, bb) = (bounds(a), bounds(b));
    let c = cross(fa.z, fb.z);
    if dot(c, c).sqrt() > 1e-9 {
        let (ca, ra) = sphere(fa, &ba);
        let (cb, rb) = sphere(fb, &bb);
        let d: [f64; 3] = std::array::from_fn(|i| cb[i] - ca[i]);
        return dot(d, d).sqrt() < ra + rb - TOUCH;
    }
    let v: [f64; 3] = std::array::from_fn(|i| fb.origin[i] - fa.origin[i]);
    let along = dot(v, fa.z);
    // The other gear's span along this gear's axis: its axis may point either way.
    let reach = bb.height * dot(fb.z, fa.z).signum();
    let (low, high) = (along.min(along + reach), along.max(along + reach));
    if high <= 0.0 || low >= ba.height {
        return false;
    }
    // Both shapes in a's plane: a's at the origin on its own axes, b's moved and turned.
    let flat = |w: [f64; 3]| [dot(w, fa.x), dot(w, fa.y)];
    let here = Placed { origin: [0.0, 0.0], x: [1.0, 0.0], y: [0.0, 1.0], shape: ba.shape };
    let there = Placed { origin: flat(v), x: flat(fb.x), y: flat(fb.y), shape: bb.shape };
    meet(&here, &there)
}

/// A shape placed in a plane: its frame's origin and x and y directions there.
struct Placed {
    origin: [f64; 2],
    x: [f64; 2],
    y: [f64; 2],
    shape: Shape,
}

impl Placed {
    /// The radii a round shape spans about its origin; None for a strip.
    fn radii(&self) -> Option<(f64, f64)> {
        match self.shape {
            Shape::Disc { r } => Some((0.0, r)),
            Shape::Annulus { inner, outer } => Some((inner, outer)),
            Shape::Strip { .. } => None,
        }
    }

    /// A strip's four corners, in order round it.
    fn corners(&self) -> Option<[[f64; 2]; 4]> {
        let Shape::Strip { from, to, low, high } = self.shape else { return None };
        let at = |u: f64, w: f64| [self.origin[0] + u * self.x[0] + w * self.y[0], self.origin[1] + u * self.x[1] + w * self.y[1]];
        Some([at(from, low), at(to, low), at(to, high), at(from, high)])
    }
}

fn distance(p: [f64; 2], q: [f64; 2]) -> f64 {
    (p[0] - q[0]).hypot(p[1] - q[1])
}

/// Whether two placed shapes in one plane overlap (closer than [`TOUCH`] does not count).
fn meet(a: &Placed, b: &Placed) -> bool {
    match (a.radii(), b.radii(), a.corners(), b.corners()) {
        (Some((ia, ra)), Some((ib, rb)), _, _) => {
            let d = distance(a.origin, b.origin);
            d < ra + rb - TOUCH && d + ra > ib + TOUCH && d + rb > ia + TOUCH
        }
        (Some(round), None, _, Some(corners)) => strip_meets_round(&corners, a.origin, round),
        (None, Some(round), Some(corners), _) => strip_meets_round(&corners, b.origin, round),
        (None, None, Some(ca), Some(cb)) => !separated(&ca, &cb) && !separated(&cb, &ca),
        _ => unreachable!("a shape is round or a strip"),
    }
}

/// Whether the rectangle `corners` meets the round shape spanning radii `inner`..`outer` about
/// `centre`: it comes nearer the centre than `outer`, and a corner (its farthest point) lies
/// beyond `inner`.
fn strip_meets_round(corners: &[[f64; 2]; 4], centre: [f64; 2], (inner, outer): (f64, f64)) -> bool {
    let nearest = (0..4).map(|i| point_to_segment(centre, corners[i], corners[(i + 1) % 4])).fold(f64::INFINITY, f64::min);
    let nearest = if inside(corners, centre) { 0.0 } else { nearest };
    let farthest = corners.iter().map(|&c| distance(c, centre)).fold(0.0, f64::max);
    nearest < outer - TOUCH && farthest > inner + TOUCH
}

/// Whether `p` lies inside the convex quadrilateral `corners`.
fn inside(corners: &[[f64; 2]; 4], p: [f64; 2]) -> bool {
    let side = |i: usize| {
        let (a, b) = (corners[i], corners[(i + 1) % 4]);
        (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
    };
    let s: Vec<f64> = (0..4).map(side).collect();
    s.iter().all(|&v| v >= 0.0) || s.iter().all(|&v| v <= 0.0)
}

fn point_to_segment(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
    distance(p, [a[0] + t * dx, a[1] + t * dy])
}

/// Whether an edge direction of rectangle `a` separates it from rectangle `b` (their extents
/// along the edge's normal overlap by no more than [`TOUCH`]).
fn separated(a: &[[f64; 2]; 4], b: &[[f64; 2]; 4]) -> bool {
    (0..2).any(|i| {
        let (p, q) = (a[i], a[i + 1]);
        let length = distance(p, q);
        if length == 0.0 {
            return false;
        }
        let normal = [-(q[1] - p[1]) / length, (q[0] - p[0]) / length];
        let span = |r: &[[f64; 2]; 4]| {
            r.iter().map(|c| c[0] * normal[0] + c[1] * normal[1]).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)))
        };
        let ((alo, ahi), (blo, bhi)) = (span(a), span(b));
        ahi.min(bhi) - alo.max(blo) <= TOUCH
    })
}

/// The centre and radius of a sphere holding a gear's bounds at `frame`.
fn sphere(frame: &Frame, b: &Bounds) -> ([f64; 3], f64) {
    let h = b.height;
    match b.shape {
        Shape::Disc { r } | Shape::Annulus { outer: r, .. } => (frame.point([0.0, 0.0, h / 2.0]), (r * r + h * h / 4.0).sqrt()),
        Shape::Strip { from, to, low, high } => {
            let length = to - from;
            let centre = frame.point([(from + to) / 2.0, (low + high) / 2.0, h / 2.0]);
            (centre, (length * length + (high - low) * (high - low) + h * h).sqrt() / 2.0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::Axis;

    fn ring(teeth: u32) -> GearSpec {
        GearSpec { gear_type: GearType::Ring, teeth, ring_rim: 5.0, ..GearSpec::default() }
    }

    fn rack(teeth: u32) -> GearSpec {
        GearSpec { gear_type: GearType::Rack, teeth, rack_height: 12.0, ..GearSpec::default() }
    }

    /// The bounding cylinders as stage 2a and 2b Tasks 3 to 6 judged them (the reference for two
    /// wheels): the tip disc, or a ring's annulus, from the lower face to the top of the hub.
    fn cylinders_overlap(fa: &Frame, a: &GearSpec, fb: &Frame, b: &GearSpec) -> bool {
        let span = |s: &GearSpec| match s.gear_type {
            GearType::Ring => (cyl_dims(s).tip_r, ring_outer_radius(s)),
            _ => (0.0, cyl_dims(s).tip_r),
        };
        let ((ia, ra), (ib, rb)) = (span(a), span(b));
        let (ha, hb) = (a.face_width + hub_height(a), b.face_width + hub_height(b));
        let v: [f64; 3] = std::array::from_fn(|i| fb.origin[i] - fa.origin[i]);
        let c = cross(fa.z, fb.z);
        if dot(c, c).sqrt() > 1e-9 {
            let mid = |f: &Frame, h: f64| -> [f64; 3] { std::array::from_fn(|i| f.origin[i] + h / 2.0 * f.z[i]) };
            let (ma, mb) = (mid(fa, ha), mid(fb, hb));
            let d: [f64; 3] = std::array::from_fn(|i| mb[i] - ma[i]);
            let reach = |r: f64, h: f64| (r * r + h * h / 4.0).sqrt();
            return dot(d, d).sqrt() < reach(ra, ha) + reach(rb, hb) - 1e-6;
        }
        let along = dot(v, fa.z);
        let reach = hb * dot(fb.z, fa.z).signum();
        let (low, high) = (along.min(along + reach), along.max(along + reach));
        if high <= 0.0 || low >= ha {
            return false;
        }
        let across: [f64; 3] = std::array::from_fn(|i| v[i] - along * fa.z[i]);
        let d = dot(across, across).sqrt();
        d < ra + rb - 1e-6 && d + ra > ib + 1e-6 && d + rb > ia + 1e-6
    }

    #[test]
    fn bounds_of_each_type() {
        let hub = GearSpec { centre: gear_math::spec::Centre { hub: Some((12.0, 6.0)), ..GearSpec::default().centre }, ..GearSpec::default() };
        assert_eq!(bounds(&hub), Bounds { shape: Shape::Disc { r: 22.0 }, height: 16.0 });
        let b = bounds(&ring(60));
        assert_eq!(b.height, 10.0);
        let Shape::Annulus { inner, outer } = b.shape else { panic!("{b:?}") };
        assert!((inner - 58.0).abs() < 1e-9 && (outer - 67.5).abs() < 1e-9, "{inner} {outer}");
        let b = bounds(&rack(10));
        assert_eq!(b.height, 10.0);
        let Shape::Strip { from, to, low, high } = b.shape else { panic!("{b:?}") };
        assert!(from == 0.0 && (to - 62.831853).abs() < 1e-6 && (low + 10.0).abs() < 1e-12 && (high - 2.0).abs() < 1e-12, "{from} {to} {low} {high}");
    }

    /// The turntable's worm (tip radius 11.990074, 40 long) and its z40 wheel, 12 wide: strong out
    /// to r_e 42.985112, plain to its tips at r2 + m_n = 41.990074.
    #[test]
    fn bounds_of_a_worm_and_its_wheel() {
        let read = |v: serde_json::Value| crate::params::parse_create(&v).unwrap().spec;
        let disc = |b: Bounds| match b.shape {
            Shape::Disc { r } => (r, b.height),
            other => panic!("{other:?}"),
        };
        let (r, h) = disc(bounds(&read(serde_json::json!({"type": "worm"}))));
        assert!((r - 11.990074).abs() < 1e-6 && h == 40.0, "{r} {h}");
        let (_, h) = disc(bounds(&read(serde_json::json!({"type": "worm", "hub": true, "hub_diameter": 14}))));
        assert_eq!(h, 46.0);
        let wheel = |kind: &str| {
            crate::params::read_create(&serde_json::json!({"type": "worm_wheel", "teeth": 40, "face_width": 12, "pressure_angle": 25, "wheel_kind": kind}))
                .unwrap()
                .spec
        };
        let (r, h) = disc(bounds(&wheel("strong")));
        assert!((r - 42.985112).abs() < 1e-6 && h == 12.0, "{r} {h}");
        let (r, _) = disc(bounds(&wheel("plain")));
        assert!((r - 41.990074).abs() < 1e-6, "{r}");
    }

    #[test]
    fn shapes_overlap_cases() {
        let spur = GearSpec::default(); // tip radius 22
        let at = |x: f64, y: f64| Frame::new([x, y, 0.0], Axis::Z);
        let z60 = ring(60); // annulus 58 .. 67.5
        // a disc in the ring's hole, then into its teeth
        assert!(!shapes_overlap(&at(0.0, 0.0), &z60, &at(0.0, 0.0), &spur));
        assert!(!shapes_overlap(&at(0.0, 0.0), &spur, &at(0.0, 0.0), &z60));
        assert!(shapes_overlap(&at(0.0, 0.0), &z60, &at(40.0, 0.0), &spur));
        assert!(shapes_overlap(&at(40.0, 0.0), &spur, &at(0.0, 0.0), &z60));
        // two annuli far apart, side by side, and nested (one in the other's hole)
        assert!(!shapes_overlap(&at(0.0, 0.0), &z60, &at(200.0, 0.0), &z60));
        assert!(shapes_overlap(&at(0.0, 0.0), &z60, &at(134.0, 0.0), &z60));
        let z20 = GearSpec { ring_rim: 2.0, ..ring(20) }; // annulus 18 .. 24.5
        assert!(!shapes_overlap(&at(0.0, 0.0), &z60, &at(5.0, 0.0), &z20));
        assert!(!shapes_overlap(&at(5.0, 0.0), &z20, &at(0.0, 0.0), &z60));
        assert!(shapes_overlap(&at(0.0, 0.0), &z60, &at(40.0, 0.0), &z20));
        // a rack (0 .. 62.83 along x, -10 .. 2 across) at (20, -31.42), turned +90 degrees: x 18 .. 30
        let z10 = rack(10);
        let turned = Frame { origin: [20.0, -31.42, 0.0], x: [0.0, 1.0, 0.0], y: [-1.0, 0.0, 0.0], z: [0.0, 0.0, 1.0] };
        assert!(shapes_overlap(&turned, &z10, &at(0.0, 0.0), &spur));
        assert!(shapes_overlap(&at(0.0, 0.0), &spur, &turned, &z10));
        assert!(!shapes_overlap(&turned, &z10, &at(-40.0, 0.0), &spur));
        assert!(!shapes_overlap(&at(-40.0, 0.0), &spur, &turned, &z10));
        // under a ring's rim and in its hole; another rack beside it and across it
        assert!(shapes_overlap(&turned, &z10, &at(80.0, 0.0), &z60));
        assert!(!shapes_overlap(&turned, &z10, &at(-10.0, 0.0), &GearSpec { ring_rim: 10.0, ..ring(200) }));
        assert!(!shapes_overlap(&turned, &z10, &at(31.0, -40.0), &z10));
        assert!(shapes_overlap(&turned, &z10, &at(0.0, 0.0), &z10));
        // a helical rack's teeth lean along x by its shear over the width (left hand: +3.64 mm
        // at the top, right hand -3.64): its strip takes that in, at both ends
        let left = GearSpec { form: gear_math::spec::Form::Helical, hand: gear_math::spec::Hand::Left, helix_angle_deg: 20.0, ..rack(10) };
        let right = GearSpec { hand: gear_math::spec::Hand::Right, ..left.clone() };
        let Shape::Strip { from, to, .. } = bounds(&left).shape else { panic!() };
        assert!((from - 0.0).abs() < 1e-12 && (to - 70.503964).abs() < 1e-6, "{from} {to}");
        let Shape::Strip { from, to, .. } = bounds(&right).shape else { panic!() };
        assert!((from + 3.639702).abs() < 1e-6 && (to - 66.864261).abs() < 1e-6, "{from} {to}");
        // a disc 24 beyond the lower section's end (x 62.83 + 24) reaches the left rack's top teeth
        let beyond = at(62.831853 + 22.0 + 2.0, -5.0);
        assert!(shapes_overlap(&at(0.0, 0.0), &left, &beyond, &spur) && !shapes_overlap(&at(0.0, 0.0), &z10, &beyond, &spur));
        // a disc reaching only between the right rack's end (66.86) and the left rack's (70.50)
        let between = at(70.503964 + 22.0 - 1.5, -5.0);
        assert!(shapes_overlap(&at(0.0, 0.0), &left, &between, &spur) && !shapes_overlap(&at(0.0, 0.0), &right, &between, &spur));
        assert!(!shapes_overlap(&between, &spur, &at(0.0, 0.0), &right) && shapes_overlap(&between, &spur, &at(0.0, 0.0), &left));
        let before = at(-22.0 - 2.0, -5.0);
        assert!(shapes_overlap(&at(0.0, 0.0), &right, &before, &spur) && !shapes_overlap(&at(0.0, 0.0), &left, &before, &spur));
        // and its bounding sphere is of the whole box
        // (left: centre (35.25, -4, 5), radius 36.10; straight: (31.42, -4, 5), 32.37; the tilted
        // disc's sphere 22.56 about (90, -4, 5))
        let tilted_far = Frame::new([85.0, -4.0, 5.0], Axis::X);
        assert!(shapes_overlap(&at(0.0, 0.0), &left, &tilted_far, &spur) && !shapes_overlap(&at(0.0, 0.0), &z10, &tilted_far, &spur));
        // above a rack's width, nothing
        assert!(!shapes_overlap(&turned, &z10, &Frame::new([0.0, 0.0, 10.0], Axis::Z), &spur));
        // crossed axes: bounding spheres; a rack's of its whole box
        let tilted = Frame::new([0.0; 3], Axis::X);
        assert!(shapes_overlap(&at(0.0, 0.0), &z10, &tilted.moved([31.4, 0.0, 30.0]), &spur));
        assert!(!shapes_overlap(&at(0.0, 0.0), &z10, &tilted.moved([31.4, 0.0, 60.0]), &spur));
    }

    /// Two wheels (and a ring and a wheel) are judged exactly as their bounding cylinders were.
    #[test]
    fn wheels_overlap_as_their_cylinders_did() {
        let spec = GearSpec::default();
        let hub = GearSpec { centre: gear_math::spec::Centre { hub: Some((12.0, 6.0)), ..GearSpec::default().centre }, ..GearSpec::default() };
        let z60 = ring(60);
        let here = Frame::new([0.0; 3], Axis::Z);
        let tilted = Frame::new([0.0; 3], Axis::X);
        let down = Frame { z: [0.0, 0.0, -1.0], y: [0.0, -1.0, 0.0], ..here };
        let mut frames = vec![tilted.moved([35.0, 0.0, 5.0]), tilted.moved([41.0, 0.0, 5.0]), tilted.moved([85.0, 0.0, 5.0]), tilted.moved([91.0, 0.0, 5.0])];
        for x in [0.0, 35.0, 37.0, 40.0, 43.9, 44.5, 80.0, 85.0, 90.0, 134.0, 136.0] {
            for z in [-12.0, -10.0, -3.0, 0.0, 9.0, 12.0, 16.0] {
                frames.push(Frame::new([x, 0.0, z], Axis::Z));
                frames.push(down.moved([x, 0.0, z]));
            }
        }
        for (a, b) in [(&spec, &spec), (&hub, &spec), (&spec, &hub), (&z60, &spec), (&spec, &z60), (&z60, &z60), (&hub, &z60)] {
            for f in &frames {
                assert_eq!(shapes_overlap(&here, a, f, b), cylinders_overlap(&here, a, f, b), "{:?} {:?} at {f:?}", a.gear_type, b.gear_type);
            }
        }
    }
}
