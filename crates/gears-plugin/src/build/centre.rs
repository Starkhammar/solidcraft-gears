//! The features at the centre of a gear: hub, body style (spokes or holes), bore with keyway,
//! set screw and nut trap.

use super::teeth::{created_curves, plane, Built};
use crate::frame::Frame;
use crate::host::{Host, HostError};
use gear_math::centre::{bore_size, nut_slot, screw, screw_side_wall};
use gear_math::dims::CylDims;
use gear_math::pockets::{hole_diameter, pocket_radii, spoke_half_width};
use gear_math::spec::{BodyStyle, Bore, GearSpec};
use serde_json::{json, Value};
use std::f64::consts::PI;

/// How far a cutting tool reaches past the faces it opens, so no face of it lies on one of the
/// gear's own, in mm.
const OVERREACH: f64 = 1.0;

/// Adds the centre features of `spec` to the gear in `built`, in the frame's local coordinates
/// (gear face at z = 0, hub on the z = face_width side). Joins and cuts work on every body in
/// `built`, so a preview's herringbone halves both get the hub and bore. In `preview` the set
/// screw, nut trap and pockets are left out. Assumes `spec` is valid.
///
/// The set screw is along `frame.x`; a D bore's flat and a hex bore's side face it, a keyway is
/// on the other side.
pub fn build_centre(
    host: &mut dyn Host,
    id: &str,
    spec: &GearSpec,
    dims: &CylDims,
    frame: &Frame,
    built: &mut Built,
    preview: bool,
) -> Result<(), HostError> {
    let c = &spec.centre;
    let width = spec.face_width;
    let targets: Vec<String> = std::iter::once(built.body.clone()).chain(built.extra_bodies.iter().cloned()).collect();
    let face_plane = plane(frame.origin, frame.x, frame.y);

    if let Some((hub_d, hub_h)) = c.hub {
        let name = format!("{id} Hub");
        host.run(
            "solid.cylinder",
            json!({
                "diameter": hub_d,
                "height": hub_h,
                "base": frame.point([0.0, 0.0, width]),
                "axis": frame.z,
                "operation": "join",
                "targets": targets,
                "name": name,
            }),
        )?;
        built.features.push(name);
    }

    if !preview {
        pockets(host, id, spec, dims, &face_plane, &targets, built)?;
    }

    if c.bore != Bore::None {
        let name = format!("{id} Bore");
        host.run("sketch.create", json!({"plane": face_plane, "name": name}))?;
        bore_outline(host, spec)?;
        host.run("sketch.finish", json!({}))?;
        host.run(
            "solid.extrude",
            json!({
                "sketch": name,
                "operation": "cut",
                "through_all": true,
                "direction": "symmetric",
                "targets": targets,
                "name": name,
            }),
        )?;
        built.sketches.push(name.clone());
        built.features.push(name);
    }

    if let (false, Some(screw), Some((hub_d, hub_h))) = (preview, screw(&c.set_screw), c.hub) {
        let screw_z = width + hub_h / 2.0;
        let hub_r = hub_d / 2.0;
        let name = format!("{id} Set Screw");
        host.run(
            "solid.cylinder",
            json!({
                "diameter": screw.hole_d,
                "height": hub_r + OVERREACH,
                "base": frame.point([0.0, 0.0, screw_z]),
                "axis": frame.x,
                "operation": "cut",
                "targets": targets,
                "name": name,
            }),
        )?;
        built.features.push(name);

        if c.nut_trap {
            // A slot on the plane through the screw and gear axes (sketch x radial, y axial),
            // centred in the hub wall as `GearSpec::validate` checks it, from below the screw
            // axis (the nut's corner reaches nut_width / sqrt(3) from its centre) up through the
            // hub's top face.
            let slot = nut_slot(&screw, screw_side_wall(&c.bore, spec.print.bore_oversize), hub_r);
            let (x0, x1) = (slot.inner, slot.outer);
            let (y0, y1) = (screw_z - screw.nut_width / 3f64.sqrt(), width + hub_h + OVERREACH);
            let sketch = format!("{id} Nut Trap Profile");
            let name = format!("{id} Nut Trap");
            host.run("sketch.create", json!({"plane": plane(frame.origin, frame.x, frame.z), "name": sketch}))?;
            host.run("sketch.line", json!({"points": [[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]]}))?;
            host.run("sketch.finish", json!({}))?;
            host.run(
                "solid.extrude",
                json!({
                    "sketch": sketch,
                    "distance": 2.0 * slot.half_width,
                    "direction": "symmetric",
                    "operation": "cut",
                    "targets": targets,
                    "name": name,
                }),
            )?;
            built.sketches.push(sketch);
            built.features.push(name);
        }
    }
    Ok(())
}

/// One pocket of the body style, patterned round the axis and cut from the gear face.
fn pockets(
    host: &mut dyn Host,
    id: &str,
    spec: &GearSpec,
    dims: &CylDims,
    face_plane: &Value,
    targets: &[String],
    built: &mut Built,
) -> Result<(), HostError> {
    let c = &spec.centre;
    let bore_size = bore_size(&c.bore, spec.print.bore_oversize);
    let hub_d = c.hub.map_or(0.0, |(d, _)| d);
    let (r_in, r_out) = pocket_radii(bore_size, hub_d, dims.root_r, c.rim_thickness);
    let count = match c.body {
        BodyStyle::Solid => return Ok(()),
        BodyStyle::Holes { count } | BodyStyle::Spokes { count } => count,
    };
    let name = format!("{id} Pockets");
    host.run("sketch.create", json!({"plane": face_plane, "name": name}))?;
    let entities = match c.body {
        BodyStyle::Holes { .. } => {
            let r_mid = (r_in + r_out) / 2.0;
            let diameter = hole_diameter(r_in, r_out, count);
            let reply = host.run("sketch.circle.center", json!({"center": [r_mid, 0.0], "diameter": diameter}))?;
            created_curves(id, "sketch.circle.center", &reply)?
        }
        _ => {
            // The pocket between the spoke along x and the next one, 2 pi / count further on.
            // Each straight side is parallel to its spoke's centre line, half a spoke away.
            let half = spoke_half_width(spec.module);
            let step = 2.0 * PI / count as f64;
            let on_spoke = |r: f64, angle: f64, side: f64| {
                let (x, y) = ((r * r - half * half).sqrt(), side * half);
                [x * angle.cos() - y * angle.sin(), x * angle.sin() + y * angle.cos()]
            };
            let (inner_a, outer_a) = (on_spoke(r_in, 0.0, 1.0), on_spoke(r_out, 0.0, 1.0));
            let (inner_b, outer_b) = (on_spoke(r_in, step, -1.0), on_spoke(r_out, step, -1.0));
            let mut entities = Vec::new();
            for (command, params) in [
                ("sketch.line", json!({"points": [inner_a, outer_a]})),
                ("sketch.arc.center_point", json!({"center": [0.0, 0.0], "start": outer_a, "end": outer_b})),
                ("sketch.line", json!({"points": [outer_b, inner_b]})),
                ("sketch.arc.center_point", json!({"center": [0.0, 0.0], "start": inner_a, "end": inner_b})),
            ] {
                entities.extend(created_curves(id, command, &host.run(command, params)?)?);
            }
            entities
        }
    };
    host.run("sketch.pattern.circular", json!({"entities": entities, "center": [0.0, 0.0], "count": count}))?;
    host.run("sketch.finish", json!({}))?;
    let mut params = json!({"sketch": name, "operation": "cut", "targets": targets, "name": name});
    if c.web_thickness > 0.0 {
        params["distance"] = json!(spec.face_width - c.web_thickness);
    } else {
        params["through_all"] = json!(true);
    }
    host.run("solid.extrude", params)?;
    built.sketches.push(name.clone());
    built.features.push(name);
    Ok(())
}

/// Draws the bore, with its keyway, as one closed outline in the sketch being edited.
fn bore_outline(host: &mut dyn Host, spec: &GearSpec) -> Result<(), HostError> {
    let oversize = spec.print.bore_oversize;
    let centre = [0.0, 0.0];
    match (&spec.centre.bore, spec.centre.keyway) {
        (Bore::Round { d }, Some((key_width, key_depth))) => {
            // The circle broken where the key slot leaves it on the -x side, and the slot's
            // three sides out to r + depth.
            let r = (d + oversize) / 2.0;
            let half = key_width / 2.0;
            let x_meet = -(r * r - half * half).sqrt();
            let x_end = -(r + key_depth);
            let (top, bottom) = ([x_meet, half], [x_meet, -half]);
            host.run("sketch.arc.center_point", json!({"center": centre, "start": bottom, "end": top}))?;
            host.run("sketch.line", json!({"points": [top, [x_end, half], [x_end, -half], bottom]}))?;
        }
        (Bore::Round { d }, None) => {
            host.run("sketch.circle.center", json!({"center": centre, "diameter": d + oversize}))?;
        }
        (Bore::D { d, flat_depth }, _) => {
            // The flat is a chord on the +x side; the arc runs round the -x side.
            let r = (d + oversize) / 2.0;
            let x = r - flat_depth;
            let y = (r * r - x * x).sqrt();
            let (low, high) = ([x, -y], [x, y]);
            host.run("sketch.line", json!({"points": [low, high]}))?;
            host.run("sketch.arc.center_point", json!({"center": centre, "start": high, "end": low}))?;
        }
        (Bore::Hex { across_flats }, _) => {
            // angle 0: a side faces +x, where the set screw is.
            host.run(
                "sketch.polygon.circumscribed",
                json!({"center": centre, "diameter": across_flats + oversize, "sides": 6, "angle": 0.0}),
            )?;
        }
        (Bore::None, _) => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::Axis;
    use crate::host::FakeHost;
    use gear_math::dims::cyl_dims;
    use gear_math::spec::{BodyStyle, Bore, SetScrew};
    use serde_json::{json, Value};

    fn built() -> Built {
        Built { body: "g1 Gear".into(), extra_bodies: Vec::new(), features: Vec::new(), sketches: Vec::new(), notes: Vec::new() }
    }

    fn run_with(spec: &GearSpec, built: &mut Built, preview: bool) -> Vec<(String, Value)> {
        let mut host = FakeHost::default();
        let frame = Frame::new([0.0; 3], Axis::Z);
        build_centre(&mut host, "g1", spec, &cyl_dims(spec), &frame, built, preview).unwrap();
        host.calls
    }

    fn run(spec: &GearSpec) -> Vec<(String, Value)> {
        run_with(spec, &mut built(), false)
    }

    fn find<'a>(calls: &'a [(String, Value)], command: &str) -> Vec<&'a Value> {
        calls.iter().filter(|(c, _)| c == command).map(|(_, p)| p).collect()
    }

    fn with_bore(bore: Bore, oversize: f64) -> GearSpec {
        let mut spec = GearSpec::default();
        spec.centre.bore = bore;
        spec.print.bore_oversize = oversize;
        spec
    }

    /// Hub, round bore, M3 set screw with nut trap and holes: every centre feature.
    fn everything() -> GearSpec {
        let mut spec = with_bore(Bore::Round { d: 6.0 }, 0.2);
        spec.centre.hub = Some((16.0, 8.0));
        spec.centre.set_screw = SetScrew::M3;
        spec.centre.nut_trap = true;
        spec.centre.body = BodyStyle::Holes { count: 5 };
        spec.centre.rim_thickness = 3.0;
        spec.validate().unwrap();
        spec
    }

    #[test]
    fn no_centre_features_makes_no_calls() {
        let mut b = built();
        let calls = run_with(&GearSpec::default(), &mut b, false);
        assert!(calls.is_empty(), "{calls:?}");
        assert_eq!(b, built());
    }

    #[test]
    fn bore_is_oversized() {
        let calls = run(&with_bore(Bore::Round { d: 5.0 }, 0.2));
        let circle = find(&calls, "sketch.circle.center");
        assert_eq!(circle.len(), 1);
        assert!((circle[0]["diameter"].as_f64().unwrap() - 5.2).abs() < 1e-12);
        assert_eq!(circle[0]["center"], json!([0.0, 0.0]));
        let extrude = find(&calls, "solid.extrude");
        assert_eq!(extrude.len(), 1);
        assert_eq!(extrude[0]["sketch"], "g1 Bore");
        assert_eq!(extrude[0]["operation"], "cut");
        assert_eq!(extrude[0]["through_all"], true);
        assert_eq!(extrude[0]["direction"], "symmetric");
        assert_eq!(extrude[0]["targets"], json!(["g1 Gear"]));
        assert_eq!(extrude[0]["name"], "g1 Bore");
    }

    #[test]
    fn preview_skips_screw_and_pockets() {
        let spec = everything();
        let kept = run(&spec);
        assert_eq!(find(&kept, "solid.cylinder").len(), 2, "hub and set screw");
        assert_eq!(find(&kept, "solid.extrude").len(), 3, "pockets, bore and nut trap");

        let mut b = Built { extra_bodies: vec!["g1 Gear Upper".into()], ..built() };
        let preview = run_with(&spec, &mut b, true);
        let cylinders = find(&preview, "solid.cylinder");
        assert_eq!(cylinders.len(), 1);
        assert_eq!(cylinders[0]["name"], "g1 Hub");
        assert_eq!(cylinders[0]["targets"], json!(["g1 Gear", "g1 Gear Upper"]));
        let extrudes = find(&preview, "solid.extrude");
        assert_eq!(extrudes.len(), 1);
        assert_eq!(extrudes[0]["name"], "g1 Bore");
        assert_eq!(extrudes[0]["targets"], json!(["g1 Gear", "g1 Gear Upper"]));
        assert!(find(&preview, "sketch.pattern.circular").is_empty());
        assert_eq!(b.features, vec!["g1 Hub", "g1 Bore"]);
        assert_eq!(b.sketches, vec!["g1 Bore"]);
    }

    #[test]
    fn d_bore_flat_position() {
        let calls = run(&with_bore(Bore::D { d: 5.0, flat_depth: 0.5 }, 0.0));
        let lines = find(&calls, "sketch.line");
        assert_eq!(lines.len(), 1);
        let points = lines[0]["points"].as_array().unwrap();
        assert_eq!(points.len(), 2);
        for p in points {
            assert!((p[0].as_f64().unwrap() - 2.0).abs() < 1e-12, "{p}");
        }
        let arc = find(&calls, "sketch.arc.center_point");
        assert_eq!(arc.len(), 1);
        // The arc runs counter-clockwise round the far side and meets the chord exactly.
        assert_eq!(arc[0]["start"], points[1]);
        assert_eq!(arc[0]["end"], points[0]);
    }

    #[test]
    fn hex_bore_pockets_start_outside_its_corners() {
        // hex 8 + 0.2 oversize: corner radius 4.734, so the ring starts at 7.734
        let mut spec = with_bore(Bore::Hex { across_flats: 8.0 }, 0.2);
        spec.teeth = 40;
        spec.centre.body = BodyStyle::Holes { count: 5 };
        spec.centre.rim_thickness = 3.0;
        spec.validate().unwrap();
        let calls = run(&spec);
        let circle = find(&calls, "sketch.circle.center")[0];
        let r_in = 8.2 / 3f64.sqrt() + 3.0;
        let r_out = cyl_dims(&spec).root_r - 3.0;
        assert!((circle["center"][0].as_f64().unwrap() - (r_in + r_out) / 2.0).abs() < 1e-12, "{circle}");
    }

    #[test]
    fn nut_trap_slot_is_the_validated_one() {
        for bore in [Bore::Round { d: 6.0 }, Bore::Hex { across_flats: 6.0 }, Bore::None] {
            let mut spec = everything();
            spec.centre.bore = bore.clone();
            spec.validate().unwrap();
            let calls = run(&spec);
            let line = find(&calls, "sketch.line").into_iter().last().unwrap();
            let slot = gear_math::centre::nut_slot(
                &gear_math::centre::screw(&SetScrew::M3).unwrap(),
                gear_math::centre::screw_side_wall(&bore, 0.2),
                8.0,
            );
            let xs: Vec<f64> = line["points"].as_array().unwrap().iter().map(|p| p[0].as_f64().unwrap()).collect();
            assert_eq!(xs, [slot.inner, slot.outer, slot.outer, slot.inner, slot.inner], "{bore:?}");
            let trap = find(&calls, "solid.extrude").into_iter().find(|p| p["name"] == "g1 Nut Trap").unwrap();
            assert_eq!(trap["distance"].as_f64().unwrap(), 2.0 * slot.half_width);
        }
    }

    #[test]
    fn web_leaves_the_pockets_short_of_the_far_face() {
        let mut spec = with_bore(Bore::Round { d: 8.0 }, 0.0);
        spec.teeth = 40;
        spec.centre.body = BodyStyle::Holes { count: 5 };
        spec.centre.rim_thickness = 3.0;
        spec.centre.web_thickness = 2.0;
        spec.validate().unwrap();
        let calls = run(&spec);
        let pockets = find(&calls, "solid.extrude").into_iter().find(|p| p["name"] == "g1 Pockets").unwrap();
        assert_eq!(pockets["distance"], 8.0);
        assert!(pockets.get("through_all").is_none(), "{pockets}");
        assert!(pockets.get("direction").is_none(), "{pockets}");
        // without a web the pockets go through
        spec.centre.web_thickness = 0.0;
        let calls = run(&spec);
        let pockets = find(&calls, "solid.extrude").into_iter().find(|p| p["name"] == "g1 Pockets").unwrap();
        assert_eq!((pockets.get("distance"), &pockets["through_all"]), (None, &json!(true)));
    }

    #[test]
    fn pocket_count_is_independent_of_spoke_count() {
        for style in [|count| BodyStyle::Spokes { count }, |count| BodyStyle::Holes { count }] {
            let count = |n| {
                let mut spec = with_bore(Bore::Round { d: 8.0 }, 0.0);
                spec.teeth = 40;
                spec.centre.body = style(n);
                spec.centre.rim_thickness = 3.0;
                spec.validate().unwrap();
                let calls = run(&spec);
                assert_eq!(find(&calls, "sketch.pattern.circular")[0]["count"], n);
                calls.len()
            };
            assert_eq!(count(3), count(12));
        }
    }
}
