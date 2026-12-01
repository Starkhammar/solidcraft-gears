//! A worm: one coil per start of the thread's axial section (`gear_math::worm::thread_section`),
//! joined to a core cylinder at the root diameter, its ends cut square (commands.md, "Worm gears").

use super::teeth::{created_curves, plane, Built};
use crate::frame::Frame;
use crate::host::{Host, HostError};
use gear_math::spec::GearSpec;
use gear_math::worm::{thread, thread_section};
use serde_json::json;

/// How far the end cuts reach past the thread's tip radius and past the coils' ends, mm.
const END_CUT_OVERREACH: f64 = 10.0;

/// The worm in `frame` (z along its axis from its lower end at z 0 to its upper end at z = length,
/// thread 0 centred on frame.x at z 0): per start one section sketch `<id> Thread <k>` (k from 1)
/// on the plane through the axis (frame.x, frame.z), one `solid.coil` per start (`<id> Coil <k>`,
/// the first `operation: "new"`, body `<id> Gear`, the others `join`), the core `<id> Core`
/// (cylinder of diameter 2 r_f1, length L, join), the ends `<id> End 1`, `<id> End 2` (cylinder
/// cuts below z 0 and above L): square ends. Its centre features follow as for a wheel
/// (`build_centre`). `clockwise: true` makes a left hand (commands.md).
///
/// Each section starts one lead below z 0 (`thread_section`) and its coil climbs one lead past L,
/// so the ends cut a whole thread.
pub fn build_worm(host: &mut dyn Host, id: &str, spec: &GearSpec, frame: &Frame) -> Result<Built, HostError> {
    let t = thread(spec);
    let length = spec.face_width;
    let body = format!("{id} Gear");
    let mut built = Built { body: body.clone(), extra_bodies: Vec::new(), features: Vec::new(), sketches: Vec::new(), notes: Vec::new() };
    let axial = plane(frame.origin, frame.x, frame.z);
    for k in 1..=t.starts {
        let section = thread_section(spec, k - 1);
        // the axial centre of the section: the middle of its inner side
        let centre = (section[0][1] + section[3][1]) / 2.0;
        let sketch = format!("{id} Thread {k}");
        let coil = format!("{id} Coil {k}");
        host.run("sketch.create", json!({"plane": axial, "name": sketch}))?;
        created_curves(id, "sketch.line", &host.run("sketch.line", json!({"points": section}))?)?;
        host.run("sketch.finish", json!({}))?;
        let mut params = json!({
            "sketch": sketch,
            "axis": frame.z,
            "base": frame.point([0.0, 0.0, centre]),
            "pitch": t.lead,
            "revolutions": (length - centre) / t.lead + 1.0,
            "clockwise": t.hand < 0.0,
            "name": coil,
        });
        if k == 1 {
            params["operation"] = json!("new");
            params["body_name"] = json!(body);
        } else {
            params["operation"] = json!("join");
            params["targets"] = json!([body]);
        }
        host.run("solid.coil", params)?;
        built.sketches.push(sketch);
        built.features.push(coil);
    }
    let cylinder = |name: &str, diameter: f64, height: f64, from: f64, operation: &str| {
        json!({
            "diameter": diameter,
            "height": height,
            "base": frame.point([0.0, 0.0, from]),
            "axis": frame.z,
            "operation": operation,
            "targets": [body],
            "name": name,
        })
    };
    let core = format!("{id} Core");
    host.run("solid.cylinder", cylinder(&core, 2.0 * t.rf1, length, 0.0, "join"))?;
    built.features.push(core);
    // Past the lowest section (one lead and half a thread below z 0) and the highest coil's end
    // (one lead above L).
    let (wide, high) = (2.0 * t.ra1 + END_CUT_OVERREACH, t.lead + END_CUT_OVERREACH);
    for (name, from) in [(format!("{id} End 1"), -high), (format!("{id} End 2"), length)] {
        host.run("solid.cylinder", cylinder(&name, wide, high, from, "cut"))?;
        built.features.push(name);
    }
    Ok(built)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::Axis;
    use crate::host::FakeHost;
    use crate::params::parse_create;
    use serde_json::Value;
    use std::f64::consts::TAU;

    fn worm(params: Value) -> GearSpec {
        parse_create(&params).unwrap().spec
    }

    fn calls<'a>(host: &'a FakeHost, command: &str) -> Vec<&'a Value> {
        host.calls.iter().filter(|(c, _)| c == command).map(|(_, p)| p).collect()
    }

    fn close(a: &Value, b: f64) {
        assert!((a.as_f64().unwrap() - b).abs() < 1e-6, "{a} != {b}");
    }

    #[test]
    fn build_worm_makes_one_coil_per_start() {
        let frame = Frame::new([0.0; 3], Axis::Z);
        let mut host = FakeHost::default();
        let built = build_worm(&mut host, "g1", &worm(json!({"type": "worm"})), &frame).unwrap();
        let lines = calls(&host, "sketch.line");
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0]["points"].as_array().unwrap().len(), 5);
        assert_eq!(calls(&host, "sketch.create")[0]["name"], "g1 Thread 1");
        assert_eq!(calls(&host, "sketch.create")[0]["plane"], json!({"origin": [0.0, 0.0, 0.0], "x_dir": [1.0, 0.0, 0.0], "y_dir": [0.0, 0.0, 1.0]}));
        let coils = calls(&host, "solid.coil");
        assert_eq!(coils.len(), 1);
        close(&coils[0]["pitch"], TAU); // the lead, pi x 2
        // the section is centred one lead below z 0 and the coil climbs one lead past the length
        close(&coils[0]["base"][2], -TAU);
        close(&coils[0]["revolutions"], (40.0 + TAU) / TAU + 1.0);
        assert_eq!((&coils[0]["clockwise"], &coils[0]["operation"], &coils[0]["body_name"]), (&json!(false), &json!("new"), &json!("g1 Gear")));
        assert_eq!((&coils[0]["sketch"], &coils[0]["name"], &coils[0]["axis"]), (&json!("g1 Thread 1"), &json!("g1 Coil 1"), &json!([0.0, 0.0, 1.0])));
        let cylinders = calls(&host, "solid.cylinder");
        assert_eq!(cylinders.len(), 3);
        assert_eq!((&cylinders[0]["name"], &cylinders[0]["operation"]), (&json!("g1 Core"), &json!("join")));
        close(&cylinders[0]["diameter"], 15.024814);
        close(&cylinders[0]["height"], 40.0);
        for (cut, name, base) in [(cylinders[1], "g1 End 1", -(TAU + 10.0)), (cylinders[2], "g1 End 2", 40.0)] {
            assert_eq!((&cut["name"], &cut["operation"], &cut["targets"]), (&json!(name), &json!("cut"), &json!(["g1 Gear"])));
            close(&cut["base"][2], base);
            close(&cut["height"], TAU + 10.0);
            close(&cut["diameter"], 2.0 * 11.990074 + 10.0);
        }
        assert_eq!(built.body, "g1 Gear");
        assert_eq!(built.sketches, ["g1 Thread 1"]);
        assert_eq!(built.features, ["g1 Coil 1", "g1 Core", "g1 End 1", "g1 End 2"]);
        assert!(built.notes.is_empty() && built.extra_bodies.is_empty());
    }

    #[test]
    fn three_starts_left_hand() {
        let frame = Frame::new([0.0; 3], Axis::Z);
        let mut host = FakeHost::default();
        let spec = worm(json!({"type": "worm", "starts": 3, "hand": "left", "bore_type": "none"}));
        let built = build_worm(&mut host, "g1", &spec, &frame).unwrap();
        let coils = calls(&host, "solid.coil");
        assert_eq!(coils.len(), 3);
        let lead = 3.0 * std::f64::consts::PI * 2.0;
        for (k, coil) in coils.iter().enumerate() {
            assert_eq!(coil["clockwise"], true);
            assert_eq!(coil["sketch"], format!("g1 Thread {}", k + 1));
            close(&coil["pitch"], lead);
            // start k is one axial pitch above start k - 1
            close(&coil["base"][2], k as f64 * std::f64::consts::PI * 2.0 - lead);
        }
        assert_eq!((&coils[0]["operation"], coils[0].get("targets")), (&json!("new"), None));
        for coil in &coils[1..] {
            assert_eq!((&coil["operation"], &coil["targets"], coil.get("body_name")), (&json!("join"), &json!(["g1 Gear"]), None));
        }
        assert_eq!(built.sketches, ["g1 Thread 1", "g1 Thread 2", "g1 Thread 3"]);
        assert_eq!(calls(&host, "solid.cylinder").len(), 3);
    }

    /// A worm on axis X at (5, 6, 7): its sketch plane holds the axis, its coil climbs along it
    /// from the placed origin.
    #[test]
    fn a_worm_on_axis_x_is_built_in_its_frame() {
        let frame = Frame::new([5.0, 6.0, 7.0], Axis::X);
        let mut host = FakeHost::default();
        build_worm(&mut host, "g2", &worm(json!({"type": "worm"})), &frame).unwrap();
        assert_eq!(calls(&host, "sketch.create")[0]["plane"], json!({"origin": [5.0, 6.0, 7.0], "x_dir": [0.0, 1.0, 0.0], "y_dir": [1.0, 0.0, 0.0]}));
        let coil = calls(&host, "solid.coil")[0];
        assert_eq!(coil["axis"], json!([1.0, 0.0, 0.0]));
        close(&coil["base"][0], 5.0 - TAU);
        assert_eq!((&coil["base"][1], &coil["base"][2]), (&json!(6.0), &json!(7.0)));
        let end = calls(&host, "solid.cylinder")[2];
        assert_eq!(end["base"], json!([45.0, 6.0, 7.0]));
    }
}
