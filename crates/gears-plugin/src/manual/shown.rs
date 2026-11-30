//! The page in the design: the manual draws it in the root component and records its sketches'
//! timeline ids and names in the plugin's document (`manual_page`); the next manual run, "Close
//! the manual" and every Create, Mate and Edit remove it. Nothing the user made is ever deleted.
//!
//! The rule for what is the page: with a record, exactly the recorded sketches the design still
//! holds under the same id and name (`document.inspect`; SolidCraft fails the whole run on a
//! `timeline.delete` of an id it does not hold, so nothing missing is ever asked for). Without a
//! record (a page drawn before the record was kept), the root's sketches of the page's own exact
//! names, and only when the root holds both "Manual Picture" and "Manual Text", which every page
//! has.
//!
//! Either way the page is removed only when nothing of the user's is built on it: a sketch takes
//! the features built on it with it. When a feature follows the page's first sketch in the
//! timeline (other than the page's own sketches), each of the page's sketches is asked
//! `timeline.dependents`; a page something is built on is kept ([`Removal::kept_by`]): Create, Mate
//! and Edit leave it and say so in a warning, the manual refuses.
//!
//! A sketch's name is unique in the whole design, so the page is drawn under the first series of
//! names none of which another sketch or feature holds: "Manual Picture", "Manual Text",
//! "Manual Text 2", … or, when one is taken, the same with " (2)", " (3)", … after it.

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

fn read_record(record: Option<&Value>) -> Option<Vec<DrawnSketch>> {
    record.and_then(|r| serde_json::from_value::<Record>(r.clone()).ok()).map(|r| r.sketches)
}

/// The names of one page's sketches in naming series `series` (1: the plain names).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageNames {
    pub series: u32,
}

impl PageNames {
    fn suffix(self) -> String {
        if self.series <= 1 {
            String::new()
        } else {
            format!(" ({})", self.series)
        }
    }

    pub fn picture(self) -> String {
        format!("{PICTURE_SKETCH}{}", self.suffix())
    }

    /// The `n`-th text sketch (1: "Manual Text", then "Manual Text 2", …).
    pub fn text(self, n: usize) -> String {
        if n <= 1 {
            format!("{TEXT_SKETCH}{}", self.suffix())
        } else {
            format!("{TEXT_SKETCH} {n}{}", self.suffix())
        }
    }

    /// The first series none of whose first `sketches` names is in `taken`.
    pub fn free(taken: &[String], sketches: usize) -> PageNames {
        (1..)
            .map(|series| PageNames { series })
            .find(|names| {
                let mine = std::iter::once(names.picture()).chain((1..sketches).map(|n| names.text(n)));
                mine.into_iter().all(|n| !taken.contains(&n))
            })
            .expect("an endless list of series has a free one")
    }
}

/// Whether `name` is one the manual gives a page's sketch in the plain series: "Manual Picture",
/// "Manual Text" or "Manual Text <n>" with n from 2 up, written plainly.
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

/// What `document.inspect {"timeline": "summary", "bodies": false}` says: every sketch and every
/// timeline feature, by id and name, the timeline in order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Inspected {
    pub sketches: Vec<(u64, String)>,
    pub timeline: Vec<(u64, String)>,
}

impl Inspected {
    pub fn read(host: &mut dyn Host) -> Result<Inspected, HostError> {
        let reply = host.run("document.inspect", json!({"timeline": "summary", "bodies": false}))?;
        let pairs = |key: &str| -> Vec<(u64, String)> {
            reply[key]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|s| Some((s["id"].as_u64()?, s["name"].as_str()?.to_string())))
                .collect()
        };
        Ok(Inspected { sketches: pairs("sketches"), timeline: pairs("timeline") })
    }

    /// Every name a sketch or feature holds.
    pub fn names(&self) -> Vec<String> {
        self.sketches.iter().chain(&self.timeline).map(|(_, n)| n.clone()).collect()
    }
}

/// Whether removing the page needs [`Inspected`]: a readable record of some sketches, or (no
/// record) the root holding a whole page by its names. Otherwise there is no page to look for.
pub fn may_hold_a_page(record: Option<&Value>, root: &[String]) -> bool {
    match read_record(record) {
        Some(sketches) => !sketches.is_empty(),
        None => root.iter().any(|s| s == PICTURE_SKETCH) && root.iter().any(|s| s == TEXT_SKETCH),
    }
}

/// The page's sketches the design holds, by the rule of this module: recorded ones still held
/// under their id and name; without a record, the root's sketches of the plain page names when
/// the root holds a whole page (their ids from `held`: a sketch's name is unique in the design).
pub fn page_sketches(record: Option<&Value>, root: &[String], held: &Inspected) -> Vec<DrawnSketch> {
    match read_record(record) {
        Some(recorded) => recorded.into_iter().filter(|s| held.sketches.contains(&(s.id, s.name.clone()))).collect(),
        None if may_hold_a_page(None, root) => held
            .sketches
            .iter()
            .filter(|(_, n)| is_page_name(n) && root.contains(n))
            .map(|(id, name)| DrawnSketch { id: *id, name: name.clone() })
            .collect(),
        None => Vec::new(),
    }
}

/// The user's features built on `page`, as (feature, sketch): none to ask about when no feature
/// but the page's own sketches follows its first sketch in the timeline; otherwise each sketch's
/// `timeline.dependents` (what goes with it and what would fail without it).
pub fn built_on(host: &mut dyn Host, page: &[DrawnSketch], held: &Inspected) -> Result<Vec<(String, String)>, HostError> {
    let ids: Vec<u64> = page.iter().map(|s| s.id).collect();
    let Some(first) = held.timeline.iter().position(|(id, _)| ids.contains(id)) else { return Ok(Vec::new()) };
    if held.timeline[first..].iter().all(|(id, _)| ids.contains(id)) {
        return Ok(Vec::new());
    }
    let mut found = Vec::new();
    for sketch in page {
        let reply = host.run("timeline.dependents", json!({"feature": sketch.id}))?;
        for key in ["deleted_with_it", "would_fail"] {
            for feature in reply[key].as_array().into_iter().flatten() {
                let name = feature.as_str().map(String::from).unwrap_or_else(|| feature.to_string());
                if !page.iter().any(|s| s.name == name) && !found.iter().any(|(f, _)| *f == name) {
                    found.push((name, sketch.name.clone()));
                }
            }
        }
    }
    Ok(found)
}

/// What became of the page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Removal {
    /// Its sketches were deleted.
    pub removed: bool,
    /// The user's features built on it, (feature, sketch): the page was left as it is.
    pub kept_by: Vec<(String, String)>,
}

/// Removes the page unless the user built on it, in one `timeline.delete` by id.
pub fn remove(host: &mut dyn Host, record: Option<&Value>, root: &[String], held: &Inspected) -> Result<Removal, HostError> {
    let page = page_sketches(record, root, held);
    if page.is_empty() {
        return Ok(Removal::default());
    }
    let kept_by = built_on(host, &page, held)?;
    if !kept_by.is_empty() {
        return Ok(Removal { removed: false, kept_by });
    }
    let ids: Vec<u64> = page.iter().map(|s| s.id).collect();
    host.run("timeline.delete", json!({"features": ids}))?;
    Ok(Removal { removed: true, kept_by })
}

/// "your feature "A" is built on its sketch "Manual Picture"" (and the others).
pub fn built_on_words(kept_by: &[(String, String)]) -> String {
    let each: Vec<String> = kept_by.iter().map(|(f, s)| format!("\"{f}\" is built on its sketch \"{s}\"")).collect();
    let lead = if kept_by.len() == 1 { "your feature " } else { "your features " };
    format!("{lead}{}", each.join(", "))
}

/// What Create, Mate and Edit did about the page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageOutcome {
    /// The store changed (the record dropped): the caller saves it.
    pub changed: bool,
    /// A warning for the reply when the page was left because the user built on it.
    pub warning: Option<Value>,
}

pub const PAGE_KEPT: &str = "manual_page_kept";

/// For Create, Mate and Edit, after [`Store::reconcile`]: removes the page and drops its record
/// from `store`. No host call when there is no record and no page in the root; with one,
/// `document.inspect`, `timeline.dependents` only when a feature follows the page, and one
/// `timeline.delete`. A page the user built on is left with its record, and a warning says so.
pub fn remove_page(host: &mut dyn Host, store: &mut Store) -> Result<PageOutcome, HostError> {
    let outcome = page_outcome(host, store)?;
    store.page_warning = outcome.warning.clone();
    Ok(outcome)
}

fn page_outcome(host: &mut dyn Host, store: &mut Store) -> Result<PageOutcome, HostError> {
    let record = store.manual_page.clone();
    if !may_hold_a_page(record.as_ref(), &store.root_sketches) {
        // an unreadable or empty record is dropped
        return Ok(PageOutcome { changed: store.manual_page.take().is_some(), warning: None });
    }
    let held = Inspected::read(host)?;
    let removal = remove(host, record.as_ref(), &store.root_sketches, &held)?;
    if !removal.kept_by.is_empty() {
        let message = format!(
            "the manual's page was left in the design: {}; Close the manual will not remove it until that is deleted or built on a sketch of your own",
            built_on_words(&removal.kept_by)
        );
        return Ok(PageOutcome { changed: false, warning: Some(json!({"code": PAGE_KEPT, "message": message})) });
    }
    store.root_sketches.retain(|s| !is_page_name(s));
    Ok(PageOutcome { changed: store.manual_page.take().is_some(), warning: None })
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

    fn drawn(host: &mut FakeHost, names: &[&str]) -> Vec<DrawnSketch> {
        names.iter().map(|n| DrawnSketch { id: sketch(host, n), name: n.to_string() }).collect()
    }

    fn root_names(host: &FakeHost) -> Vec<String> {
        host.root_sketches.iter().map(|(_, n)| n.clone()).collect()
    }

    #[test]
    fn page_names_are_exact() {
        for name in ["Manual Picture", "Manual Text", "Manual Text 2", "Manual Text 17"] {
            assert!(is_page_name(name), "{name}");
        }
        for name in ["Manual Text 1", "Manual Text 02", "Manual Text 2b", "Manual Text ", "Manual text", "Manual Picture 2", "My Manual Text", "Manual Text x", "Manual Text (2)"] {
            assert!(!is_page_name(name), "{name}");
        }
    }

    #[test]
    fn a_page_takes_the_first_free_series_of_names() {
        let names = PageNames::free(&[], 3);
        assert_eq!((names.picture(), names.text(1), names.text(2)), ("Manual Picture".into(), "Manual Text".into(), "Manual Text 2".into()));
        let names = PageNames::free(&["Manual Text 2".into()], 3);
        assert_eq!((names.picture(), names.text(1), names.text(2)), ("Manual Picture (2)".into(), "Manual Text (2)".into(), "Manual Text 2 (2)".into()));
        // a name the page does not use does not matter
        assert_eq!(PageNames::free(&["Manual Text 5".into()], 3).series, 1);
        assert_eq!(PageNames::free(&["Manual Picture".into(), "Manual Picture (2)".into()], 1).series, 3);
    }

    #[test]
    fn a_recorded_page_is_deleted_by_id_and_nothing_else() {
        let mut host = FakeHost::default();
        let mine = sketch(&mut host, "My sketch");
        let page = drawn(&mut host, &["Manual Picture", "Manual Text", "Manual Text 2"]);
        host.calls.clear();
        let held = Inspected::read(&mut host).unwrap();
        let root = root_names(&host);
        let removal = remove(&mut host, Some(&record(&page)), &root, &held).unwrap();
        assert_eq!(removal, Removal { removed: true, kept_by: vec![] });
        assert_eq!(host.root_sketches, [(mine, "My sketch".to_string())]);
        // no feature follows the page: no timeline.dependents
        assert_eq!(host.calls.iter().map(|(c, _)| c.as_str()).collect::<Vec<_>>(), ["document.inspect", "timeline.delete"]);
    }

    #[test]
    fn a_recorded_sketch_the_user_deleted_or_renamed_is_not_asked_for() {
        let mut host = FakeHost::default();
        let page = drawn(&mut host, &["Manual Picture", "Manual Text", "Manual Text 2"]);
        // the second deleted by hand and a sketch of its name made again; the third renamed
        host.run("timeline.delete", json!({"features": [page[1].id]})).unwrap();
        let again = sketch(&mut host, "Manual Text");
        host.root_sketches.iter_mut().find(|(id, _)| *id == page[2].id).unwrap().1 = "Notes".into();
        let held = Inspected::read(&mut host).unwrap();
        assert_eq!(page_sketches(Some(&record(&page)), &[], &held), page[..1]);
        remove(&mut host, Some(&record(&page)), &[], &held).unwrap();
        assert_eq!(host.root_sketches, [(page[2].id, "Notes".to_string()), (again, "Manual Text".to_string())]);
    }

    #[test]
    fn a_page_the_user_built_on_is_kept_whole() {
        let mut host = FakeHost::default();
        let page = drawn(&mut host, &["Manual Picture", "Manual Text"]);
        host.build_on("Manual Picture", "My Plate");
        let before = host.root_sketches.clone();
        let held = Inspected::read(&mut host).unwrap();
        let removal = remove(&mut host, Some(&record(&page)), &[], &held).unwrap();
        assert_eq!(removal.kept_by, [("My Plate".to_string(), "Manual Picture".to_string())]);
        assert!(!removal.removed);
        assert_eq!((host.root_sketches.clone(), host.built_on.len()), (before, 1));
        assert!(!host.calls.iter().any(|(c, _)| c == "timeline.delete"));
        assert_eq!(built_on_words(&removal.kept_by), "your feature \"My Plate\" is built on its sketch \"Manual Picture\"");
    }

    #[test]
    fn a_feature_after_the_page_on_no_page_sketch_does_not_keep_it() {
        let mut host = FakeHost::default();
        let page = drawn(&mut host, &["Manual Picture", "Manual Text"]);
        sketch(&mut host, "Mine");
        host.build_on("Mine", "My Plate");
        let held = Inspected::read(&mut host).unwrap();
        host.calls.clear();
        assert!(remove(&mut host, Some(&record(&page)), &[], &held).unwrap().removed);
        assert_eq!(host.calls.iter().filter(|(c, _)| c == "timeline.dependents").count(), 2);
        assert_eq!(root_names(&host), ["Mine"]);
        assert_eq!(host.built_on.len(), 1);
    }

    #[test]
    fn without_a_record_only_a_whole_page_is_taken_by_its_names_and_never_one_built_on() {
        let mut host = FakeHost::default();
        // a user's own sketch named like one of the page's: not a page, no call
        sketch(&mut host, "Manual Text");
        sketch(&mut host, "Manual Text 2");
        assert!(!may_hold_a_page(None, &root_names(&host)));
        // an unreadable record counts as none
        assert!(!may_hold_a_page(Some(&json!("odd")), &root_names(&host)));
        sketch(&mut host, "Manual Picture");
        sketch(&mut host, "Manual Text notes");
        let held = Inspected::read(&mut host).unwrap();
        let names: Vec<String> = page_sketches(None, &root_names(&host), &held).into_iter().map(|s| s.name).collect();
        assert_eq!(names, ["Manual Text", "Manual Text 2", "Manual Picture"]);
        // the user built on one: the doubtful page stays whole
        host.build_on("Manual Text", "My Letters");
        let held = Inspected::read(&mut host).unwrap();
        let root = root_names(&host);
        let removal = remove(&mut host, None, &root, &held).unwrap();
        assert_eq!(removal.kept_by, [("My Letters".to_string(), "Manual Text".to_string())]);
        assert_eq!(root_names(&host).len(), 4);
    }

    #[test]
    fn remove_page_costs_nothing_without_a_page() {
        let mut host = FakeHost::default();
        sketch(&mut host, "Manual Text");
        host.calls.clear();
        let mut store = Store { root_sketches: vec!["Manual Text".into()], ..Store::default() };
        assert_eq!(remove_page(&mut host, &mut store).unwrap(), PageOutcome::default());
        assert!(host.calls.is_empty());
    }

    #[test]
    fn remove_page_deletes_the_recorded_page_and_drops_the_record() {
        let mut host = FakeHost::default();
        let page = drawn(&mut host, &["Manual Picture", "Manual Text"]);
        let mut store = Store { manual_page: Some(record(&page)), root_sketches: root_names(&host), ..Store::default() };
        assert_eq!(remove_page(&mut host, &mut store).unwrap(), PageOutcome { changed: true, warning: None });
        assert!(host.root_sketches.is_empty() && store.manual_page.is_none() && store.root_sketches.is_empty());
    }

    #[test]
    fn remove_page_leaves_a_page_built_on_and_warns() {
        let mut host = FakeHost::default();
        let page = drawn(&mut host, &["Manual Picture", "Manual Text"]);
        host.build_on("Manual Picture", "My Plate");
        let mut store = Store { manual_page: Some(record(&page)), root_sketches: root_names(&host), ..Store::default() };
        let outcome = remove_page(&mut host, &mut store).unwrap();
        assert!(!outcome.changed);
        let warning = outcome.warning.unwrap();
        assert_eq!(warning["code"], PAGE_KEPT);
        assert!(warning["message"].as_str().unwrap().contains("\"My Plate\" is built on its sketch \"Manual Picture\""), "{warning}");
        assert_eq!(store.manual_page, Some(record(&page)));
        assert_eq!(root_names(&host), ["Manual Picture", "Manual Text"]);
    }

    #[test]
    fn root_sketches_are_the_root_components() {
        let list = json!({"components": [{"id": 0, "sketches": ["A", "B"]}, {"id": 1, "sketches": ["g1 Profile"]}]});
        assert_eq!(root_sketches(&list), ["A", "B"]);
    }
}
