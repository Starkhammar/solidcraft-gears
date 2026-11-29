//! The rack: a gear of infinite radius. Lengths in mm.
//!
//! A rack lies along +x from its origin with its teeth towards +y; the reference line is y = 0
//! and its back is at y = addendum - height. It starts and ends at the middle of a tooth space:
//! space k is centred at x = k * pitch (k = 0..=teeth) at the lower face.

use crate::dims::cyl_dims;
use crate::spec::{GearSpec, Hand};
use std::f64::consts::PI;

/// The transverse pitch, pi m_t.
pub fn rack_pitch(rack: &GearSpec) -> f64 {
    PI * cyl_dims(rack).m_t
}

/// The rack's length: teeth times the pitch.
pub fn rack_length(rack: &GearSpec) -> f64 {
    rack.teeth as f64 * rack_pitch(rack)
}

/// The rack's outline at its lower face, closed (the first point repeated last): along the
/// toothed side from x = 0 to its length, then down to its back and along it back to x = 0.
pub fn rack_points(rack: &GearSpec) -> Vec<[f64; 2]> {
    let d = cyl_dims(rack);
    let m = rack.module;
    let (p, s, tan) = (rack_pitch(rack), d.tooth_thickness_t, d.alpha_t.tan());
    let (tip_y, root_y) = (rack.addendum * m, -rack.dedendum * m);
    let half_tip = s / 2.0 - rack.addendum * m * tan;
    let half_root = s / 2.0 + rack.dedendum * m * tan;
    let length = rack_length(rack);
    let back_y = tip_y - rack.rack_height;
    let mut points = Vec::with_capacity(4 * rack.teeth as usize + 5);
    points.push([0.0, root_y]);
    for k in 0..rack.teeth {
        let c = (k as f64 + 0.5) * p;
        points.extend([[c - half_root, root_y], [c - half_tip, tip_y], [c + half_tip, tip_y], [c + half_root, root_y]]);
    }
    points.extend([[length, root_y], [length, back_y], [0.0, back_y], [0.0, root_y]]);
    points
}

/// The area of [`rack_points`]: the bar below the roots and `teeth` trapezoids.
pub fn rack_area(rack: &GearSpec) -> f64 {
    let d = cyl_dims(rack);
    let m = rack.module;
    let (ha, hf) = (rack.addendum, rack.dedendum);
    let teeth_height = (ha + hf) * m;
    rack_length(rack) * (rack.rack_height - teeth_height)
        + rack.teeth as f64 * teeth_height * (d.tooth_thickness_t - (ha - hf) * m * d.alpha_t.tan())
}

/// How far along x the top face's teeth lie from the lower face's: +w tan(beta) for a left hand,
/// -w tan(beta) for a right hand, 0 for a straight rack.
pub fn rack_shear(rack: &GearSpec) -> f64 {
    let slant = rack.face_width * rack.helix_rad().tan();
    match rack.hand {
        Hand::Left => slant,
        // 0 - slant, not -slant: a straight rack's shear is +0, never -0.
        Hand::Right => 0.0 - slant,
    }
}

/// The x of tooth space k's centre at the rack's mid-width.
pub fn rack_space_x(rack: &GearSpec, k: u32) -> f64 {
    k as f64 * rack_pitch(rack) + rack_shear(rack) / 2.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dims::cyl_dims;
    use crate::spec::{Form, GearSpec, GearType, Hand};

    fn rack(f: impl FnOnce(&mut GearSpec)) -> GearSpec {
        let mut s = GearSpec { gear_type: GearType::Rack, teeth: 10, rack_height: 12.0, ..GearSpec::default() };
        s.print.root_fillet = false;
        f(&mut s);
        s
    }

    fn close_to(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() < tol, "{a} != {b} (tolerance {tol})");
    }

    /// The signed area and the centroid of a closed polygon (first point repeated last).
    fn shoelace(points: &[[f64; 2]]) -> (f64, [f64; 2]) {
        let (mut a, mut cx, mut cy) = (0.0, 0.0, 0.0);
        for w in points.windows(2) {
            let cross = w[0][0] * w[1][1] - w[1][0] * w[0][1];
            a += cross;
            cx += (w[0][0] + w[1][0]) * cross;
            cy += (w[0][1] + w[1][1]) * cross;
        }
        (a / 2.0, [cx / (3.0 * a), cy / (3.0 * a)])
    }

    #[test]
    fn outline_area_centroid_and_points() {
        let straight = rack(|_| {});
        let points = rack_points(&straight);
        assert_eq!(points.len(), 45);
        assert_eq!(points[0], [0.0, -2.5]);
        assert_eq!(points.last(), points.first());
        let (area, centroid) = shoelace(&points);
        close_to(area.abs(), 618.5499, 1e-4);
        close_to(rack_area(&straight), 618.5499, 1e-4);
        close_to(rack_area(&straight), area.abs(), 1e-9);
        close_to(centroid[0], 31.415927, 1e-6);
        close_to(centroid[1], -4.910435, 1e-6);
        close_to(rack_length(&straight), 62.831853, 1e-6);
        close_to(cyl_dims(&straight).tip_land, 1.635712, 1e-6);
        assert_eq!(rack_shear(&straight), 0.0);
        close_to(rack_space_x(&straight, 3), 3.0 * rack_pitch(&straight), 1e-12);
        // teeth towards +y up to the addendum, the back at addendum - height
        let top = points.iter().map(|p| p[1]).fold(f64::MIN, f64::max);
        let bottom = points.iter().map(|p| p[1]).fold(f64::MAX, f64::min);
        close_to(top, 2.0, 1e-12);
        close_to(bottom, -10.0, 1e-12);

        let left = rack(|s| { s.form = Form::Helical; s.hand = Hand::Left });
        close_to(rack_pitch(&left), 6.686426, 1e-6);
        let (area, centroid) = shoelace(&rack_points(&left));
        close_to(area.abs(), 658.3915, 1e-4);
        close_to(rack_area(&left), 658.3915, 1e-4);
        close_to(centroid[0], 33.432131, 1e-6);
        close_to(centroid[1], -4.909412, 1e-6);
        close_to(rack_shear(&left), 3.639702, 1e-6);
        close_to(rack_shear(&GearSpec { hand: Hand::Right, ..left.clone() }), -3.639702, 1e-6);
        close_to(rack_space_x(&left, 5), 35.251982, 1e-6);

        let long = rack(|s| { s.module = 1.0; s.teeth = 200 });
        let points = rack_points(&long);
        assert_eq!(points.len(), 805);
        let (area, centroid) = shoelace(&points);
        close_to(area.abs(), 6851.4107, 1e-4);
        close_to(rack_area(&long), 6851.4107, 1e-4);
        close_to(centroid[0], 314.159265, 1e-6);
        close_to(rack_length(&long), 628.318531, 1e-6);
    }
}
