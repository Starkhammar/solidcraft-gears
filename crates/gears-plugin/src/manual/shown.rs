//! The page in the design: the manual draws it in the root component and records its sketches'
//! timeline ids and names in the plugin's document (`manual_page`); the next manual run, "Close
//! the manual" and every Create, Mate and Edit remove it.
//!
//! The rule for what is the page: with a record, exactly the recorded sketches the design still
//! holds under the same id and name (`document.inspect`, one call; SolidCraft fails the whole run
//! on `timeline.delete` of an id it does not hold, so nothing missing is ever asked for). Without
//! a record (a page drawn before the record was kept), the root's sketches of the page's own exact
//! names, and only when the root holds both "Manual Picture" and "Manual Text", which every page
//! has: a user's sketch merely named like one of them is never taken for a page.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::host::{Host, HostError};
use crate::store::Store;

/// The key of the record in the plugin's document.
pub const RECORD_KEY: &str = "manual_page";
pub const PICTURE_SKETCH: &str = "Manual Picture";
pub const TEXT_SKETCH: &str = "Manual Text";

/// A sketch the manual drew: its timeline id and its name.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DrawnSketch {
    pub id: u64,
    pub name: String,
}

#[derive(Serialize, Deserialize)]
struct Record {
    sketches: Vec<DrawnSketch>,
}

/// The record of a page made of `sketches`, as the document holds it.
pub fn record(sketches: &[DrawnSketch]) -> Value {
    json!({"sketches": sketches})
}

/// Whether `name` is one the manual gives a page's sketch: "Manual Picture", "Manual Text" or
/// "Manual Text <n>" with n from 2 up, written plainly.
pub fn is_page_name(name: &str) -> bool {
    if name == PICTURE_SKETCH || name == TEXT_SKETCH {
        return true;
    }
    let Some(n) = name.strip_prefix(TEXT_SKETCH).and_then(|rest| rest.strip_prefix(' ')) else { return false };
    !n.starts_with('0') && n.bytes().all(|c| c.is_ascii_digit()) && n.parse::<u32>().is_ok_and(|n| n >= 2)
}

/// The names of the root component's sketches in a `component.list` reply.
pub fn root_sketches(list: &Value) -> Vec<String> {
    list["components"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| c["id"].as_u64() == Some(0))
        .flat_map(|c| c["sketches"].as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from))
        .collect()
}

/// What `timeline.delete` must be given to remove the page, by the rule of this module: recorded
/// ids, or names for a page drawn without a record. `record` is the document's `manual_page`
/// (an unreadable one counts as none); `root` the root component's sketch names.
pub fn page_in_design(host: &mut dyn Host, record: Option<&Value>, root: &[String]) -> Result<Vec<Value>, HostError> {
    match record.and_then(|r| serde_json::from_value::<Record>(r.clone()).ok()) {
        Some(record) if record.sketches.is_empty() => Ok(Vec::new()),
        Some(record) => {
            let inspected = host.run("document.inspect", json!({"timeline": false, "bodies": false}))?;
            let held: Vec<(u64, &str)> = inspected["sketches"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|s| Some((s["id"].as_u64()?, s["name"].as_str()?)))
                .collect();
            Ok(record
                .sketches
                .iter()
                .filter(|s| held.contains(&(s.id, s.name.as_str())))
                .map(|s| json!(s.id))
                .collect())
        }
        None => {
            let has = |name: &str| root.iter().any(|s| s == name);
            if !(has(PICTURE_SKETCH) && has(TEXT_SKETCH)) {
                return Ok(Vec::new());
            }
            let mut names: Vec<&String> = root.iter().filter(|s| is_page_name(s)).collect();
            names.dedup();
            Ok(names.into_iter().map(|n| json!(n)).collect())
        }
    }
}

/// Deletes `targets` in one `timeline.delete`; no call when there are none. Returns whether any
/// were deleted.
pub fn delete(host: &mut dyn Host, targets: Vec<Value>) -> Result<bool, HostError> {
    if targets.is_empty() {
        return Ok(false);
    }
    host.run("timeline.delete", json!({"features": targets}))?;
    Ok(true)
}

/// For Create, Mate and Edit, after [`Store::reconcile`]: removes the page and drops its record
/// from `store`. With no record and no page in the root it makes no host call; with a record,
/// `document.inspect` and, if any of the page is left, one `timeline.delete`. Returns whether the
/// store changed (the caller saves it).
pub fn remove_page(host: &mut dyn Host, store: &mut Store) -> Result<bool, HostError> {
    let targets = page_in_design(host, store.manual_page.as_ref(), &store.root_sketches)?;
    delete(host, targets)?;
    store.root_sketches.retain(|s| !is_page_name(s));
    Ok(store.manual_page.take().is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::FakeHost;

    fn sketch(host: &mut FakeHost, name: &str) -> u64 {
        let reply = host.run("sketch.create", json!({"plane": {}, "name": name})).unwrap();
        host.run("sketch.finish", json!({})).unwrap();
        reply["sketch"].as_u64().unwrap()
    }

    fn root_names(host: &FakeHost) -> Vec<&str> {
        host.root_sketches.iter().map(|(_, n)| n.as_str()).collect()
    }

    #[test]
    fn page_names_are_exact() {
        for name in ["Manual Picture", "Manual Text", "Manual Text 2", "Manual Text 17"] {
            assert!(is_page_name(name), "{name}");
        }
        for name in ["Manual Text 1", "Manual Text 02", "Manual Text 2b", "Manual Text ", "Manual text", "Manual Picture 2", "My Manual Text", "Manual Text x"] {
            assert!(!is_page_name(name), "{name}");
        }
    }

    #[test]
    fn a_recorded_page_is_deleted_by_id_and_a_lookalike_survives() {
        let mut host = FakeHost::default();
        let mine = sketch(&mut host, "Manual Text");
        let ids = [sketch(&mut host, "Manual Picture"), sketch(&mut host, "Manual Text"), sketch(&mut host, "Manual Text 2")];
        let names = ["Manual Picture", "Manual Text", "Manual Text 2"];
        let drawn: Vec<DrawnSketch> = ids.iter().zip(names).map(|(&id, name)| DrawnSketch { id, name: name.into() }).collect();
        host.calls.clear();
        let targets = page_in_design(&mut host, Some(&record(&drawn)), &[]).unwrap();
        assert_eq!(targets, ids.map(|id| json!(id)));
        assert!(delete(&mut host, targets).unwrap());
        assert_eq!(host.root_sketches, [(mine, "Manual Text".to_string())]);
        assert_eq!(host.calls.iter().map(|(c, _)| c.as_str()).collect::<Vec<_>>(), ["document.inspect", "timeline.delete"]);
    }

    #[test]
    fn a_recorded_sketch_the_user_deleted_or_renamed_is_not_asked_for() {
        let mut host = FakeHost::default();
        let a = sketch(&mut host, "Manual Picture");
        let b = sketch(&mut host, "Manual Text");
        let c = sketch(&mut host, "Manual Text 2");
        let drawn = vec![
            DrawnSketch { id: a, name: "Manual Picture".into() },
            DrawnSketch { id: b, name: "Manual Text".into() },
            DrawnSketch { id: c, name: "Manual Text 2".into() },
        ];
        // b deleted by hand and a sketch of its name made again; c renamed
        host.run("timeline.delete", json!({"features": [b]})).unwrap();
        let again = sketch(&mut host, "Manual Text");
        host.root_sketches.iter_mut().find(|(id, _)| *id == c).unwrap().1 = "Notes".into();
        let targets = page_in_design(&mut host, Some(&record(&drawn)), &[]).unwrap();
        assert_eq!(targets, [json!(a)]);
        delete(&mut host, targets).unwrap();
        assert_eq!(host.root_sketches, [(c, "Notes".to_string()), (again, "Manual Text".to_string())]);
    }

    #[test]
    fn without_a_record_only_a_whole_page_is_taken_by_its_names() {
        let mut host = FakeHost::default();
        // a user's own sketch named like one of the page's: not a page, no call
        let root = vec!["Manual Text".to_string(), "Manual Text 2".to_string(), "Sketch1".to_string()];
        assert!(page_in_design(&mut host, None, &root).unwrap().is_empty());
        // an unreadable record counts as none
        assert!(page_in_design(&mut host, Some(&json!("odd")), &root).unwrap().is_empty());
        assert!(host.calls.is_empty());
        let root = vec!["Manual Picture".into(), "Manual Text".into(), "Manual Text 2".into(), "Manual Text notes".into()];
        assert_eq!(page_in_design(&mut host, None, &root).unwrap(), [json!("Manual Picture"), json!("Manual Text"), json!("Manual Text 2")]);
        assert!(host.calls.is_empty());
    }

    #[test]
    fn remove_page_costs_nothing_without_a_page() {
        let mut host = FakeHost::default();
        sketch(&mut host, "Manual Text");
        host.calls.clear();
        let mut store = Store { root_sketches: vec!["Manual Text".into()], ..Store::default() };
        assert!(!remove_page(&mut host, &mut store).unwrap());
        assert!(host.calls.is_empty());
        assert_eq!(root_names(&host), ["Manual Text"]);
    }

    #[test]
    fn remove_page_deletes_the_recorded_page_and_drops_the_record() {
        let mut host = FakeHost::default();
        let a = sketch(&mut host, "Manual Picture");
        let b = sketch(&mut host, "Manual Text");
        let drawn = [DrawnSketch { id: a, name: "Manual Picture".into() }, DrawnSketch { id: b, name: "Manual Text".into() }];
        let mut store = Store { manual_page: Some(record(&drawn)), root_sketches: vec!["Manual Picture".into(), "Manual Text".into()], ..Store::default() };
        assert!(remove_page(&mut host, &mut store).unwrap());
        assert!(host.root_sketches.is_empty() && store.manual_page.is_none() && store.root_sketches.is_empty());
    }

    #[test]
    fn root_sketches_are_the_root_components() {
        let list = json!({"components": [{"id": 0, "sketches": ["A", "B"]}, {"id": 1, "sketches": ["g1 Profile"]}]});
        assert_eq!(root_sketches(&list), ["A", "B"]);
    }
}
