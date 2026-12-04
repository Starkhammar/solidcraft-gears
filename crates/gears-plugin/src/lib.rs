//! Gears: a SolidCraft command plugin.

pub mod bounds;
pub mod build;
pub mod dialog;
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
pub mod ratio;
#[cfg(test)]
mod ranges;
pub mod store;

#[cfg(target_arch = "wasm32")]
mod wasm {
    use super::entries::{self, EntryError};
    use super::host::{Host, HostError, HostErrorKind};
    use serde_json::Value;

    wit_bindgen::generate!({ path: "wit", world: "command-dialog-plugin" });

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
            #[cfg(feature = "hook-echo")]
            if let Some(reply) = crate::dialog::echo(&mut host, &params) {
                return Ok(reply.to_string());
            }
            entries::execute(&mut host, &entry, &params).map(|v| v.to_string()).map_err(|e| match e {
                // SolidCraft shows only the reason, so it names the field too, once.
                EntryError::Invalid(e) => {
                    PluginError::InvalidInput(FieldFailure { field: e.field.into(), reason: entries::refusal_message(&e) })
                }
                EntryError::Host(e) => to_plugin_error(e),
            })
        }
    }

    impl exports::craft::plugin::dialog_provider::Guest for Plugin {
        /// The dialog hook: hints, and for Edit Gear the position where the gear stands as the
        /// position's default; an empty reply for anything it cannot read, never an error
        /// (SolidCraft fails a script's whole run on one; `crate::dialog`).
        fn update_fields(entry: String, values: String) -> Result<String, PluginError> {
            let values = serde_json::from_str::<Value>(&values).unwrap_or(Value::Null);
            // a design too large to read within the hook's fuel gets no hint
            let read = |command: &str, args: &str, max: usize| commands::run(command, args).ok().filter(|r| r.len() <= max);
            let storage = crate::dialog::reads_design(&entry, &values)
                .then(|| read("storage.get", "{}", crate::dialog::STORAGE_MAX))
                .flatten();
            let reply = match storage {
                Some(storage) => {
                    let components = crate::dialog::reads_components(&entry, &values)
                        .then(|| read("component.list", r#"{"compact": true}"#, crate::dialog::COMPONENTS_MAX))
                        .flatten();
                    // read only when the hook confirms the links (dialog::JOINTS_MAX)
                    let mut joints = || read("joint.list", "{}", crate::dialog::JOINTS_MAX);
                    crate::dialog::update_fields(&entry, &values, &storage, components.as_deref(), &mut joints)
                }
                None => crate::dialog::empty_reply(&entry, &values),
            };
            #[cfg(feature = "hook-echo")]
            let reply = crate::dialog::with_probe(reply);
            Ok(reply.to_string())
        }
    }

    export!(Plugin);
}
