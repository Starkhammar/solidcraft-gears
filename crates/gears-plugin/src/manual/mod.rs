//! The Manual entry: Run draws the chosen topic's page in the design's root component, square on
//! to the reader, and records it ([`shown`]); the next manual run replaces it, and "Close the
//! manual", Undo, or the next Create, Mate or Edit removes it. A preview draws the same page.

pub mod draw;
pub mod page;
pub mod render;
pub mod shown;
pub mod topics;

use gear_math::spec::SpecError;
use serde_json::{json, Value};

use crate::entries::EntryError;
use crate::host::{Host, HostError};

pub const DEFAULT_TOPIC: &str = "start_here";
/// The Topic option that removes the page and draws none; it is not a page.
pub const CLOSE: &str = "close";
pub const CLOSE_TITLE: &str = "Close the manual";

fn refuse(reason: String) -> EntryError {
    EntryError::Invalid(SpecError { field: "topic", reason })
}

/// A host that counts the calls made through it.
struct Counted<'a> {
    host: &'a mut dyn Host,
    calls: usize,
}

impl Host for Counted<'_> {
    fn run(&mut self, command: &str, params: Value) -> Result<Value, HostError> {
        self.calls += 1;
        self.host.run(command, params)
    }

    fn open_form(&mut self, entry: &str, params: Value) -> Result<(), HostError> {
        self.host.open_form(entry, params)
    }
}

/// Reads `topic` and lays its page out (refused naming `topic` when it is neither a topic of
/// TOPICS nor `close`, before any host call). Then: `storage.get` and `component.list`; removes
/// a page already in the design ([`shown::page_in_design`]); for a topic draws the page in the
/// root component (activating the root for the drawing and the user's active component again
/// after it), records it in the plugin's document and turns the camera onto it, replying
/// {"topic", "shown": true, "host_calls"}; for `close` writes the document back without the
/// record (none at all when the record was all it held) and asks for Home, replying {"topic":
/// "close", "shown": false, "removed", "host_calls"}. The gears data is written back as read.
pub fn manual(host: &mut dyn Host, params: &Value) -> Result<Value, EntryError> {
    let topic = match params.get("topic") {
        None | Some(Value::Null) => Some(topics::find(DEFAULT_TOPIC).ok_or_else(|| refuse(format!("the default topic {DEFAULT_TOPIC} is not in the manual")))?),
        Some(Value::String(id)) if id == CLOSE => None,
        Some(Value::String(id)) => Some(topics::find(id).ok_or_else(|| refuse(format!("topic {id} is not in the manual")))?),
        Some(other) => return Err(refuse(format!("topic must be a topic's name, not {other}"))),
    };
    let items = match topic {
        Some(topic) => {
            let page = (topic.page)().map_err(|reason| refuse(format!("the {} page cannot be drawn: {reason}", topic.title)))?;
            let see_also: Vec<&str> = page.see_also.iter().map(|id| topics::find(id).map_or(*id, |t| t.title)).collect();
            Some(page::layout(topic.title, &page, &see_also))
        }
        None => None,
    };
    let mut host = Counted { host, calls: 0 };
    let mut document = host.run("storage.get", json!({}))?["document"].clone();
    let list = host.run("component.list", json!({}))?;
    let targets = shown::page_in_design(&mut host, document.get(shown::RECORD_KEY), &shown::root_sketches(&list))?;
    let removed = shown::delete(&mut host, targets)?;
    let recorded = document.as_object_mut().and_then(|d| d.remove(shown::RECORD_KEY)).is_some();
    let (Some(topic), Some(items)) = (topic, items) else {
        if recorded {
            let empty = document.as_object().is_some_and(|d| d.is_empty());
            host.run("storage.set", json!({"document": if empty { Value::Null } else { document }}))?;
        }
        host.run("view.home", json!({}))?;
        return Ok(json!({"topic": CLOSE, "shown": false, "removed": removed, "host_calls": host.calls}));
    };
    let active = list["active"].as_u64().filter(|id| *id != 0);
    if active.is_some() {
        host.run("component.activate.parent", json!({}))?;
    }
    let drawn = render::render(&mut host, &items)?;
    if let Some(id) = active {
        host.run("component.activate", json!({"component": id}))?;
    }
    if !document.is_object() {
        document = json!({});
    }
    document[shown::RECORD_KEY] = shown::record(&drawn);
    host.run("storage.set", json!({"document": document}))?;
    let (command, params) = render::view_call(render::PAGE_VIEW);
    host.run(command, params)?;
    Ok(json!({"topic": topic.id, "shown": true, "host_calls": host.calls}))
}

#[cfg(test)]
mod tests {
    use super::shown::is_page_name;
    use super::*;
    use crate::host::{FakeComponent, FakeHost};

    fn root(host: &FakeHost) -> Vec<&str> {
        host.root_sketches.iter().map(|(_, n)| n.as_str()).collect()
    }

    fn commands(host: &FakeHost) -> Vec<&str> {
        host.calls.iter().map(|(c, _)| c.as_str()).collect()
    }

    /// The sketches a page of `topic` is drawn as, in order.
    fn page_sketches(topic: &str) -> Vec<String> {
        let mut host = FakeHost::default();
        manual(&mut host, &json!({"topic": topic})).unwrap();
        host.root_sketches.iter().map(|(_, n)| n.clone()).collect()
    }

    #[test]
    fn a_kept_run_draws_exactly_the_page_and_records_it() {
        let mut host = FakeHost::default();
        let reply = manual(&mut host, &json!({"topic": "pressure_angle"})).unwrap();
        assert_eq!(reply["shown"], true);
        assert_eq!(reply["host_calls"], host.calls.len());
        let names = root(&host);
        assert_eq!(names[..2], ["Manual Picture", "Manual Text"]);
        assert!(names.len() > 2 && names.iter().all(|n| is_page_name(n)), "{names:?}");
        let recorded: Vec<(u64, String)> = host.document[shown::RECORD_KEY]["sketches"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| (s["id"].as_u64().unwrap(), s["name"].as_str().unwrap().to_string()))
            .collect();
        assert_eq!(recorded, host.root_sketches);
        // the document holds nothing else, and the camera turns last
        assert_eq!(host.document.as_object().unwrap().len(), 1);
        assert_eq!(commands(&host).last(), Some(&render::view_call(render::PAGE_VIEW).0));
    }

    #[test]
    fn a_preview_draws_the_same_page() {
        let mut host = FakeHost::previewing();
        manual(&mut host, &json!({"topic": "teeth"})).unwrap();
        assert_eq!(root(&host), page_sketches("teeth"));
    }

    #[test]
    fn a_second_run_replaces_the_page() {
        let mut host = FakeHost::default();
        manual(&mut host, &json!({"topic": "teeth"})).unwrap();
        manual(&mut host, &json!({"topic": "backlash"})).unwrap();
        assert_eq!(root(&host), page_sketches("backlash"));
        let deleted: Vec<&Value> = host.calls.iter().filter(|(c, _)| c == "timeline.delete").map(|(_, p)| p).collect();
        assert_eq!(deleted.len(), 1);
        manual(&mut host, &json!({"topic": "backlash"})).unwrap();
        assert_eq!(root(&host), page_sketches("backlash"));
    }

    #[test]
    fn close_leaves_the_design_as_it_was_before_the_first_run() {
        for document in [Value::Null, json!({"gears": {"g1": {"spec": {"teeth": 20}}}, "next_id": 2, "links": []})] {
            let mut host = FakeHost::default();
            host.document = document.clone();
            manual(&mut host, &json!({"topic": "teeth"})).unwrap();
            manual(&mut host, &json!({"topic": "rack"})).unwrap();
            host.calls.clear();
            let reply = manual(&mut host, &json!({"topic": CLOSE})).unwrap();
            assert_eq!(reply, json!({"topic": CLOSE, "shown": false, "removed": true, "host_calls": host.calls.len()}));
            assert!(host.root_sketches.is_empty());
            assert_eq!(host.document, document);
            assert_eq!(commands(&host).last(), Some(&"view.home"));
            assert!(!commands(&host).iter().any(|c| c.starts_with("sketch.")));
            // closing again finds nothing and writes nothing
            host.calls.clear();
            let reply = manual(&mut host, &json!({"topic": CLOSE})).unwrap();
            assert_eq!(reply["removed"], false);
            assert_eq!(commands(&host), ["storage.get", "component.list", "view.home"]);
        }
    }

    #[test]
    fn a_page_drawn_without_a_record_is_closed_by_its_names_and_a_lookalike_survives() {
        let mut host = FakeHost::default();
        manual(&mut host, &json!({"topic": "teeth"})).unwrap();
        host.document = Value::Null;
        host.run("sketch.create", json!({"name": "Manual Text notes"})).unwrap();
        manual(&mut host, &json!({"topic": CLOSE})).unwrap();
        assert_eq!(root(&host), ["Manual Text notes"]);
        // a lone sketch of a page's name is the user's
        manual(&mut host, &json!({"topic": CLOSE})).unwrap();
        host.run("sketch.create", json!({"name": "Manual Text"})).unwrap();
        manual(&mut host, &json!({"topic": "teeth"})).unwrap();
        manual(&mut host, &json!({"topic": CLOSE})).unwrap();
        assert_eq!(root(&host), ["Manual Text notes", "Manual Text"]);
    }

    #[test]
    fn an_unknown_topic_is_refused_before_any_call() {
        for params in [json!({"topic": "gear_ratio"}), json!({"topic": 3})] {
            let mut host = FakeHost::previewing();
            let Err(EntryError::Invalid(e)) = manual(&mut host, &params) else { panic!("{params}") };
            assert_eq!(e.field, "topic");
            assert!(host.calls.is_empty());
        }
        let mut host = FakeHost::previewing();
        assert_eq!(manual(&mut host, &json!({})).unwrap()["topic"], "start_here");
    }

    #[test]
    fn manual_draws_in_the_root_and_touches_no_gear() {
        let document = json!({"gears": {"g1": {"spec": {"teeth": 20}}}, "next_id": 2});
        let parts = vec![FakeComponent {
            name: "Spur m2 z20".into(),
            id: 2,
            occurrence_id: 3,
            bodies: vec!["g1 Gear".into()],
            features: vec!["g1 Teeth".into()],
            sketches: vec!["g1 Profile".into()],
            ..FakeComponent::default()
        }];
        for (active, topic) in [(None, "start_here"), (Some(0), "bore"), (Some(0), "pinion_on_rack")] {
            let mut host = FakeHost::default();
            host.document = document.clone();
            host.parts = parts.clone();
            host.active = active;
            manual(&mut host, &json!({"topic": topic})).unwrap();
            let mut kept = host.document.clone();
            kept.as_object_mut().unwrap().remove(shown::RECORD_KEY);
            assert_eq!(kept, document);
            assert_eq!(host.parts, parts, "{topic}");
            assert_eq!(host.active, active, "{topic}: the active component is put back");
            assert!(!host.root_sketches.is_empty());
            for (command, params) in &host.calls {
                for group in ["component.create", "component.rename", "joint.", "solid.", "occurrence."] {
                    assert!(!command.starts_with(group), "{command}");
                }
                if command == "sketch.create" {
                    assert!(params["plane"].is_object(), "{params}");
                }
            }
            if active.is_some() {
                let order = commands(&host);
                let at = |c: &str| order.iter().position(|o| *o == c).unwrap();
                assert!(at("component.activate.parent") < at("sketch.create"));
                assert!(order.iter().rposition(|o| *o == "sketch.finish").unwrap() < at("component.activate"));
                assert_eq!(host.calls[at("component.activate")].1, json!({"component": 2}));
            } else {
                assert!(!commands(&host).iter().any(|c| c.starts_with("component.activate")));
            }
        }
    }

    #[test]
    fn every_topic_draws_within_the_call_budget_with_a_page_already_there() {
        for topic in topics::TOPICS {
            let mut host = FakeHost::default();
            manual(&mut host, &json!({"topic": "hub"})).unwrap();
            host.calls.clear();
            let reply = manual(&mut host, &json!({"topic": topic.id})).unwrap();
            assert_eq!(reply["shown"], true);
            assert_eq!(reply["host_calls"], host.calls.len());
            assert!(host.calls.len() < 200, "{}: {}", topic.id, host.calls.len());
        }
    }
}
