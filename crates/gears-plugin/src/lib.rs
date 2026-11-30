//! Gears: a SolidCraft command plugin.

pub mod bounds;
pub mod build;
pub mod edit_rules;
pub mod entries;
pub mod follow;
pub mod frame;
pub mod host;
pub mod manual;
#[cfg(test)]
mod manifest;
pub mod mate;
pub mod mate_params;
pub mod params;
pub mod store;

#[cfg(target_arch = "wasm32")]
mod wasm {
    use super::entries::{self, EntryError};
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
            PluginError::Unsupported(reason) => HostError { kind: HostErrorKind::Unsupported, message: reason },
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
            HostErrorKind::Unsupported => PluginError::Unsupported(error.message),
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
            entries::execute(&mut host, &entry, &params).map(|v| v.to_string()).map_err(|e| match e {
                // SolidCraft shows only the reason, so it names the field too, once.
                EntryError::Invalid(e) => {
                    PluginError::InvalidInput(FieldFailure { field: e.field.into(), reason: entries::refusal_message(&e) })
                }
                EntryError::Host(e) => to_plugin_error(e),
            })
        }
    }

    export!(Plugin);
}
