//! The strong worm wheel: one sector of the wheel, one tooth pitch wide, revolved from the blank's
//! radial profile (its tops hollowed by the throat), the tooth space lofted through the wheel's
//! planes as a body and cut from both edges of the sector, and the sector patterned round and
//! joined (commands.md, "Worm gears": the sector route).

use super::teeth::{created_curves, plane, Built};
use crate::frame::Frame;
use crate::host::{Host, HostError};
use gear_math::centre::bore_inner_radius;
use gear_math::spec::GearSpec;
use gear_math::wheel_sections::{blank_profile, space_zero_angle, wheel_sections};
use serde_json::{json, Value};

/// The radius the sectors start from, mm; the core cylinder fills the hole they leave round the
/// axis (the route verified from 2.5 for modules 1 to 5, commands.md).
pub const SECTOR_INNER_RADIUS: f64 = 2.5;
/// How far the core cylinder reaches into the sectors, mm.
const CORE_OVERLAP: f64 = 0.5;
/// A root arc shorter than this is left out: the generating thread is pointed and both flanks
/// start at one point (`gear_math::wheel_sections`), mm.
const POINT: f64 = 1e-9;

/// The strong wheel in `frame` (lower face at z 0): the sector blank `<id> Blank` (angle
/// `space_zero_angle` .. + 2π/z, from r_in to r_e, its tops hollowed by the throat in the revolved
/// profile `<id> Blank Profile`), per plane a sketch `<id> Space <k>` (root arc, right flank
/// spline, outer arc, left flank spline: one closed tooth space), `solid.loft` `<id> Space` as a
/// body, patterned once to the sector's other edge (`<id> Space Copy`), `solid.combine` cut from
/// the blank (`<id> Cut`), the sector patterned round and joined (`<id> Teeth`, body `<id> Gear`),
/// the core cylinder joined (`<id> Core`) unless the bore holds the sectors' inner circle; the
/// centre features follow as for any wheel.
///
/// Every SolidCraft command here either builds or ends the whole run, which SolidCraft then rolls
/// back (a failed command cannot be caught, commands.md): which wheels are built strong is decided
/// before building, by `GearSpec::validate`.
pub fn build_strong_wheel(host: &mut dyn Host, id: &str, spec: &GearSpec, frame: &Frame) -> Result<Built, HostError> {
    let body = format!("{id} Gear");
    let mut built = Built { body: body.clone(), extra_bodies: Vec::new(), features: Vec::new(), sketches: Vec::new(), notes: Vec::new() };
    let pitch_deg = 360.0 / spec.teeth as f64;
    let axis = json!({"origin": frame.origin, "dir": frame.z});
    let width = spec.face_width;

    // The blank: the profile in the plane through the axis that holds space 0's centre, drawn with
    // its y along −z, so that the revolve turns towards +y (counter-clockwise, commands.md).
    let start = frame.turned(space_zero_angle(spec));
    let down = frame.z.map(|v| -v);
    let profile_sketch = format!("{id} Blank Profile");
    host.run("sketch.create", json!({"plane": plane(frame.origin, start.x, down), "name": profile_sketch}))?;
    let at = |p: [f64; 2]| [p[0], -p[1]];
    let profile = blank_profile(spec, SECTOR_INNER_RADIUS);
    let line = |host: &mut dyn Host, points: &[[f64; 2]]| -> Result<(), HostError> {
        let points: Vec<[f64; 2]> = points.iter().map(|&p| at(p)).collect();
        created_curves(id, "sketch.line", &host.run("sketch.line", json!({"points": points}))?)?;
        Ok(())
    };
    line(host, &profile.before)?;
    if let Some(arc) = &profile.throat {
        // counter-clockwise in the sketch (y = −z): from the lower end through the innermost point
        let params = json!({"center": at(arc.centre), "start": at(arc.from), "end": at(arc.to)});
        created_curves(id, "sketch.arc.center_point", &host.run("sketch.arc.center_point", params)?)?;
        line(host, &profile.after)?;
    }
    host.run("sketch.finish", json!({}))?;
    built.sketches.push(profile_sketch.clone());
    let blank = format!("{id} Blank");
    host.run(
        "solid.revolve",
        json!({"sketch": profile_sketch, "axis": axis, "angle": pitch_deg, "operation": "new", "name": blank, "body_name": body}),
    )?;
    built.features.push(blank);

    // One tooth space, lofted through the planes as a body of its own.
    let mut sections = Vec::new();
    for (k, s) in wheel_sections(spec).iter().enumerate() {
        let name = format!("{id} Space {}", k + 1);
        host.run("sketch.create", json!({"plane": plane(frame.point([0.0, 0.0, width / 2.0 + s.h]), frame.x, frame.y), "name": name}))?;
        let (root_l, root_r) = (s.left[0], s.right[0]);
        if (root_l[0] - root_r[0]).hypot(root_l[1] - root_r[1]) > POINT {
            arc(host, id, root_l, root_r)?;
        }
        spline(host, id, s.right.clone())?;
        arc(host, id, *s.left.last().unwrap(), *s.right.last().unwrap())?;
        spline(host, id, s.left.iter().rev().copied().collect())?;
        host.run("sketch.finish", json!({}))?;
        sections.push(json!({"sketch": name}));
        built.sketches.push(name);
    }
    let space = format!("{id} Space");
    host.run("solid.loft", json!({"sections": sections, "operation": "new", "name": space, "body_name": space}))?;
    // The copy at the sector's other edge is named `<body> (2)` (commands.md).
    let copy = format!("{id} Space Copy");
    host.run("solid.pattern.circular", json!({"bodies": [space], "axis": axis, "count": 2, "angle": pitch_deg, "name": copy}))?;
    let cut = format!("{id} Cut");
    host.run("solid.combine", json!({"target": body, "tools": [space.clone(), format!("{space} (2)")], "operation": "cut", "name": cut}))?;
    let teeth = format!("{id} Teeth");
    host.run("solid.pattern.circular", json!({"bodies": [body], "axis": axis, "count": spec.teeth, "join": true, "name": teeth}))?;
    built.features.extend([space, copy, cut, teeth]);
    // The hole the sectors leave round the axis is filled, unless the bore takes it away anyway
    // (the join costs about 4 s on the turntable wheel).
    if bore_inner_radius(&spec.centre.bore, spec.print.bore_oversize) < SECTOR_INNER_RADIUS {
        let core = format!("{id} Core");
        host.run(
            "solid.cylinder",
            json!({
                "diameter": 2.0 * (SECTOR_INNER_RADIUS + CORE_OVERLAP),
                "height": width,
                "base": frame.origin,
                "axis": frame.z,
                "operation": "join",
                "targets": [body],
                "name": core,
            }),
        )?;
        built.features.push(core);
    }
    Ok(built)
}

/// An arc about the wheel's axis, counter-clockwise from `from` to `to`.
fn arc(host: &mut dyn Host, id: &str, from: [f64; 2], to: [f64; 2]) -> Result<(), HostError> {
    let params = json!({"center": [0.0, 0.0], "start": from, "end": to});
    created_curves(id, "sketch.arc.center_point", &host.run("sketch.arc.center_point", params)?)?;
    Ok(())
}

/// A flank: a spline through every one of its points. Every plane's flank has as many points
/// (`gear_math::wheel_sections::RADII` + 1), so the loft's sections are alike; a spline fitted to a
/// tolerance (`sketch.spline.fit_tolerance`) picks its own points in each plane, and with such
/// flanks SolidCraft refused many wheels (commands.md, "The strong wheel's build table").
fn spline(host: &mut dyn Host, id: &str, points: Vec<[f64; 2]>) -> Result<(), HostError> {
    let params: Value = json!({"points": points});
    created_curves(id, "sketch.spline.fit_point", &host.run("sketch.spline.fit_point", params)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::teeth::build_teeth;
    use crate::frame::Axis;
    use crate::host::FakeHost;
    use crate::params::parse_create;
    use gear_math::worm::plain_wheel;

    /// The turntable wheel (module 2, 1 start, pitch diameter 20, 25°, share 0.45, backlash 0.1),
    /// 12 mm wide unless `more` says otherwise.
    fn wheel(more: Value) -> GearSpec {
        let mut params = json!({"type": "worm_wheel", "teeth": 40, "face_width": 12, "pressure_angle": 25});
        for (k, v) in more.as_object().unwrap() {
            params[k] = v.clone();
        }
        let spec = parse_create(&params).unwrap().spec;
        spec.validate().unwrap();
        spec
    }

    /// The feasibility build's pair: module 2, 1 start, pitch diameter 18, 20°, share 0.5, 15 mm wide.
    fn feasibility_wheel() -> GearSpec {
        wheel(json!({"worm_diameter": 18, "pressure_angle": 20, "thread_share": 0.5, "face_width": 15}))
    }

    fn build(spec: &GearSpec) -> (Built, FakeHost) {
        let mut host = FakeHost::default();
        let built = build_strong_wheel(&mut host, "g2", spec, &Frame::new([0.0; 3], Axis::Z)).unwrap();
        (built, host)
    }

    fn calls<'a>(host: &'a FakeHost, command: &str) -> Vec<&'a Value> {
        host.calls.iter().filter(|(c, _)| c == command).map(|(_, p)| p).collect()
    }

    /// The commands of each sketch, from its `sketch.create` to its `sketch.finish`, by name.
    fn sketches(host: &FakeHost) -> Vec<(String, Value, Vec<&str>)> {
        let mut out: Vec<(String, Value, Vec<&str>)> = Vec::new();
        for (command, params) in &host.calls {
            match command.as_str() {
                "sketch.create" => out.push((params["name"].as_str().unwrap().to_string(), params["plane"].clone(), Vec::new())),
                "sketch.finish" => {}
                c if c.starts_with("sketch.") => out.last_mut().unwrap().2.push(c),
                _ => {}
            }
        }
        out
    }

    fn close(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-9, "{a} != {b}");
    }

    #[test]
    fn strong_wheel_lofts_one_space_through_three_planes() {
        let (built, host) = build(&wheel(json!({})));
        let spaces: Vec<_> = sketches(&host).into_iter().filter(|(n, _, _)| n.starts_with("g2 Space")).collect();
        assert_eq!(spaces.len(), 3);
        for (k, (name, plane, curves)) in spaces.iter().enumerate() {
            assert_eq!(*name, format!("g2 Space {}", k + 1));
            close(plane["origin"][2].as_f64().unwrap(), [6.0 - 6.3, 6.0, 6.0 + 6.3][k]);
            assert_eq!((&plane["x_dir"], &plane["y_dir"]), (&json!([1.0, 0.0, 0.0]), &json!([0.0, 1.0, 0.0])));
            assert_eq!(curves, &["sketch.arc.center_point", "sketch.spline.fit_point", "sketch.arc.center_point", "sketch.spline.fit_point"]);
        }
        let lofts = calls(&host, "solid.loft");
        assert_eq!(lofts.len(), 1);
        assert_eq!(lofts[0]["sections"], json!([{"sketch": "g2 Space 1"}, {"sketch": "g2 Space 2"}, {"sketch": "g2 Space 3"}]));
        assert_eq!((&lofts[0]["operation"], &lofts[0]["body_name"]), (&json!("new"), &json!("g2 Space")));
        let cuts = calls(&host, "solid.combine");
        assert_eq!(cuts.len(), 1);
        assert_eq!(
            (&cuts[0]["target"], &cuts[0]["tools"], &cuts[0]["operation"]),
            (&json!("g2 Gear"), &json!(["g2 Space", "g2 Space (2)"]), &json!("cut"))
        );
        let patterns = calls(&host, "solid.pattern.circular");
        let axis = json!({"origin": [0.0, 0.0, 0.0], "dir": [0.0, 0.0, 1.0]});
        // the space copied once to the sector's other edge, then the sector round and joined
        assert_eq!(patterns[0], &json!({"bodies": ["g2 Space"], "axis": axis, "count": 2, "angle": 9.0, "name": "g2 Space Copy"}));
        let joined: Vec<_> = patterns.iter().filter(|p| p["join"] == true).collect();
        assert_eq!(joined.len(), 1);
        assert_eq!((&joined[0]["bodies"], &joined[0]["count"], &joined[0]["name"]), (&json!(["g2 Gear"]), &json!(40), &json!("g2 Teeth")));
        assert_eq!(built.body, "g2 Gear");
        assert_eq!(built.features, ["g2 Blank", "g2 Space", "g2 Space Copy", "g2 Cut", "g2 Teeth"]);
        assert_eq!(built.sketches, ["g2 Blank Profile", "g2 Space 1", "g2 Space 2", "g2 Space 3"]);
        assert!(built.notes.is_empty() && built.extra_bodies.is_empty());
        // the 5 mm bore (cut 5.2) takes the sectors' inner circle away: no core
        assert!(calls(&host, "solid.cylinder").is_empty());
        // the feasibility build's 15 mm wheel: 5 planes
        let (built, _) = build(&feasibility_wheel());
        assert_eq!(built.sketches.iter().filter(|s| s.starts_with("g2 Space ")).count(), 5);
    }

    #[test]
    fn the_sector_starts_at_space_zero() {
        let spec = wheel(json!({}));
        let zero = space_zero_angle(&spec);
        let (_, host) = build(&spec);
        let all = sketches(&host);
        let (name, plane, curves) = &all[0];
        assert_eq!(name, "g2 Blank Profile");
        // the profile's plane holds the axis and space 0's centre; its y is −z
        assert_eq!(plane["y_dir"], json!([0.0, 0.0, -1.0]));
        close(plane["x_dir"][0].as_f64().unwrap(), zero.cos());
        close(plane["x_dir"][1].as_f64().unwrap(), zero.sin());
        assert_eq!(curves, &["sketch.line", "sketch.arc.center_point", "sketch.line"]);
        let revolve = calls(&host, "solid.revolve");
        assert_eq!(revolve.len(), 1);
        assert_eq!(
            revolve[0],
            &json!({"sketch": "g2 Blank Profile", "axis": {"origin": [0.0, 0.0, 0.0], "dir": [0.0, 0.0, 1.0]}, "angle": 9.0,
                    "operation": "new", "name": "g2 Blank", "body_name": "g2 Gear"})
        );
        // the throat: centre (a, −W/2) in the sketch, from the lower end up
        let arc = calls(&host, "sketch.arc.center_point")[0];
        assert_eq!(arc["center"], json!([50.0, -6.0]));
        assert!(arc["start"][1].as_f64().unwrap() > arc["end"][1].as_f64().unwrap());
        // the mid-plane space's root arc is centred on space 0's angle
        let splines = calls(&host, "sketch.spline.fit_point");
        let (right, left) = (&splines[2]["points"], &splines[3]["points"]);
        let angle = |p: &Value| p[1].as_f64().unwrap().atan2(p[0].as_f64().unwrap());
        let left_foot = &left[left.as_array().unwrap().len() - 1];
        assert!((0.5 * (angle(&right[0]) + angle(left_foot)) - zero).abs() < 1e-9);
        assert!(angle(&right[0]) > zero && angle(left_foot) < zero);
    }

    #[test]
    fn strong_wheel_calls_do_not_grow_with_teeth() {
        let count = |spec: &GearSpec| build(spec).1.calls.len();
        let (z24, z80) = (count(&wheel(json!({"teeth": 24}))), count(&wheel(json!({"teeth": 80}))));
        assert_eq!(z24, z80);
        // 6 for the blank, 6 a plane, loft, 2 patterns, the cut (and the core without a bore)
        assert_eq!(z24, 6 + 3 * 6 + 4);
        let five = count(&wheel(json!({"face_width": 16, "bore_type": "none"})));
        assert_eq!(five, 6 + 5 * 6 + 5);
        assert!(five <= 50);
    }

    /// A preview builds the plain wheel exactly as a plain wheel is built, with the note that the
    /// Run builds the strong one; a plain wheel is the plain wheel in a Run too, without the note.
    #[test]
    fn a_preview_builds_the_plain_wheel() {
        let frame = Frame::new([0.0; 3], Axis::Z);
        let spec = wheel(json!({}));
        let mut host = FakeHost::default();
        let built = build_teeth(&mut host, "g2", &spec, &frame, true).unwrap();
        assert!(calls(&host, "solid.loft").is_empty());
        let sweeps = calls(&host, "solid.sweep");
        assert_eq!(sweeps.len(), 1);
        let plain = plain_wheel(&spec);
        let twist = gear_math::dims::cyl_dims(&plain).row_twist_rad.to_degrees();
        assert_eq!(sweeps[0]["twist"], format!("{twist:.6} deg"));
        assert!(twist > 0.0, "a right hand turns counter-clockwise going up");
        let mut alone = FakeHost::default();
        let plain_built = build_teeth(&mut alone, "g2", &plain, &frame, true).unwrap();
        assert_eq!(host.calls, alone.calls);
        assert_eq!((&built.body, &built.features, &built.sketches), (&plain_built.body, &plain_built.features, &plain_built.sketches));
        assert_eq!(built.body, "g2 Gear");
        let seconds = gear_math::wheel_sections::strong_wheel_seconds(&spec);
        assert_eq!(
            built.notes,
            [json!({"code": "strong_wheel_on_run", "message":
                format!("the preview shows the plain wheel; Run calculates the strong wheel (about {seconds} s)")})]
        );
        // the plain wheel in a Run
        let plain_kind = wheel(json!({"wheel_kind": "plain"}));
        let mut host = FakeHost::default();
        let built = build_teeth(&mut host, "g2", &plain_kind, &frame, false).unwrap();
        assert!(calls(&host, "solid.loft").is_empty() && built.notes.is_empty());
        assert_eq!(calls(&host, "solid.sweep").len(), 1);
        // and the strong wheel in a Run
        let mut host = FakeHost::default();
        let built = build_teeth(&mut host, "g2", &spec, &frame, false).unwrap();
        assert_eq!((calls(&host, "solid.loft").len(), calls(&host, "solid.sweep").len()), (1, 0));
        assert!(built.notes.is_empty());
    }

    /// Every strong wheel gets its hollowed tops from the revolved blank: no tops step of its own
    /// that could fail apart (no torus), so no wheel is ever built without them and no note says so.
    #[test]
    fn every_strong_wheel_has_its_tops() {
        for teeth in [12, 24, 40, 60, 80] {
            for width in [6.0, 12.0, 16.0] {
                // 5 planes need 17 teeth
                if teeth < 17 && width > 12.0 {
                    continue;
                }
                let spec = wheel(json!({"teeth": teeth, "face_width": width}));
                let (built, host) = build(&spec);
                assert!(calls(&host, "solid.torus").is_empty());
                assert_eq!(calls(&host, "solid.revolve").len(), 1);
                let profile = &sketches(&host)[0];
                assert_eq!(profile.2.iter().filter(|c| **c == "sketch.arc.center_point").count(), 1, "z{teeth} W{width}");
                assert!(built.notes.is_empty());
            }
        }
    }

    /// A failed command cannot be caught: SolidCraft ends the run there and rolls it back
    /// (commands.md). The builder hands the failure on as it is and tries nothing after it: no
    /// clean-up of its own (there is nothing left to clean up), no second attempt.
    #[test]
    fn a_refused_cut_ends_the_build() {
        let mut host = FakeHost::default();
        host.fail = Some(("solid.combine".into(), 1));
        let e = build_strong_wheel(&mut host, "g2", &wheel(json!({})), &Frame::new([0.0; 3], Axis::Z)).unwrap_err();
        assert!(e.message.contains("SMLib"), "{}", e.message);
        assert_eq!(host.calls.last().unwrap().0, "solid.combine");
        assert!(calls(&host, "timeline.delete").is_empty());
    }

    /// A pointed generating thread (the turntable wheel at 30°: its flanks meet before its tip)
    /// leaves no root arc: in every plane both flanks start at one point, and the space is closed
    /// by the two splines and the outer arc.
    #[test]
    fn a_pointed_root_has_no_arc() {
        let (built, host) = build(&wheel(json!({"pressure_angle": 30})));
        let spaces: Vec<_> = sketches(&host).into_iter().filter(|(n, _, _)| n.starts_with("g2 Space")).collect();
        assert_eq!(spaces.len(), 3);
        for (_, _, curves) in &spaces {
            assert_eq!(curves, &["sketch.spline.fit_point", "sketch.arc.center_point", "sketch.spline.fit_point"]);
        }
        assert_eq!(built.features.len(), 5);
    }

    /// The wheels `just wheel-check` builds are strong wheels the rules accept (the corners of the
    /// region the strong wheel is offered in), and a 2-start strong wheel or one of 16 teeth and
    /// 5 planes is refused before anything is built.
    #[test]
    fn the_wheel_check_corners_are_offered() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../gears/tests/wheels");
        let mut count = 0;
        for entry in std::fs::read_dir(dir).unwrap() {
            let case: Value = serde_json::from_str(&std::fs::read_to_string(entry.unwrap().path()).unwrap()).unwrap();
            let spec = parse_create(&case["params"]).unwrap().spec;
            assert_eq!((spec.wheel_kind.clone(), spec.validate()), (gear_math::spec::WheelKind::Strong, Ok(())), "{case}");
            count += 1;
        }
        assert_eq!(count, 7);
        let field = |more: Value| {
            let mut params = json!({"type": "worm_wheel", "teeth": 40, "face_width": 12, "pressure_angle": 25});
            params.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            crate::params::read_create(&params).unwrap().spec.validate().map_err(|e| e.field)
        };
        assert_eq!(field(json!({"starts": 2})), Err("wheel_kind"));
        assert_eq!(field(json!({"starts": 2, "wheel_kind": "plain"})), Ok(()));
        assert_eq!(field(json!({"teeth": 16, "face_width": 15})), Err("face_width"));
        assert_eq!(field(json!({"teeth": 17, "face_width": 15})), Ok(()));
    }

    /// The sectors start 2.5 mm from the axis: a core cylinder 6 mm across fills the hole they
    /// leave, unless the bore as cut holds that circle (a round 5 mm bore cuts 5.2, a hex 5 mm
    /// across the flats 5.2 there); a 4 mm bore, a D bore whose flat comes nearer, or no bore get it.
    #[test]
    fn the_core_fills_what_the_bore_leaves() {
        for (bore, core) in [
            (json!({"bore_type": "none"}), true),
            (json!({"bore_type": "round", "bore_diameter": 5}), false),
            (json!({"bore_type": "round", "bore_diameter": 4}), true),
            (json!({"bore_type": "hex", "bore_diameter": 5}), false),
            (json!({"bore_type": "d", "bore_diameter": 5, "d_flat_depth": 0.5}), true),
        ] {
            let (built, host) = build(&wheel(bore.clone()));
            let cylinders = calls(&host, "solid.cylinder");
            assert_eq!(cylinders.len(), usize::from(core), "{bore}");
            assert_eq!(built.features.last().unwrap() == "g2 Core", core, "{bore}");
            if core {
                assert_eq!(
                    cylinders[0],
                    &json!({"diameter": 6.0, "height": 12.0, "base": [0.0, 0.0, 0.0], "axis": [0.0, 0.0, 1.0], "operation": "join",
                            "targets": ["g2 Gear"], "name": "g2 Core"})
                );
            }
        }
    }
}
