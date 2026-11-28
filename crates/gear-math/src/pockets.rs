//! The pockets of the spoked and holed body styles. The builder cuts them with these formulas and
//! `GearSpec::validate` refuses specs they cannot make, so the two cannot drift apart.

use std::f64::consts::PI;

/// Space left between a pocket and the hub or bore, in mm.
pub const POCKET_CLEARANCE: f64 = 3.0;
/// Smallest hole the holes body style may cut, in mm.
pub const MIN_HOLE_DIAMETER: f64 = 2.0;
/// Narrowest ring the pockets of either body style may lie in, in mm.
pub const MIN_RING_WIDTH: f64 = 2.0;

/// Inner and outer radius of the ring the pockets lie in. `bore_size` and `hub_diameter` are 0
/// when absent.
pub fn pocket_radii(bore_size: f64, hub_diameter: f64, root_r: f64, rim_thickness: f64) -> (f64, f64) {
    (hub_diameter.max(bore_size) / 2.0 + POCKET_CLEARANCE, root_r - rim_thickness)
}

/// Diameter of each of `count` holes centred midway between `r_in` and `r_out`: the largest that
/// fits the ring, leaving 3 mm between neighbouring holes.
pub fn hole_diameter(r_in: f64, r_out: f64, count: u32) -> f64 {
    let r_mid = (r_in + r_out) / 2.0;
    (r_out - r_in).min(2.0 * r_mid * (PI / count as f64).sin() - 3.0)
}

/// Half the width of one spoke, in mm.
pub fn spoke_half_width(module: f64) -> f64 {
    3.0f64.max(1.5 * module) / 2.0
}

/// Angular span, in radians, of the pocket between two of `count` spokes at radius `r_in`, where
/// it is narrowest. Zero or negative when the spokes overlap there.
pub fn spoke_span(r_in: f64, module: f64, count: u32) -> f64 {
    let half = spoke_half_width(module);
    2.0 * PI / count as f64 - 2.0 * (half / r_in).min(1.0).asin()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn radii_use_the_larger_of_hub_and_bore() {
        assert_eq!(pocket_radii(5.0, 0.0, 17.5, 3.0), (5.5, 14.5));
        assert_eq!(pocket_radii(5.0, 12.0, 17.5, 3.0), (9.0, 14.5));
    }

    #[test]
    fn hole_diameter_is_limited_by_ring_width_or_neighbours() {
        // ring 3.5 wide, neighbours leave 14.99 - 3
        assert!((hole_diameter(11.0, 14.5, 5) - 3.5).abs() < 1e-12);
        // 12 holes at r_mid 10: 2 * 10 * sin(15 deg) - 3 = 2.176
        assert!((hole_diameter(5.5, 14.5, 12) - 2.1764).abs() < 1e-3);
        assert!(hole_diameter(5.5, 14.5, 12) < 9.0);
    }

    #[test]
    fn spoke_span_shrinks_with_count_and_inner_radius() {
        // 3 spokes of half-width 1.5 (module 2) at r 11: 120 deg - 2 asin(1.5/11)
        assert!((spoke_span(11.0, 2.0, 3) - (2.0 * PI / 3.0 - 2.0 * (1.5f64 / 11.0).asin())).abs() < 1e-12);
        // module 4: half-width 3; 12 spokes at r 7 overlap (30 deg < 2 asin(3/7) = 50.8 deg)
        assert!(spoke_span(7.0, 4.0, 12) < 0.0);
        assert!(spoke_span(2.0, 4.0, 12) < 0.0, "spoke wider than the radius");
        assert!(spoke_span(7.0, 2.0, 12) > 0.0);
    }

    #[test]
    fn spoke_half_width_has_a_floor() {
        assert_eq!(spoke_half_width(2.0), 1.5);
        assert_eq!(spoke_half_width(4.0), 3.0);
    }
}
