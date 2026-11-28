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

    #[test]
    fn point_maps_local_to_world() {
        let f = Frame::new([50.0, 1.0, 2.0], Axis::X);
        assert_eq!(f.point([1.0, 2.0, 3.0]), [53.0, 2.0, 4.0]);
    }
}
