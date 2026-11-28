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

/// A host that records every call and answers with replies shaped like SolidCraft's.
#[cfg(test)]
#[derive(Default)]
pub struct FakeHost {
    pub calls: Vec<(String, Value)>,
    sketches: u64,
    features: u64,
    /// Curves made in the current sketch, per id prefix (s, a, l, c).
    curves: std::collections::HashMap<&'static str, usize>,
}

#[cfg(test)]
impl FakeHost {
    fn new_curves(&mut self, prefix: &'static str, count: usize) -> Value {
        let next = self.curves.entry(prefix).or_default();
        let ids: Vec<String> = (1..=count).map(|i| format!("{prefix}{}", *next + i)).collect();
        *next += count;
        serde_json::json!({"curve": ids[0], "created": {"curves": ids}})
    }
}

#[cfg(test)]
impl Host for FakeHost {
    fn run(&mut self, command: &str, params: Value) -> Result<Value, HostError> {
        use serde_json::json;
        let reply = match command {
            "sketch.create" => {
                self.sketches += 1;
                self.curves.clear();
                json!({"sketch": self.sketches, "name": params["name"]})
            }
            "sketch.spline.fit_tolerance" => self.new_curves("s", 1),
            "sketch.arc.center_point" => self.new_curves("a", 1),
            "sketch.circle.center" => self.new_curves("c", 1),
            "sketch.polygon.circumscribed" => self.new_curves("l", 6),
            "sketch.line" => {
                let points = params["points"].as_array().map_or(2, Vec::len);
                self.new_curves("l", points.saturating_sub(1).max(1))
            }
            "sketch.pattern.circular" => json!({"pattern": "pat1", "created": {"curves": []}}),
            "sketch.finish" => json!({"profiles": 1, "sketch": self.sketches}),
            c if c.starts_with("solid.") => {
                self.features += 1;
                json!({"feature": self.features, "name": params["name"], "created_bodies": ["Body1"]})
            }
            _ => json!({}),
        };
        self.calls.push((command.to_string(), params));
        Ok(reply)
    }

    fn is_preview(&mut self) -> bool {
        false
    }

    fn open_form(&mut self, _entry: &str, _params: Value) -> Result<(), HostError> {
        Ok(())
    }
}
