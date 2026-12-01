//! Sizes of the centre features that the builder cuts and `GearSpec::validate` checks, so the two
//! cannot drift apart. Lengths in mm.

use crate::spec::{Bore, SetScrew};

/// Distance from the axis to a corner of a hex bore `across_flats` wide, with the oversize.
pub fn hex_corner_radius(across_flats: f64, oversize: f64) -> f64 {
    (across_flats + oversize) / 3f64.sqrt()
}

/// The bore's size as the size rules and the pockets use it, a diameter: the bore diameter of a
/// round or D bore, twice the corner radius (with the oversize) of a hex; 0 without a bore.
pub fn bore_size(bore: &Bore, oversize: f64) -> f64 {
    match *bore {
        Bore::None => 0.0,
        Bore::Round { d } | Bore::D { d, .. } => d,
        Bore::Hex { across_flats } => 2.0 * hex_corner_radius(across_flats, oversize),
    }
}

/// The diameter of the circle round the bore as it is cut, with the oversize; 0 without a bore.
pub fn bore_cut_diameter(bore: &Bore, oversize: f64) -> f64 {
    match *bore {
        Bore::None => 0.0,
        Bore::Round { d } | Bore::D { d, .. } => d + oversize,
        Bore::Hex { .. } => bore_size(bore, oversize),
    }
}

/// The radius of the largest circle about the axis inside the bore as it is cut, with the
/// oversize: a round bore's radius, the flat of a D bore, half a hex's size across the flats; 0
/// without a bore.
pub fn bore_inner_radius(bore: &Bore, oversize: f64) -> f64 {
    match *bore {
        Bore::None => 0.0,
        Bore::Round { d } => (d + oversize) / 2.0,
        Bore::D { d, flat_depth } => (d + oversize) / 2.0 - flat_depth,
        Bore::Hex { across_flats } => (across_flats + oversize) / 2.0,
    }
}

/// Distance from the axis to the bore's wall on the set screw's side, as the nut trap's slot is
/// centred from it: the radius of a round bore, the flat of a D bore (which faces the screw), and
/// for a hex the corner radius, although a flat of the hex faces the screw (its wall there is at
/// half the across-flats size): like every rule that sizes from a hex bore, the slot counts the
/// hex by its corners. 0 without a bore.
pub fn screw_side_wall(bore: &Bore, oversize: f64) -> f64 {
    match *bore {
        Bore::None => 0.0,
        Bore::Round { d } => (d + oversize) / 2.0,
        Bore::D { d, flat_depth } => (d + oversize) / 2.0 - flat_depth,
        Bore::Hex { across_flats } => hex_corner_radius(across_flats, oversize),
    }
}

/// A set screw's hole diameter (the screw cuts its own thread in plastic) and the nut slot's width
/// (the nut's width across flats) and thickness.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screw {
    pub hole_d: f64,
    pub nut_width: f64,
    pub nut_thickness: f64,
}

pub fn screw(size: &SetScrew) -> Option<Screw> {
    match size {
        SetScrew::None => None,
        SetScrew::M3 => Some(Screw { hole_d: 2.8, nut_width: 5.7, nut_thickness: 2.6 }),
        SetScrew::M4 => Some(Screw { hole_d: 3.7, nut_width: 7.2, nut_thickness: 3.4 }),
    }
}

/// The nut trap's slot seen along the gear axis: radially from `inner` to `outer` along the set
/// screw, centred in the hub wall, and `half_width` to each side of the screw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NutSlot {
    pub inner: f64,
    pub outer: f64,
    pub half_width: f64,
}

/// The slot for `screw`'s nut in the wall between `bore_wall` (see [`screw_side_wall`]) and the
/// hub radius `hub_r`.
pub fn nut_slot(screw: &Screw, bore_wall: f64, hub_r: f64) -> NutSlot {
    let middle = (bore_wall + hub_r) / 2.0;
    NutSlot {
        inner: middle - screw.nut_thickness / 2.0,
        outer: middle + screw.nut_thickness / 2.0,
        half_width: screw.nut_width / 2.0,
    }
}

impl NutSlot {
    /// Distance from the axis to the slot's outer corners, the part furthest out.
    pub fn outer_corner_radius(&self) -> f64 {
        self.outer.hypot(self.half_width)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-6, "{a} != {b}");
    }

    #[test]
    fn hex_corner_radius_includes_the_oversize() {
        close(hex_corner_radius(8.0, 0.0), 8.0 / 3f64.sqrt());
        close(hex_corner_radius(8.0, 0.2), 4.734272);
    }

    #[test]
    fn bore_sizes() {
        let hex = Bore::Hex { across_flats: 8.0 };
        close(bore_size(&hex, 0.2), 9.468544);
        close(bore_cut_diameter(&hex, 0.2), 9.468544);
        close(bore_size(&Bore::Round { d: 6.0 }, 0.2), 6.0);
        close(bore_cut_diameter(&Bore::Round { d: 6.0 }, 0.2), 6.2);
        close(bore_cut_diameter(&Bore::D { d: 6.0, flat_depth: 1.0 }, 0.2), 6.2);
        close(bore_size(&Bore::None, 0.2), 0.0);
        close(bore_cut_diameter(&Bore::None, 0.2), 0.0);
    }

    #[test]
    fn screw_side_walls() {
        close(screw_side_wall(&Bore::Round { d: 8.0 }, 0.2), 4.1);
        close(screw_side_wall(&Bore::D { d: 8.0, flat_depth: 1.5 }, 0.2), 2.6);
        close(screw_side_wall(&Bore::Hex { across_flats: 8.0 }, 0.2), 4.734272);
        close(screw_side_wall(&Bore::None, 0.2), 0.0);
    }

    #[test]
    fn nut_slot_is_centred_in_the_wall() {
        // centre-set-screw: bore 8 (no oversize), hub 18, M3: wall 4..9, slot 5.2..7.8
        let slot = nut_slot(&screw(&SetScrew::M3).unwrap(), 4.0, 9.0);
        close(slot.inner, 5.2);
        close(slot.outer, 7.8);
        close(slot.half_width, 2.85);
        close(slot.outer_corner_radius(), 7.8f64.hypot(2.85));
        assert_eq!(screw(&SetScrew::None), None);
    }
}
