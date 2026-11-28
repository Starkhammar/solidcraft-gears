//! Each gear is its own component, placed in the root and turning on a revolute joint about its
//! axis. The gear's features are made while its component is active, so they land in it.

use crate::frame::Frame;
use crate::host::{Host, HostError, HostErrorKind};
use crate::store::GearRecord;
use serde_json::json;

/// Makes the gear's component in the root and activates it. Returns its name and the name of its
/// placement (occurrence).
pub fn begin_component(host: &mut dyn Host, id: &str, name: &str) -> Result<(String, String), HostError> {
    let reply = host.run("component.create", json!({"name": name, "parent": "root", "activate": true}))?;
    let component = reply["name"].as_str().ok_or_else(|| HostError {
        kind: HostErrorKind::Other,
        message: format!("component.create for {id} replied without a name: {reply}"),
    })?;
    // A new component's only placement is named "<component>:1".
    Ok((component.to_string(), format!("{component}:1")))
}

/// Returns to the root, frees the gear's placement (the design's first part is grounded) and
/// joins it to the root with a revolute joint about the gear axis. Returns the joint's name.
///
/// The placement is freed unconditionally: `grounded: false` is a no-op for every gear but the
/// design's first part, and this way the create reply need not be carried here.
pub fn finish_component(host: &mut dyn Host, id: &str, occurrence: &str, frame: &Frame) -> Result<String, HostError> {
    host.run("component.activate.parent", json!({}))?;
    host.run("occurrence.ground", json!({"occurrence": occurrence, "grounded": false}))?;
    let name = format!("{id} Axis");
    host.run(
        "joint.as_built",
        json!({"type": "revolute", "a": 0, "b": occurrence, "at": {"point": frame.origin, "z": frame.z}, "name": name}),
    )?;
    Ok(name)
}

/// Deletes the gear's features and sketches, which takes its body with them; the component, its
/// placement and the joint stay. The gear's component must be active. Only what is still in the
/// component is deleted, so a feature the user deleted by hand does not fail the rebuild.
pub fn remove_geometry(host: &mut dyn Host, record: &GearRecord) -> Result<(), HostError> {
    let reply = host.run("component.list", json!({}))?;
    let part = reply["components"].as_array().into_iter().flatten().find(|c| c["name"] == record.component.as_str());
    let has = |key: &str, name: &str| part.and_then(|p| p[key].as_array()).is_some_and(|names| names.iter().any(|n| n == name));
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
        }
    }

    fn design(features: &[&str], sketches: &[&str]) -> FakeHost {
        let names = |v: &[&str]| v.iter().map(|s| s.to_string()).collect();
        let mut host = FakeHost::default();
        host.parts = vec![
            FakeComponent { name: "Other".into(), features: names(&["g1 Teeth"]), sketches: vec![] },
            FakeComponent { name: "Spur m2 z20".into(), features: names(features), sketches: names(sketches) },
        ];
        host
    }

    #[test]
    fn remove_geometry_deletes_features_and_sketches_in_one_step() {
        let mut host = design(&["g1 Teeth", "g1 Bore"], &["g1 Profile", "g1 Bore"]);
        remove_geometry(&mut host, &record()).unwrap();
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
        remove_geometry(&mut host, &record()).unwrap();
        assert_eq!(host.calls[1], ("timeline.delete".to_string(), json!({"features": ["g1 Teeth", "g1 Profile", "g1 Bore"]})));

        let mut host = design(&[], &[]);
        remove_geometry(&mut host, &record()).unwrap();
        assert_eq!(host.calls.iter().map(|(c, _)| c.as_str()).collect::<Vec<_>>(), ["component.list"]);
    }
}
