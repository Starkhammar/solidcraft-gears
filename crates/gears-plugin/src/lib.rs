//! Gears: a SolidCraft command plugin.

pub mod build;
pub mod frame;
pub mod host;
pub mod params;

use build::centre::build_centre;
use build::teeth::build_teeth;
use frame::{Axis, Frame};
use gear_math::dims::cyl_dims;
use gear_math::spec::{BodyStyle, Bore, Centre, GearSpec, GearType, Print, SetScrew};
use host::{Host, HostError, HostErrorKind};
use serde_json::{json, Value};

/// Runs the entry `create` against any host. Temporary: builds the default gear's teeth, with the
/// few settings the plugin cases vary, read straight from `params`, and its centre features.
pub fn create(host: &mut dyn Host, params: &Value) -> Result<Value, HostError> {
    let gear_type = match params["type"].as_str().unwrap_or("spur") {
        "spur" => GearType::Spur,
        "helical" => GearType::Helical,
        "herringbone" => GearType::Herringbone,
        other => return Err(invalid(format!("type: unknown gear type {other}"))),
    };
    let number = |key: &str, default: f64| params[key].as_f64().unwrap_or(default);
    let text = |key: &str, default: &'static str| params[key].as_str().unwrap_or(default).to_string();
    let base = GearSpec::default();
    let bore = match text("bore", "none").as_str() {
        "none" => Bore::None,
        "round" => Bore::Round { d: number("bore_diameter", 0.0) },
        "d" => Bore::D { d: number("bore_diameter", 0.0), flat_depth: number("d_flat_depth", 0.0) },
        "hex" => Bore::Hex { across_flats: number("bore_diameter", 0.0) },
        other => return Err(invalid(format!("bore: unknown bore {other}"))),
    };
    let count = params["body_count"].as_u64().unwrap_or(5) as u32;
    let body = match text("body_style", "solid").as_str() {
        "solid" => BodyStyle::Solid,
        "spokes" => BodyStyle::Spokes { count },
        "holes" => BodyStyle::Holes { count },
        other => return Err(invalid(format!("body_style: unknown body style {other}"))),
    };
    let set_screw = match text("set_screw", "none").to_lowercase().as_str() {
        "none" => SetScrew::None,
        "m3" => SetScrew::M3,
        "m4" => SetScrew::M4,
        other => return Err(invalid(format!("set_screw: unknown set screw {other}"))),
    };
    let positive = |key: &str| Some(number(key, 0.0)).filter(|v| *v > 0.0);
    let centre = Centre {
        bore,
        keyway: positive("keyway_width").map(|w| (w, number("keyway_depth", 0.0))),
        hub: positive("hub_diameter").map(|d| (d, number("hub_height", 0.0))),
        set_screw,
        nut_trap: params["nut_trap"].as_bool().unwrap_or(false),
        body,
        rim_thickness: number("rim_thickness", 0.0),
        web_thickness: number("web_thickness", 0.0),
    };
    let spec = GearSpec {
        gear_type,
        teeth: params["teeth"].as_u64().map_or(base.teeth, |t| t as u32),
        helix_angle_deg: number("helix_angle", base.helix_angle_deg),
        centre,
        print: Print {
            backlash: number("backlash", base.print.backlash),
            bore_oversize: number("bore_oversize", base.print.bore_oversize),
            tooth_chamfer: number("tooth_chamfer", base.print.tooth_chamfer),
            root_fillet: params["root_fillet"].as_bool().unwrap_or(base.print.root_fillet),
        },
        ..base
    };
    let axis = match params["axis"].as_str().unwrap_or("Z") {
        "X" => Axis::X,
        "Y" => Axis::Y,
        "Z" => Axis::Z,
        other => return Err(invalid(format!("axis: unknown axis {other}"))),
    };
    spec.validate().map_err(|e| invalid(format!("{}: {}", e.field, e.reason)))?;
    let frame = Frame::new([number("pos_x", 0.0), 0.0, 0.0], axis);
    let preview = host.is_preview();
    let mut built = build_teeth(host, "g1", &spec, &frame, preview)?;
    build_centre(host, "g1", &spec, &cyl_dims(&spec), &frame, &mut built, preview)?;
    Ok(json!({"body": built.body}))
}

fn invalid(message: String) -> HostError {
    HostError { kind: HostErrorKind::InvalidInput, message }
}

#[cfg(target_arch = "wasm32")]
mod wasm {
    use super::host::{Host, HostError, HostErrorKind};
    use serde_json::Value;

    wit_bindgen::generate!({ path: "wit", world: "command-plugin" });

    use craft::plugin::types::{CommandFailure, FieldFailure, PluginError};
    use craft::plugin::{commands, forms};
    use exports::craft::plugin::entry::Guest;

    fn to_host_error(error: PluginError) -> HostError {
        match error {
            PluginError::CommandFailed(f) => HostError {
                kind: HostErrorKind::CommandFailed,
                message: format!("{}: {}", f.command, f.reason),
            },
            PluginError::InvalidInput(f) => HostError {
                kind: HostErrorKind::InvalidInput,
                message: format!("{}: {}", f.field, f.reason),
            },
            other => HostError {
                kind: HostErrorKind::Other,
                message: format!("{other:?}"),
            },
        }
    }

    fn to_plugin_error(error: HostError) -> PluginError {
        match error.kind {
            HostErrorKind::CommandFailed => PluginError::CommandFailed(CommandFailure {
                command: String::new(),
                reason: error.message,
            }),
            HostErrorKind::InvalidInput => PluginError::InvalidInput(FieldFailure {
                field: String::new(),
                reason: error.message,
            }),
            HostErrorKind::Other => PluginError::Trap(error.message),
        }
    }

    struct WasmHost;

    impl Host for WasmHost {
        fn run(&mut self, command: &str, params: Value) -> Result<Value, HostError> {
            let reply = commands::run(command, &params.to_string()).map_err(to_host_error)?;
            serde_json::from_str(&reply).map_err(|e| HostError {
                kind: HostErrorKind::Other,
                message: format!("reply of {command} is not JSON: {e}"),
            })
        }

        fn is_preview(&mut self) -> bool {
            self.run("plugin.preview", Value::Object(Default::default()))
                .ok()
                .and_then(|v| v.get("preview").and_then(Value::as_bool))
                .unwrap_or(false)
        }

        fn open_form(&mut self, entry: &str, params: Value) -> Result<(), HostError> {
            forms::open(entry, &params.to_string()).map_err(to_host_error)
        }
    }

    struct Plugin;

    impl Guest for Plugin {
        fn execute(entry: String, params: String) -> Result<String, PluginError> {
            let mut host = WasmHost;
            let params: Value = serde_json::from_str(&params).map_err(|e| {
                PluginError::InvalidInput(FieldFailure { field: "params".into(), reason: e.to_string() })
            })?;
            match entry.as_str() {
                "create" => super::create(&mut host, &params)
                    .map(|v| v.to_string())
                    .map_err(to_plugin_error),
                other => Err(PluginError::InvalidInput(FieldFailure {
                    field: "entry".into(),
                    reason: format!("unknown entry {other}"),
                })),
            }
        }
    }

    export!(Plugin);
}
