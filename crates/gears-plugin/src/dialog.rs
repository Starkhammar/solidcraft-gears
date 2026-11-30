//! The dialog hook (`dialog@0.1`): while a person changes the teeth (or the ratio, or the type)
//! in Mate Gear or Edit Gear, the ratio of the pair and of the whole train, as the hint of the
//! field they size it with. SolidCraft calls it with the dialog's current values on every change
//! (and once before a script's run of the entry); the reply patches only hints.
//!
//! It never fails: SolidCraft fails a script's whole run when the hook errs, traps or runs out of
//! fuel (commands.md, "The dialog hook"), so anything it cannot read gives an empty reply.

use crate::params::{read_target, Target};
use crate::ratio::{join, pair_words, train_lines, Net, Wheel};
use crate::store::{kinds, names_body};
use gear_math::limits::{TEETH_MAX, TEETH_MIN};
use gear_math::mesh::teeth_for_ratio;
use serde::Deserialize;
use serde_json::{json, Value};
use std::borrow::Cow;
use std::collections::BTreeMap;

/// The largest `storage.get` reply the hook reads, in bytes; above it the hook answers nothing
/// (List still gives the trains). Reading costs about 50 fuel a byte and following the train
/// about 14,000 a gear, so at this size the hook needs under half of its 10,000,000 fuel: a
/// margin of 2, pinned by `just hook-check` (commands.md, "The dialog hook"). About 100 gears.
pub const STORAGE_MAX: usize = 64_000;

/// The gears of the largest sample design ([`sample_store`]) whose gears data is under
/// [`STORAGE_MAX`]: `just hook-check` runs it with half the hook's fuel.
pub const HOOK_CHECK_GEARS: u32 = 106;

/// What the hook reads of the gears data: only what a ratio needs, straight from the reply's
/// text, its strings borrowed where they have no escapes (reading every record as `Store` does
/// costs about 250,000 fuel a gear: a hook could read only 35 gears). Fields it does not name
/// are skipped.
#[derive(Deserialize)]
struct Reply<'a> {
    #[serde(default, borrow)]
    document: Option<Document<'a>>,
    #[serde(default)]
    format: Option<u64>,
    #[serde(default)]
    plugin_format: Option<u64>,
}

#[derive(Deserialize)]
struct Document<'a> {
    #[serde(default = "first_id")]
    next_id: u32,
    #[serde(default, borrow)]
    gears: BTreeMap<Cow<'a, str>, Gear<'a>>,
    #[serde(default, borrow)]
    links: Vec<StoredLink<'a>>,
}

fn first_id() -> u32 {
    1
}

#[derive(Deserialize)]
struct Gear<'a> {
    #[serde(borrow)]
    spec: Spec<'a>,
    #[serde(default, borrow)]
    body: Cow<'a, str>,
    #[serde(default, borrow)]
    component: Cow<'a, str>,
}

#[derive(Deserialize)]
struct StoredLink<'a> {
    #[serde(borrow)]
    a: Cow<'a, str>,
    #[serde(borrow)]
    b: Cow<'a, str>,
    #[serde(borrow)]
    kind: Cow<'a, str>,
}

/// The keys of a stored spec (Create Gear's parameters) a ratio needs, with Create Gear's defaults.
#[derive(Deserialize)]
struct Spec<'a> {
    #[serde(rename = "type", default = "spur", borrow)]
    gear_type: Cow<'a, str>,
    #[serde(default = "twenty")]
    teeth: u32,
    #[serde(default = "two")]
    module: f64,
    #[serde(default = "twenty_f")]
    helix_angle: f64,
    #[serde(default = "straight", borrow)]
    form: Cow<'a, str>,
}

fn spur() -> Cow<'static, str> {
    Cow::Borrowed("spur")
}
fn straight() -> Cow<'static, str> {
    Cow::Borrowed("straight")
}
fn twenty() -> u32 {
    20
}
fn twenty_f() -> f64 {
    20.0
}
fn two() -> f64 {
    2.0
}

impl Spec<'_> {
    /// As `Wheel::of` gives it: the transverse module is the module over the cosine of the helix
    /// angle of the gear's family (none for a straight ring or rack, or a spur).
    fn wheel(&self) -> Wheel {
        let slanted = match &*self.gear_type {
            "spur" => false,
            "ring" | "rack" => self.form != "straight",
            _ => true,
        };
        let helix = if slanted { self.helix_angle.to_radians() } else { 0.0 };
        Wheel { teeth: self.teeth, rack: self.gear_type == "rack", m_t: self.module / helix.cos() }
    }
}

impl<'a> Document<'a> {
    /// None when the reply cannot be read, or holds data of a newer Gears.
    fn read(storage: &'a str) -> Option<Document<'a>> {
        let reply: Reply = serde_json::from_str(storage).ok()?;
        if let (Some(data), Some(plugin)) = (reply.format, reply.plugin_format) {
            if data > plugin {
                return None;
            }
        }
        Some(reply.document.unwrap_or(Document { next_id: 1, gears: BTreeMap::new(), links: Vec::new() }))
    }

    /// The id the next gear gets ([`crate::store::Store::new_id`]).
    fn new_id(&self) -> String {
        (u64::from(self.next_id)..)
            .take(self.gears.len() + 1)
            .map(|n| format!("g{n}"))
            .find(|id| !self.gears.contains_key(id.as_str()))
            .unwrap_or_default()
    }

    fn find_by_body(&self, pick: &str) -> Option<&str> {
        self.gears.iter().find(|(_, g)| names_body(pick, &g.body, &g.component)).map(|(id, _)| &**id)
    }

    fn wheel(&self, id: &str) -> Option<Wheel> {
        self.gears.get(id).map(|g| g.spec.wheel())
    }

    /// The net of the design's gears and links, with `changed` in place of a gear's wheel or as
    /// one more gear, and `extra` as one more link.
    fn net<'b>(&'b self, changed: Option<(&'b str, Wheel)>, extra: Option<(&'b str, &'b str, &'b str)>) -> Net<'b> {
        let gears = self
            .gears
            .iter()
            .map(|(id, g)| (&**id, g.spec.wheel()))
            .filter(|(id, _)| changed.as_ref().map_or(true, |(c, _)| c != id))
            .chain(changed.clone());
        let links = self.links.iter().map(|l| (&*l.a, &*l.b, &*l.kind)).chain(extra);
        Net::new(gears, links)
    }
}

/// Whether the hook has anything to say without reading the design: Mate Gear always, Create
/// Gear only as Edit Gear (with a `gear_id`), so a new gear's dialog and a script's Create make
/// no host call for it.
pub fn reads_design(entry: &str, values: &Value) -> bool {
    match entry {
        "mate" => values.is_object(),
        "create" => values.get("gear_id").is_some_and(Value::is_string),
        _ => false,
    }
}

/// The hook's reply for `entry` with the dialog's `values` and the text of the design's
/// `storage.get` reply.
pub fn update_fields(entry: &str, values: &Value, storage: &str) -> Value {
    let Some(design) = Document::read(storage) else { return json!({}) };
    let patch = match entry {
        "mate" => mate_hint(&design, values),
        "create" => edit_hint(&design, values),
        _ => None,
    };
    match patch {
        Some((field, lines)) => json!({ field: {"hint": join(&lines)} }),
        None => json!({}),
    }
}

fn text<'a>(values: &'a Value, key: &str, default: &'a str) -> &'a str {
    values.get(key).and_then(Value::as_str).unwrap_or(default)
}

/// A tooth count a field holds, when it is a whole number in range.
fn teeth(values: &Value) -> Option<Option<u32>> {
    match values.get("teeth") {
        None | Some(Value::Null) => Some(None),
        Some(v) => v.as_u64().filter(|z| (TEETH_MIN as u64..=TEETH_MAX as u64).contains(z)).map(|z| Some(z as u32)),
    }
}

/// Mate Gear: the pair of the picked gear and the partner being defined, and the train they make.
fn mate_hint(design: &Document, values: &Value) -> Option<(&'static str, Vec<String>)> {
    values.as_object()?;
    let picked_id: String = match read_target(values, "") {
        Ok(Target::Body(body)) => design.find_by_body(&body)?.to_string(),
        Ok(Target::Id(id)) if design.gears.contains_key(id.as_str()) => id,
        _ => return None,
    };
    let picked_spec = &design.gears.get(picked_id.as_str())?.spec;
    let relation = text(values, "relation", "meshes");
    let same_shaft = relation == "same_shaft";
    let by_ratio = !same_shaft && text(values, "size_by", "teeth") == "ratio";
    let field = if by_ratio { "ratio" } else { "teeth" };
    let gear_type = text(values, "type", "same");
    let picked_ring = picked_spec.gear_type == "ring";
    let picked_rack = picked_spec.gear_type == "rack";
    let partner_rack = gear_type == "rack" && !picked_ring && !picked_rack;
    let kind = match () {
        _ if same_shaft => kinds::SHAFT,
        _ if relation == "crossed" => kinds::CROSSED,
        _ if picked_ring || gear_type == "ring" => kinds::INTERNAL,
        _ if picked_rack || partner_rack => kinds::RACK,
        _ => kinds::GEAR,
    };
    let picked = picked_spec.wheel();
    let mut lines = Vec::new();
    let partner_teeth = if by_ratio {
        if picked_rack || partner_rack {
            return Some((field, vec!["A rack has no turning ratio: give its tooth count".into()]));
        }
        let Some(r) = values.get("ratio").map_or(Some(1.0), Value::as_f64) else { return Some((field, Vec::new())) };
        match teeth_for_ratio(picked.teeth, r) {
            Ok(z) => {
                lines.push(format!("Partner: {z} teeth"));
                z
            }
            Err(e) => return Some((field, vec![capitalised(&e.reason)])),
        }
    } else {
        match teeth(values) {
            Some(z) => z.unwrap_or(20),
            None => return Some((field, Vec::new())),
        }
    };
    let partner = Wheel { teeth: partner_teeth, rack: partner_rack, m_t: picked.m_t };
    let new_id = design.new_id();
    lines.push(format!("This pair: {}", pair_words(&picked_id, &picked, &new_id, &partner, kind)));
    let net = design.net(Some((&new_id, partner)), Some((&picked_id, &new_id, kind)));
    if let Some(train) = net.train_of(&new_id) {
        lines.extend(train_lines(&train));
    }
    Some((field, lines))
}

/// Edit Gear (the Create Gear form with the gear's id): with the new teeth, each pair the gear
/// meshes in and the train it is in; nothing for a new gear or one without a mesh.
fn edit_hint(design: &Document, values: &Value) -> Option<(&'static str, Vec<String>)> {
    let id = values.get("gear_id")?.as_str()?;
    let mut edited = design.wheel(id)?;
    let Some(z) = teeth(values) else { return Some(("teeth", Vec::new())) };
    if let Some(z) = z {
        edited.teeth = z;
    }
    let wheel = |g: &str| if g == id { Some(edited.clone()) } else { design.wheel(g) };
    let train = design.net(Some((id, edited.clone())), None).train_of(id)?;
    let mut lines: Vec<String> = design
        .links
        .iter()
        .filter(|l| (l.a == id || l.b == id) && l.kind != kinds::SHAFT)
        .filter_map(|l| Some(format!("Pair {} → {}: {}", l.a, l.b, pair_words(&l.a, &wheel(&l.a)?, &l.b, &wheel(&l.b)?, &l.kind))))
        .collect();
    lines.extend(train_lines(&train));
    Some(("teeth", lines))
}

fn capitalised(s: &str) -> String {
    let mut chars = s.chars();
    chars.next().map(|c| c.to_uppercase().collect::<String>() + chars.as_str()).unwrap_or_default()
}

/// A design's gears data of `n` gears in one train (z20 and z38 in turn, each meshing with the one
/// before, every record as Create Gear saves it): the hook's worst case at a size, for
/// `just hook-check` and the tests.
#[cfg(any(test, feature = "hook-echo"))]
pub fn sample_store(n: u32) -> crate::store::Store {
    use crate::store::{GearRecord, Link, Store};
    let mut store = Store::default();
    for i in 1..=n {
        let id = format!("g{i}");
        let teeth = if i % 2 == 1 { 20 } else { 38 };
        let p = crate::params::read_create(&json!({"teeth": teeth, "pos_x": 60.0 * f64::from(i), "bore_type": "round", "bore_diameter": 5}))
            .expect("a valid sample gear");
        let name = format!("Spur m2 z{teeth} ({id})");
        store.gears.insert(
            id.clone(),
            GearRecord {
                spec: p.spec,
                placement: p.placement,
                component: name.clone(),
                occurrence: format!("{name}:1"),
                body: format!("{id} Gear"),
                joint: format!("{id} Axis"),
                features: vec![format!("{id} Teeth"), format!("{id} Bore")],
                sketches: vec![format!("{id} Profile"), format!("{id} Bore")],
                occurrence_id: Some(u64::from(i) * 7),
                lock: None,
            },
        );
        if i > 1 {
            store.links.push(Link { a: format!("g{}", i - 1), b: id, kind: kinds::GEAR.into() });
        }
    }
    store.next_id = n + 1;
    store
}

/// `just hook-check`: `probe_seed: n` saves [`sample_store`]`(n)` as the design's gears data, and
/// any other run with a `probe` key replies with it (what the hook put there) instead of building.
#[cfg(feature = "hook-echo")]
pub fn echo(host: &mut dyn crate::host::Host, params: &Value) -> Option<Value> {
    if let Some(n) = params.get("probe_seed").and_then(Value::as_u64) {
        let result = sample_store(n as u32).save(host).map_err(|e| e.message);
        return Some(json!({"seeded": n, "error": result.err()}));
    }
    params.get("probe").map(|p| json!({"probe": p}))
}

/// `just hook-check`: the hook's hint also as the default of the field `probe` (declared only in
/// the check's copy of the manifest), so a script's run of the entry receives it.
#[cfg(feature = "hook-echo")]
pub fn with_probe(mut reply: Value) -> Value {
    let said = ["teeth", "ratio"].iter().find_map(|f| reply[*f]["hint"].as_str().map(|h| format!("{f}: {h}")));
    reply["probe"] = json!({"default": said.unwrap_or_else(|| "none".into())});
    reply
}

/// The values a hook reply may name: used by the tests to hold every reply to SolidCraft's rules.
#[cfg(test)]
fn check_reply(reply: &Value) {
    let map: &serde_json::Map<String, Value> = reply.as_object().unwrap();
    for (field, patch) in map {
        assert!(["teeth", "ratio"].contains(&field.as_str()), "{field}");
        let hint = patch["hint"].as_str().unwrap();
        assert!(hint.len() <= crate::ratio::HINT_MAX);
        assert!(!hint.chars().any(char::is_control), "{hint}");
        assert_eq!(patch.as_object().unwrap().len(), 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::read_create;
    use crate::store::GearRecord;

    fn record(id: &str, params: Value) -> GearRecord {
        let p = read_create(&params).unwrap();
        GearRecord {
            spec: p.spec,
            placement: p.placement,
            component: format!("C {id}"),
            occurrence: format!("C {id}:1"),
            body: format!("{id} Gear"),
            joint: format!("{id} Axis"),
            features: vec![],
            sketches: vec![],
            occurrence_id: None,
            lock: None,
        }
    }

    /// A `storage.get` reply of the gears and links, as SolidCraft gives it.
    fn storage(gears: &[(&str, Value)], links: &[(&str, &str, &str)]) -> String {
        let mut store = crate::store::Store::default();
        for (id, params) in gears {
            store.gears.insert(id.to_string(), record(id, params.clone()));
        }
        store.next_id = gears.len() as u32 + 1;
        store.links = links.iter().map(|(a, b, k)| crate::store::Link { a: a.to_string(), b: b.to_string(), kind: k.to_string() }).collect();
        let mut host = crate::host::FakeHost::default();
        store.save(&mut host).unwrap();
        json!({"document": host.document, "format": 1, "plugin_format": 1, "read_only": false}).to_string()
    }

    fn owner() -> String {
        storage(
            &[("g1", json!({"teeth": 20})), ("g2", json!({"teeth": 20, "pos_x": 40})), ("g3", json!({"teeth": 38, "pos_x": 98}))],
            &[("g1", "g2", "gear"), ("g2", "g3", "gear")],
        )
    }

    fn hint(reply: &Value, field: &str) -> String {
        check_reply(reply);
        reply[field]["hint"].as_str().unwrap_or_else(|| panic!("no hint on {field}: {reply}")).to_string()
    }

    #[test]
    fn edit_of_the_owners_train() {
        let s = owner();
        let reply = update_fields("create", &json!({"gear_id": "g3", "teeth": 38}), &s);
        assert_eq!(
            hint(&reply, "teeth"),
            "Pair g2 → g3: 38 : 20 = 1.9 : 1 · Whole train g1 → g3: 1.9 : 1, g3 turns the same way as g1 · g1 turns 1.9 times for each turn of g3"
        );
        // the new teeth in the dialog
        let reply = update_fields("create", &json!({"gear_id": "g3", "teeth": 30}), &s);
        assert!(hint(&reply, "teeth").starts_with("Pair g2 → g3: 30 : 20 = 1.5 : 1 · Whole train g1 → g3: 1.5 : 1"), "{reply}");
        // the middle gear is an idler: both its pairs, the train unchanged
        let reply = update_fields("create", &json!({"gear_id": "g2", "teeth": 40}), &s);
        assert_eq!(
            hint(&reply, "teeth"),
            "Pair g1 → g2: 40 : 20 = 2 : 1 · Pair g2 → g3: 38 : 40 = 1 : 1.053 · Whole train g1 → g3: 1.9 : 1, g3 turns the same way as g1 · g1 turns 1.9 times for each turn of g3"
        );
    }

    #[test]
    fn only_mate_and_edit_read_the_design() {
        assert!(reads_design("mate", &json!({})));
        assert!(reads_design("create", &json!({"gear_id": "g1"})));
        assert!(!reads_design("create", &json!({"teeth": 30})));
        assert!(!reads_design("list", &json!({})));
        assert!(!reads_design("mate", &Value::Null));
    }

    #[test]
    fn create_without_links_says_nothing() {
        let s = storage(&[("g1", json!({"teeth": 20}))], &[]);
        assert_eq!(update_fields("create", &json!({"teeth": 30}), &s), json!({}));
        assert_eq!(update_fields("create", &json!({"gear_id": "g1", "teeth": 30}), &s), json!({}));
        assert_eq!(update_fields("create", &json!({"teeth": 30}), r#"{"document": null}"#), json!({}));
        assert_eq!(update_fields("list", &json!({}), &owner()), json!({}));
    }

    #[test]
    fn mate_on_the_owners_train() {
        let s = owner();
        let pick = json!([{"type": "body", "name": "g3 Gear"}]);
        let reply = update_fields("mate", &json!({"gear": pick, "teeth": 19}), &s);
        assert_eq!(
            hint(&reply, "teeth"),
            "This pair: 19 : 38 = 1 : 2 · Whole train g1 → g4: 1 : 1.053, g4 turns the opposite way to g1 · g4 turns 1.053 times for each turn of g1"
        );
        // the owner's own pair, as mate made it
        let s2 = storage(&[("g1", json!({"teeth": 20})), ("g2", json!({"teeth": 20, "pos_x": 40}))], &[("g1", "g2", "gear")]);
        let reply = update_fields("mate", &json!({"gear_id": "g2", "teeth": 38}), &s2);
        assert_eq!(
            hint(&reply, "teeth"),
            "This pair: 38 : 20 = 1.9 : 1 · Whole train g1 → g3: 1.9 : 1, g3 turns the same way as g1 · g1 turns 1.9 times for each turn of g3"
        );
    }

    #[test]
    fn mate_by_ratio_rounds_to_whole_teeth() {
        let s = storage(&[("g1", json!({"teeth": 20}))], &[]);
        let reply = update_fields("mate", &json!({"gear_id": "g1", "size_by": "ratio", "ratio": 1.9}), &s);
        assert_eq!(
            hint(&reply, "ratio"),
            "Partner: 38 teeth · This pair: 38 : 20 = 1.9 : 1 · Whole train g1 → g2: 1.9 : 1, g2 turns the opposite way to g1 · g1 turns 1.9 times for each turn of g2"
        );
        // near a whole number: rounded, the real ratio shown
        let reply = update_fields("mate", &json!({"gear_id": "g1", "size_by": "ratio", "ratio": 1.9004}), &s);
        assert!(hint(&reply, "ratio").starts_with("Partner: 38 teeth · This pair: 38 : 20 = 1.9 : 1"), "{reply}");
        // not whole: Mate's refusal, with the nearest ratios
        let reply = update_fields("mate", &json!({"gear_id": "g1", "size_by": "ratio", "ratio": 1.93}), &s);
        let h = hint(&reply, "ratio");
        assert!(h.starts_with("A ratio of 1.93 gives 38.6 teeth"), "{h}");
        assert!(h.contains("1.9 (38 teeth)") && h.contains("1.95 (39 teeth)"), "{h}");
    }

    #[test]
    fn mate_rings_racks_shafts_and_crossed() {
        let s = storage(&[("g1", json!({"teeth": 20}))], &[]);
        let one = |extra: Value| {
            let mut v = json!({"gear_id": "g1"});
            v.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            hint(&update_fields("mate", &v, &s), if v["size_by"] == "ratio" && v["relation"] != "same_shaft" { "ratio" } else { "teeth" })
        };
        assert!(one(json!({"type": "ring", "teeth": 60})).contains("Whole train g1 → g2: 3 : 1, g2 turns the same way as g1"));
        assert_eq!(
            one(json!({"type": "rack", "teeth": 30})),
            "This pair: g2 moves 125.66 mm for each turn of g1 · Whole train g1 → g2: g2 moves 125.66 mm for each turn of g1"
        );
        assert_eq!(one(json!({"type": "rack", "size_by": "ratio", "ratio": 2})), "A rack has no turning ratio: give its tooth count");
        assert_eq!(one(json!({"relation": "same_shaft", "teeth": 30})), "This pair: g2 turns with g1 on one shaft");
        assert_eq!(one(json!({"relation": "crossed", "teeth": 30})), "This pair: 30 : 20 = 1.5 : 1 · Whole train g1 → g2: 1.5 : 1 · g1 turns 1.5 times for each turn of g2");
        // a tooth count out of range clears the hint
        assert_eq!(one(json!({"teeth": 2})), "");
    }

    #[test]
    fn a_compound_shaft_in_mate() {
        // g1 z20 - g2 z40, g3 z15 on g2's shaft: a partner of 45 teeth on g3
        let s = storage(
            &[("g1", json!({"teeth": 20})), ("g2", json!({"teeth": 40, "pos_x": 60})), ("g3", json!({"teeth": 15, "pos_x": 60}))],
            &[("g1", "g2", "gear"), ("g2", "g3", "shaft")],
        );
        let reply = update_fields("mate", &json!({"gear_id": "g3", "teeth": 45}), &s);
        assert!(hint(&reply, "teeth").contains("Whole train g1 → g4: 6 : 1, g4 turns the same way as g1"), "{reply}");
    }

    #[test]
    fn the_largest_design_read_is_within_the_cap() {
        // the hook reads a design up to STORAGE_MAX bytes: just hook-check runs this many gears
        // under the hook's fuel with a margin
        let bytes = |n: u32| {
            let mut host = crate::host::FakeHost::default();
            sample_store(n).save(&mut host).unwrap();
            json!({"document": host.document}).to_string().len()
        };
        let (at, above) = (bytes(HOOK_CHECK_GEARS), bytes(HOOK_CHECK_GEARS + 1));
        assert!(at <= STORAGE_MAX && above > STORAGE_MAX, "{at} {above}");
        let mut host = crate::host::FakeHost::default();
        sample_store(HOOK_CHECK_GEARS).save(&mut host).unwrap();
        let s = json!({"document": host.document, "format": 1, "plugin_format": 1}).to_string();
        let reply = update_fields("mate", &json!({"gear_id": format!("g{HOOK_CHECK_GEARS}"), "teeth": 20}), &s);
        assert!(hint(&reply, "teeth").starts_with("This pair: 20 : 38"), "{reply}");
    }

    #[test]
    fn unreadable_input_gives_an_empty_reply() {
        let s = owner();
        assert_eq!(update_fields("mate", &json!({"gear_id": "g9"}), &s), json!({}));
        assert_eq!(update_fields("mate", &json!([1, 2]), &s), json!({}));
        assert_eq!(update_fields("mate", &json!({"gear": [{"type": "body", "name": "Body1"}]}), &s), json!({}));
        assert_eq!(update_fields("mate", &json!({"gear_id": "g1"}), r#"{"document": "x"}"#), json!({}));
        assert_eq!(update_fields("mate", &json!({"gear_id": "g1"}), r#"{"format": 9, "plugin_format": 1}"#), json!({}));
        assert_eq!(update_fields("mate", &json!({"gear_id": "g1", "ratio": "x", "size_by": "ratio"}), &s), json!({"ratio": {"hint": ""}}));
    }
}
