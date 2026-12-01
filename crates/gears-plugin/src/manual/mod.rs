//! The Manual entry: Run draws the chosen topic's page in the design's root component, square on
//! to the reader, and records it ([`shown`]); the next manual run replaces it, and "Close the
//! manual", Undo, or the next Create, Mate or Edit removes it. A preview draws the same page.

pub mod draw;
pub mod page;
pub mod place;
pub mod render;
pub mod shown;
pub mod topics;

use gear_math::spec::SpecError;
use serde_json::{json, Value};

use crate::entries::EntryError;
use crate::host::{Host, HostError};
use crate::store::Store;

pub const DEFAULT_TOPIC: &str = "start_here";
/// The Topic option that removes the page and draws none; it is not a page.
pub const CLOSE: &str = "close";
pub const CLOSE_TITLE: &str = "Close the manual";
/// What "Close the manual" says when the design holds no record of a page.
pub const NO_PAGE_RECORDED: &str = "No manual page is recorded in this design, so nothing was removed. A page left from elsewhere (for example after an older version of the plugin dropped its record) is removed by deleting its sketches by hand: Manual Picture, Manual Text, Manual Text 2 and so on.";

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
/// TOPICS nor `close`, before any host call). Then `storage.get`, read as every entry reads it (a
/// document this version cannot read, or one saved by a newer version, fails the run before
/// anything changes; a read-only one is refused, naming `topic`), `component.list` and
/// `document.inspect`. A page already in the design is removed ([`shown::remove`]); one the user
/// built on is refused, naming the user's feature, before anything changes. For a topic: the page
/// is drawn in the root component under the first free series of names
/// ([`shown::PageNames::free`]), with the root activated for the drawing and the user's active
/// component (at its exact placement) again after it; the record is written into the document as
/// read and the camera turned onto the page: {"topic", "shown": true, "host_calls"}. For `close`:
/// the document is written back without the record, exactly as it was before the first page
/// (`null` when the record was all it held), and Home is asked for: {"topic": "close", "shown":
/// false, "removed", "host_calls"}. The gears data is never parsed into anything written back.
pub fn manual(host: &mut dyn Host, params: &Value) -> Result<Value, EntryError> {
    manual_from(topics::TOPICS, host, params)
}

/// [`manual`] with the topics taken from `table` (a test gives its own).
fn manual_from(table: &'static [topics::Topic], host: &mut dyn Host, params: &Value) -> Result<Value, EntryError> {
    let find = |id: &str| table.iter().find(|t| t.id == id);
    let topic = match params.get("topic") {
        None | Some(Value::Null) => Some(find(DEFAULT_TOPIC).ok_or_else(|| refuse(format!("the default topic {DEFAULT_TOPIC} is not in the manual")))?),
        Some(Value::String(id)) if id == CLOSE => None,
        Some(Value::String(id)) => Some(find(id).ok_or_else(|| refuse(format!("topic {id} is not in the manual")))?),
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
    let stored = host.run("storage.get", json!({}))?;
    // as every entry reads it: what cannot be read, or was saved by a newer version, is refused
    let store = Store::from_reply(&stored)?;
    if store.formats.read_only {
        return Err(refuse("the Gearwright data in this design is read-only, so the manual cannot record its page here".into()));
    }
    let mut document = stored["document"].clone();
    let list = host.run("component.list", json!({}))?;
    let held = shown::Inspected::read(&mut host)?;
    let removal = shown::remove(&mut host, store.manual_page.as_ref(), &held)?;
    if removal.kept() {
        let (words, several) = removal.why();
        let them = if several { "them" } else { "it" };
        let what = if removal.kept_by.is_empty() {
            "delete its sketches by hand if nothing is".to_string()
        } else {
            format!("delete {them} or build {them} on a sketch of your own")
        };
        return Err(refuse(format!("the manual's page cannot be replaced or removed: {words}; {what}, then run the manual again")));
    }
    let recorded = document.as_object_mut().and_then(|d| d.remove(shown::RECORD_KEY)).is_some();
    let (Some(topic), Some(items)) = (topic, items) else {
        if recorded {
            let empty = document.as_object().is_some_and(|d| d.is_empty());
            host.run("storage.set", json!({"document": if empty { Value::Null } else { document }}))?;
        }
        host.run("view.home", json!({}))?;
        let mut reply = json!({"topic": CLOSE, "shown": false, "removed": removal.removed, "host_calls": host.calls});
        if !shown::recorded(store.manual_page.as_ref()) {
            reply["message"] = json!(NO_PAGE_RECORDED);
        }
        return Ok(reply);
    };
    // the names the page may take: none another sketch or feature still holds
    let gone: Vec<String> = if removal.removed { shown::page_sketches(store.manual_page.as_ref(), &held).into_iter().map(|s| s.name).collect() } else { Vec::new() };
    let taken: Vec<String> = held.names().into_iter().filter(|n| !gone.contains(n)).collect();
    let names = shown::PageNames::free(&taken, render::sketch_count(&items));
    let active = list["active"].as_u64().filter(|id| *id != 0);
    if active.is_some() {
        host.run("component.activate", json!({"component": 0}))?;
    }
    // beside the design's bodies, never over or under them
    let page = place::page_box(&render::page_plane(render::PAGE_VIEW));
    let by = place::page_offset(page, place::design_box(&mut host, &list, &store)?);
    let drawn = render::render(&mut host, &items, names, by)?;
    if let Some(id) = active {
        // back to the user's component at the exact placement they had active
        let mut again = json!({"component": id});
        if let Some(occurrence) = list["active_path"].as_array().and_then(|p| p.last()) {
            again["occurrence"] = occurrence.clone();
        }
        host.run("component.activate", again)?;
    }
    if document.is_null() {
        document = json!({});
    }
    document[shown::RECORD_KEY] = shown::record(&drawn);
    host.run("storage.set", json!({"document": document}))?;
    let (command, params) = render::view_call_at(render::PAGE_VIEW, by);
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
            assert_eq!(commands(&host), ["storage.get", "component.list", "document.inspect", "view.home"]);
        }
    }

    /// Without a record nothing is the manual's, whatever it is called: Close removes nothing
    /// and says where a page left from elsewhere is; a new page is drawn under free names.
    #[test]
    fn without_a_record_close_removes_nothing_and_says_so() {
        let mut host = FakeHost::default();
        manual(&mut host, &json!({"topic": "teeth"})).unwrap();
        // the record lost (an older Gears saved over it)
        host.document = Value::Null;
        let before = host.root_sketches.clone();
        host.calls.clear();
        let reply = manual(&mut host, &json!({"topic": CLOSE})).unwrap();
        assert_eq!((&reply["removed"], &reply["message"]), (&json!(false), &json!(NO_PAGE_RECORDED)));
        assert_eq!(host.root_sketches, before);
        assert_eq!(host.document, Value::Null);
        assert!(!commands(&host).contains(&"storage.set") && !commands(&host).contains(&"timeline.delete"));
        // a page now goes beside it, under the next free names, and Close takes only that one
        manual(&mut host, &json!({"topic": "backlash"})).unwrap();
        assert!(root(&host).contains(&"Manual Picture (2)"));
        let reply = manual(&mut host, &json!({"topic": CLOSE})).unwrap();
        assert_eq!(reply["removed"], true);
        assert!(reply.get("message").is_none());
        assert_eq!(host.root_sketches, before);
    }

    /// A sketch's name is unique in the design: with a user's sketch of a page's name, the page
    /// takes the next free series of names, and removal goes by the record.
    #[test]
    fn a_page_is_drawn_under_free_names_beside_a_users_sketch_of_a_page_name() {
        let mut host = FakeHost::default();
        host.run("sketch.create", json!({"name": "Manual Text"})).unwrap();
        manual(&mut host, &json!({"topic": "teeth"})).unwrap();
        let names = root(&host);
        assert_eq!(names[..3], ["Manual Text", "Manual Picture (2)", "Manual Text (2)"]);
        assert!(names[3..].iter().all(|n| n.starts_with("Manual Text ") && n.ends_with(" (2)")), "{names:?}");
        // a second page replaces it, back under the same free series
        manual(&mut host, &json!({"topic": "backlash"})).unwrap();
        assert_eq!(root(&host)[..3], ["Manual Text", "Manual Picture (2)", "Manual Text (2)"]);
        manual(&mut host, &json!({"topic": CLOSE})).unwrap();
        assert_eq!(root(&host), ["Manual Text"]);
        assert_eq!(host.document, Value::Null);
    }

    /// The user built on the page: the manual refuses, naming the feature, and changes nothing.
    #[test]
    fn a_page_the_user_built_on_is_neither_replaced_nor_closed() {
        let mut host = FakeHost::default();
        manual(&mut host, &json!({"topic": "teeth"})).unwrap();
        host.build_on("Manual Picture", "My Plate");
        let before = (host.root_sketches.clone(), host.built_on.clone(), host.document.clone());
        for topic in ["backlash", CLOSE] {
            let Err(EntryError::Invalid(e)) = manual(&mut host, &json!({"topic": topic})) else { panic!("{topic}") };
            assert_eq!(e.field, "topic");
            assert!(e.reason.contains("\"My Plate\" is built on its sketch \"Manual Picture\""), "{}", e.reason);
            assert_eq!((host.root_sketches.clone(), host.built_on.clone(), host.document.clone()), before);
        }
        // once the user's feature is gone, Close removes the page
        host.built_on.clear();
        assert_eq!(manual(&mut host, &json!({"topic": CLOSE})).unwrap()["removed"], true);
        assert!(host.root_sketches.is_empty());
    }

    /// Data the plugin cannot read, saved by a newer Gears, or read-only: refused before any
    /// change; the stored data stays as it was.
    #[test]
    fn stored_data_it_cannot_write_is_refused_and_left_alone() {
        for document in [json!(5), json!({"gears": 5}), json!([1, 2]), json!({"links": []})] {
            let mut host = FakeHost::default();
            host.document = document.clone();
            assert!(matches!(manual(&mut host, &json!({"topic": "teeth"})), Err(EntryError::Host(_))), "{document}");
            assert_eq!(host.document, document);
            assert!(host.root_sketches.is_empty());
        }
        struct ReadOnly(FakeHost);
        impl Host for ReadOnly {
            fn run(&mut self, command: &str, params: Value) -> Result<Value, HostError> {
                let mut reply = self.0.run(command, params)?;
                if command == "storage.get" {
                    reply["read_only"] = json!(true);
                }
                Ok(reply)
            }
            fn open_form(&mut self, entry: &str, params: Value) -> Result<(), HostError> {
                self.0.open_form(entry, params)
            }
        }
        let mut host = ReadOnly(FakeHost::default());
        let Err(EntryError::Invalid(e)) = manual(&mut host, &json!({"topic": "teeth"})) else { panic!() };
        assert!(e.field == "topic" && e.reason.contains("read-only"), "{}", e.reason);
        assert_eq!(host.0.calls.len(), 1);
    }

    /// A component two levels down is active: the page is drawn in the root (activated by id 0,
    /// not one level up) and the user's component is activated again at its exact placement.
    #[test]
    fn a_nested_active_component_is_put_back_exactly() {
        let mut host = FakeHost::default();
        host.parts = vec![
            FakeComponent { name: "A".into(), id: 1, occurrence_id: 2, ..FakeComponent::default() },
            FakeComponent { name: "B".into(), id: 3, occurrence_id: 4, ..FakeComponent::default() },
        ];
        host.active = Some(1);
        host.active_path = vec![2, 4];
        manual(&mut host, &json!({"topic": "teeth"})).unwrap();
        assert_eq!(host.active, Some(1));
        assert!(host.parts.iter().all(|p| p.sketches.is_empty()));
        assert!(!host.root_sketches.is_empty());
        let activations: Vec<&Value> = host.calls.iter().filter(|(c, _)| c.starts_with("component.activate")).map(|(_, p)| p).collect();
        assert_eq!(activations, [&json!({"component": 0}), &json!({"component": 3, "occurrence": 4})]);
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
                let activations: Vec<usize> = order.iter().enumerate().filter(|(_, o)| **o == "component.activate").map(|(i, _)| i).collect();
                assert_eq!(activations.len(), 2);
                assert_eq!(host.calls[activations[0]].1, json!({"component": 0}));
                assert!(activations[0] < at("sketch.create"));
                assert!(order.iter().rposition(|o| *o == "sketch.finish").unwrap() < activations[1]);
                assert_eq!(host.calls[activations[1]].1, json!({"component": 2}));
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

    /// Where the first sketch.create put the page's origin, and the camera's target.
    fn placed(host: &FakeHost) -> ([f64; 2], [f64; 2]) {
        let create = host.calls.iter().find(|(c, _)| c == "sketch.create").unwrap();
        let origin = [0, 1].map(|i| create.1["plane"]["origin"][i].as_f64().unwrap());
        let camera = &host.calls.iter().rev().find(|(c, _)| c == "view.apply").unwrap().1["camera"];
        (origin, [0, 1].map(|i| camera["target"][i].as_f64().unwrap()))
    }

    /// The plan boxes of the gears in the fake design, as the manual sees them.
    fn gear_boxes(host: &mut FakeHost) -> Vec<place::PlanBox> {
        let store = Store::load(host).unwrap();
        let list = host.run("component.list", json!({})).unwrap();
        let ids: Vec<String> = store.gears.keys().cloned().collect();
        crate::edit_rules::gear_frames(&list, &store, &ids).iter().map(|(id, f)| place::gear_box(f, &store.gears[id].spec)).collect()
    }

    #[test]
    fn in_an_empty_design_the_page_is_at_the_origin() {
        let mut host = FakeHost::default();
        manual(&mut host, &json!({"topic": "backlash"})).unwrap();
        let (origin, target) = placed(&host);
        assert_eq!(origin, [0.0, 0.0]);
        let (_, at) = render::page_camera();
        assert_eq!(target, at);
        assert!(!commands(&host).contains(&"inspect.measure"));
    }

    /// A gear at the origin, then a train: the page frame is drawn clear of every gear in plan,
    /// at least the margin away, and the camera's target moves with it.
    #[test]
    fn with_gears_the_page_is_drawn_beside_them() {
        for steps in [
            vec![("create", json!({}))],
            vec![("create", json!({})), ("mate", json!({"gear_id": "g1", "teeth": 40})), ("mate", json!({"gear_id": "g2", "teeth": 30, "angle": 90}))],
            vec![("create", json!({"type": "rack", "teeth": 60, "pos_y": -150}))],
        ] {
            let mut host = FakeHost::default();
            for (entry, params) in &steps {
                crate::entries::execute(&mut host, entry, params).unwrap();
            }
            host.calls.clear();
            manual(&mut host, &json!({"topic": "backlash"})).unwrap();
            let (origin, target) = placed(&host);
            let page = place::page_box(&render::page_plane(render::PAGE_VIEW)).moved(origin);
            for gear in gear_boxes(&mut host) {
                let gap = (0..2).map(|i| (gear.min[i] - page.max[i]).max(page.min[i] - gear.max[i])).fold(f64::NEG_INFINITY, f64::max);
                assert!(gap >= place::MARGIN - 1e-6, "{steps:?}: page {page:?} gear {gear:?}");
            }
            let (_, at) = render::page_camera();
            assert!((target[0] - at[0] - origin[0]).abs() < 1e-3 && (target[1] - at[1] - origin[1]).abs() < 1e-3);
            // the gears' own bounds: no inspect.measure
            assert!(!commands(&host).contains(&"inspect.measure"), "{steps:?}");
        }
    }

    /// A body of the user's own: found by inspect.measure, and the page goes beside it too.
    #[test]
    fn with_a_body_of_the_users_the_page_is_drawn_beside_it() {
        let mut host = FakeHost::default();
        host.root_bodies.push(("Plate".into(), [-50.0, -40.0, 60.0, 30.0]));
        manual(&mut host, &json!({"topic": "teeth"})).unwrap();
        let (origin, _) = placed(&host);
        let page = place::page_box(&render::page_plane(render::PAGE_VIEW)).moved(origin);
        let plate = place::PlanBox { min: [-50.0, -40.0], max: [60.0, 30.0] };
        assert!(!page.overlaps(plate) && origin != [0.0, 0.0], "{page:?}");
        let measured = commands(&host).iter().filter(|c| **c == "inspect.measure").count();
        assert!(measured > 4 && measured < 70, "{measured}");
    }

    /// The fallback that faces the page from Home: its tilted plan is kept clear the same way.
    #[test]
    fn the_iso_page_is_moved_clear_too() {
        let gear = place::PlanBox { min: [-22.0, -22.0], max: [22.0, 22.0] };
        let page = place::page_box(&render::page_plane(render::PageView::IsoHome));
        let by = place::page_offset(page, Some(gear));
        assert!(!page.moved(by).overlaps(gear));
        let plane = render::page_plane_at(render::PageView::IsoHome, by);
        let r = |x: f64| (x * 1e4).round() / 1e4;
        assert_eq!(plane["origin"], json!([r(by[0]), r(by[1]), 0.0]));
        assert_eq!(render::view_call_at(render::PageView::IsoHome, by), ("view.home", json!({})));
    }

    /// A page recorded by the build that drew it at the origin, in a design with a gear: the next
    /// run removes it by the record and draws beside the gear.
    #[test]
    fn a_page_recorded_at_the_origin_is_removed_by_its_record() {
        let mut host = FakeHost::default();
        crate::entries::execute(&mut host, "create", &json!({})).unwrap();
        // the old build's page: at the origin, over the gear
        let old = render::render(&mut host, &[], shown::PageNames { series: 1 }, [0.0, 0.0]).unwrap();
        host.document[shown::RECORD_KEY] = shown::record(&old);
        host.calls.clear();
        manual(&mut host, &json!({"topic": "teeth"})).unwrap();
        let ids: Vec<u64> = old.iter().map(|s| s.id).collect();
        assert!(host.root_sketches.iter().all(|(id, _)| !ids.contains(id)));
        assert_eq!(placed(&host).0[1], 22.0 + place::MARGIN + 112.5);
    }

    /// A page that cannot be drawn is the entry's refusal, naming `topic`, before any host call.
    #[test]
    fn a_page_that_cannot_be_drawn_is_refused() {
        fn broken() -> Result<page::Page, String> {
            Err("the builder made a call the page cannot read".into())
        }
        static TABLE: &[topics::Topic] = &[topics::Topic { id: "broken", title: "Broken", group: topics::Group::Start, page: broken }];
        let mut host = FakeHost::default();
        let Err(EntryError::Invalid(e)) = manual_from(TABLE, &mut host, &json!({"topic": "broken"})) else { panic!() };
        assert_eq!((e.field, e.reason.as_str()), ("topic", "the Broken page cannot be drawn: the builder made a call the page cannot read"));
        assert!(host.calls.is_empty());
    }
}

