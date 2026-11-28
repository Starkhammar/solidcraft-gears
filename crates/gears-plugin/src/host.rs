//! The plugin's view of SolidCraft, so the logic can be tested without a host.

use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostErrorKind {
    CommandFailed,
    InvalidInput,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostError {
    pub kind: HostErrorKind,
    pub message: String,
}

pub trait Host {
    /// Runs a SolidCraft command and returns its reply.
    fn run(&mut self, command: &str, params: Value) -> Result<Value, HostError>;
    /// True when the run is a preview whose result is discarded.
    fn is_preview(&mut self) -> bool;
    /// Asks the host to open the entry's form filled with `params`.
    fn open_form(&mut self, entry: &str, params: Value) -> Result<(), HostError>;
}
