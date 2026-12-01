//! Each gear is its own component, placed in the root and turning on a revolute joint about its
//! axis (a rack slides on a slider joint along its length). The gear's features are made while
//! its component is active, so they land in it.

use crate::frame::{placement_matrix, Frame};
use crate::host::{Host, HostError, HostErrorKind};
use crate::store::GearRecord;
use serde_json::{json, Value};

/// Makes the gear's component in the root and activates it. Returns its name, the name of its
/// placement (occurrence) and the placement's id.
pub fn begin_component(host: &mut dyn Host, id: &str, name: &str) -> Result<(String, String, Option<u64>), HostError> {
    let reply = host.run("component.create", json!({"name": name, "parent": "root", "activate": true}))?;
    let component = reply["name"].as_str().ok_or_else(|| failed(format!("component.create for gear {id} replied without a name: {reply}")))?;
    // A new component's only placement is named "<component>:1" when no other component has its
    // name (the create entry makes sure of that; V5).
    Ok((component.to_string(), format!("{component}:1"), reply["occurrence"].as_u64()))
}

/// Returns to the root, frees the gear's placement (the design's first part is grounded) and
/// joins it to the root with a revolute joint about the gear axis. Returns the joint's name.
///
/// The placement is freed unconditionally: `grounded: false` is a no-op for every gear but the
/// design's first part, and this way the create reply need not be carried here.
pub fn finish_component(host: &mut dyn Host, id: &str, occurrence: &str, frame: &Frame) -> Result<String, HostError> {
    finish_partner(host, id, occurrence, frame, frame)
}

/// Returns to the root, frees the placement and moves it so that what was built in `built`
/// stands in `placed` (`occurrence.move` with `to_matrix`; no move when they are the same).
fn place(host: &mut dyn Host, occurrence: &str, built: &Frame, placed: &Frame) -> Result<(), HostError> {
    host.run("component.activate.parent", json!({}))?;
    host.run("occurrence.ground", json!({"occurrence": occurrence, "grounded": false}))?;
    if !built.approx_eq(placed, 1e-12) {
        host.run("occurrence.move", json!({"occurrence": occurrence, "to_matrix": placement_matrix(built, placed)}))?;
    }
    Ok(())
}

/// [`finish_component`] for a gear built in `built` that belongs in `placed`: the placement is
/// moved there first, then joined to the root by a revolute joint about `placed`'s axis, which
/// takes the moved pose as its zero (V3, V4). Returns the joint's name as the reply gives it
/// (asked for as `<id> Axis`).
pub fn finish_partner(host: &mut dyn Host, id: &str, occurrence: &str, built: &Frame, placed: &Frame) -> Result<String, HostError> {
    place(host, occurrence, built, placed)?;
    let name = format!("{id} Axis");
    let reply = host.run(
        "joint.as_built",
        json!({"type": "revolute", "a": 0, "b": occurrence, "at": {"point": placed.origin, "z": placed.z}, "name": name}),
    )?;
    Ok(joint_name(&reply, name))
}

/// [`finish_partner`] for a rack, which slides instead of turning: the placement is moved to
/// `placed`, then joined to the root by a slider along `placed.x` (the rack's length) through
/// `placed.origin`; a positive slider value moves it along that x (V-R1). Returns the joint's
/// name as the reply gives it (asked for as `<id> Slide`).
pub fn finish_rack(host: &mut dyn Host, id: &str, occurrence: &str, built: &Frame, placed: &Frame) -> Result<String, HostError> {
    place(host, occurrence, built, placed)?;
    let name = format!("{id} Slide");
    let reply = host.run(
        "joint.as_built",
        json!({"type": "slider", "a": 0, "b": occurrence, "at": {"point": placed.origin, "z": placed.x}, "name": name}),
    )?;
    Ok(joint_name(&reply, name))
}

/// [`finish_partner`] for a gear locked to another gear's shaft: the moved placement is joined to
/// `base` (the base gear's placement, by id or name) by a rigid joint (V7). Returns the joint's
/// name as the reply gives it (asked for as `<id> Shaft`).
pub fn finish_locked(
    host: &mut dyn Host,
    id: &str,
    occurrence: &str,
    built: &Frame,
    placed: &Frame,
    base: Value,
) -> Result<String, HostError> {
    place(host, occurrence, built, placed)?;
    let name = format!("{id} Shaft");
    let reply = host.run("joint.as_built", json!({"type": "rigid", "a": base, "b": occurrence, "name": name}))?;
    Ok(joint_name(&reply, name))
}

/// The name a `joint.as_built` reply gives the joint, else the one asked for.
fn joint_name(reply: &Value, asked: String) -> String {
    reply["name"].as_str().map_or(asked, String::from)
}

/// Links two gears' revolute joints with `joint.gear`, by tooth counts (on crossed axes the
/// pitch radii ratio is not the tooth ratio, V2); `b` keeps its pose (V1). Returns the link's index.
pub fn link_gears(
    host: &mut dyn Host,
    a_joint: &str,
    b_joint: &str,
    a_teeth: u32,
    b_teeth: u32,
    internal: bool,
) -> Result<u64, HostError> {
    let mut params = json!({"a": a_joint, "b": b_joint, "ra": a_teeth, "rb": b_teeth});
    if internal {
        params["internal"] = json!(true);
    }
    let reply = host.run("joint.gear", params)?;
    reply["link"]
        .as_u64()
        .ok_or_else(|| failed(format!("joint.gear for {a_joint} and {b_joint} replied without a link: {reply}")))
}

/// joint.gear {a: worm_joint, b: wheel_joint, ra: starts, rb: teeth}: the worm drives, whichever was picked.
/// A wheel driven alone is held by the link, so the worm is always SolidCraft's `a`. The external
/// sign holds for both hands: Mate's crossed placement turns a left-hand pair's partner the other
/// way about the line of centres, which reverses one axis against the other just as the hand
/// reverses the thread's push (docs/reference/commands.md, "Worm drives by Mate Gear").
/// Returns the link's index.
pub fn link_worm(host: &mut dyn Host, worm_joint: &str, wheel_joint: &str, starts: u32, teeth: u32) -> Result<u64, HostError> {
    link_gears(host, worm_joint, wheel_joint, starts, teeth, false)
}

/// Links a pinion's revolute joint and a rack's slider with `joint.rack_pinion`, `a` driving `b`
/// (either may be the pinion), `radius` the pinion's reference pitch radius: the rack travels
/// radius × the turn in radians, and a positive pinion turn moves the slider positively (V-R2,
/// V-R3). `b` keeps its pose. Returns the link's index.
pub fn link_rack(host: &mut dyn Host, a_joint: &str, b_joint: &str, radius: f64) -> Result<u64, HostError> {
    let reply = host.run("joint.rack_pinion", json!({"a": a_joint, "b": b_joint, "radius": radius}))?;
    reply["link"]
        .as_u64()
        .ok_or_else(|| failed(format!("joint.rack_pinion for {a_joint} and {b_joint} replied without a link: {reply}")))
}

fn components(list: &Value) -> impl Iterator<Item = &Value> {
    list["components"].as_array().into_iter().flatten()
}

fn occurrences(component: &Value) -> impl Iterator<Item = &Value> {
    component["occurrences"].as_array().into_iter().flatten()
}

/// The gear's component in a `component.list` reply. With the placement's id: the component one
/// of whose placements has that id and the stored placement name (a component the user renamed
/// renames its placement with it, and that gear counts as gone). Without it (a record saved by
/// stage 1): the only component of the stored name, or among several the one holding one of the
/// gear's features.
pub fn find_component<'a>(list: &'a Value, id: &str, record: &GearRecord) -> Result<&'a Value, HostError> {
    let gone = || failed(format!("the component of gear {id} is not in the design"));
    if let Some(occurrence) = record.occurrence_id {
        return components(list)
            .find(|c| occurrences(c).any(|o| o["id"].as_u64() == Some(occurrence) && o["name"] == record.occurrence.as_str()))
            .ok_or_else(gone);
    }
    let named: Vec<&Value> = components(list).filter(|c| c["name"] == record.component.as_str()).collect();
    let holds_a_feature = |c: &Value| {
        c["features"].as_array().is_some_and(|names| names.iter().any(|n| record.features.iter().any(|f| n == f.as_str())))
    };
    match named.as_slice() {
        [] => Err(gone()),
        [only] => Ok(only),
        several => match several.iter().copied().filter(|c| holds_a_feature(c)).collect::<Vec<_>>().as_slice() {
            [one] => Ok(one),
            _ => Err(failed(format!(
                "the design has several components named {} and none can be told to be gear {id}'s",
                record.component
            ))),
        },
    }
}

/// How a command names `component`: its name when no other component in `list` has it, else its
/// numeric id (a shared name is refused as ambiguous, V5).
pub fn component_ref(list: &Value, component: &Value) -> Value {
    let shared = components(list).filter(|c| c["name"] == component["name"]).count() > 1;
    if shared {
        component["id"].clone()
    } else {
        component["name"].clone()
    }
}

/// The id of the gear's placement in a `component.list` reply: its stored id, else the id of
/// the placement of its stored name in its component (none when the reply gives no id).
pub fn placement_id(list: &Value, id: &str, record: &GearRecord) -> Result<Option<u64>, HostError> {
    if record.occurrence_id.is_some() {
        return Ok(record.occurrence_id);
    }
    let component = find_component(list, id, record)?;
    Ok(occurrences(component).find(|o| o["name"] == record.occurrence.as_str()).and_then(|o| o["id"].as_u64()))
}

/// The gear's frame where its component now is, from a `component.list` reply: the stored
/// placement carried by the transform of the gear's placement (a joint may have turned it). The
/// placement is found by its id, else by its stored name inside the gear's component.
pub fn component_frame_from(list: &Value, id: &str, record: &GearRecord) -> Result<Frame, HostError> {
    let component = find_component(list, id, record)?;
    let frame = Frame::new(record.placement.origin, record.placement.axis);
    let transform = occurrences(component)
        .find(|o| match record.occurrence_id {
            Some(occurrence) => o["id"].as_u64() == Some(occurrence),
            None => o["name"] == record.occurrence.as_str(),
        })
        .map(|o| &o["transform"]);
    match transform {
        None => Err(failed(format!("the placement {} of gear {id} is not in the design", record.occurrence))),
        // An identity transform may be left out.
        Some(Value::Null) => Ok(frame),
        Some(t) => {
            let m: [[f64; 4]; 4] = serde_json::from_value(t.clone())
                .map_err(|e| failed(format!("the transform of {} (gear {id}) cannot be read: {e}", record.occurrence)))?;
            Ok(frame.transformed(&m))
        }
    }
}

/// Deletes the gear's features and sketches, which takes its body with them; the component, its
/// placement and the joint stay. The gear's component must be active. Only what is still in the
/// component is deleted, so a feature the user deleted by hand does not fail the rebuild.
pub fn remove_geometry(host: &mut dyn Host, id: &str, record: &GearRecord) -> Result<(), HostError> {
    let list = host.run("component.list", json!({}))?;
    let part = find_component(&list, id, record)?;
    let has = |key: &str, name: &str| part[key].as_array().is_some_and(|names| names.iter().any(|n| n == name));
    // A name shared by a sketch and its feature ("g1 Bore") is listed twice and both go.
    let names: Vec<&String> = record
        .features
        .iter()
        .filter(|f| has("features", f))
        .chain(record.sketches.iter().filter(|s| has("sketches", s)))
        .collect();
    if !names.is_empty() {
        host.run("timeline.delete", json!({"features": names}))?;
    }
    Ok(())
}

/// Renames the gear's component to `name` and returns the names of the component and of its
/// placement, which SolidCraft renames with it ("Spur m2 z20:1" becomes "<name>:1",
/// commands.md): read back from the design by the placement's id `occurrence`, else made.
pub fn rename_component(
    host: &mut dyn Host,
    id: &str,
    record: &GearRecord,
    occurrence: Option<u64>,
    name: &str,
) -> Result<(String, String), HostError> {
    let list = host.run("component.list", json!({}))?;
    let target = component_ref(&list, find_component(&list, id, record)?);
    let reply = host.run("component.rename", json!({"component": target, "name": name}))?;
    let component = reply["name"]
        .as_str()
        .ok_or_else(|| failed(format!("component.rename for gear {id} replied without a name: {reply}")))?;
    let component = component.to_string();
    let listed = match occurrence {
        Some(occurrence) => {
            let list = host.run("component.list", json!({}))?;
            let name = components(&list)
                .flat_map(occurrences)
                .find(|o| o["id"].as_u64() == Some(occurrence))
                .and_then(|o| o["name"].as_str())
                .map(String::from);
            name
        }
        None => None,
    };
    let placement = listed.unwrap_or_else(|| format!("{component}:1"));
    Ok((component, placement))
}

fn failed(message: String) -> HostError {
    HostError { kind: HostErrorKind::CommandFailed, message }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::Axis;
    use crate::host::{FakeComponent, FakeHost};
    use crate::params::Placement;
    use gear_math::spec::GearSpec;

    fn record() -> GearRecord {
        GearRecord {
            spec: GearSpec::default(),
            placement: Placement { origin: [0.0; 3], axis: Axis::Z },
            component: "Spur m2 z20".into(),
            occurrence: "Spur m2 z20:1".into(),
            body: "g1 Gear".into(),
            joint: "g1 Axis".into(),
            features: vec!["g1 Teeth".into(), "g1 Bore".into()],
            sketches: vec!["g1 Profile".into(), "g1 Bore".into()],
            occurrence_id: None,
            lock: None,
        }
    }

    /// Two components named `Spur m2 z20`, ids 1 and 8, placements 2 and 9 (V5, V6).
    fn same_named() -> Value {
        json!({"components": [
            {"id": 1, "name": "Spur m2 z20", "features": ["Extrude1"], "occurrences": [{"id": 2, "component": 1, "name": "Spur m2 z20:1"}]},
            {"id": 8, "name": "Spur m2 z20", "features": ["g1 Teeth"], "occurrences": [{"id": 9, "component": 8, "name": "Spur m2 z20:2"}]},
            {"id": 12, "name": "Other", "features": [], "occurrences": [{"id": 13, "component": 12, "name": "Other:1"}]},
        ]})
    }

    /// A fake design holding empty components named `names` (placements 3, 5, ...), the root active.
    fn parts(names: &[&str]) -> FakeHost {
        let mut host = FakeHost::default();
        for name in names {
            host.run("component.create", json!({"name": name, "parent": "root", "activate": true})).unwrap();
        }
        host.active = None;
        host.calls.clear();
        host
    }

    fn names(host: &FakeHost) -> Vec<&str> {
        host.calls.iter().map(|(c, _)| c.as_str()).collect()
    }

    #[test]
    fn finish_partner_moves_before_the_joint() {
        let built = Frame::new([40.0, 0.0, 0.0], Axis::Z);
        let placed = built.turned(9f64.to_radians());
        let mut host = parts(&["P2"]);
        let joint = finish_partner(&mut host, "g2", "P2:1", &built, &placed).unwrap();
        assert_eq!(joint, "g2 Axis");
        assert_eq!(names(&host), ["component.activate.parent", "occurrence.ground", "occurrence.move", "joint.as_built"]);
        assert_eq!(host.calls[1].1, json!({"occurrence": "P2:1", "grounded": false}));
        assert_eq!(host.calls[2].1, json!({"occurrence": "P2:1", "to_matrix": placement_matrix(&built, &placed)}));
        assert_eq!(
            host.calls[3].1,
            json!({"type": "revolute", "a": 0, "b": "P2:1", "at": {"point": [40.0, 0.0, 0.0], "z": placed.z}, "name": "g2 Axis"})
        );

        let mut host = parts(&["P2"]);
        finish_partner(&mut host, "g2", "P2:1", &built, &built).unwrap();
        assert_eq!(names(&host), ["component.activate.parent", "occurrence.ground", "joint.as_built"]);
    }

    #[test]
    fn finish_locked_makes_a_rigid_joint() {
        let built = Frame::new([0.0, 0.0, 10.0], Axis::Z);
        let placed = built.turned(0.5);
        // P1's placement is 3
        let mut host = parts(&["P1", "P3"]);
        let joint = finish_locked(&mut host, "g2", "P3:1", &built, &placed, json!(3)).unwrap();
        assert_eq!(joint, "g2 Shaft");
        assert_eq!(names(&host), ["component.activate.parent", "occurrence.ground", "occurrence.move", "joint.as_built"]);
        assert_eq!(host.calls[3].1, json!({"type": "rigid", "a": 3, "b": "P3:1", "name": "g2 Shaft"}));
        assert_eq!(host.joints.len(), 1);
        assert_eq!(host.joints[0].kind, "rigid");
    }

    /// A rack built at (20, -31.415927, 0) and turned +90 degrees about its z there, so its frame's
    /// x (its length, the slider's travel) is +Y: moved first, then a slider along that x through
    /// its origin; no revolute joint.
    #[test]
    fn finish_rack_makes_a_slider_along_x() {
        let built = Frame::new([20.0, -31.415927, 0.0], Axis::Z);
        let placed = built.turned(std::f64::consts::FRAC_PI_2);
        let mut host = parts(&["P1", "P2"]);
        let joint = finish_rack(&mut host, "g2", "P2:1", &built, &placed).unwrap();
        assert_eq!(joint, "g2 Slide");
        assert_eq!(names(&host), ["component.activate.parent", "occurrence.ground", "occurrence.move", "joint.as_built"]);
        let slider = &host.calls[3].1;
        assert_eq!((&slider["type"], &slider["a"], &slider["b"], &slider["name"]), (&json!("slider"), &json!(0), &json!("P2:1"), &json!("g2 Slide")));
        assert_eq!(slider["at"]["point"], json!([20.0, -31.415927, 0.0]));
        let z: Vec<f64> = slider["at"]["z"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
        assert!(z.iter().zip([0.0, 1.0, 0.0]).all(|(a, b)| (a - b).abs() < 1e-12), "{z:?}");
        assert_eq!(slider.as_object().unwrap().len(), 5, "{slider}");
        assert_eq!(host.joints.iter().map(|j| j.kind.as_str()).collect::<Vec<_>>(), ["slider"]);

        // not moved when built where it stands; the name comes from the reply
        let mut host = Naming(parts(&["P1", "P2"]), Some("g2 Slide 2"));
        assert_eq!(finish_rack(&mut host, "g2", "P2:1", &built, &built).unwrap(), "g2 Slide 2");
        assert!(host.0.calls.iter().all(|(c, _)| c != "occurrence.move"));
    }

    /// A host whose `joint.as_built` names the joint `renamed` (none: leaves the name out).
    struct Naming(FakeHost, Option<&'static str>);

    impl Host for Naming {
        fn run(&mut self, command: &str, params: Value) -> Result<Value, HostError> {
            let mut reply = self.0.run(command, params)?;
            if command == "joint.as_built" {
                match self.1 {
                    Some(name) => reply["name"] = json!(name),
                    None => {
                        reply.as_object_mut().unwrap().remove("name");
                    }
                }
            }
            Ok(reply)
        }
        fn open_form(&mut self, _: &str, _: Value) -> Result<(), HostError> {
            Ok(())
        }
    }

    #[test]
    fn the_joint_name_comes_from_the_reply() {
        let built = Frame::new([40.0, 0.0, 0.0], Axis::Z);
        for (named, expected) in [(Some("g2 Axis 2"), "g2 Axis 2"), (None, "g2 Axis")] {
            let mut host = Naming(parts(&["P1", "P2"]), named);
            assert_eq!(finish_partner(&mut host, "g2", "P2:1", &built, &built).unwrap(), expected);
        }
        for (named, expected) in [(Some("g2 Shaft 2"), "g2 Shaft 2"), (None, "g2 Shaft")] {
            let mut host = Naming(parts(&["P1", "P2"]), named);
            assert_eq!(finish_locked(&mut host, "g2", "P2:1", &built, &built, json!(3)).unwrap(), expected);
        }
    }

    #[test]
    fn link_gears_uses_tooth_counts() {
        let mut host = parts(&["P1", "P2"]);
        let frame = Frame::new([0.0; 3], Axis::Z);
        finish_component(&mut host, "g1", "P1:1", &frame).unwrap();
        finish_component(&mut host, "g2", "P2:1", &frame.moved([60.0, 0.0, 0.0])).unwrap();
        host.calls.clear();
        host.loose_links = true;
        assert_eq!(link_gears(&mut host, "g1 Axis", "g2 Axis", 20, 40, false).unwrap(), 0);
        assert_eq!(host.calls, [("joint.gear".to_string(), json!({"a": "g1 Axis", "b": "g2 Axis", "ra": 20, "rb": 40}))]);
        assert_eq!(link_gears(&mut host, "g1 Axis", "g2 Axis", 20, 40, true).unwrap(), 1);
        assert_eq!(host.calls[1].1, json!({"a": "g1 Axis", "b": "g2 Axis", "ra": 20, "rb": 40, "internal": true}));
        let ids: Vec<u64> = host.joints.iter().map(|j| j.id).collect();
        assert_eq!(host.motion_links[0].a, ids[0]);
        assert_eq!(host.motion_links[0].b, ids[1]);
        assert_eq!(host.motion_links[1].coupling, json!({"type": "gear", "ra": 20, "rb": 40, "internal": true}));
    }

    /// `link_rack` couples the two joints with `joint.rack_pinion`, `a` driving `b`, and returns
    /// the link's index.
    #[test]
    fn link_rack_couples_a_pinion_and_a_slider() {
        let mut host = parts(&["P1", "P2"]);
        let frame = Frame::new([0.0; 3], Axis::Z);
        finish_component(&mut host, "g1", "P1:1", &frame).unwrap();
        finish_rack(&mut host, "g2", "P2:1", &frame.moved([20.0, 0.0, 0.0]), &frame.moved([20.0, 0.0, 0.0])).unwrap();
        host.calls.clear();
        assert_eq!(link_rack(&mut host, "g1 Axis", "g2 Slide", 20.0).unwrap(), 0);
        assert_eq!(host.calls, [("joint.rack_pinion".to_string(), json!({"a": "g1 Axis", "b": "g2 Slide", "radius": 20.0}))]);
        assert_eq!(link_rack(&mut host, "g2 Slide", "g1 Axis", 20.0).unwrap(), 1);
        assert_eq!(host.motion_links[1].coupling, json!({"type": "rack_pinion", "radius": 20.0}));
        assert!(link_rack(&mut host, "g1 Axis", "g1 Axis", 20.0).is_err());
    }

    #[test]
    fn the_fake_moves_the_placement_and_lists_joints() {
        let mut host = parts(&["P2", "P1"]);
        let built = Frame::new([40.0, 0.0, 0.0], Axis::Z);
        let placed = built.turned(9f64.to_radians());
        finish_partner(&mut host, "g2", "P2:1", &built, &placed).unwrap();
        // the placement's transform carries the built frame onto the placed one
        let m = host.parts[0].transform.unwrap();
        assert!(built.transformed(&m).approx_eq(&placed, 1e-12));
        // also by the placement's id
        host.run("occurrence.move", json!({"occurrence": 3, "to_matrix": placement_matrix(&built, &built)})).unwrap();
        assert!(built.transformed(&host.parts[0].transform.unwrap()).approx_eq(&built, 1e-12));
        finish_component(&mut host, "g1", "P1:1", &Frame::new([0.0; 3], Axis::Z)).unwrap();
        link_gears(&mut host, "g2 Axis", "g1 Axis", 10, 20, false).unwrap();
        let list = host.run("joint.list", json!({})).unwrap();
        let (j2, j1) = (host.joints[0].id, host.joints[1].id);
        // the ends are placement ids, as SolidCraft lists them (V8)
        assert_eq!(list["joints"][0], json!({"id": j2, "name": "g2 Axis", "type": "revolute", "a": 0, "b": 3}));
        assert_eq!(list["links"], json!([{"a": j2, "b": j1, "coupling": {"type": "gear", "ra": 10, "rb": 20}, "ratio": -0.5}]));
        // deleting a joint takes its links with it (commands.md)
        host.run("joint.delete", json!({"joint": "g2 Axis"})).unwrap();
        assert!(host.joints.len() == 1 && host.motion_links.is_empty());
    }

    #[test]
    fn find_component_by_occurrence_id_among_same_named() {
        let list = same_named();
        let record = GearRecord { occurrence: "Spur m2 z20:2".into(), occurrence_id: Some(9), features: vec![], ..record() };
        let found = find_component(&list, "g1", &record).unwrap();
        assert_eq!(found["id"], 8);
        assert_eq!(component_ref(&list, found), json!(8));
        let other = &list["components"][2];
        assert_eq!(component_ref(&list, other), json!("Other"));
    }

    #[test]
    fn find_component_without_an_id_uses_the_name_then_the_features() {
        let mut list = same_named();
        let record = GearRecord { features: vec!["g1 Teeth".into()], ..record() };
        assert_eq!(find_component(&list, "g1", &record).unwrap()["id"], 8);
        list["components"][1]["features"] = json!([]);
        let e = find_component(&list, "g1", &record).unwrap_err();
        assert_eq!(e.kind, HostErrorKind::CommandFailed);
        assert!(e.message.contains("several components named Spur m2 z20"), "{}", e.message);
    }

    fn design(features: &[&str], sketches: &[&str]) -> FakeHost {
        let names = |v: &[&str]| v.iter().map(|s| s.to_string()).collect();
        let mut host = FakeHost::default();
        host.parts = vec![
            FakeComponent { name: "Other".into(), features: names(&["g1 Teeth"]), ..FakeComponent::default() },
            FakeComponent { name: "Spur m2 z20".into(), features: names(features), sketches: names(sketches), ..FakeComponent::default() },
        ];
        host
    }

    #[test]
    fn remove_geometry_deletes_features_and_sketches_in_one_step() {
        let mut host = design(&["g1 Teeth", "g1 Bore"], &["g1 Profile", "g1 Bore"]);
        remove_geometry(&mut host, "g1", &record()).unwrap();
        assert_eq!(
            host.calls,
            [
                ("component.list".to_string(), json!({})),
                ("timeline.delete".to_string(), json!({"features": ["g1 Teeth", "g1 Bore", "g1 Profile", "g1 Bore"]})),
            ]
        );
    }

    #[test]
    fn remove_geometry_skips_what_was_deleted_by_hand() {
        // the bore cut was deleted by hand; another component's "g1 Teeth" does not count
        let mut host = design(&["g1 Teeth"], &["g1 Profile", "g1 Bore"]);
        remove_geometry(&mut host, "g1", &record()).unwrap();
        assert_eq!(host.calls[1], ("timeline.delete".to_string(), json!({"features": ["g1 Teeth", "g1 Profile", "g1 Bore"]})));

        let mut host = design(&[], &[]);
        remove_geometry(&mut host, "g1", &record()).unwrap();
        assert_eq!(host.calls.iter().map(|(c, _)| c.as_str()).collect::<Vec<_>>(), ["component.list"]);
    }

    #[test]
    fn remove_geometry_refuses_a_missing_component() {
        let mut host = design(&["g1 Teeth"], &["g1 Profile"]);
        host.parts.retain(|p| p.name != "Spur m2 z20");
        let e = remove_geometry(&mut host, "g1", &record()).unwrap_err();
        assert_eq!(e.kind, HostErrorKind::CommandFailed);
        assert!(e.message.contains("gear g1") && !e.message.contains("g1 Gear"), "{}", e.message);
        assert_eq!(host.calls.iter().map(|(c, _)| c.as_str()).collect::<Vec<_>>(), ["component.list"]);
    }
}
