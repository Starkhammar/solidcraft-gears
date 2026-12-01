//! The toothed body: the tooth outline sketched once, patterned round the axis, then extruded
//! (spur) or swept with a twist (helical; herringbone mirrors a half-width sweep; double helical
//! mirrors one row with half the groove on it). A ring gear is its virtual gear's outline inside
//! a rim circle, built as that gear's family.

use crate::frame::Frame;
use crate::host::{Host, HostError, HostErrorKind};
use gear_math::dims::{cyl_dims, ring_outer_radius, ring_virtual};
use gear_math::outline::{tooth_segments, Seg};
use gear_math::rack::{rack_length, rack_points, rack_shear};
use gear_math::spec::{Form, GearSpec, GearType, WheelKind};
use gear_math::wheel_sections::strong_wheel_seconds;
use gear_math::worm::plain_wheel;
use serde_json::{json, Value};

/// How closely a fitted spline follows its points, in mm.
const SPLINE_TOLERANCE: f64 = 0.001;

/// How closely a ring's flank splines follow their points, in mm: `gear_math`'s
/// [`ring_flank_fit`](gear_math::dims::ring_flank_fit), 0.0015 module, at least
/// [`SPLINE_TOLERANCE`] and at most 0.0075 (the one definition, which the ring check's least
/// backlash also uses). With 0.001 SolidCraft's kernel refuses large rings
/// ("Face Loop has bad orientation": module 2 from about 390 teeth, module 1.5 to 5 near 400);
/// with this fit (3 spline points instead of 5 at module 2, deviation at most about 0.0008 module,
/// 0.007 mm at the cap) every ring tried builds, a z60 ring measures within 3e-6 of its
/// calculated volume as before, and the fit stays far inside the 0.05 mm half backlash
/// (commands.md, Ring gears). The fitted flanks lie slightly outside the exact outline the mesh
/// mathematics uses, so `create` warns of a ring whose backlash is below four times this
/// (`ring_fit`, [`crate::entries::warnings_reply`]).
pub(crate) fn ring_spline_tolerance(module: f64) -> f64 {
    gear_math::dims::ring_flank_fit(module)
}

/// How far the chamfer's cutting triangle reaches past the gear, so no face of it lies on the
/// gear's own faces, in mm.
const CHAMFER_OVERREACH: f64 = 1.0;

/// What a build step made, by name.
#[derive(Clone, Debug, PartialEq)]
pub struct Built {
    /// The gear's body.
    pub body: String,
    /// Further bodies the build left apart: in preview, the upper half of a herringbone or the
    /// upper row of a double helical gear.
    pub extra_bodies: Vec<String>,
    pub features: Vec<String>,
    pub sketches: Vec<String>,
    /// Warnings the build adds to the reply (`{code, message}`): empty for the types before worms.
    pub notes: Vec<Value>,
}

/// Builds the toothed body of `spec` in `frame`, naming everything `<id> <role>`.
/// One tooth is drawn and copied round the sketch by doubling (see [`copy_round`]), so the number
/// of SolidCraft commands grows only with log2 of the tooth count. Assumes `spec` is valid.
/// A ring is drawn as its virtual gear ([`ring_virtual`]: its teeth are the ring's spaces) and the
/// rim circle; the sketch's one region, the annulus, is extruded or swept as that gear's family,
/// with no chamfer.
///
/// In `preview` the slow steps are left out: a herringbone's halves and a double helical gear's
/// rows are not joined (the union takes about 17 s and 1.4 s for the default gears; a double
/// helical preview saves only about 1.2 s, as the mirror itself is the slow part) and the tooth
/// chamfer is not cut.
pub fn build_teeth(host: &mut dyn Host, id: &str, spec: &GearSpec, frame: &Frame, preview: bool) -> Result<Built, HostError> {
    match spec.gear_type {
        GearType::Rack => return build_rack(host, id, spec, frame),
        GearType::Worm => return super::worm::build_worm(host, id, spec, frame),
        // The strong wheel takes SolidCraft about 10 s to about 2 minutes: a preview shows the plain
        // wheel (seconds), the Run builds the strong one.
        GearType::WormWheel => {
            if spec.wheel_kind == WheelKind::Strong && !preview {
                return super::wheel::build_strong_wheel(host, id, spec, frame);
            }
            let mut built = build_teeth(host, id, &plain_wheel(spec), frame, preview)?;
            if spec.wheel_kind == WheelKind::Strong {
                built.notes.push(json!({"code": "strong_wheel_on_run", "message": strong_wheel_on_run(spec)}));
            }
            return Ok(built);
        }
        _ => {}
    }
    let ring = spec.gear_type == GearType::Ring;
    let shape = if ring { ring_virtual(spec) } else { spec.clone() };
    let d = cyl_dims(&shape);
    let profile = format!("{id} Profile");
    let teeth_feature = format!("{id} Teeth");
    let body = format!("{id} Gear");
    let mut built = Built {
        body: body.clone(),
        extra_bodies: Vec::new(),
        features: vec![teeth_feature.clone()],
        sketches: vec![profile.clone()],
        notes: Vec::new(),
    };

    host.run("sketch.create", json!({"plane": plane(frame.origin, frame.x, frame.y), "name": profile}))?;
    let tolerance = if ring { ring_spline_tolerance(spec.module) } else { SPLINE_TOLERANCE };
    let mut entities = Vec::new();
    for seg in tooth_segments(&d, shape.teeth, shape.print.root_fillet) {
        let (command, params) = match seg {
            Seg::Spline { points } => ("sketch.spline.fit_tolerance", json!({"points": points, "tolerance": tolerance})),
            Seg::Arc { centre, from, to } => ("sketch.arc.center_point", json!({"center": centre, "start": from, "end": to})),
            Seg::Line { from, to } => ("sketch.line", json!({"points": [from, to]})),
        };
        entities.extend(created_curves(id, command, &host.run(command, params)?)?);
    }
    copy_round(host, id, entities, shape.teeth)?;
    if ring {
        host.run("sketch.circle.center", json!({"center": [0.0, 0.0], "diameter": 2.0 * ring_outer_radius(spec)}))?;
    }
    host.run("sketch.finish", json!({}))?;

    let width = spec.face_width;
    // One sweep makes one row: the whole width, a herringbone's half or a double helical row.
    let (row, twist_deg) = (d.row_width, d.row_twist_rad.to_degrees());
    match shape.gear_type {
        GearType::Spur => {
            solid(
                host,
                id,
                spec,
                "solid.extrude",
                json!({"sketch": profile, "distance": width, "operation": "new", "name": teeth_feature, "body_name": body}),
            )?;
        }
        GearType::Helical => {
            sweep(host, id, spec, frame, &mut built, row, twist_deg)?;
        }
        GearType::Ring | GearType::Rack => unreachable!("a ring is built as its virtual gear; a rack returns above"),
        GearType::Worm | GearType::WormWheel => unreachable!("built above"),
        GearType::Herringbone | GearType::DoubleHelical => {
            sweep(host, id, spec, frame, &mut built, row, twist_deg)?;
            if shape.gear_type == GearType::DoubleHelical {
                // The lower half of the groove; the mirror makes the upper half with the upper row,
                // so the union is between two flat discs in the mid-plane (commands.md).
                let groove = format!("{id} Groove");
                host.run(
                    "solid.cylinder",
                    json!({
                        "diameter": 2.0 * d.root_r,
                        "height": spec.groove_width / 2.0,
                        "base": frame.point([0.0, 0.0, row]),
                        "axis": frame.z,
                        "operation": "join",
                        "targets": [body],
                        "name": groove,
                    }),
                )?;
                built.features.push(groove);
            }
            // The union of the two halves is the slow part; a preview keeps the copy apart.
            let mirror = format!("{id} Mirror");
            let mut params = json!({
                "bodies": [body],
                "plane": {"origin": frame.point([0.0, 0.0, width / 2.0]), "normal": frame.z},
                "combine": !preview,
                "name": mirror,
            });
            if preview {
                params["body_name"] = json!(format!("{id} Gear Upper"));
            }
            solid(host, id, spec, "solid.mirror", params)?;
            if preview {
                built.extra_bodies = vec![format!("{id} Gear Upper")];
            }
            built.features.push(mirror);
        }
    }

    // A ring has none (its virtual gear's chamfer is 0).
    if shape.print.tooth_chamfer > 0.0 && !preview {
        chamfer(host, id, frame, &mut built, d.tip_r, width, shape.print.tooth_chamfer)?;
    }
    Ok(built)
}

/// The note of a preview of a strong wheel: the plain wheel stands in, and how long the Run takes.
pub(crate) fn strong_wheel_on_run(spec: &GearSpec) -> String {
    format!(
        "the preview shows the plain wheel; Run calculates the strong wheel (about {} s)",
        strong_wheel_seconds(spec)
    )
}

/// A rack: its whole outline ([`rack_points`]: along +x from the frame's origin, teeth towards
/// +y, a tooth space centred at x = k·p on the lower face) as one `sketch.line` on the frame's x-y
/// plane, whatever its tooth count. Straight: extruded the face width along the frame's z.
/// Helical: swept along the line from the origin to (`rack_shear`, w) in the frame's x-z plane,
/// kept parallel to itself (`orientation: "parallel"`), so each section is the lower one moved
/// along x (V-R4).
fn build_rack(host: &mut dyn Host, id: &str, spec: &GearSpec, frame: &Frame) -> Result<Built, HostError> {
    let profile = format!("{id} Profile");
    let mut built =
        Built { body: format!("{id} Gear"), extra_bodies: Vec::new(), features: vec![format!("{id} Teeth")], sketches: vec![profile.clone()], notes: Vec::new() };
    host.run("sketch.create", json!({"plane": plane(frame.origin, frame.x, frame.y), "name": profile}))?;
    created_curves(id, "sketch.line", &host.run("sketch.line", json!({"points": rack_points(spec)}))?)?;
    host.run("sketch.finish", json!({}))?;
    let width = spec.face_width;
    let params = match spec.form {
        Form::Straight => {
            json!({"sketch": profile, "distance": width, "operation": "new", "name": built.features[0], "body_name": built.body})
        }
        Form::Helical => {
            let path = format!("{id} Path");
            host.run("sketch.create", json!({"plane": axial_plane(frame), "name": path}))?;
            let points = json!([[0.0, 0.0], [rack_shear(spec), width]]);
            let line = created_curves(id, "sketch.line", &host.run("sketch.line", json!({"points": points}))?)?;
            host.run("sketch.finish", json!({}))?;
            built.sketches.push(path.clone());
            json!({
                "sketch": profile,
                "path_sketch": path,
                "path": line,
                "orientation": "parallel",
                "operation": "new",
                "name": built.features[0],
                "body_name": built.body,
            })
        }
        // Refused by GearSpec::validate; an error rather than a panic all the same.
        Form::Herringbone => {
            return Err(HostError { kind: HostErrorKind::CommandFailed, message: format!("gear {id}: a rack is straight or helical") })
        }
    };
    let command = if spec.form == Form::Straight { "solid.extrude" } else { "solid.sweep" };
    solid(host, id, spec, command, params)?;
    Ok(built)
}

/// Runs `command`, which makes the gear's solid (its extrude, sweep or mirror). SolidCraft's
/// kernel has refused valid large gears (rings near 400 teeth before their flank fit was
/// loosened, commands.md) and may refuse others, so a refusal is reported in the user's words:
/// whose solid could not be built (whatever the cause), that the run changed nothing (a failed
/// command discards it), what may help a large gear, then SolidCraft's own message.
fn solid(host: &mut dyn Host, id: &str, spec: &GearSpec, command: &str, params: Value) -> Result<Value, HostError> {
    host.run(command, params).map_err(|e| match e.kind {
        HostErrorKind::CommandFailed => {
            let (z, m) = (spec.teeth, spec.module);
            let tip = || format!("tip diameter {} mm", mm(2.0 * cyl_dims(spec).tip_r));
            let (what, size) = match spec.gear_type {
                GearType::Spur => ("spur gear", tip()),
                GearType::Helical => ("helical gear", tip()),
                GearType::Herringbone => ("herringbone gear", tip()),
                GearType::DoubleHelical => ("double helical gear", tip()),
                GearType::Ring => ("ring gear", format!("outside diameter {} mm", mm(2.0 * ring_outer_radius(spec)))),
                GearType::Rack => ("rack", format!("length {} mm", mm(rack_length(spec)))),
                GearType::Worm => ("worm", tip()),
                GearType::WormWheel => ("worm wheel", tip()),
            };
            HostError {
                kind: HostErrorKind::CommandFailed,
                message: format!(
                    "gear {id}: SolidCraft could not build the solid of this {what} ({z} teeth, module {m}, {size}), so nothing was \
                     changed. If it is a large gear, a slightly different tooth count or a smaller module may build. SolidCraft \
                     said: {}",
                    e.message
                ),
            }
        }
        _ => e,
    })
}

/// A length for a message: to 0.01 mm, without trailing zeros (44, 46.57, 62.83).
fn mm(v: f64) -> String {
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Copies one tooth's curves round the sketch origin until there are `teeth` of them, with plain
/// copies (`sketch.move` with `copy: true`) rather than `sketch.pattern.circular`: a pattern ties
/// its copies together with constraints, and the solver refuses a group of more than 4000
/// unknowns (from about 31 teeth at module 20 and 80 at module 1). The copies double the teeth
/// drawn so far (1, 2, 4, ...) and then add the rest one binary digit at a time, each copy taken
/// from teeth 0 .. 2^j, so the outline costs at most 2 * floor(log2(teeth)) commands.
fn copy_round(host: &mut dyn Host, id: &str, tooth: Vec<Value>, teeth: u32) -> Result<(), HostError> {
    let pitch = 360.0 / teeth as f64;
    let copy = |host: &mut dyn Host, entities: &[Value], offset: u32| -> Result<Vec<Value>, HostError> {
        let params = json!({"entities": entities, "angle": offset as f64 * pitch, "center": [0.0, 0.0], "copy": true});
        created_curves(id, "sketch.move", &host.run("sketch.move", params)?)
    };
    // first[j]: the curves of teeth 0 .. 2^j
    let mut first = vec![tooth];
    let mut drawn = 1;
    while drawn * 2 <= teeth {
        let copies = copy(host, first.last().unwrap(), drawn)?;
        let doubled = first.last().unwrap().iter().cloned().chain(copies).collect();
        first.push(doubled);
        drawn *= 2;
    }
    for (j, block) in first.iter().enumerate().rev() {
        let size = 1 << j;
        if drawn + size <= teeth {
            copy(host, block, drawn)?;
            drawn += size;
        }
    }
    Ok(())
}

/// An explicit sketch plane.
pub(super) fn plane(origin: [f64; 3], x_dir: [f64; 3], y_dir: [f64; 3]) -> Value {
    json!({"origin": origin, "x_dir": x_dir, "y_dir": y_dir})
}

/// The plane through the gear axis: sketch x along `frame.x` (radial), y along `frame.z` (axial).
fn axial_plane(frame: &Frame) -> Value {
    plane(frame.origin, frame.x, frame.z)
}

/// The curve ids a sketch command reports in `created.curves`, for gear `id`.
pub(super) fn created_curves(id: &str, command: &str, reply: &Value) -> Result<Vec<Value>, HostError> {
    match reply["created"]["curves"].as_array() {
        Some(curves) if !curves.is_empty() => Ok(curves.clone()),
        _ => Err(HostError {
            kind: HostErrorKind::CommandFailed,
            message: format!("gear {id}: {command} reported no curves: {reply}"),
        }),
    }
}

/// Sweeps the profile along the axis for `length`, turning it `twist_deg` (counter-clockwise seen
/// from +axis when positive, as `solid.sweep` turns it).
fn sweep(
    host: &mut dyn Host,
    id: &str,
    spec: &GearSpec,
    frame: &Frame,
    built: &mut Built,
    length: f64,
    twist_deg: f64,
) -> Result<(), HostError> {
    let path = format!("{id} Path");
    host.run("sketch.create", json!({"plane": axial_plane(frame), "name": path}))?;
    let line = created_curves(id, "sketch.line", &host.run("sketch.line", json!({"points": [[0.0, 0.0], [0.0, length]]}))?)?;
    host.run("sketch.finish", json!({}))?;
    solid(
        host,
        id,
        spec,
        "solid.sweep",
        json!({
            "sketch": built.sketches[0],
            "path_sketch": path,
            "path": line,
            "twist": format!("{twist_deg:.6} deg"),
            "operation": "new",
            "name": built.features[0],
            "body_name": built.body,
        }),
    )?;
    built.sketches.push(path);
    Ok(())
}

/// Cuts a 45-degree chamfer of `size` off the tips at both ends: a triangle at each end of the
/// axial plane, revolved about the gear axis. Its long side passes through (tip_r - size, end)
/// and (tip_r, end +- size) and reaches past the gear on the other two sides.
fn chamfer(
    host: &mut dyn Host,
    id: &str,
    frame: &Frame,
    built: &mut Built,
    tip_r: f64,
    width: f64,
    size: f64,
) -> Result<(), HostError> {
    let sketch = format!("{id} Chamfer Profile");
    let feature = format!("{id} Chamfer");
    let e = CHAMFER_OVERREACH;
    let (inner, outer) = (tip_r - size - e, tip_r + e);
    host.run("sketch.create", json!({"plane": axial_plane(frame), "name": sketch}))?;
    for (end, out) in [(0.0, -1.0), (width, 1.0)] {
        let triangle = [[inner, end + out * e], [outer, end + out * e], [outer, end - out * (size + e)], [inner, end + out * e]];
        host.run("sketch.line", json!({"points": triangle}))?;
    }
    host.run("sketch.finish", json!({}))?;
    host.run(
        "solid.revolve",
        json!({
            "sketch": sketch,
            "axis": {"origin": frame.origin, "dir": frame.z},
            "operation": "cut",
            "targets": [built.body],
            "name": feature,
        }),
    )?;
    built.sketches.push(sketch);
    built.features.push(feature);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::Axis;
    use crate::host::FakeHost;
    use gear_math::spec::GearType;
    use serde_json::Value;

    fn run(spec: &GearSpec, frame: &Frame) -> (Built, Vec<(String, Value)>) {
        run_with(spec, frame, false)
    }

    fn run_with(spec: &GearSpec, frame: &Frame, preview: bool) -> (Built, Vec<(String, Value)>) {
        let mut host = FakeHost::default();
        let built = build_teeth(&mut host, "g1", spec, frame, preview).unwrap();
        (built, host.calls)
    }

    fn origin_z() -> Frame {
        Frame::new([0.0, 0.0, 0.0], Axis::Z)
    }

    fn find<'a>(calls: &'a [(String, Value)], command: &str) -> Vec<&'a Value> {
        calls.iter().filter(|(c, _)| c == command).map(|(_, p)| p).collect()
    }

    fn of_type(gear_type: GearType) -> GearSpec {
        GearSpec { gear_type, ..GearSpec::default() }
    }

    #[test]
    fn spur_uses_extrude_not_sweep() {
        let (built, calls) = run(&GearSpec::default(), &origin_z());
        assert!(find(&calls, "solid.sweep").is_empty());
        let extrude = find(&calls, "solid.extrude");
        assert_eq!(extrude.len(), 1);
        assert_eq!(extrude[0]["sketch"], "g1 Profile");
        assert_eq!(extrude[0]["distance"], 10.0);
        assert_eq!(extrude[0]["operation"], "new");
        assert_eq!(extrude[0]["name"], "g1 Teeth");
        assert_eq!(extrude[0]["body_name"], "g1 Gear");
        assert_eq!(built.body, "g1 Gear");
        assert_eq!(built.features, vec!["g1 Teeth"]);
        assert_eq!(built.sketches, vec!["g1 Profile"]);
    }

    /// The tooth index of every copy: `sketch.move` turns its entities by a whole number of
    /// tooth pitches, and every tooth from 0 to teeth - 1 is drawn exactly once.
    fn placed_teeth(calls: &[(String, Value)], teeth: u32, per_tooth: usize) -> Vec<u32> {
        let pitch = 360.0 / teeth as f64;
        let mut placed = vec![0];
        for m in find(calls, "sketch.move") {
            assert_eq!(m["copy"], true);
            assert_eq!(m["center"], serde_json::json!([0.0, 0.0]));
            let offset = (m["angle"].as_f64().unwrap() / pitch).round() as u32;
            let copied = m["entities"].as_array().unwrap().len();
            assert_eq!(copied % per_tooth, 0);
            // the copied teeth are always the first ones, 0 .. copied / per_tooth
            placed.extend((0..(copied / per_tooth) as u32).map(|t| t + offset));
        }
        placed.sort();
        placed
    }

    #[test]
    fn profile_is_one_tooth_copied_round_by_doubling() {
        for teeth in [4, 20, 37, 200, 255, 256, 383, 400] {
            let spec = GearSpec { teeth, ..GearSpec::default() };
            let (_, calls) = run(&spec, &origin_z());
            assert!(find(&calls, "sketch.pattern.circular").is_empty());
            let per_tooth = tooth_segments(&cyl_dims(&spec), teeth, spec.print.root_fillet).len();
            assert_eq!(placed_teeth(&calls, teeth, per_tooth), (0..teeth).collect::<Vec<_>>(), "{teeth}");
            // doublings plus one copy per further binary digit
            let copies = find(&calls, "sketch.move").len() as u32;
            assert_eq!(copies, (31 - teeth.leading_zeros()) + teeth.count_ones() - 1, "{teeth}");
        }
    }

    #[test]
    fn helical_sweeps_with_twist() {
        let (built, calls) = run(&of_type(GearType::Helical), &origin_z());
        assert!(find(&calls, "solid.extrude").is_empty());
        let path = &find(&calls, "sketch.create")[1];
        assert_eq!(path["name"], "g1 Path");
        assert_eq!(path["plane"]["x_dir"], serde_json::json!([1.0, 0.0, 0.0]));
        assert_eq!(path["plane"]["y_dir"], serde_json::json!([0.0, 0.0, 1.0]));
        let line = find(&calls, "sketch.line");
        assert_eq!(line.last().unwrap()["points"], serde_json::json!([[0.0, 0.0], [0.0, 10.0]]));
        let sweep = find(&calls, "solid.sweep");
        assert_eq!(sweep.len(), 1);
        assert_eq!(sweep[0]["twist"], "9.798155 deg");
        assert_eq!(sweep[0]["sketch"], "g1 Profile");
        assert_eq!(sweep[0]["path_sketch"], "g1 Path");
        assert_eq!(sweep[0]["path"], serde_json::json!(["l1"]));
        assert_eq!(sweep[0]["operation"], "new");
        assert_eq!(built.body, "g1 Gear");
        assert_eq!(built.sketches, vec!["g1 Profile", "g1 Path"]);
    }

    #[test]
    fn left_hand_twists_the_other_way() {
        let spec = GearSpec { hand: gear_math::spec::Hand::Left, ..of_type(GearType::Helical) };
        let (_, calls) = run(&spec, &origin_z());
        assert_eq!(find(&calls, "solid.sweep")[0]["twist"], "-9.798155 deg");
    }

    #[test]
    fn left_hand_herringbone_negates_the_half_twist() {
        let spec = GearSpec { hand: gear_math::spec::Hand::Left, ..of_type(GearType::Herringbone) };
        let (_, calls) = run(&spec, &origin_z());
        assert_eq!(find(&calls, "solid.sweep")[0]["twist"], "-4.899078 deg");
        let mirror = find(&calls, "solid.mirror");
        assert_eq!(mirror[0]["plane"]["origin"], serde_json::json!([0.0, 0.0, 5.0]));
        assert_eq!(mirror[0]["combine"], true);
    }

    #[test]
    fn herringbone_mirrors_half() {
        let (built, calls) = run(&of_type(GearType::Herringbone), &origin_z());
        let sweep = find(&calls, "solid.sweep");
        assert_eq!(sweep[0]["twist"], "4.899078 deg");
        let line = find(&calls, "sketch.line");
        assert_eq!(line.last().unwrap()["points"], serde_json::json!([[0.0, 0.0], [0.0, 5.0]]));
        let mirror = find(&calls, "solid.mirror");
        assert_eq!(mirror.len(), 1);
        assert_eq!(mirror[0]["combine"], true);
        assert_eq!(mirror[0]["bodies"], serde_json::json!(["g1 Gear"]));
        assert_eq!(mirror[0]["plane"]["origin"], serde_json::json!([0.0, 0.0, 5.0]));
        assert_eq!(mirror[0]["plane"]["normal"], serde_json::json!([0.0, 0.0, 1.0]));
        assert_eq!(mirror[0]["name"], "g1 Mirror");
        assert_eq!(built.features, vec!["g1 Teeth", "g1 Mirror"]);
    }

    /// The calls are a fixed number, plus one per segment of one tooth, plus the copies, which
    /// grow with log2 of the tooth count: floor(log2(teeth)) doublings and one copy per further
    /// binary digit, so at most 2 * floor(log2(teeth)), and at most 15 up to 400 teeth (383).
    /// 12 teeth have their root circle below the base circle, so each tooth has two radial lines
    /// (from the root circle up to the involute) more than at 200 teeth; from 42 teeth on the
    /// tooth shape is the same.
    #[test]
    fn command_count_grows_only_with_log_of_teeth() {
        for gear_type in [GearType::Spur, GearType::Helical, GearType::Herringbone, GearType::DoubleHelical] {
            let spec = |teeth| GearSpec { teeth, groove_width: 3.0, ..of_type(gear_type.clone()) };
            let calls = |teeth| run(&spec(teeth), &origin_z()).1;
            let segments = |teeth| {
                let s = spec(teeth);
                tooth_segments(&cyl_dims(&s), teeth, s.print.root_fillet).len()
            };
            let fixed = |teeth| {
                let c = calls(teeth);
                c.len() - segments(teeth) - find(&c, "sketch.move").len()
            };
            assert_eq!(fixed(12), fixed(400), "{gear_type:?}");
            assert_eq!(fixed(50), fixed(200), "{gear_type:?}");
            for teeth in 4..=400 {
                let copies = find(&calls(teeth), "sketch.move").len() as u32;
                let log2 = 31 - teeth.leading_zeros();
                assert!(copies <= 2 * log2 && copies <= 15, "{gear_type:?} {teeth}: {copies}");
            }
            assert!(segments(12) <= 8, "{gear_type:?}");
        }
    }

    #[test]
    fn frame_x_axis_plane() {
        let (_, calls) = run(&GearSpec::default(), &Frame::new([50.0, 0.0, 0.0], Axis::X));
        let profile = &find(&calls, "sketch.create")[0];
        assert_eq!(profile["name"], "g1 Profile");
        assert_eq!(profile["plane"]["origin"], serde_json::json!([50.0, 0.0, 0.0]));
        assert_eq!(profile["plane"]["x_dir"], serde_json::json!([0.0, 1.0, 0.0]));
        assert_eq!(profile["plane"]["y_dir"], serde_json::json!([0.0, 0.0, 1.0]));
    }

    #[test]
    fn chamfer_cuts_a_revolve_about_the_axis() {
        let mut spec = GearSpec::default();
        spec.print.tooth_chamfer = 0.5;
        let frame = Frame::new([50.0, 0.0, 0.0], Axis::X);
        let (built, calls) = run(&spec, &frame);
        let revolve = find(&calls, "solid.revolve");
        assert_eq!(revolve.len(), 1);
        assert_eq!(revolve[0]["operation"], "cut");
        assert_eq!(revolve[0]["targets"], serde_json::json!(["g1 Gear"]));
        assert_eq!(revolve[0]["axis"]["origin"], serde_json::json!([50.0, 0.0, 0.0]));
        assert_eq!(revolve[0]["axis"]["dir"], serde_json::json!([1.0, 0.0, 0.0]));
        assert_eq!(revolve[0]["name"], "g1 Chamfer");
        assert_eq!(built.features, vec!["g1 Teeth", "g1 Chamfer"]);
        assert_eq!(built.sketches, vec!["g1 Profile", "g1 Chamfer Profile"]);
    }

    #[test]
    fn preview_herringbone_skips_union() {
        let (built, calls) = run_with(&of_type(GearType::Herringbone), &origin_z(), true);
        let mirror = find(&calls, "solid.mirror");
        assert_eq!(mirror.len(), 1);
        assert_eq!(mirror[0]["combine"], false);
        assert!(find(&calls, "solid.combine").is_empty());
        assert!(calls.iter().all(|(_, p)| p["operation"] != "join"));
        assert_eq!(mirror[0]["body_name"], "g1 Gear Upper");
        assert_eq!(built.body, "g1 Gear");
        // named from what was asked for, not from the reply's body list
        assert_eq!(built.extra_bodies, ["g1 Gear Upper"]);
    }

    fn double_helical(f: impl FnOnce(&mut GearSpec)) -> GearSpec {
        let mut s = GearSpec { groove_width: 3.0, ..of_type(GearType::DoubleHelical) };
        f(&mut s);
        s
    }

    /// Module 2, 20 teeth, helix 20, width 10, groove 3: rows of 3.5 mm, the lower one swept with
    /// a twist of 3.5 tan 20 / 21.283556 rad = 3.429354 deg (counter-clockwise for a right hand).
    #[test]
    fn double_helical_sweeps_the_lower_row() {
        let (built, calls) = run(&double_helical(|_| {}), &origin_z());
        let line = find(&calls, "sketch.line");
        assert_eq!(line.last().unwrap()["points"], serde_json::json!([[0.0, 0.0], [0.0, 3.5]]));
        let sweep = find(&calls, "solid.sweep");
        assert_eq!(sweep.len(), 1);
        assert_eq!(sweep[0]["twist"], "3.429354 deg");
        assert_eq!(sweep[0]["operation"], "new");
        assert_eq!(sweep[0]["body_name"], "g1 Gear");
        assert_eq!(built.body, "g1 Gear");
        assert!(built.extra_bodies.is_empty());
        assert_eq!(built.features, vec!["g1 Teeth", "g1 Groove", "g1 Mirror"]);
        assert_eq!(built.sketches, vec!["g1 Profile", "g1 Path"]);
    }

    #[test]
    fn left_hand_double_helical_negates_the_row_twist() {
        let (_, calls) = run(&double_helical(|s| s.hand = gear_math::spec::Hand::Left), &origin_z());
        assert_eq!(find(&calls, "solid.sweep")[0]["twist"], "-3.429354 deg");
    }

    /// The groove is a root-radius cylinder joined on top of the lower row. Only its lower half
    /// is made: the mirror copies it with the row, and the union of the two flat half-groove
    /// faces is the fastest route to one body (docs/reference/commands.md).
    #[test]
    fn double_helical_joins_half_the_groove_then_mirrors_in_the_mid_plane() {
        let spec = double_helical(|_| {});
        let (_, calls) = run(&spec, &origin_z());
        let order: Vec<&str> = calls.iter().map(|(c, _)| c.as_str()).filter(|c| c.starts_with("solid.")).collect();
        assert_eq!(order, ["solid.sweep", "solid.cylinder", "solid.mirror"]);
        let groove = find(&calls, "solid.cylinder");
        assert_eq!(groove.len(), 1);
        assert!((groove[0]["diameter"].as_f64().unwrap() - 2.0 * cyl_dims(&spec).root_r).abs() < 1e-12);
        assert!((cyl_dims(&spec).root_r - 18.783556).abs() < 1e-6);
        assert_eq!(groove[0]["height"], 1.5);
        assert_eq!(groove[0]["base"], serde_json::json!([0.0, 0.0, 3.5]));
        assert_eq!(groove[0]["axis"], serde_json::json!([0.0, 0.0, 1.0]));
        assert_eq!(groove[0]["operation"], "join");
        assert_eq!(groove[0]["targets"], serde_json::json!(["g1 Gear"]));
        assert_eq!(groove[0]["name"], "g1 Groove");
        let mirror = find(&calls, "solid.mirror");
        assert_eq!(mirror.len(), 1);
        assert_eq!(mirror[0]["bodies"], serde_json::json!(["g1 Gear"]));
        assert_eq!(mirror[0]["plane"]["origin"], serde_json::json!([0.0, 0.0, 5.0]));
        assert_eq!(mirror[0]["plane"]["normal"], serde_json::json!([0.0, 0.0, 1.0]));
        assert_eq!(mirror[0]["combine"], true);
        assert_eq!(mirror[0]["name"], "g1 Mirror");
    }

    #[test]
    fn double_helical_is_built_in_the_gear_frame() {
        let spec = double_helical(|s| { s.face_width = 14.0; s.groove_width = 4.0 });
        let (_, calls) = run(&spec, &Frame::new([50.0, 1.0, 2.0], Axis::X));
        let groove = find(&calls, "solid.cylinder");
        // rows of 5: the groove starts 5 along +X, the mid-plane is at 7
        assert_eq!(groove[0]["base"], serde_json::json!([55.0, 1.0, 2.0]));
        assert_eq!(groove[0]["height"], 2.0);
        assert_eq!(groove[0]["axis"], serde_json::json!([1.0, 0.0, 0.0]));
        let mirror = find(&calls, "solid.mirror");
        assert_eq!(mirror[0]["plane"]["origin"], serde_json::json!([57.0, 1.0, 2.0]));
        assert_eq!(mirror[0]["plane"]["normal"], serde_json::json!([1.0, 0.0, 0.0]));
    }

    #[test]
    fn preview_double_helical_leaves_the_rows_apart() {
        let (built, calls) = run_with(&double_helical(|_| {}), &origin_z(), true);
        let mirror = find(&calls, "solid.mirror");
        assert_eq!(mirror[0]["combine"], false);
        assert_eq!(mirror[0]["body_name"], "g1 Gear Upper");
        assert_eq!(find(&calls, "solid.cylinder")[0]["targets"], serde_json::json!(["g1 Gear"]));
        assert_eq!(built.extra_bodies, ["g1 Gear Upper"]);
        assert_eq!(built.features, vec!["g1 Teeth", "g1 Groove", "g1 Mirror"]);
    }

    #[test]
    fn a_reply_without_curves_is_a_command_failure_naming_the_gear() {
        struct NoCurves(FakeHost);
        impl Host for NoCurves {
            fn run(&mut self, command: &str, params: Value) -> Result<Value, HostError> {
                if command == "sketch.arc.center_point" {
                    return Ok(serde_json::json!({}));
                }
                self.0.run(command, params)
            }
            fn open_form(&mut self, _: &str, _: Value) -> Result<(), HostError> {
                Ok(())
            }
        }
        let e = build_teeth(&mut NoCurves(FakeHost::default()), "g7", &GearSpec::default(), &origin_z(), false).unwrap_err();
        assert_eq!(e.kind, HostErrorKind::CommandFailed);
        assert!(e.message.contains("gear g7") && e.message.contains("sketch.arc.center_point"), "{}", e.message);
    }

    /// A ring as `create` reads it: no fillet, chamfer or centre, a 5 mm rim.
    fn ring(teeth: u32, form: gear_math::spec::Form) -> GearSpec {
        let mut s = GearSpec { gear_type: GearType::Ring, teeth, form, ring_rim: 5.0, ..GearSpec::default() };
        s.print.root_fillet = false;
        s
    }

    fn position(calls: &[(String, Value)], command: &str) -> Vec<usize> {
        calls.iter().enumerate().filter(|(_, (c, _))| c == command).map(|(i, _)| i).collect()
    }

    /// Ring z60, module 2, rim 5: the virtual tooth (a space of the ring) is 2 involute splines
    /// and 2 arcs (tip and root), copied round by doubling (floor(log2 60) + popcount(60) - 1 =
    /// 5 + 4 - 1 = 8 copies), then the rim circle of diameter 2 x (60 + 1.25 x 2 + 5) = 135 (root
    /// radius 62.5 plus the rim); one profile region, the annulus, extruded 10.
    #[test]
    fn ring_profile_is_the_virtual_tooth_and_a_rim_circle() {
        use gear_math::dims::ring_virtual;
        let spec = ring(60, gear_math::spec::Form::Straight);
        let (built, calls) = run(&spec, &origin_z());
        let moves = position(&calls, "sketch.move");
        assert_eq!(moves.len(), 8);
        let before: Vec<&str> = calls[..moves[0]].iter().map(|(c, _)| c.as_str()).collect();
        assert_eq!(before.iter().filter(|c| **c == "sketch.spline.fit_tolerance").count(), 2, "{before:?}");
        assert_eq!(before.iter().filter(|c| **c == "sketch.arc.center_point").count(), 2, "{before:?}");
        assert!(!before.contains(&"sketch.line"), "{before:?}");
        let per_tooth = tooth_segments(&cyl_dims(&ring_virtual(&spec)), 60, false).len();
        assert_eq!(per_tooth, 4);
        assert_eq!(placed_teeth(&calls, 60, per_tooth), (0..60).collect::<Vec<_>>());
        let circle = position(&calls, "sketch.circle.center");
        assert_eq!(circle.len(), 1);
        assert!(circle[0] > *moves.last().unwrap() && circle[0] < position(&calls, "sketch.finish")[0]);
        let c = &calls[circle[0]].1;
        assert_eq!(c["center"], serde_json::json!([0.0, 0.0]));
        assert!((c["diameter"].as_f64().unwrap() - 135.0).abs() < 1e-9, "{c}");
        assert!(find(&calls, "solid.sweep").is_empty());
        let extrude = find(&calls, "solid.extrude");
        assert_eq!(extrude.len(), 1);
        assert_eq!(extrude[0]["distance"], 10.0);
        assert_eq!(extrude[0]["sketch"], "g1 Profile");
        assert_eq!(extrude[0]["operation"], "new");
        assert_eq!(extrude[0]["name"], "g1 Teeth");
        assert_eq!(extrude[0]["body_name"], "g1 Gear");
        assert!(find(&calls, "solid.revolve").is_empty());
        assert_eq!(built, Built { body: "g1 Gear".into(), extra_bodies: vec![], features: vec!["g1 Teeth".into()], sketches: vec!["g1 Profile".into()], notes: vec![] });
    }

    /// The ring's spaces are the virtual gear's teeth, so the sweep twists them as that helical
    /// gear: 10 tan 20 / 63.850676 rad = 3.266052 deg (right hand, counter-clockwise going up);
    /// a herringbone ring sweeps half the width with half the twist and mirrors it.
    #[test]
    fn helical_ring_sweeps_with_the_virtual_twist() {
        use gear_math::spec::{Form, Hand};
        let helical = ring(60, Form::Helical);
        let (built, calls) = run(&helical, &origin_z());
        assert!(find(&calls, "solid.extrude").is_empty());
        let sweep = find(&calls, "solid.sweep");
        assert_eq!(sweep.len(), 1);
        assert_eq!(sweep[0]["twist"], "3.266052 deg");
        assert_eq!(find(&calls, "sketch.line").last().unwrap()["points"], serde_json::json!([[0.0, 0.0], [0.0, 10.0]]));
        assert_eq!(built.sketches, vec!["g1 Profile", "g1 Path"]);
        assert_eq!(find(&calls, "sketch.circle.center").len(), 1);
        let left = GearSpec { hand: Hand::Left, ..helical.clone() };
        assert_eq!(find(&run(&left, &origin_z()).1, "solid.sweep")[0]["twist"], "-3.266052 deg");

        let herringbone = ring(60, Form::Herringbone);
        let (built, calls) = run(&herringbone, &origin_z());
        assert_eq!(find(&calls, "solid.sweep")[0]["twist"], "1.633026 deg");
        assert_eq!(find(&calls, "sketch.line").last().unwrap()["points"], serde_json::json!([[0.0, 0.0], [0.0, 5.0]]));
        let mirror = find(&calls, "solid.mirror");
        assert_eq!(mirror.len(), 1);
        assert_eq!(mirror[0]["combine"], true);
        assert_eq!(mirror[0]["bodies"], serde_json::json!(["g1 Gear"]));
        assert_eq!(mirror[0]["plane"]["origin"], serde_json::json!([0.0, 0.0, 5.0]));
        assert_eq!(built.features, vec!["g1 Teeth", "g1 Mirror"]);
        assert!(built.extra_bodies.is_empty());

        let (built, calls) = run_with(&herringbone, &origin_z(), true);
        let mirror = find(&calls, "solid.mirror");
        assert_eq!(mirror[0]["combine"], false);
        assert_eq!(mirror[0]["body_name"], "g1 Gear Upper");
        assert_eq!(built.extra_bodies, ["g1 Gear Upper"]);
    }

    /// The copies grow with log2 of the teeth: 30 = 11110b, 4 doublings and 3 more copies (7);
    /// 400 = 110010000b, 8 doublings and 2 more (10). The whole ring stays far inside the 256
    /// host calls of a run.
    /// The most host calls a ring's teeth take: a herringbone ring of 383 teeth (4 segments, 15
    /// copies, the rim circle, the path sketch, the sweep and the mirror).
    const MAX_RING_CALLS: usize = 27;

    #[test]
    fn ring_command_count_grows_with_log2_of_teeth() {
        use gear_math::spec::Form;
        let copies = |teeth| find(&run(&ring(teeth, Form::Straight), &origin_z()).1, "sketch.move").len();
        assert_eq!(copies(30), 7);
        assert_eq!(copies(400), 10);
        for form in [Form::Straight, Form::Helical, Form::Herringbone] {
            let calls = run(&GearSpec { module: 1.0, ..ring(400, form.clone()) }, &origin_z()).1;
            assert!(calls.len() <= 25, "{form:?}: {}", calls.len());
        }
        for teeth in 10..=400 {
            let n = copies(teeth) as u32;
            assert!(n <= 2 * (31 - teeth.leading_zeros()) && n <= 15, "{teeth}: {n}");
            for form in [Form::Straight, Form::Herringbone] {
                let calls = run(&ring(teeth, form.clone()), &origin_z()).1.len();
                assert!(calls <= MAX_RING_CALLS, "{form:?} {teeth}: {calls}");
            }
        }
    }

    /// A ring's flanks are fitted to 0.0015 module (0.001 to 0.0075 mm): with the wheels' 0.001
    /// SolidCraft's kernel refuses large rings (module 2 from about 390 teeth, module 4 and 5 at
    /// 390-400; commands.md), and with the looser fit every one tried builds. Wheels keep 0.001.
    #[test]
    fn a_ring_fits_its_flanks_to_a_tolerance_that_grows_with_module() {
        use gear_math::spec::Form;
        for (module, tolerance) in [(0.5, 0.001), (1.0, 0.0015), (2.0, 0.003), (4.0, 0.006), (5.0, 0.0075), (20.0, 0.0075)] {
            let teeth = if module > 5.0 { 95 } else { 60 };
            let (_, calls) = run(&GearSpec { module, ..ring(teeth, Form::Straight) }, &origin_z());
            let splines = find(&calls, "sketch.spline.fit_tolerance");
            assert_eq!(splines.len(), 2);
            for s in splines {
                assert!((s["tolerance"].as_f64().unwrap() - tolerance).abs() < 1e-12, "module {module}: {s}");
            }
        }
        let (_, calls) = run(&GearSpec { module: 4.0, ..GearSpec::default() }, &origin_z());
        assert!(find(&calls, "sketch.spline.fit_tolerance").iter().all(|s| s["tolerance"] == 0.001));
    }

    #[test]
    fn ring_has_no_centre_feature_calls() {
        let spec = ring(60, gear_math::spec::Form::Straight);
        let mut host = FakeHost::default();
        let mut built = build_teeth(&mut host, "g1", &spec, &origin_z(), false).unwrap();
        let before = host.calls.len();
        crate::build::centre::build_centre(&mut host, "g1", &spec, &cyl_dims(&spec), &origin_z(), &mut built, false).unwrap();
        assert_eq!(host.calls.len(), before);
    }

    /// A rack as `create` reads it (module 2, height 12, width 10, backlash 0.1; no fillet,
    /// chamfer or centre).
    fn rack(json: Value) -> GearSpec {
        let mut params = serde_json::json!({"type": "rack", "rack_height": 12});
        params.as_object_mut().unwrap().extend(json.as_object().unwrap().clone());
        crate::params::parse_create(&params).unwrap().spec
    }

    fn near(v: &Value, expected: &[[f64; 2]]) -> bool {
        let points = v.as_array().unwrap();
        points.len() == expected.len()
            && points.iter().zip(expected).all(|(p, e)| (0..2).all(|i| (p[i].as_f64().unwrap() - e[i]).abs() < 1e-6))
    }

    /// z10: the whole outline (4 points per tooth, the two ends of the root line, the back's two
    /// corners and the start repeated: 45) is one `sketch.line` in the profile sketch on the
    /// frame's x-y plane, extruded 10 along the frame's z. No copies, no sweep, no chamfer.
    #[test]
    fn straight_rack_is_one_polyline_extruded() {
        let spec = rack(serde_json::json!({"form": "straight", "teeth": 10}));
        let (built, calls) = run(&spec, &Frame::new([5.0, 0.0, 0.0], Axis::X));
        let sketches = find(&calls, "sketch.create");
        assert_eq!(sketches.len(), 1);
        assert_eq!(sketches[0], &serde_json::json!({"plane": plane([5.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]), "name": "g1 Profile"}));
        let lines = find(&calls, "sketch.line");
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0]["points"], serde_json::json!(gear_math::rack::rack_points(&spec)));
        assert_eq!(lines[0]["points"].as_array().unwrap().len(), 45);
        assert!(find(&calls, "sketch.move").is_empty() && find(&calls, "solid.sweep").is_empty() && find(&calls, "solid.revolve").is_empty());
        let extrude = find(&calls, "solid.extrude");
        assert_eq!(extrude, [&serde_json::json!({"sketch": "g1 Profile", "distance": 10.0, "operation": "new", "name": "g1 Teeth", "body_name": "g1 Gear"})]);
        assert_eq!(built, Built { body: "g1 Gear".into(), extra_bodies: vec![], features: vec!["g1 Teeth".into()], sketches: vec!["g1 Profile".into()], notes: vec![] });
    }

    /// A helical rack's teeth slant along x by `rack_shear` over the width (10 tan 20 = 3.639702;
    /// +x going up for a left hand, -x for a right hand): the profile is swept along that slanted
    /// line in the frame's x-z plane, kept parallel to itself (no twist).
    #[test]
    fn helical_rack_sweeps_parallel_along_a_slanted_line() {
        for (hand, shear) in [("left", 3.639702), ("right", -3.639702)] {
            let spec = rack(serde_json::json!({"form": "helical", "helix_angle": 20, "hand": hand, "teeth": 10}));
            let (built, calls) = run(&spec, &origin_z());
            assert!(find(&calls, "solid.extrude").is_empty());
            let path = find(&calls, "sketch.create")[1];
            assert_eq!(path, &serde_json::json!({"plane": plane([0.0; 3], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]), "name": "g1 Path"}));
            let lines = find(&calls, "sketch.line");
            assert_eq!(lines.len(), 2);
            assert!(near(&lines[1]["points"], &[[0.0, 0.0], [shear, 10.0]]), "{hand}: {}", lines[1]);
            let sweep = find(&calls, "solid.sweep");
            assert_eq!(
                sweep,
                [&serde_json::json!({"sketch": "g1 Profile", "path_sketch": "g1 Path", "path": ["l1"], "orientation": "parallel",
                                     "operation": "new", "name": "g1 Teeth", "body_name": "g1 Gear"})],
                "{hand}"
            );
            assert_eq!(built.sketches, vec!["g1 Profile", "g1 Path"]);
            assert_eq!(built.features, vec!["g1 Teeth"]);
        }
    }

    /// The outline is one command whatever the tooth count: a 10- and a 200-tooth rack make the
    /// same calls, straight or helical (the 200-tooth outline is 805 points).
    #[test]
    fn rack_command_count_is_independent_of_teeth() {
        for form in [serde_json::json!({"form": "straight"}), serde_json::json!({"form": "helical", "helix_angle": 20, "hand": "left"})] {
            let names = |teeth: u32| {
                let mut params = form.clone();
                params["teeth"] = serde_json::json!(teeth);
                params["module"] = serde_json::json!(1);
                run(&rack(params), &origin_z()).1.into_iter().map(|(c, _)| c).collect::<Vec<_>>()
            };
            assert_eq!(names(10), names(200), "{form}");
            assert!(names(200).len() <= 7, "{form}");
        }
        let long = rack(serde_json::json!({"form": "straight", "module": 1, "teeth": 200}));
        assert_eq!(find(&run(&long, &origin_z()).1, "sketch.line")[0]["points"].as_array().unwrap().len(), 805);
    }

    /// A host that fails `failing` as SolidCraft's kernel does (Task 3: large rings).
    struct KernelRefuses(FakeHost, &'static str);

    impl Host for KernelRefuses {
        fn run(&mut self, command: &str, params: Value) -> Result<Value, HostError> {
            if command == self.1 {
                return Err(HostError {
                    kind: HostErrorKind::CommandFailed,
                    message: format!("{command}: SMLib's check refuses the result: Face Loop has bad orientation"),
                });
            }
            self.0.run(command, params)
        }
        fn open_form(&mut self, _: &str, _: Value) -> Result<(), HostError> {
            Ok(())
        }
    }

    /// When the command that makes the solid fails, the user is told in their words what could
    /// not be built (its tooth count, module and size), that nothing changed and what to try,
    /// then SolidCraft's own message. (A helical ring z60's roots are at 66.350666, its rim at
    /// 71.350666; a helical rack's transverse pitch is 6.686426.)
    #[test]
    fn a_solid_the_kernel_refuses_is_reported_in_the_users_words() {
        use gear_math::spec::Form;
        let big_ring = GearSpec { teeth: 400, ..ring(400, Form::Straight) };
        let cases = [
            (big_ring.clone(), "solid.extrude", "SolidCraft could not build the solid of this ring gear (400 teeth, module 2, outside diameter 815 mm)"),
            (ring(60, Form::Helical), "solid.sweep", "SolidCraft could not build the solid of this ring gear (60 teeth, module 2, outside diameter 142.7 mm)"),
            (ring(60, Form::Herringbone), "solid.mirror", "SolidCraft could not build the solid of this ring gear (60 teeth, module 2, outside diameter 142.7 mm)"),
            (rack(serde_json::json!({"form": "straight", "teeth": 10})), "solid.extrude", "SolidCraft could not build the solid of this rack (10 teeth, module 2, length 62.83 mm)"),
            (rack(serde_json::json!({"form": "helical", "hand": "left", "teeth": 10})), "solid.sweep", "SolidCraft could not build the solid of this rack (10 teeth, module 2, length 66.86 mm)"),
            (GearSpec::default(), "solid.extrude", "SolidCraft could not build the solid of this spur gear (20 teeth, module 2, tip diameter 44 mm)"),
            (of_type(GearType::Helical), "solid.sweep", "SolidCraft could not build the solid of this helical gear (20 teeth, module 2, tip diameter 46.57 mm)"),
        ];
        for (spec, command, says) in cases {
            let mut host = KernelRefuses(FakeHost::default(), command);
            let e = build_teeth(&mut host, "g1", &spec, &origin_z(), false).unwrap_err();
            assert_eq!(e.kind, HostErrorKind::CommandFailed);
            let expected = format!(
                "gear g1: {says}, so nothing was changed. If it is a large gear, a slightly different tooth count or a smaller module may build. \
                 SolidCraft said: {command}: SMLib's check refuses the result: Face Loop has bad orientation"
            );
            assert_eq!(e.message, expected);
        }
        // a failure of another kind, or of another command, is passed on unchanged
        let mut host = KernelRefuses(FakeHost::default(), "sketch.finish");
        let e = build_teeth(&mut host, "g1", &GearSpec::default(), &origin_z(), false).unwrap_err();
        assert_eq!(e.message, "sketch.finish: SMLib's check refuses the result: Face Loop has bad orientation");
    }

    #[test]
    fn preview_skips_chamfer() {
        let mut spec = GearSpec::default();
        spec.print.tooth_chamfer = 0.5;
        let (built, calls) = run_with(&spec, &origin_z(), true);
        assert!(find(&calls, "solid.revolve").is_empty());
        assert_eq!(built.features, vec!["g1 Teeth"]);
    }

    #[test]
    fn no_chamfer_by_default() {
        let (_, calls) = run(&GearSpec::default(), &origin_z());
        assert!(find(&calls, "solid.revolve").is_empty());
    }
}
