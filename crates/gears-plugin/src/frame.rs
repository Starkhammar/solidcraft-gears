//! Where a gear sits: an origin and a right-handed set of axes, z along the gear axis.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Axis {
    X,
    Y,
    Z,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub origin: [f64; 3],
    pub x: [f64; 3],
    pub y: [f64; 3],
    pub z: [f64; 3],
}

impl Frame {
    /// A frame at `origin` whose z is `axis`. Z: x = +X, y = +Y; X: x = +Y, y = +Z; Y: x = +Z, y = +X.
    pub fn new(origin: [f64; 3], axis: Axis) -> Frame {
        const X: [f64; 3] = [1.0, 0.0, 0.0];
        const Y: [f64; 3] = [0.0, 1.0, 0.0];
        const Z: [f64; 3] = [0.0, 0.0, 1.0];
        let (x, y, z) = match axis {
            Axis::Z => (X, Y, Z),
            Axis::X => (Y, Z, X),
            Axis::Y => (Z, X, Y),
        };
        Frame { origin, x, y, z }
    }

    /// This frame carried by a placement's transform: column-major, `m[column][row]`, the
    /// translation in the last column, as `component.list` gives an occurrence's transform.
    pub fn transformed(&self, m: &[[f64; 4]; 4]) -> Frame {
        let turn = |v: [f64; 3]| std::array::from_fn(|r| m[0][r] * v[0] + m[1][r] * v[1] + m[2][r] * v[2]);
        let o = turn(self.origin);
        Frame { origin: std::array::from_fn(|r| o[r] + m[3][r]), x: turn(self.x), y: turn(self.y), z: turn(self.z) }
    }

    /// The world point at frame coordinates `local`.
    pub fn point(&self, local: [f64; 3]) -> [f64; 3] {
        let [a, b, c] = local;
        std::array::from_fn(|i| self.origin[i] + a * self.x[i] + b * self.y[i] + c * self.z[i])
    }

    /// This frame turned by `angle` (radians) about its own z, through its origin:
    /// counter-clockwise seen from +z.
    pub fn turned(&self, angle: f64) -> Frame {
        let (s, c) = angle.sin_cos();
        let x = std::array::from_fn(|i| c * self.x[i] + s * self.y[i]);
        let y = std::array::from_fn(|i| c * self.y[i] - s * self.x[i]);
        Frame { x, y, ..*self }
    }

    /// This frame turned by `angle` (radians) about the line through `point` along the unit
    /// vector `dir`, by the right-hand rule.
    pub fn rotated_about(&self, point: [f64; 3], dir: [f64; 3], angle: f64) -> Frame {
        let (s, c) = angle.sin_cos();
        // Rodrigues: v cos + (k × v) sin + k (k · v)(1 − cos)
        let turn = |v: [f64; 3]| {
            let (k, d) = (cross(dir, v), dot(dir, v));
            std::array::from_fn(|i| v[i] * c + k[i] * s + dir[i] * d * (1.0 - c))
        };
        let o = turn(std::array::from_fn(|i| self.origin[i] - point[i]));
        Frame { origin: std::array::from_fn(|i| o[i] + point[i]), x: turn(self.x), y: turn(self.y), z: turn(self.z) }
    }

    /// This frame with its origin moved by `offset`.
    pub fn moved(&self, offset: [f64; 3]) -> Frame {
        Frame { origin: std::array::from_fn(|i| self.origin[i] + offset[i]), ..*self }
    }

    /// Whether every coordinate of the origin and the axes is within `tol` of `other`'s.
    pub fn approx_eq(&self, other: &Frame, tol: f64) -> bool {
        let near = |a: [f64; 3], b: [f64; 3]| (0..3).all(|i| (a[i] - b[i]).abs() <= tol);
        near(self.origin, other.origin) && near(self.x, other.x) && near(self.y, other.y) && near(self.z, other.z)
    }
}

pub fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// `occurrence.move`'s `to_matrix` (row-major 3×4: three rows, the translation last in each)
/// taking geometry built in `from` onto `to`: R = [to.x to.y to.z]·[from.x from.y from.z]ᵀ,
/// t = to.origin − R·from.origin.
pub fn placement_matrix(from: &Frame, to: &Frame) -> [f64; 12] {
    let r: [[f64; 3]; 3] =
        std::array::from_fn(|row| std::array::from_fn(|col| to.x[row] * from.x[col] + to.y[row] * from.y[col] + to.z[row] * from.z[col]));
    let mut m = [0.0; 12];
    for row in 0..3 {
        m[4 * row..4 * row + 3].copy_from_slice(&r[row]);
        m[4 * row + 3] = to.origin[row] - dot(r[row], from.origin);
    }
    m
}

/// The gear's stationary reference: z = `current.z`, x = `built.x` with its part along
/// `current.z` removed and normalised (`built.y` so treated when that is shorter than 1e-6),
/// y = z × x, origin `current.origin`.
pub fn reference_frame(built: &Frame, current: &Frame) -> Frame {
    let z = current.z;
    let square = |v: [f64; 3]| -> [f64; 3] {
        let d = dot(v, z);
        std::array::from_fn(|i| v[i] - d * z[i])
    };
    let mut x = square(built.x);
    if dot(x, x).sqrt() < 1e-6 {
        x = square(built.y);
    }
    let length = dot(x, x).sqrt();
    let x = x.map(|c| c / length);
    Frame { origin: current.origin, x, y: cross(z, x), z }
}

/// How far `current` has turned about its z from `reference` (radians, counter-clockwise seen
/// from +z): atan2(current.x · reference.y, current.x · reference.x).
pub fn rotation_in(reference: &Frame, current: &Frame) -> f64 {
    dot(current.x, reference.y).atan2(dot(current.x, reference.x))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn axes_are_right_handed() {
        for axis in [Axis::X, Axis::Y, Axis::Z] {
            let f = Frame::new([0.0; 3], axis);
            let cross = [
                f.x[1] * f.y[2] - f.x[2] * f.y[1],
                f.x[2] * f.y[0] - f.x[0] * f.y[2],
                f.x[0] * f.y[1] - f.x[1] * f.y[0],
            ];
            assert_eq!(cross, f.z, "{axis:?}");
        }
    }

    #[test]
    fn transformed_turns_and_moves_the_frame() {
        let f = Frame::new([30.0, 0.0, 5.0], Axis::Z);
        // 90 degrees about +Z, then 1 along +Z
        let m = [[0.0, 1.0, 0.0, 0.0], [-1.0, 0.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 1.0, 1.0]];
        let t = f.transformed(&m);
        assert_eq!(t, Frame { origin: [0.0, 30.0, 6.0], x: [0.0, 1.0, 0.0], y: [-1.0, 0.0, 0.0], z: [0.0, 0.0, 1.0] });
        let identity = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];
        assert_eq!(f.transformed(&identity), f);
    }

    fn close(a: [f64; 3], b: [f64; 3], tol: f64) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() < tol)
    }

    #[test]
    fn placement_matrix_turns_about_a_point() {
        let from = Frame::new([40.0, 0.0, 0.0], Axis::Z);
        let to = from.turned(9f64.to_radians());
        let (c, s) = (9f64.to_radians().cos(), 9f64.to_radians().sin());
        let m = placement_matrix(&from, &to);
        let expected = [c, -s, 0.0, 40.0 - 40.0 * c, s, c, 0.0, -40.0 * s, 0.0, 0.0, 1.0, 0.0];
        assert!((0..12).all(|i| (m[i] - expected[i]).abs() < 1e-12), "{m:?}");
        let p = from.point([1.0, 0.0, 0.0]);
        let moved: [f64; 3] = std::array::from_fn(|r| m[4 * r] * p[0] + m[4 * r + 1] * p[1] + m[4 * r + 2] * p[2] + m[4 * r + 3]);
        assert!(close(moved, to.point([1.0, 0.0, 0.0]), 1e-12), "{moved:?}");
    }

    #[test]
    fn rotated_about_tilts_the_axis() {
        let f = Frame::new([0.0; 3], Axis::Z).rotated_about([0.0, 0.0, 5.0], [1.0, 0.0, 0.0], (-45f64).to_radians());
        let h = std::f64::consts::FRAC_1_SQRT_2; // 0.707107
        assert!(close(f.z, [0.0, h, h], 1e-12), "{:?}", f.z);
        assert!(close(f.origin, [0.0, -3.535534, 1.464466], 1e-6), "{:?}", f.origin);
        assert!(close(cross(f.x, f.y), f.z, 1e-12) && dot(f.x, f.z).abs() < 1e-12);
    }

    #[test]
    fn moved_and_approx_eq() {
        let f = Frame::new([1.0, 2.0, 3.0], Axis::Y);
        let g = f.moved([0.5, 0.0, -1.0]);
        assert_eq!(g.origin, [1.5, 2.0, 2.0]);
        assert_eq!((g.x, g.y, g.z), (f.x, f.y, f.z));
        assert!(!f.approx_eq(&g, 1e-12) && f.approx_eq(&g, 1.1));
        assert!(f.approx_eq(&f.turned(1e-14), 1e-12) && !f.approx_eq(&f.turned(1e-6), 1e-12));
    }

    #[test]
    fn reference_and_rotation_of_a_turned_gear() {
        let built = Frame::new([30.0, 0.0, 0.0], Axis::Z);
        // 90 degrees about Z, through (30, 0, 0)
        let m = [[0.0, 1.0, 0.0, 0.0], [-1.0, 0.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [30.0, -30.0, 0.0, 1.0]];
        let current = built.transformed(&m);
        let reference = reference_frame(&built, &current);
        assert_eq!(reference, built);
        assert!((rotation_in(&reference, &current) - std::f64::consts::FRAC_PI_2).abs() < 1e-12);

        let built = Frame::new([0.0, 0.0, 0.0], Axis::X);
        let current = built.rotated_about([0.0; 3], built.z, 0.3);
        let reference = reference_frame(&built, &current);
        assert!(close(reference.x, [0.0, 1.0, 0.0], 1e-12), "{:?}", reference.x);
        assert!(reference.approx_eq(&built, 1e-12));
        assert!((rotation_in(&reference, &current) - 0.3).abs() < 1e-12);
    }

    #[test]
    fn reference_frame_squares_x_to_a_tilted_axis() {
        // the axis tilted about +Y by 30 degrees: x keeps its direction, made square to z
        let built = Frame::new([0.0; 3], Axis::Z);
        let current = built.rotated_about([0.0; 3], [0.0, 1.0, 0.0], 30f64.to_radians());
        let reference = reference_frame(&built, &current);
        assert_eq!(reference.z, current.z);
        assert!(dot(reference.x, reference.z).abs() < 1e-12 && (dot(reference.x, reference.x) - 1.0).abs() < 1e-12);
        assert!(close(cross(reference.z, reference.x), reference.y, 1e-12));
        // tilted by 90 degrees about +Y: x lies along z, so y is taken
        let current = built.rotated_about([0.0; 3], [0.0, 1.0, 0.0], std::f64::consts::FRAC_PI_2);
        let reference = reference_frame(&built, &current);
        assert!(close(reference.x, [0.0, 1.0, 0.0], 1e-12), "{:?}", reference.x);
    }

    #[test]
    fn point_maps_local_to_world() {
        let f = Frame::new([50.0, 1.0, 2.0], Axis::X);
        assert_eq!(f.point([1.0, 2.0, 3.0]), [53.0, 2.0, 4.0]);
    }
}
