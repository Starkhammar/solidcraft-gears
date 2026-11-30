//! The Manual entry: its dialog's live preview draws the chosen topic's page in the 3D view, square
//! on to the reader; Cancel discards it with the preview. A kept run (Run instead of Cancel)
//! changes nothing and says why.

pub mod draw;
pub mod page;
pub mod render;
pub mod topics;

use gear_math::spec::SpecError;
use serde_json::{json, Value};

use crate::entries::EntryError;
use crate::host::Host;

pub const DEFAULT_TOPIC: &str = "start_here";
pub const NOT_KEPT: &str = "The manual is shown while its dialog is open and adds nothing to your design.";

fn refuse(reason: String) -> EntryError {
    EntryError::Invalid(SpecError { field: "topic", reason })
}

/// Reads `topic` (refused naming `topic` when absent from TOPICS, before any host call); a kept run
/// replies {"topic", "shown": false, "message": NOT_KEPT} after its one plugin.preview call; a
/// preview lays out and renders the page and replies {"topic", "shown": true, "host_calls": n}
/// (n counts plugin.preview too).
pub fn manual(host: &mut dyn Host, params: &Value) -> Result<Value, EntryError> {
    let topic = match params.get("topic") {
        None | Some(Value::Null) => topics::find(DEFAULT_TOPIC).ok_or_else(|| refuse(format!("the default topic {DEFAULT_TOPIC} is not in the manual")))?,
        Some(Value::String(id)) => topics::find(id).ok_or_else(|| refuse(format!("topic {id} is not in the manual")))?,
        Some(other) => return Err(refuse(format!("topic must be a topic's name, not {other}"))),
    };
    if !host.is_preview()? {
        return Ok(json!({"topic": topic.id, "shown": false, "message": NOT_KEPT}));
    }
    let page = (topic.page)().map_err(|reason| refuse(format!("the {} page cannot be drawn: {reason}", topic.title)))?;
    let see_also: Vec<&str> =
        page.see_also.iter().map(|id| topics::find(id).map_or(*id, |t| t.title)).collect();
    let items = page::layout(topic.title, &page, &see_also);
    let calls = render::render(host, &items)?;
    Ok(json!({"topic": topic.id, "shown": true, "host_calls": calls + 1}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::{FakeComponent, FakeHost};

    #[test]
    fn a_kept_run_draws_nothing() {
        let mut host = FakeHost::default();
        let reply = manual(&mut host, &json!({"topic": "pressure_angle"})).unwrap();
        assert_eq!(host.calls.iter().map(|(c, _)| c.as_str()).collect::<Vec<_>>(), ["plugin.preview"]);
        assert_eq!(reply, json!({"topic": "pressure_angle", "shown": false, "message": NOT_KEPT}));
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
    fn manual_draws_in_world_coordinates_and_touches_no_gear() {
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
        for topic in topics::TOPICS {
            let mut host = FakeHost::previewing();
            host.document = document.clone();
            host.parts = parts.clone();
            host.active = Some(0);
            manual(&mut host, &json!({"topic": topic.id})).unwrap();
            assert_eq!(host.document, document);
            // FakeHost records sketches made in the active component by name: only the page's own
            // are added, after the gear's
            let part = &host.parts[0];
            assert_eq!((&part.bodies, &part.features), (&parts[0].bodies, &parts[0].features));
            assert_eq!(part.sketches[..1], parts[0].sketches[..]);
            assert!(part.sketches[1..].iter().all(|s| s.starts_with("Manual ")), "{:?}", part.sketches);
            for (command, params) in &host.calls {
                for group in ["storage.", "component.", "joint.", "timeline.", "solid."] {
                    assert!(!command.starts_with(group), "{command}");
                }
                if command == "sketch.create" {
                    assert!(params["plane"].is_object(), "{params}");
                }
            }
        }
    }

    #[test]
    fn every_topic_renders_within_the_call_budget() {
        for topic in topics::TOPICS {
            let mut host = FakeHost::previewing();
            let reply = manual(&mut host, &json!({"topic": topic.id})).unwrap();
            assert_eq!(reply["shown"], true);
            assert_eq!(reply["host_calls"], host.calls.len());
            assert!(host.calls.len() < 200, "{}: {}", topic.id, host.calls.len());
        }
    }
}
