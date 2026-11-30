//! Teeth topics.

use std::f64::consts::{FRAC_PI_2, PI};

use gear_math::dims::{cyl_dims, stated_least_ring_backlash, undercut_free_shift};
use gear_math::limits::{ADDENDUM_MAX, BACKLASH_MAX, CHAMFER_PER_MODULE, DEDENDUM_MAX, DEDENDUM_OVER_ADDENDUM};
use gear_math::limits::{MODULE_MAX, MODULE_MIN, PRESSURE_ANGLE_MAX, PRESSURE_ANGLE_MIN, SHIFT_MAX, SHIFT_MIN};
use gear_math::limits::{SMALL_MODULE, TEETH_MAX, TEETH_MIN};
use gear_math::mesh::parallel_geometry;
use gear_math::phase::external_phase;
use gear_math::spec::{GearSpec, ShiftMode};

use crate::manual::draw::{angle_dimension, arc, circle, dialog_default, dimension, gap_dimension, gear, label};
use crate::manual::draw::{leader, narrow_dimension, radial_dimension, teeth_row, ARROW_LENGTH};
use crate::manual::page::{num, Align, Item, Page, P, LABEL_HEIGHT, TEXT_HEIGHT};

/// Where three variants stand side by side, and where two do.
const THREE: [f64; 3] = [-115.0, 0.0, 115.0];
const TWO: [f64; 2] = [-85.0, 85.0];

fn on(centre: P, radius: f64, deg: f64) -> P {
    let a = deg.to_radians();
    [centre[0] + radius * a.cos(), centre[1] + radius * a.sin()]
}

fn line(points: Vec<P>) -> Item {
    Item::Line { points, construction: false }
}

/// A dimension's items with its label moved: its top at `at`, aligned by `align`.
fn relabelled(items: Vec<Item>, to: P, how: Align) -> Vec<Item> {
    items
        .into_iter()
        .map(|item| match item {
            Item::Text { text, height, .. } => Item::Text { text, at: to, height, align: how },
            other => other,
        })
        .collect()
}

/// The fewest teeth a standard gear (addendum 1, 20°) has without undercut, unshifted.
pub(super) fn least_undercut_free_teeth() -> Result<u32, String> {
    (TEETH_MIN..=TEETH_MAX)
        .find(|&z| undercut_free_shift(1.0, z, 20f64.to_radians(), 0.0) <= 0.0)
        .ok_or_else(|| "no tooth count is free of undercut".to_string())
}

fn module_gears() -> Result<[GearSpec; 3], String> {
    let base = dialog_default()?;
    Ok([2.0, 3.0, 4.0].map(|m| GearSpec { teeth: 12, module: m, ..base.clone() }))
}

/// The smallest count is the least that draws no warning at module 2 (8 and 9 have thin tips).
fn teeth_gears() -> Result<[GearSpec; 3], String> {
    let base = dialog_default()?;
    Ok([10, 16, 24].map(|teeth| GearSpec { teeth, ..base.clone() }))
}

fn pressure_angle_gears() -> [GearSpec; 3] {
    [14.5, 20.0, 25.0].map(|pa| GearSpec {
        module: 10.0,
        teeth: 18,
        pressure_angle_deg: pa,
        shift: ShiftMode::None,
        ..GearSpec::default()
    })
}

fn addendum_dedendum_gears() -> Result<[GearSpec; 2], String> {
    let base = dialog_default()?;
    Ok([(1.0, 1.25), (0.8, 1.0)].map(|(addendum, dedendum)| GearSpec { teeth: 18, module: 10.0, addendum, dedendum, ..base.clone() }))
}

/// Manual 0.6: 0.8 brings these teeth to a point (refused), 0.65 already warns of a thin tip.
fn profile_shift_gears() -> Result<[GearSpec; 3], String> {
    let base = dialog_default()?;
    Ok([ShiftMode::None, ShiftMode::Auto, ShiftMode::Manual(0.6)].map(|shift| GearSpec { teeth: 10, module: 8.0, shift, ..base.clone() }))
}

fn backlash_gears() -> Result<[GearSpec; 3], String> {
    let base = dialog_default()?;
    Ok([0.0, 0.1, 0.3].map(|b| {
        let mut spec = GearSpec { teeth: 20, module: 1.0, ..base.clone() };
        spec.print.backlash = b;
        spec
    }))
}

fn root_fillet_gears() -> Result<[GearSpec; 2], String> {
    let base = dialog_default()?;
    Ok([false, true].map(|fillet| {
        let mut spec = GearSpec { teeth: 12, module: 10.0, ..base.clone() };
        spec.print.root_fillet = fillet;
        spec
    }))
}

/// 0.75 mm the largest: a chamfer stays below 0.4 module, 0.8 mm at module 2.
fn tooth_chamfer_gears() -> Result<[GearSpec; 3], String> {
    let base = dialog_default()?;
    Ok([0.0, 0.5, 0.75].map(|chamfer| {
        let mut spec = base.clone();
        spec.print.tooth_chamfer = chamfer;
        spec
    }))
}

/// Every gear the teeth pages draw, by topic (a test checks them against the rules).
#[cfg(test)]
pub(super) fn drawn_gears() -> Vec<(&'static str, GearSpec)> {
    let mut all = Vec::new();
    let mut add = |id: &'static str, specs: &[GearSpec]| all.extend(specs.iter().map(|s| (id, s.clone())));
    add("module", &module_gears().unwrap());
    add("teeth", &teeth_gears().unwrap());
    add("pressure_angle", &pressure_angle_gears());
    add("addendum_dedendum", &addendum_dedendum_gears().unwrap());
    add("profile_shift", &profile_shift_gears().unwrap());
    add("backlash", &backlash_gears().unwrap());
    add("root_fillet", &root_fillet_gears().unwrap());
    add("tooth_chamfer", &tooth_chamfer_gears().unwrap());
    all
}

/// Whole gears drawn `scale` times their size side by side, each with its pitch circle and its
/// pitch diameter, dimensioned below the gears (extension lines down from the circle's ends, the
/// value under the dimension line), and its name above.
fn whole_gears(gears: [(GearSpec, String); 3], scale: f64) -> Vec<Item> {
    const Y: f64 = 17.0;
    let top = gears.iter().map(|(s, _)| cyl_dims(s).tip_r * scale).fold(0.0, f64::max);
    let mut picture = Vec::new();
    for ((spec, name), x) in gears.iter().zip(THREE) {
        let d = cyl_dims(spec);
        let (c, pitch) = ([x, Y], d.pitch_r * scale);
        picture.push(gear(spec, c, scale, 0.0));
        picture.push(circle(c, pitch, true));
        let value = format!("pitch diameter {} mm", num(2.0 * d.pitch_r));
        // the value clear of the extension lines' ends, which it is wider than
        let size = dimension([x + pitch, Y], [x - pitch, Y], top + 4.0, &value);
        picture.extend(relabelled(size, [x, Y - top - 7.5], Align::Centre));
        picture.push(label(name, [x, Y + top + 3.0 + LABEL_HEIGHT], Align::Centre));
    }
    picture.push(label("Orange: each gear's pitch circle", [0.0, Y - top - 15.0], Align::Centre));
    picture
}

/// Module: gears of 12 teeth at module 2, 3 and 4.
pub fn module() -> Result<Page, String> {
    let gears = module_gears()?.map(|s| {
        let name = format!("Module {}", num(s.module));
        (s, name)
    });
    Ok(Page {
        picture: whole_gears(gears, 1.5),
        explanation: vec![
            "The module sets the size of the teeth: the pitch diameter is module × teeth.".into(),
            "Gears that mesh need the same module. Larger teeth are stronger and print more reliably.".into(),
            format!(
                "{} (the default) is a good start. The plugin accepts {} to {} mm and warns below {} mm.",
                num(dialog_default()?.module),
                num(MODULE_MIN),
                num(MODULE_MAX),
                num(SMALL_MODULE)
            ),
        ],
        see_also: vec!["teeth", "pressure_angle"],
    })
}

/// Teeth: gears of module 2 with 10, 16 and 24 teeth.
pub fn teeth() -> Result<Page, String> {
    let gears = teeth_gears()?.map(|s| {
        let name = format!("{} teeth", s.teeth);
        (s, name)
    });
    Ok(Page {
        picture: whole_gears(gears, 1.5),
        explanation: vec![
            "The number of teeth. With the same module, more teeth make a larger gear.".into(),
            "Meshing gears turn at the ratio of their teeth: 16 driving 24 turn it at two thirds the speed.".into(),
            format!(
                "At 20°, below {} teeth a gear is undercut unless it is shifted, which Auto profile shift does.",
                least_undercut_free_teeth()?
            ),
            format!("The plugin accepts {TEETH_MIN} to {TEETH_MAX} teeth."),
        ],
        see_also: vec!["module", "profile_shift", "meshing"],
    })
}

/// Pressure angle: three rows of the same teeth (z18 module 10, no shift) at 14.5°, 20° and 25°,
/// their pitch points on one line, each with its tangent, its line of action and the angle between.
pub fn pressure_angle() -> Result<Page, String> {
    let pitch_line = 22.0;
    let mut picture = Vec::new();
    for (spec, x) in pressure_angle_gears().into_iter().zip(THREE) {
        let pa = spec.pressure_angle_deg;
        let d = cyl_dims(&spec);
        let c = [x, pitch_line - d.pitch_r];
        picture.push(teeth_row(&spec, c, 1.0, 0.0, -1, 1));
        picture.push(arc(c, d.pitch_r, 58.0, 122.0, true));
        picture.push(arc(c, d.base_r, 58.0, 122.0, true));
        // the pitch point on tooth 0's right flank, the tangent there and the line of action
        let phi = FRAC_PI_2 - d.tooth_thickness_t / (2.0 * d.pitch_r);
        let (u, t) = ([phi.cos(), phi.sin()], [phi.sin(), -phi.cos()]);
        let p = [c[0] + d.pitch_r * u[0], c[1] + d.pitch_r * u[1]];
        let a = pa.to_radians();
        let push = [t[0] * a.cos() - u[0] * a.sin(), t[1] * a.cos() - u[1] * a.sin()];
        let at = |dir: [f64; 2], l: f64| [p[0] + l * dir[0], p[1] + l * dir[1]];
        picture.push(Item::Line { points: vec![at(t, -40.0), at(t, 40.0)], construction: true });
        picture.push(line(vec![at(push, -40.0), at(push, 40.0)]));
        // the angle just past the next tooth, so that its value is clear of that tooth's flank
        let tangent_deg = t[1].atan2(t[0]).to_degrees();
        picture.extend(angle_dimension(p, tangent_deg - pa, tangent_deg, 36.0, &format!("{}°", num(pa))));
        picture.push(Item::Text {
            text: format!("{}°", num(pa)),
            at: [x, pitch_line + 36.0],
            height: TEXT_HEIGHT,
            align: Align::Centre,
        });
        // the middle row (the standard angle) names its lines and circles once: the lines above
        // the teeth (the tangent where it crosses the space left of tooth 0), the circles at
        // their left ends, below the row, clear of the angle's value
        if pa == 20.0 {
            let y = |dy: f64| pitch_line + dy;
            picture.extend(leader(at(t, -22.0), [-50.0, y(12.0)], "Tangent", Align::Right));
            picture.extend(leader(at(push, -40.0), [-50.0, y(24.0)], "Line of action", Align::Right));
            picture.extend(leader(on(c, d.pitch_r, 122.0), [-52.0, y(-40.0)], "Pitch circle", Align::Left));
            picture.extend(leader(on(c, d.base_r, 122.0), [-46.0, y(-32.0)], "Base circle", Align::Left));
        }
    }
    Ok(Page {
        picture,
        explanation: vec![
            "The angle between the line of action, along which the teeth push, and the pitch circle tangent.".into(),
            "A larger angle gives wider, stronger tooth roots, but pushes the shafts apart harder.".into(),
            "20° is the standard and the default. Gears that mesh must have the same pressure angle.".into(),
            format!("The plugin accepts {}° to {}°.", num(PRESSURE_ANGLE_MIN), num(PRESSURE_ANGLE_MAX)),
        ],
        see_also: vec!["module", "teeth"],
    })
}

/// Addendum and dedendum: rows of z18 module 10 teeth 1.3 times their size, standard (1 and
/// 1.25) and short (0.8 and 1.0), with their tip, pitch and root circles; the addendum dimensioned
/// on tooth 0's centre line (its value above the tip), the dedendum in the space right of it (its
/// value below the row, at the end of a leader through the gear's body).
pub fn addendum_dedendum() -> Result<Page, String> {
    const SCALE: f64 = 1.3;
    let pitch_line = 26.0;
    let mut picture = Vec::new();
    for ((spec, name), x) in addendum_dedendum_gears()?.into_iter().zip(["Standard: 1 and 1.25", "Short: 0.8 and 1"]).zip(TWO) {
        let (ha, hf) = (spec.addendum, spec.dedendum);
        let d = cyl_dims(&spec);
        let (tip, pitch, root_r) = (d.tip_r * SCALE, d.pitch_r * SCALE, d.root_r * SCALE);
        let c = [x, pitch_line - pitch];
        picture.push(teeth_row(&spec, c, SCALE, 0.0, -1, 1));
        for r in [tip, pitch, root_r] {
            picture.push(arc(c, r, 55.0, 125.0, true));
        }
        let mm = |k: f64| format!("{} = {} mm", num(k), num(k * spec.module));
        let addendum = radial_dimension(c, pitch, tip, 90.0, &format!("addendum {}", mm(ha)));
        picture.extend(relabelled(addendum, [x, pitch_line + 20.0], Align::Centre));
        let space = 90.0 - 180.0 / spec.teeth as f64;
        let root = on(c, root_r, space);
        let dedendum = radial_dimension(c, root_r, pitch, space, &format!("dedendum {}", mm(hf)));
        picture.extend(relabelled(dedendum, [root[0], pitch_line - 40.0], Align::Centre));
        picture.push(line(vec![root, [root[0], pitch_line - 38.5]]));
        picture.push(label(name, [x, pitch_line + 30.0], Align::Centre));
    }
    Ok(Page {
        picture,
        explanation: vec![
            "How far a tooth reaches above the pitch circle (addendum) and its space goes below (dedendum),".into(),
            "in modules. The dedendum is deeper so that the partner's tips clear the roots.".into(),
            "1 and 1.25 are standard; shorter teeth are stronger but overlap less.".into(),
            format!(
                "Addendum at most {}; dedendum from the addendum + {} to {}.",
                num(ADDENDUM_MAX),
                num(DEDENDUM_OVER_ADDENDUM),
                num(DEDENDUM_MAX)
            ),
        ],
        see_also: vec!["module", "profile_shift"],
    })
}

/// Profile shift: rows of a 10-tooth gear, module 8, with no shift, Auto and Manual 0.6, their
/// pitch and base circles, and how far the tips reach past the pitch circle.
pub fn profile_shift() -> Result<Page, String> {
    let pitch_line = 30.0;
    let mut picture = Vec::new();
    for (spec, x) in profile_shift_gears()?.into_iter().zip(THREE) {
        let d = cyl_dims(&spec);
        let name = match spec.shift {
            ShiftMode::None => "None".to_string(),
            ShiftMode::Auto => format!("Auto: {}", num(d.x)),
            ShiftMode::Manual(v) => format!("Manual: {}", num(v)),
        };
        let c = [x, pitch_line - d.pitch_r];
        picture.push(teeth_row(&spec, c, 1.0, 0.0, -1, 1));
        // the circles reach past the row's ends, so that their names leave them clear of the teeth
        picture.push(arc(c, d.pitch_r, 30.0, 150.0, true));
        picture.push(arc(c, d.base_r, 30.0, 150.0, true));
        let reach = radial_dimension(c, d.pitch_r, d.tip_r, 90.0, &format!("{} mm", num(d.tip_r - d.pitch_r)));
        picture.extend(relabelled(reach, [x, pitch_line + 21.0], Align::Centre));
        picture.push(label(&name, [x, pitch_line + 30.0], Align::Centre));
        // the first row names its circles once, from their left ends down to labels below it
        if spec.shift == ShiftMode::None {
            picture.extend(leader(on(c, d.base_r, 150.0), [x - 32.0, pitch_line - 28.0], "Base circle", Align::Left));
            picture.extend(leader(on(c, d.pitch_r, 150.0), [x - 46.0, pitch_line - 38.0], "Pitch circle", Align::Left));
        }
    }
    picture.push(label("The arrows: tip height above the pitch circle", [0.0, pitch_line - 46.0], Align::Centre));
    Ok(Page {
        picture,
        explanation: vec![
            "Shifting moves the teeth outward: the tips reach further past the pitch circle (the arrows).".into(),
            "It keeps a small gear's roots from being undercut: cut away, weak, hit by the partner's tips.".into(),
            format!(
                "Auto gives each gear the least shift that avoids undercut, none from {} teeth at 20°.",
                least_undercut_free_teeth()?
            ),
            format!("Manual accepts {} to {} module. A ring gear or a rack has no shift.", num(SHIFT_MIN), num(SHIFT_MAX)),
        ],
        see_also: vec!["teeth", "addendum_dedendum"],
    })
}

/// Backlash: two z20 module 1 gears meshing, drawn 10 times their size near the mesh only, with
/// no backlash, the default 0.1 mm and 0.3 mm. The upper gear is turned so that its teeth touch
/// the lower gear's on their right; the gap on the left, on the pitch line, is the backlash.
pub fn backlash() -> Result<Page, String> {
    const SCALE: f64 = 10.0;
    let pitch_line = 21.0;
    let mut picture = Vec::new();
    for (spec, x) in backlash_gears()?.into_iter().zip(THREE) {
        let b = spec.print.backlash;
        let d = cyl_dims(&spec);
        let pitch = 2.0 * PI / spec.teeth as f64;
        // the pair a quarter pitch right, so that the six teeth stand centred about x
        let lower = [x + PI * spec.module * SCALE / 4.0, pitch_line - d.pitch_r * SCALE];
        let upper = [lower[0], lower[1] + parallel_geometry(&spec, &spec).centre_distance * SCALE];
        // the lower gear's tooth 0 points up (it is turned a quarter); the upper gear's teeth fall
        // into its spaces, the row taken about the tooth half a pitch left of straight down, then
        // turned clockwise by half the backlash so that its teeth touch on the right
        picture.push(teeth_row(&spec, lower, SCALE, 0.0, -1, 1));
        let phase = external_phase(&spec, &spec, FRAC_PI_2, FRAC_PI_2);
        let wanted = 1.5 * PI - pitch / 2.0;
        let tooth = phase + ((wanted - phase) / pitch).round() * pitch - b / (2.0 * d.pitch_r);
        picture.push(teeth_row(&spec, upper, SCALE, tooth - FRAC_PI_2, -1, 1));
        if b > 0.0 {
            // the upper tooth's right flank and the lower tooth 0's left flank, on the pitch circles
            let half = d.tooth_thickness_t / (2.0 * d.pitch_r);
            let from = on(upper, d.pitch_r * SCALE, (tooth + half).to_degrees());
            let to = on(lower, d.pitch_r * SCALE, (FRAC_PI_2 + half).to_degrees());
            // the value below tooth 0, the leader through its body
            picture.extend(gap_dimension(from, to, &format!("{} mm", num(b)), [lower[0], pitch_line - 20.0]));
        } else {
            // the first pair names its gears once, inside their bodies
            picture.push(label("Partner", [lower[0], pitch_line + 23.5], Align::Centre));
            picture.push(label("Gear", [lower[0], pitch_line - 17.0], Align::Centre));
        }
        let name = if b > 0.0 { format!("Backlash {} mm", num(b)) } else { "No backlash".into() };
        picture.push(label(&name, [x, pitch_line + 32.0], Align::Centre));
    }
    picture.push(label("All drawn 10 times larger", [0.0, pitch_line - 42.0], Align::Centre));
    Ok(Page {
        picture,
        explanation: vec![
            "The play between meshing teeth: each gear's teeth are made thinner by half of it. Printed".into(),
            format!(
                "gears need some, as plastic swells and printers are not exact: {} mm, the default, suits most",
                num(dialog_default()?.print.backlash)
            ),
            format!("printers, more if gears bind. The plugin accepts 0 to {} mm; at 0, large gears are costly to", num(BACKLASH_MAX)),
            format!(
                "check and edit. A ring gear and its pinion need at least {:.3} mm backlash at module 2.",
                stated_least_ring_backlash(2.0)
            ),
        ],
        see_also: vec!["pinion_in_ring", "module"],
    })
}

/// Root fillet: rows of z12 module 10 teeth, the fillet off and on, the right one's named.
pub fn root_fillet() -> Result<Page, String> {
    let pitch_line = 27.0;
    let mut picture = Vec::new();
    for (spec, x) in root_fillet_gears()?.into_iter().zip(TWO) {
        let fillet = spec.print.root_fillet;
        let d = cyl_dims(&spec);
        let c = [x, pitch_line - d.pitch_r];
        let row = teeth_row(&spec, c, 1.0, 0.0, -1, 1);
        if fillet {
            // the rounded corner right of tooth 0: the outline's point there a little above the
            // root circle, named below the row at the end of a leader through the gear's body
            let Item::Line { points, .. } = &row else { unreachable!() };
            let spot = points
                .iter()
                .filter(|p| (p[0] - c[0]) > 0.0 && (p[1] - c[1]).atan2(p[0] - c[0]).to_degrees() > 90.0 - 180.0 / 12.0)
                .min_by(|p, q| {
                    let off = |p: &&P| ((p[0] - c[0]).hypot(p[1] - c[1]) - d.root_r - 0.15 * spec.module).abs();
                    off(p).total_cmp(&off(q))
                })
                .copied()
                .ok_or("the row has no root right of tooth 0")?;
            picture.push(line(vec![spot, [spot[0], pitch_line - 30.5]]));
            picture.push(label("fillet", [spot[0], pitch_line - 32.0], Align::Centre));
        }
        picture.push(row);
        picture.push(label(if fillet { "Fillet on" } else { "Fillet off" }, [x, pitch_line + 20.0], Align::Centre));
    }
    Ok(Page {
        picture,
        explanation: vec![
            "Rounds the corner between a tooth and the root circle.".into(),
            "A rounded root is stronger and prints cleaner, so the fillet is on by default.".into(),
            "Where a space is too narrow, the plugin makes the fillet smaller or leaves it out.".into(),
            "Ring gears and racks have none.".into(),
        ],
        see_also: vec!["profile_shift"],
    })
}

/// Tooth chamfer: one tooth of the default gear seen from the side (face width across, tip at the
/// top) 8 times its size, with chamfers of 0, 0.5 and 0.75 mm: 45° cut off its corners at the tip,
/// each cut's width dimensioned at its right corner.
/// The brief's 1 mm is refused at module 2.
pub fn tooth_chamfer() -> Result<Page, String> {
    const SCALE: f64 = 8.0;
    let bottom = 2.0;
    let mut picture = Vec::new();
    for (spec, x) in tooth_chamfer_gears()?.into_iter().zip(THREE) {
        let chamfer = spec.print.tooth_chamfer;
        let d = cyl_dims(&spec);
        let (half, top) = (spec.face_width * SCALE / 2.0, bottom + (d.tip_r - d.root_r) * SCALE);
        // every value on one line above its tooth: the largest chamfer's is its dimension's
        let names_top = top + 12.0;
        let cut = chamfer * SCALE;
        let (left, right) = (x - half, x + half);
        let mut outline = vec![[left, bottom], [right, bottom]];
        if cut > 0.0 {
            outline.extend([[right, top - cut], [right - cut, top], [left + cut, top], [left, top - cut]]);
        } else {
            outline.extend([[right, top], [left, top]]);
        }
        outline.push([left, bottom]);
        picture.push(line(outline));
        if chamfer > 0.0 {
            // the cut's width at the right corner, dimensioned above it (arrows from outside when
            // it is too narrow for them inside); its value is the tooth's name
            let (a, b) = ([right - cut, top], [right, top]);
            let value = format!("{} mm", num(chamfer));
            let size = if cut < 2.5 * ARROW_LENGTH {
                let (da, db) = ([a[0], top + 4.0], [b[0], top + 4.0]);
                let mut items = vec![line(vec![a, [a[0], top + 5.5]]), line(vec![b, [b[0], top + 5.5]])];
                items.extend(narrow_dimension(da, db, ARROW_LENGTH + 4.0, &value));
                items
            } else {
                dimension(a, b, 4.0, &value)
            };
            picture.extend(relabelled(size, [right - cut / 2.0, names_top], Align::Centre));
        } else {
            let name = if chamfer > 0.0 { format!("{} mm", num(chamfer)) } else { "No chamfer".into() };
            picture.push(label(&name, [x, names_top], Align::Centre));
        }
    }
    picture.push(label("One tooth from the side, its tip at the top", [0.0, bottom - 5.0], Align::Centre));
    Ok(Page {
        picture,
        explanation: vec![
            "Bevels the ends of each tooth at its tip, where the first printed layers bulge".into(),
            "and where meshing gears would catch on a sharp edge. Spur gears only.".into(),
            format!("The chamfer stays below {} module and below half the face width.", num(CHAMFER_PER_MODULE)),
        ],
        see_also: vec!["face_width"],
    })
}
