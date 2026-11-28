//! Each gear is its own component, placed in the root and turning on a revolute joint about its
//! axis. The gear's features are made while its component is active, so they land in it.

use crate::frame::Frame;
use crate::host::{Host, HostError, HostErrorKind};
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
