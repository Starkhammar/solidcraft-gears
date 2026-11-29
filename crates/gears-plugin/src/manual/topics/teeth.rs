//! Teeth topics.

use gear_math::dims::cyl_dims;
use gear_math::limits::{PRESSURE_ANGLE_MAX, PRESSURE_ANGLE_MIN};
use gear_math::spec::{GearSpec, ShiftMode};

use crate::manual::draw::{angle_dimension, arc, leader, teeth_row};
use crate::manual::page::{num, Align, Item, Page, TEXT_HEIGHT};

/// Pressure angle: three rows of the same teeth (z18 module 10, no shift) at 14.5°, 20° and 25°,
/// their pitch points on one line, each with its tangent, its line of action and the angle between.
pub fn pressure_angle() -> Page {
    let pitch_line = 22.0;
    let mut picture = Vec::new();
    for (i, pa) in [14.5, 20.0, 25.0].into_iter().enumerate() {
        let spec = GearSpec { module: 10.0, teeth: 18, pressure_angle_deg: pa, shift: ShiftMode::None, ..GearSpec::default() };
        let d = cyl_dims(&spec);
        let c = [(i as f64 - 1.0) * 115.0, pitch_line - d.pitch_r];
        picture.push(teeth_row(&spec, c, 1.0, 0.0, -1, 1));
        picture.push(arc(c, d.pitch_r, 58.0, 122.0, true));
        picture.push(arc(c, d.base_r, 58.0, 122.0, true));
        // the pitch point on tooth 0's right flank, the tangent there and the line of action
        let phi = std::f64::consts::FRAC_PI_2 - d.tooth_thickness_t / (2.0 * d.pitch_r);
        let (u, t) = ([phi.cos(), phi.sin()], [phi.sin(), -phi.cos()]);
        let p = [c[0] + d.pitch_r * u[0], c[1] + d.pitch_r * u[1]];
        let a = pa.to_radians();
        let push = [t[0] * a.cos() - u[0] * a.sin(), t[1] * a.cos() - u[1] * a.sin()];
        let along = |dir: [f64; 2], l: f64| vec![[p[0] - l * dir[0], p[1] - l * dir[1]], [p[0] + l * dir[0], p[1] + l * dir[1]]];
        picture.push(Item::Line { points: along(t, 40.0), construction: true });
        picture.push(Item::Line { points: along(push, 40.0), construction: false });
        // the angle just past the next tooth, so that its value is clear of that tooth's flank
        let tangent_deg = t[1].atan2(t[0]).to_degrees();
        picture.extend(angle_dimension(p, tangent_deg - pa, tangent_deg, 36.0, &format!("{}°", num(pa))));
        picture.push(Item::Text {
            text: format!("{}°", num(pa)),
            at: [c[0], pitch_line + 36.0],
            height: TEXT_HEIGHT,
            align: Align::Centre,
        });
        // the middle row (the standard angle) names its lines and circles once: the lines at their
        // left ends, above the teeth; the circles at their right ends, below the next row's
        if i == 1 {
            let on = |r: f64, deg: f64| [c[0] + r * deg.to_radians().cos(), c[1] + r * deg.to_radians().sin()];
            let y = |dy: f64| pitch_line + dy;
            picture.extend(leader(along(t, 40.0)[0], [-50.0, y(12.0)], "Tangent", Align::Right));
            picture.extend(leader(along(push, 40.0)[0], [-50.0, y(24.0)], "Line of action", Align::Right));
            picture.extend(leader(on(d.pitch_r, 58.0), [52.0, y(-30.0)], "Pitch circle", Align::Left));
            picture.extend(leader(on(d.base_r, 58.0), [52.0, y(-38.0)], "Base circle", Align::Left));
        }
    }
    Page {
        picture,
        explanation: vec![
            "The angle between the line of action, along which the teeth push, and the pitch circle tangent.".into(),
            "A larger angle gives wider, stronger tooth roots, but pushes the shafts apart harder.".into(),
            "20° is the standard and the default. Gears that mesh must have the same pressure angle.".into(),
            format!("The plugin accepts {}° to {}°.", num(PRESSURE_ANGLE_MIN), num(PRESSURE_ANGLE_MAX)),
        ],
        see_also: vec![],
    }
}
