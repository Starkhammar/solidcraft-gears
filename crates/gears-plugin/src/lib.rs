//! Gears: a SolidCraft command plugin.

pub mod host;

use host::{Host, HostError};
use serde_json::{json, Value};

/// Runs the entry `create` against any host: one cylinder, so the plugin can be checked end to end.
pub fn create(host: &mut impl Host) -> Result<Value, HostError> {
    host.run(
        "solid.cylinder",
        json!({"radius": 10, "height": 5, "operation": "new"}),
    )?;
    Ok(json!({"ok": true}))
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
        fn execute(entry: String, _params: String) -> Result<String, PluginError> {
            let mut host = WasmHost;
            match entry.as_str() {
                "create" => super::create(&mut host)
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
