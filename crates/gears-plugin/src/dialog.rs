//! The dialog hook (`dialog@0.1`): while a person changes the teeth (or the ratio, or the type)
//! in Mate Gear or Edit Gear, the ratio of the pair and of the whole train, as the hint of the
//! field they size it with. SolidCraft calls it with the dialog's current values on every change
//! (and once before a script's run of the entry); the reply patches only hints.
//!
//! It never fails: SolidCraft fails a script's whole run when the hook errs, traps or runs out of
//! fuel (commands.md, "The dialog hook"), so anything it cannot read gives an empty reply.

use crate::entries::form_number;
use crate::frame::{Axis, Frame};
use crate::params::{read_target, Target};
use crate::ratio::{join, pair_words, train_lines, Net, Wheel};
use crate::store::{kinds, names_body};
use gear_math::limits::{STRONG_WHEEL_STARTS_MAX, TEETH_MAX, TEETH_MIN, WORM_STARTS_MAX, WORM_STARTS_MIN};
use gear_math::mesh::teeth_for_ratio;
use gear_math::spec::{GearSpec, GearType, WheelKind};
use gear_math::wheel_sections::{strong_wheel_edit_seconds, strong_wheel_seconds};
use gear_math::worm::{default_wheel_width, thread};
use serde::Deserialize;
use serde_json::value::RawValue;
use serde_json::{json, Value};
use std::borrow::Cow;
use std::collections::BTreeMap;

/// The hint of a Worm drive field that counts only when a worm is picked (shown on it when a worm
/// wheel or helical gear is picked).
pub const FOR_A_PICKED_WORM: &str = "Used when a worm is picked";
/// The hint of a Worm drive field that counts only when a worm wheel or helical gear is picked.
pub const FOR_A_PICKED_WHEEL: &str = "Used when a worm wheel or helical gear is picked";

/// The largest `storage.get` reply the hook reads, in bytes; above it the hook answers nothing
/// (List still gives the trains). Reading it and following the train costs up to about 75 fuel a
/// byte (the smallest records, the most gears), so the hook stays under half of its 10,000,000
/// fuel with Edit's placements read too: a margin of 2, pinned by `just hook-check` (commands.md,
/// "The dialog hook"). About 65 to 75 gears.
pub const STORAGE_MAX: usize = 40_000;

/// The largest `component.list {compact: true}` reply the hook reads for Edit Gear's position, in
/// bytes, components of every kind counted (an empty one is about 190 bytes, a gear's about 290:
/// about 2,000 components). The hook looks for the gear's own placement in it, about 2.5 fuel a
/// byte, and parses only that (commands.md, "The dialog hook"); above it the position is not given.
pub const COMPONENTS_MAX: usize = 400_000;

/// At most this many pair lines in Edit Gear's hint (a gear meshing with many partners), then
/// `and N more`, so the train lines after them always fit.
pub const MAX_PAIR_LINES: usize = 3;

/// What the hook reads of the gears data: only what a ratio and a position need, straight from
/// the reply's text, its strings borrowed where they have no escapes (reading every record as
/// `Store` does costs about 250,000 fuel a gear: a hook could read only 35 gears). Fields it does
/// not name are skipped. Read in one pass first; when a record or link cannot be read, again
/// one record at a time, as `Store::from_reply` does, leaving out what cannot be read (only for a
/// reply of at most half [`STORAGE_MAX`]: that reads it twice).
#[derive(Deserialize)]
struct WholeReply<'a> {
    #[serde(default, borrow)]
    document: Option<WholeDocument<'a>>,
    #[serde(default)]
    format: Option<u64>,
    #[serde(default)]
    plugin_format: Option<u64>,
}

#[derive(Deserialize)]
struct RawReply<'a> {
    #[serde(default, borrow)]
    document: Option<RawDocument<'a>>,
    #[serde(default)]
    format: Option<u64>,
    #[serde(default)]
    plugin_format: Option<u64>,
}

#[derive(Deserialize)]
struct WholeDocument<'a> {
    #[serde(default = "first_id")]
    next_id: u32,
    #[serde(default, borrow)]
    gears: BTreeMap<Cow<'a, str>, Gear<'a>>,
    #[serde(default, borrow)]
    links: Vec<StoredLink<'a>>,
}

#[derive(Deserialize)]
struct RawDocument<'a> {
    #[serde(default = "first_id")]
    next_id: u32,
    #[serde(default, borrow)]
    gears: BTreeMap<Cow<'a, str>, &'a RawValue>,
    #[serde(default, borrow)]
    links: Vec<&'a RawValue>,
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
    #[serde(default, borrow)]
    occurrence: Cow<'a, str>,
    #[serde(default)]
    occurrence_id: Option<u64>,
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

/// The keys of a stored spec (Create Gear's parameters) the hook needs, with Create Gear's defaults.
/// A worm is saved with its `starts` and no `teeth`: its teeth are its starts.
#[derive(Deserialize)]
struct Spec<'a> {
    #[serde(rename = "type", default = "spur", borrow)]
    gear_type: Cow<'a, str>,
    #[serde(default)]
    teeth: Option<u32>,
    #[serde(default)]
    starts: Option<u32>,
    #[serde(default = "two")]
    module: f64,
    #[serde(default = "twenty_f")]
    helix_angle: f64,
    #[serde(default = "straight", borrow)]
    form: Cow<'a, str>,
    #[serde(default)]
    pos_x: f64,
    #[serde(default)]
    pos_y: f64,
    #[serde(default)]
    pos_z: f64,
    #[serde(default = "z_axis")]
    axis: Axis,
    // a worm's thread and a wheel's width and kind: what a strong wheel's time needs
    #[serde(default = "twenty_f")]
    worm_diameter: f64,
    #[serde(default = "one_f")]
    addendum: f64,
    #[serde(default = "share")]
    thread_share: f64,
    #[serde(default = "ten")]
    face_width: f64,
    #[serde(default = "strong", borrow)]
    wheel_kind: Cow<'a, str>,
}

fn spur() -> Cow<'static, str> {
    Cow::Borrowed("spur")
}
fn straight() -> Cow<'static, str> {
    Cow::Borrowed("straight")
}
fn twenty_f() -> f64 {
    20.0
}
fn two() -> f64 {
    2.0
}
fn z_axis() -> Axis {
    Axis::Z
}
fn one_f() -> f64 {
    1.0
}
fn share() -> f64 {
    0.45
}
fn ten() -> f64 {
    10.0
}
fn strong() -> Cow<'static, str> {
    Cow::Borrowed("strong")
}

/// A worm of `module`, `starts`, pitch diameter `diameter`, `addendum` and thread `share`, as
/// gear-math reads it: what a wheel's default width and its time need.
fn worm_spec(module: f64, starts: u32, diameter: f64, addendum: f64, share: f64) -> GearSpec {
    GearSpec {
        gear_type: GearType::Worm,
        module,
        teeth: starts,
        worm_starts: starts,
        worm_diameter: diameter,
        addendum,
        thread_share: share,
        ..GearSpec::default()
    }
}

/// The hint of a strong wheel of `teeth` teeth and `width` for `worm`: its time on Run.
fn strong_wheel_hint(worm: &GearSpec, teeth: u32, width: f64) -> String {
    let wheel = GearSpec { gear_type: GearType::WormWheel, teeth, face_width: width, ..worm.clone() };
    format!(
        "Run calculates the strong wheel, about {} s for {teeth} teeth; the preview shows the plain one",
        strong_wheel_seconds(&wheel)
    )
}

impl Spec<'_> {
    /// A stored worm as gear-math reads its thread (its teeth are its starts).
    fn worm(&self) -> GearSpec {
        worm_spec(self.module, self.teeth(), self.worm_diameter, self.addendum, self.thread_share)
    }

    /// As `Wheel::of` gives it: the transverse module is the module over the cosine of the helix
    /// angle of the gear's family (none for a straight ring or rack, or a spur).
    fn wheel(&self) -> Wheel {
        let slanted = match &*self.gear_type {
            "spur" => false,
            "ring" | "rack" => self.form != "straight",
            _ => true,
        };
        let helix = if slanted { self.helix_angle.to_radians() } else { 0.0 };
        Wheel { teeth: self.teeth(), rack: self.gear_type == "rack", m_t: self.module / helix.cos() }
    }

    /// The gear's teeth as `Wheel::of` counts them: a worm's are its starts (1 when left out, as
    /// Create Gear reads it), any other gear's its `teeth` (20 when left out).
    fn teeth(&self) -> u32 {
        match &*self.gear_type {
            "worm" => self.starts.unwrap_or(1),
            _ => self.teeth.unwrap_or(20),
        }
    }
}

/// The design as the hook reads it.
struct Design<'a> {
    next_id: u32,
    gears: BTreeMap<Cow<'a, str>, Gear<'a>>,
    links: Vec<StoredLink<'a>>,
}

impl<'a> Design<'a> {
    /// None when the reply cannot be read, or holds data of a newer Gears.
    fn read(storage: &'a str) -> Option<Design<'a>> {
        let newer = |format: Option<u64>, plugin: Option<u64>| matches!((format, plugin), (Some(d), Some(p)) if d > p);
        let empty = || Design { next_id: 1, gears: BTreeMap::new(), links: Vec::new() };
        if let Ok(reply) = serde_json::from_str::<WholeReply>(storage) {
            if newer(reply.format, reply.plugin_format) {
                return None;
            }
            return Some(reply.document.map_or_else(empty, |d| Design { next_id: d.next_id, gears: d.gears, links: d.links }));
        }
        if storage.len() > STORAGE_MAX / 2 {
            return None;
        }
        let reply: RawReply = serde_json::from_str(storage).ok()?;
        if newer(reply.format, reply.plugin_format) {
            return None;
        }
        let Some(raw) = reply.document else { return Some(empty()) };
        let gears = raw.gears.into_iter().filter_map(|(id, g)| Some((id, serde_json::from_str(g.get()).ok()?))).collect();
        let links = raw.links.into_iter().filter_map(|l| serde_json::from_str(l.get()).ok()).collect();
        Some(Design { next_id: raw.next_id, gears, links })
    }

    /// The id the next gear gets ([`crate::store::Store::new_id`]; a record that cannot be read
    /// here is skipped as if absent, so its id could come out: Mate's own run never reuses it).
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
            .filter(|(id, _)| changed.as_ref().is_none_or(|(c, _)| c != id))
            .chain(changed.clone());
        let links = self.links.iter().map(|l| (&*l.a, &*l.b, &*l.kind)).chain(extra);
        Net::new(gears, links)
    }

    /// Where gear `id` stands now, as Edit's form shows it ([`shown_placement`]): the centre of
    /// its lower face moved by its placement's transform in `components` (a `component.list
    /// {compact: true}` reply), rounded the same way, and its saved axis. None when its placement
    /// cannot be found, or is found twice.
    ///
    /// Only the gear's own placement is read: its name is looked for in the text (a placement
    /// object is `{"grounded", "id", "name", "parent", "transform"}`, so the `{` before its
    /// `"name"` opens it), and only that object is parsed. Looking costs a few fuel a byte, so
    /// the reply may hold many components of any kind ([`COMPONENTS_MAX`]).
    fn standing(&self, id: &str, components: &str) -> Option<([f64; 3], Axis)> {
        let gear = self.gears.get(id)?;
        let quoted = serde_json::to_string(&*gear.occurrence).ok()?;
        let mut found = components.match_indices(quoted.as_str()).filter_map(|(at, _)| {
            let key = components[..at].trim_end().strip_suffix(':')?.trim_end();
            if !key.ends_with("\"name\"") {
                return None;
            }
            let start = components[..at].rfind('{')?;
            let occurrence: Occurrence = serde_json::Deserializer::from_str(&components[start..]).into_iter().next()?.ok()?;
            let same = occurrence.occurrences.is_none()
                && occurrence.name == gear.occurrence
                && gear.occurrence_id.is_none_or(|oid| occurrence.id == Some(oid));
            same.then_some(occurrence)
        });
        let occurrence = found.next()?;
        if found.next().is_some() {
            return None;
        }
        let spec = &gear.spec;
        let frame = Frame::new([spec.pos_x, spec.pos_y, spec.pos_z], spec.axis);
        let frame = match &occurrence.transform {
            Some(m) => frame.transformed(m),
            None => frame,
        };
        Some((frame.origin.map(form_number), spec.axis))
    }
}

/// What the hook reads of a placement in `component.list {compact: true}`: its id, name and
/// transform (left out when it is the identity).
#[derive(Deserialize)]
struct Occurrence<'a> {
    #[serde(default)]
    id: Option<u64>,
    #[serde(default, borrow)]
    name: Cow<'a, str>,
    #[serde(default)]
    transform: Option<[[f64; 4]; 4]>,
    /// Set on a component, never on a placement: a component named like the placement is not it.
    #[serde(default)]
    occurrences: Option<serde::de::IgnoredAny>,
}

/// Whether the hook has anything to say without reading the design: Mate Gear always, Create
/// Gear only as Edit Gear (with a `gear_id`), so a new gear's dialog and a script's Create make
/// no host call for it.
pub fn reads_design(entry: &str, values: &Value) -> bool {
    match entry {
        "mate" => values.is_object(),
        "create" => edit_id(values).is_some(),
        _ => false,
    }
}

/// Whether the hook also reads where the gear stands (`component.list {compact: true}`): for
/// Edit Gear, to give a script that leaves out the position the gear's own.
pub fn reads_components(entry: &str, values: &Value) -> bool {
    entry == "create" && edit_id(values).is_some()
}

fn edit_id(values: &Value) -> Option<&str> {
    values.get("gear_id").and_then(Value::as_str)
}

/// The reply that says nothing: empty hints on the fields the hook writes, so a hint it gave
/// before is cleared (Mate's Teeth and Ratio, Edit's Teeth), and nothing for any other entry.
pub fn empty_reply(entry: &str, values: &Value) -> Value {
    match entry {
        "mate" => json!({"teeth": {"hint": ""}, "ratio": {"hint": ""}}),
        "create" if edit_id(values).is_some() => json!({"teeth": {"hint": ""}}),
        "create" => create_worm_patch(values).map_or_else(|| json!({}), |patch| json!({"worm_diameter": patch})),
        _ => json!({}),
    }
}

/// Create Gear for a new worm (no design read): its lead and lead angle as the hint of Pitch
/// diameter (`Lead 6.283 mm, lead angle 5.71°`), and 10 module as the field's default (the
/// turntable's 20 at module 2; SolidCraft applies a default only to a value not given). None for
/// another type, or a module or starts that cannot be read.
fn create_worm_patch(values: &Value) -> Option<Value> {
    if text(values, "type", "spur") != "worm" {
        return None;
    }
    let number = |key: &str, default: f64| values.get(key).map_or(Some(default), Value::as_f64);
    let module = number("module", 2.0).filter(|m| *m > 0.0)?;
    let starts = number("starts", 1.0).filter(|s| s.fract() == 0.0 && (f64::from(WORM_STARTS_MIN)..=f64::from(WORM_STARTS_MAX)).contains(s))? as u32;
    let default = 10.0 * module;
    let diameter = number("worm_diameter", default).filter(|d| *d > 0.0);
    let addendum = number("addendum", 1.0).unwrap_or(1.0);
    let share = number("thread_share", 0.45).unwrap_or(0.45);
    let hint = diameter.map_or_else(String::new, |d| {
        let t = thread(&worm_spec(module, starts, d, addendum, share));
        format!("Lead {} mm, lead angle {}°", crate::ratio::number(t.lead, 3), crate::ratio::number(t.lead_angle.to_degrees(), 2))
    });
    Some(json!({"hint": hint, "default": default}))
}

/// The hook's reply for `entry` with the dialog's `values`, the text of the design's
/// `storage.get` reply and, for Edit Gear, of `component.list {compact: true}`.
pub fn update_fields(entry: &str, values: &Value, storage: &str, components: Option<&str>) -> Value {
    let mut reply = empty_reply(entry, values);
    let Some(design) = Design::read(storage) else { return reply };
    match entry {
        "mate" => {
            if text(values, "relation", "meshes") == "worm_drive" {
                reply["starts"] = json!({"hint": ""});
            }
            if let Some((field, lines)) = mate_hint(&design, values) {
                reply[field]["hint"] = json!(join(&lines));
            }
            if let Some(patch) = wheel_kind_patch(&design, values) {
                reply["wheel_kind"] = patch;
            }
            worm_drive_fields(&design, values, &mut reply);
        }
        "create" => {
            let Some(id) = edit_id(values) else { return reply };
            // a worm's pair is said on its starts (it has no teeth field)
            let field = if design.gears.get(id).is_some_and(|g| g.spec.gear_type == "worm") { "starts" } else { "teeth" };
            if field == "starts" {
                reply["starts"] = json!({"hint": ""});
            }
            if let Some(lines) = edit_hint(&design, id, values) {
                reply[field]["hint"] = json!(join(&lines));
            }
            strong_wheel_time(&design, id, values, &mut reply);
            // A script that leaves out the position gets where the gear stands, not the schema's
            // 0 (SolidCraft applies a hook's default only to a key left out; commands.md, "The
            // dialog hook"), so the rebuild's placement_ignored warns only on a position asked for.
            if let Some((origin, axis)) = components.and_then(|c| design.standing(id, c)) {
                for (key, v) in ["pos_x", "pos_y", "pos_z"].iter().zip(origin) {
                    reply[*key] = json!({"default": v});
                }
                reply["axis"] = json!({"default": axis});
            }
        }
        _ => {}
    }
    reply
}

fn text<'a>(values: &'a Value, key: &str, default: &'a str) -> &'a str {
    values.get(key).and_then(Value::as_str).unwrap_or(default)
}

/// What a Teeth field holds.
enum Teeth {
    /// Left out: the default.
    Absent,
    Valid(u32),
    /// Cleared, not a whole number, or out of range: no hint.
    Invalid,
}

/// The tooth count in `values`: a whole number in range, also as a number with no fraction (30.0).
fn teeth(values: &Value) -> Teeth {
    let Some(v) = values.get("teeth") else { return Teeth::Absent };
    let whole = v.as_u64().or_else(|| v.as_f64().filter(|f| f.fract() == 0.0 && *f >= 0.0 && *f <= f64::from(u32::MAX)).map(|f| f as u64));
    match whole.filter(|z| (u64::from(TEETH_MIN)..=u64::from(TEETH_MAX)).contains(z)) {
        Some(z) => Teeth::Valid(z as u32),
        None => Teeth::Invalid,
    }
}

/// The id of the gear Mate Gear's `values` pick, when the design has it.
fn picked_id(design: &Design, values: &Value) -> Option<String> {
    values.as_object()?;
    match read_target(values, "") {
        Ok(Target::Body(body)) => Some(design.find_by_body(&body)?.to_string()),
        Ok(Target::Id(id)) if design.gears.contains_key(id.as_str()) => Some(id),
        _ => None,
    }
}

/// Mate Gear's Wheel field in a worm drive: for a picked worm of more starts than the strong wheel
/// is made for, the plain wheel as its default (what a script that leaves the field out gets, as
/// Mate itself chooses) and a hint saying why; else its hint cleared. None outside a worm drive.
fn wheel_kind_patch(design: &Design, values: &Value) -> Option<Value> {
    if text(values, "relation", "meshes") != "worm_drive" {
        return None;
    }
    let picked = picked_id(design, values).and_then(|id| design.gears.get(id.as_str()));
    let Some(worm) = picked.filter(|g| g.spec.gear_type == "worm").map(|g| g.spec.worm()) else {
        let wheel = picked.is_some_and(|g| matches!(&*g.spec.gear_type, "worm_wheel" | "helical"));
        return Some(json!({"hint": if wheel { FOR_A_PICKED_WORM } else { "" }}));
    };
    let starts = worm.worm_starts;
    if starts > STRONG_WHEEL_STARTS_MAX {
        let hint = format!("The strong wheel is made for {STRONG_WHEEL_STARTS_MAX}-start worms: this worm of {starts} starts gets the plain wheel");
        return Some(json!({"default": "plain", "hint": hint}));
    }
    if text(values, "wheel_kind", "strong") != "strong" {
        return Some(json!({"hint": ""}));
    }
    // the wheel's teeth, as Mate sizes it, and its width
    let teeth = if text(values, "size_by", "teeth") == "ratio" {
        values.get("ratio").map_or(Some(1.0), Value::as_f64).and_then(|r| teeth_for_ratio(starts, r).ok())
    } else {
        match teeth(values) {
            Teeth::Absent => Some(crate::params::WORM_WHEEL_TEETH),
            Teeth::Valid(z) => Some(z),
            Teeth::Invalid => None,
        }
    };
    let own = values.get("own_face_width").and_then(Value::as_bool).unwrap_or(false);
    let width = if own { values.get("face_width").map_or(Some(10.0), Value::as_f64) } else { Some(default_wheel_width(&worm)) };
    match (teeth, width) {
        (Some(z), Some(w)) => Some(json!({"hint": strong_wheel_hint(&worm, z, w)})),
        _ => Some(json!({"hint": ""})),
    }
}

/// Mate Gear's Worm drive: the fields that count only for one kind of pick say so on the other
/// (a picked worm's Starts and Worm length; a picked wheel's Teeth, Wheel width and its own-width
/// switch), as Mate ignores them there.
fn worm_drive_fields(design: &Design, values: &Value, reply: &mut Value) {
    if text(values, "relation", "meshes") != "worm_drive" {
        return;
    }
    let Some(picked) = picked_id(design, values).and_then(|id| design.gears.get(id.as_str())) else { return };
    match &*picked.spec.gear_type {
        "worm" => {
            for field in ["starts", "worm_length"] {
                reply[field] = json!({"hint": FOR_A_PICKED_WHEEL});
            }
        }
        "worm_wheel" | "helical" => {
            for field in ["own_face_width", "face_width"] {
                reply[field] = json!({"hint": FOR_A_PICKED_WORM});
            }
            if reply["teeth"]["hint"] == "" {
                reply["teeth"]["hint"] = json!(FOR_A_PICKED_WORM);
            }
        }
        _ => {}
    }
}

/// Whether gear `id`'s shaft (it and the gears joined to it by shaft links) is turned by another
/// gear: a mesh link's `b` is on it, or a worm link's wheel, whichever end the link stores first
/// (SolidCraft's link always has the worm drive: a picked wheel is stored as `a`).
fn driven(design: &Design, id: &str) -> bool {
    let mut node = vec![id];
    let mut i = 0;
    while i < node.len() {
        for l in design.links.iter().filter(|l| l.kind == kinds::SHAFT) {
            for (x, y) in [(&*l.a, &*l.b), (&*l.b, &*l.a)] {
                if x == node[i] && !node.contains(&y) {
                    node.push(y);
                }
            }
        }
        i += 1;
    }
    let is_worm = |g: &str| design.gears.get(g).is_some_and(|g| g.spec.gear_type == "worm");
    design.links.iter().any(|l| match &*l.kind {
        kinds::SHAFT => false,
        kinds::WORM => {
            let wheel = if is_worm(&l.a) { &*l.b } else { &*l.a };
            node.contains(&wheel)
        }
        _ => node.contains(&&*l.b),
    })
}

/// Mate Gear: the pair of the picked gear and the partner being defined, and the train they make,
/// for the field the partner is sized with; Mate's own refusal for a pair it would refuse, or no
/// lines when it is refused another way.
fn mate_hint(design: &Design, values: &Value) -> Option<(&'static str, Vec<String>)> {
    let picked_id = picked_id(design, values)?;
    let picked_spec = &design.gears.get(picked_id.as_str())?.spec;
    let relation = text(values, "relation", "meshes");
    let same_shaft = relation == "same_shaft";
    let crossed = relation == "crossed";
    let worm_drive = relation == "worm_drive";
    let by_ratio = !same_shaft && text(values, "size_by", "teeth") == "ratio";
    let field = if by_ratio { "ratio" } else { "teeth" };
    let refused = |reason: &str| Some((field, vec![capitalised(reason)]));
    // a worm and a worm wheel in another relation, in Mate's words (mate.rs, worm_relation)
    match (&*picked_spec.gear_type, relation) {
        ("worm", "same_shaft") => {
            return refused("a worm meshes only with its wheel, and in this version no other gear shares its shaft: use Worm drive")
        }
        ("worm", "meshes" | "crossed") => return refused("a worm meshes only with its wheel: use Worm drive"),
        ("worm_wheel", "meshes" | "crossed") => {
            return refused("a worm wheel meshes only with its worm: use Worm drive to give it one, or On the same shaft for a gear beside it")
        }
        _ => {}
    }
    if worm_drive {
        return worm_drive_hint(design, &picked_id, values, by_ratio, field);
    }
    let gear_type = text(values, "type", "same");
    let picked_ring = picked_spec.gear_type == "ring";
    let picked_rack = picked_spec.gear_type == "rack";
    // the pairs Mate refuses before it sizes the partner, in Mate's words (mate.rs)
    if crossed && (picked_ring || picked_rack) {
        return refused("a ring gear or a rack meshes only on a parallel axis");
    }
    if crossed && !matches!(gear_type, "same" | "helical") {
        return refused("crossed axes need two helical gears");
    }
    if !same_shaft && !crossed && picked_ring && gear_type == "ring" {
        return refused("a ring gear meshes with a pinion inside it: choose its type or same");
    }
    // a ring for a picked rack, a rack for a picked ring or rack: Mate refuses it in its own words
    if !same_shaft && ((picked_rack && matches!(gear_type, "ring" | "rack")) || (picked_ring && gear_type == "rack")) {
        return Some((field, Vec::new()));
    }
    let partner_rack = gear_type == "rack" && !picked_ring && !picked_rack;
    let kind = match () {
        _ if same_shaft => kinds::SHAFT,
        _ if crossed => kinds::CROSSED,
        _ if picked_ring || gear_type == "ring" => kinds::INTERNAL,
        _ if picked_rack || partner_rack => kinds::RACK,
        _ => kinds::GEAR,
    };
    let picked = picked_spec.wheel();
    let mut lines = Vec::new();
    let partner_teeth = if by_ratio {
        if picked_rack || partner_rack {
            return refused("a rack has no turning ratio: give its tooth count");
        }
        let Some(r) = values.get("ratio").map_or(Some(1.0), Value::as_f64) else { return Some((field, Vec::new())) };
        match teeth_for_ratio(picked.teeth, r) {
            Ok(z) => {
                lines.push(format!("Partner: {z} teeth"));
                z
            }
            Err(e) => return refused(&e.reason),
        }
    } else {
        match teeth(values) {
            Teeth::Absent => 20,
            Teeth::Valid(z) => z,
            Teeth::Invalid => return Some((field, Vec::new())),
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

/// Mate Gear's Worm drive: the wheel for a picked worm, sized by its teeth (40 when left out) or
/// by the ratio to the worm's starts; the worm of `starts` for a picked worm wheel or helical gear
/// that has none yet. The pair reads as wheel teeth : starts whichever was picked; Mate's refusal
/// of another gear, or of a wheel that has its worm.
fn worm_drive_hint(design: &Design, picked_id: &str, values: &Value, by_ratio: bool, field: &'static str) -> Option<(&'static str, Vec<String>)> {
    let refused = |reason: &str| Some((field, vec![capitalised(reason)]));
    let picked = design.gears.get(picked_id)?.spec.wheel();
    let mut lines = Vec::new();
    let partner_teeth = match &*design.gears.get(picked_id)?.spec.gear_type {
        "worm" if by_ratio => {
            let Some(r) = values.get("ratio").map_or(Some(1.0), Value::as_f64) else { return Some((field, Vec::new())) };
            match teeth_for_ratio(picked.teeth, r) {
                Ok(z) => {
                    lines.push(format!("Partner: {z} teeth"));
                    z
                }
                Err(e) => return refused(&e.reason),
            }
        }
        "worm" => match teeth(values) {
            Teeth::Absent => crate::params::WORM_WHEEL_TEETH,
            Teeth::Valid(z) => z,
            Teeth::Invalid => return Some((field, Vec::new())),
        },
        // a picked wheel has its teeth: refused by ratio, as Mate refuses it
        "worm_wheel" | "helical" if by_ratio => return refused("the wheel has its teeth: choose the worm's starts"),
        "worm_wheel" | "helical" if field == "teeth" => {
            // the worm's starts size the pair: said on Starts
            return worm_drive_hint(design, picked_id, values, by_ratio, "starts");
        }
        "worm_wheel" | "helical" => {
            let worm = design.links.iter().filter(|l| l.kind == kinds::WORM).find_map(|l| {
                if l.a == picked_id {
                    Some(&l.b)
                } else if l.b == picked_id {
                    Some(&l.a)
                } else {
                    None
                }
            });
            if let Some(worm) = worm {
                return refused(&format!("gear {picked_id} already has its worm {worm}"));
            }
            if driven(design, picked_id) {
                return refused(&crate::mate::driven_wheel(picked_id));
            }
            let starts = values.get("starts").map_or(Some(1), |v| v.as_u64().or_else(|| v.as_f64().filter(|f| f.fract() == 0.0).map(|f| f as u64)));
            match starts.filter(|s| (u64::from(WORM_STARTS_MIN)..=u64::from(WORM_STARTS_MAX)).contains(s)) {
                Some(s) => s as u32,
                None => return Some((field, Vec::new())),
            }
        }
        _ => return refused("a worm drive needs a worm, or a helical gear or worm wheel to give a worm to"),
    };
    let partner = Wheel { teeth: partner_teeth, rack: false, m_t: picked.m_t };
    let new_id = design.new_id();
    lines.push(format!("This pair: {}", pair_words(picked_id, &picked, &new_id, &partner, kinds::WORM)));
    let net = design.net(Some((&new_id, partner)), Some((picked_id, &new_id, kinds::WORM)));
    if let Some(train) = net.train_of(&new_id) {
        lines.extend(train_lines(&train));
    }
    Some((field, lines))
}

/// Edit Gear (the Create Gear form with the gear's id): with the teeth in the dialog, each pair the
/// gear meshes in (at most [`MAX_PAIR_LINES`]) and the train it is in; none for a gear without a
/// mesh, an empty list for a tooth count that cannot be read.
fn edit_hint(design: &Design, id: &str, values: &Value) -> Option<Vec<String>> {
    let mut edited = design.wheel(id)?;
    let stored = &design.gears.get(id)?.spec;
    let worm = stored.gear_type == "worm";
    // a worm's teeth are its starts
    let count = if worm { starts(values) } else { teeth(values) };
    match count {
        Teeth::Absent => {}
        Teeth::Valid(z) => edited.teeth = z,
        Teeth::Invalid => return Some(Vec::new()),
    }
    let wheel = |g: &str| if g == id { Some(edited.clone()) } else { design.wheel(g) };
    let train = design.net(Some((id, edited.clone())), None).train_of(id)?;
    let pairs = || design.links.iter().filter(|l| (l.a == id || l.b == id) && l.kind != kinds::SHAFT && wheel(&l.a).is_some() && wheel(&l.b).is_some());
    let mut lines: Vec<String> = pairs()
        .take(MAX_PAIR_LINES)
        .filter_map(|l| Some(format!("Pair {} → {}: {}", l.a, l.b, pair_words(&l.a, &wheel(&l.a)?, &l.b, &wheel(&l.b)?, &l.kind))))
        .collect();
    let more = pairs().count().saturating_sub(MAX_PAIR_LINES);
    if more > 0 {
        lines.push(format!("and {more} more"));
    }
    lines.extend(train_lines(&train));
    if worm {
        lines.extend(rethread_lines(design, id, stored, edited.teeth, values));
    }
    Some(lines)
}

/// A worm's starts in `values` (1 to 4), as [`teeth`] reads a tooth count.
fn starts(values: &Value) -> Teeth {
    let Some(v) = values.get("starts") else { return Teeth::Absent };
    let whole = v.as_u64().or_else(|| v.as_f64().filter(|f| f.fract() == 0.0 && *f >= 0.0 && *f <= 8.0).map(|f| f as u64));
    match whole.filter(|z| (u64::from(WORM_STARTS_MIN)..=u64::from(WORM_STARTS_MAX)).contains(z)) {
        Some(z) => Teeth::Valid(z as u32),
        None => Teeth::Invalid,
    }
}

/// Edit Gear of worm `id` (`stored`) with `starts` and the pitch diameter in `values`: a new
/// thread rebuilds each wheel it drives (Edit's follow): a strong wheel is calculated again (its
/// time said), or, for a worm of more starts than it is made for, rebuilt plain.
fn rethread_lines(design: &Design, id: &str, stored: &Spec, starts: u32, values: &Value) -> Vec<String> {
    let diameter = values.get("worm_diameter").map_or(Some(stored.worm_diameter), Value::as_f64);
    let Some(diameter) = diameter.filter(|d| *d > 0.0) else { return Vec::new() };
    if starts == stored.teeth() && diameter == stored.worm_diameter {
        return Vec::new();
    }
    let new = worm_spec(stored.module, starts, diameter, stored.addendum, stored.thread_share);
    design
        .links
        .iter()
        .filter(|l| l.kind == kinds::WORM && (l.a == id || l.b == id))
        .filter_map(|l| {
            let w = if l.a == id { &*l.b } else { &*l.a };
            let wheel = &design.gears.get(w)?.spec;
            let probe = GearSpec { gear_type: GearType::WormWheel, teeth: wheel.teeth(), face_width: wheel.face_width, ..new.clone() };
            match (&*wheel.gear_type, &*wheel.wheel_kind) {
                ("worm_wheel", "strong") if starts > STRONG_WHEEL_STARTS_MAX => Some(format!(
                    "Wheel {w} is rebuilt as the plain wheel: the strong wheel is made for {STRONG_WHEEL_STARTS_MAX}-start worms; about {} s",
                    strong_wheel_edit_seconds(&probe, false)
                )),
                ("worm_wheel", "strong") => {
                    Some(format!("Wheel {w} is calculated again for the new thread and moved: about {} s", strong_wheel_edit_seconds(&probe, true)))
                }
                ("worm_wheel", _) => {
                    let kind = |starts: u32| GearSpec { worm_starts: starts, wheel_kind: WheelKind::Plain, ..GearSpec::default() };
                    let plain = crate::entries::stays_plain(w, &kind(stored.teeth()), &kind(starts));
                    Some(plain.map_or_else(|| format!("Wheel {w} is rebuilt for the new thread"), |p| capitalised(&p)))
                }
                _ => None,
            }
        })
        .collect()
}

/// Edit Gear of a worm pair: how long an edit takes that moves a strong wheel without a new thread
/// (that one [`rethread_lines`] says): a worm's new length moves its strong wheel along it (on
/// Length, `strong_wheel_edit_seconds`); a strong wheel's new teeth or width calculate it again
/// where it moves to (on Teeth or Face width; built after the move, `strong_wheel_seconds`).
fn strong_wheel_time(design: &Design, id: &str, values: &Value, reply: &mut Value) {
    let Some(stored) = design.gears.get(id).map(|g| &g.spec) else { return };
    let partners = || {
        design.links.iter().filter(|l| l.kind == kinds::WORM && (l.a == id || l.b == id)).map(move |l| if l.a == id { &*l.b } else { &*l.a })
    };
    let number = |key: &str| values.get(key).and_then(Value::as_f64);
    match &*stored.gear_type {
        "worm" if number("worm_length").is_some_and(|l| l != stored.face_width) => {
            let lines: Vec<String> = partners()
                .filter_map(|w| design.gears.get(w).filter(|g| g.spec.gear_type == "worm_wheel" && g.spec.wheel_kind == "strong").map(|g| (w, g)))
                .map(|(w, g)| {
                    let wheel = GearSpec { gear_type: GearType::WormWheel, teeth: g.spec.teeth(), face_width: g.spec.face_width, ..GearSpec::default() };
                    format!("Wheel {w} moves along the worm: about {} s", strong_wheel_edit_seconds(&wheel, false))
                })
                .collect();
            if !lines.is_empty() {
                reply["worm_length"] = json!({"hint": join(&lines)});
            }
        }
        "worm_wheel" if stored.wheel_kind == "strong" && partners().next().is_some() => {
            let teeth = match teeth(values) {
                Teeth::Valid(z) => z,
                _ => stored.teeth(),
            };
            let width = number("face_width").unwrap_or(stored.face_width);
            let field = if teeth != stored.teeth() { "teeth" } else if width != stored.face_width { "face_width" } else { return };
            let wheel = GearSpec { gear_type: GearType::WormWheel, teeth, face_width: width, ..GearSpec::default() };
            let line = format!("The strong wheel is calculated again where it moves to: about {} s", strong_wheel_seconds(&wheel));
            let hint = match reply[field]["hint"].as_str().filter(|h| !h.is_empty()) {
                Some(h) => crate::ratio::join(&[h.to_string(), line]),
                None => line,
            };
            reply[field] = json!({"hint": hint});
        }
        _ => {}
    }
}

fn capitalised(s: &str) -> String {
    let mut chars = s.chars();
    chars.next().map(|c| c.to_uppercase().collect::<String>() + chars.as_str()).unwrap_or_default()
}

/// The shapes of [`sample_store`]: a chain (each gear meshing with the one before) or a star (every
/// gear meshing with g1).
#[cfg(any(test, feature = "hook-echo"))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Chain,
    Star,
}

/// A design's gears data of `n` gears in one train (g1 z20, the others z20 and z38 in turn), every
/// record as Create Gear saves it: the hook's worst cases at a size, for `just hook-check` and the
/// tests. `small`: the smallest records (a spur without a bore), the most gears in a given number
/// of bytes; else a round bore.
#[cfg(any(test, feature = "hook-echo"))]
pub fn sample_store(n: u32, shape: Shape, small: bool) -> crate::store::Store {
    use crate::store::{GearRecord, Link, Store};
    let mut store = Store::default();
    for i in 1..=n {
        let id = format!("g{i}");
        let teeth = if i % 2 == 1 { 20 } else { 38 };
        let bore = if small { json!({"bore_type": "none"}) } else { json!({"bore_type": "round", "bore_diameter": 5}) };
        let mut params = json!({"teeth": teeth, "pos_x": 60.0 * f64::from(i)});
        params.as_object_mut().into_iter().for_each(|m| m.extend(bore.as_object().cloned().unwrap_or_default()));
        let p = crate::params::read_create(&params).expect("a valid sample gear");
        let name = format!("Spur m2 z{teeth} ({id})");
        let (features, sketches) = if small {
            (vec![format!("{id} Teeth")], vec![format!("{id} Profile")])
        } else {
            (vec![format!("{id} Teeth"), format!("{id} Bore")], vec![format!("{id} Profile"), format!("{id} Bore")])
        };
        store.gears.insert(
            id.clone(),
            GearRecord {
                spec: p.spec,
                placement: p.placement,
                component: name.clone(),
                occurrence: format!("{name}:1"),
                body: format!("{id} Gear"),
                joint: format!("{id} Axis"),
                features,
                sketches,
                // found by its name, as the check places a copy of each
                occurrence_id: None,
                lock: None,
            },
        );
        if i > 1 {
            let a = match shape {
                Shape::Chain => format!("g{}", i - 1),
                Shape::Star => "g1".to_string(),
            };
            store.links.push(Link { a, b: id, kind: kinds::GEAR.into() });
        }
    }
    store.next_id = n + 1;
    store
}

/// The bytes of a `storage.get` reply holding `store`, as SolidCraft words it (the keys around the
/// document included).
#[cfg(any(test, feature = "hook-echo"))]
pub fn reply_bytes(store: &crate::store::Store) -> usize {
    use crate::host::{Host, HostError};
    /// Keeps what `storage.set` is given.
    struct Keep(Value);
    impl Host for Keep {
        fn run(&mut self, _: &str, params: Value) -> Result<Value, HostError> {
            self.0 = params["document"].clone();
            Ok(json!({}))
        }
        fn open_form(&mut self, _: &str, _: Value) -> Result<(), HostError> {
            Ok(())
        }
    }
    let mut keep = Keep(Value::Null);
    if store.save(&mut keep).is_err() {
        return usize::MAX;
    }
    json!({"blobs": [], "document": keep.0, "format": 1, "name": "Gears", "plugin": "gears", "plugin_format": 1,
           "plugin_version": "0.3.0", "read_only": false})
    .to_string()
    .len()
}

/// The most gears of a sample whose `storage.get` reply the hook reads (at most [`STORAGE_MAX`]).
#[cfg(any(test, feature = "hook-echo"))]
pub fn largest_sample(shape: Shape, small: bool) -> u32 {
    (1..1000).take_while(|&n| reply_bytes(&sample_store(n, shape, small)) <= STORAGE_MAX).last().unwrap_or(0)
}

/// `just hook-check`: `probe_seed: "chain"` or `"star"` (with `probe_small`) saves the largest
/// such sample the hook reads, plus `probe_extra` gears (default 0), or `probe_n` gears, as the design's gears data
/// and replies with its gears' components and placements; any other run with a `probe` key
/// replies with it (what the hook put there) instead of building.
#[cfg(feature = "hook-echo")]
pub fn echo(host: &mut dyn crate::host::Host, params: &Value) -> Option<Value> {
    if let Some(shape) = params.get("probe_seed").and_then(Value::as_str) {
        let shape = if shape == "star" { Shape::Star } else { Shape::Chain };
        let small = params.get("probe_small").and_then(Value::as_bool).unwrap_or(false);
        let n = match params.get("probe_n").and_then(Value::as_u64) {
            Some(n) => n as u32,
            None => largest_sample(shape, small) + params.get("probe_extra").and_then(Value::as_u64).unwrap_or(0) as u32,
        };
        let store = sample_store(n, shape, small);
        let result = store.save(host).map_err(|e| e.message);
        let components: Vec<Value> = store.gears.values().map(|r| json!({"name": r.component, "x": r.placement.origin[0]})).collect();
        return Some(json!({"seeded": n, "bytes": reply_bytes(&store), "error": result.err(), "components": components}));
    }
    params.get("probe").map(|p| json!({"probe": p}))
}

/// `just hook-check`: the hook's hint also as the default of the field `probe` (declared only in
/// the check's copy of the manifest), so a script's run of the entry receives it: `<field>:
/// <hint>`, `none` with no hint, and ` | at x, y, z, axis` when it gives Edit's position.
#[cfg(feature = "hook-echo")]
pub fn with_probe(mut reply: Value) -> Value {
    let said = ["teeth", "ratio"].iter().find_map(|f| reply[*f]["hint"].as_str().filter(|h| !h.is_empty()).map(|h| format!("{f}: {h}")));
    let mut probe = said.unwrap_or_else(|| "none".into());
    if let Some(axis) = reply["axis"]["default"].as_str() {
        let at: Vec<String> = ["pos_x", "pos_y", "pos_z"].iter().map(|k| reply[*k]["default"].to_string()).collect();
        probe += &format!(" | at {}, {axis}", at.join(", "));
    }
    reply["probe"] = json!({"default": probe});
    reply
}

/// The values a hook reply may name: used by the tests to hold every reply to SolidCraft's rules.
/// Holds a hook reply to SolidCraft's rules and to what the hook may say: hints on Teeth and
/// Ratio (one printable line within the limit), position defaults for Edit.
#[cfg(test)]
fn check_reply(reply: &Value) {
    let map: &serde_json::Map<String, Value> = reply.as_object().unwrap();
    for (field, patch) in map {
        let patch = patch.as_object().unwrap();
        // Wheel's patch may give a default beside its hint, Pitch diameter's always does
        match field.as_str() {
            "wheel_kind" => assert!(patch.contains_key("hint") && (patch.len() == 1 || (patch.len() == 2 && patch.contains_key("default"))), "{patch:?}"),
            "worm_diameter" => assert!(patch.len() == 2 && patch.contains_key("hint") && patch.contains_key("default"), "{patch:?}"),
            _ => assert_eq!(patch.len(), 1, "{field}: {patch:?}"),
        }
        match field.as_str() {
            "teeth" | "ratio" | "starts" | "worm_length" | "own_face_width" | "face_width" => {
                let hint = patch["hint"].as_str().unwrap();
                assert!(hint.len() <= crate::ratio::HINT_MAX);
                assert!(!hint.chars().any(char::is_control), "{hint}");
            }
            "wheel_kind" => {
                let hint = patch["hint"].as_str().unwrap();
                assert!(hint.len() <= crate::ratio::HINT_MAX && !hint.chars().any(char::is_control), "{hint}");
                assert!(patch.get("default").is_none_or(|d| d == "plain"), "{patch:?}");
            }
            "worm_diameter" => {
                let hint = patch["hint"].as_str().unwrap();
                assert!(hint.len() <= crate::ratio::HINT_MAX && !hint.chars().any(char::is_control), "{hint}");
                assert!(patch["default"].as_f64().is_some_and(|d| d > 0.0), "{patch:?}");
            }
            "pos_x" | "pos_y" | "pos_z" => assert!(patch["default"].is_f64(), "{field}: {patch:?}"),
            "axis" => assert!(["X", "Y", "Z"].contains(&patch["default"].as_str().unwrap())),
            _ => panic!("{field}"),
        }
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

    fn mate(values: Value, s: &str) -> Value {
        let reply = update_fields("mate", &values, s, None);
        check_reply(&reply);
        reply
    }

    fn edit(values: Value, s: &str) -> Value {
        let reply = update_fields("create", &values, s, None);
        check_reply(&reply);
        reply
    }

    fn hint(reply: &Value, field: &str) -> String {
        check_reply(reply);
        reply[field]["hint"].as_str().unwrap_or_else(|| panic!("no hint on {field}: {reply}")).to_string()
    }

    /// Mate's reply with `hint` on `field` and the other field's cleared.
    fn mate_says(field: &str, hint: &str) -> Value {
        let mut reply = json!({"teeth": {"hint": ""}, "ratio": {"hint": ""}});
        reply[field]["hint"] = json!(hint);
        reply
    }

    #[test]
    fn edit_of_the_owners_train() {
        let s = owner();
        assert_eq!(
            hint(&edit(json!({"gear_id": "g3", "teeth": 38}), &s), "teeth"),
            "Pair g2 → g3: 38 : 20 = 1.9 : 1 · Whole train g1 → g3: 1.9 : 1, g3 turns the same way as g1 · g1 turns 1.9 times for each turn of g3"
        );
        // the new teeth in the dialog, also as a number with no fraction
        for teeth in [json!(30), json!(30.0)] {
            let h = hint(&edit(json!({"gear_id": "g3", "teeth": teeth}), &s), "teeth");
            assert!(h.starts_with("Pair g2 → g3: 30 : 20 = 1.5 : 1 · Whole train g1 → g3: 1.5 : 1"), "{h}");
        }
        // the middle gear is an idler: both its pairs, the train unchanged
        assert_eq!(
            hint(&edit(json!({"gear_id": "g2", "teeth": 40}), &s), "teeth"),
            "Pair g1 → g2: 40 : 20 = 2 : 1 · Pair g2 → g3: 38 : 40 = 1 : 1.053 · Whole train g1 → g3: 1.9 : 1, g3 turns the same way as g1 · g1 turns 1.9 times for each turn of g3"
        );
        // a cleared field, or one that is not a whole tooth count: the hint cleared
        for teeth in [Value::Null, json!(30.5), json!(2), json!("30")] {
            assert_eq!(edit(json!({"gear_id": "g3", "teeth": teeth}), &s), json!({"teeth": {"hint": ""}}), "{teeth}");
        }
    }

    #[test]
    fn a_hub_with_many_partners_keeps_its_train_lines() {
        // g1 z20 meshing with 9 partners of 38 teeth
        let mut gears = vec![("g1".to_string(), json!({"teeth": 20}))];
        let mut links = Vec::new();
        for i in 2..=10 {
            gears.push((format!("g{i}"), json!({"teeth": 38, "pos_x": 60 * i})));
        }
        for i in 2..=10 {
            links.push(("g1".to_string(), format!("g{i}")));
        }
        let gears: Vec<(&str, Value)> = gears.iter().map(|(id, v)| (id.as_str(), v.clone())).collect();
        let links: Vec<(&str, &str, &str)> = links.iter().map(|(a, b)| (a.as_str(), b.as_str(), "gear")).collect();
        let h = hint(&edit(json!({"gear_id": "g1", "teeth": 20}), &storage(&gears, &links)), "teeth");
        assert!(
            h.starts_with("Pair g1 → g2: 38 : 20 = 1.9 : 1 · Pair g1 → g3: 38 : 20 = 1.9 : 1 · Pair g1 → g4: 38 : 20 = 1.9 : 1 · and 6 more · Whole train g1 → g2: 1.9 : 1"),
            "{h}"
        );
        assert!(h.ends_with("Whole train g1 → g7: 1.9 : 1, g7 turns the opposite way to g1 · and 3 more"), "{h}");
    }

    #[test]
    fn only_mate_and_edit_read_the_design() {
        assert!(reads_design("mate", &json!({})));
        assert!(reads_design("create", &json!({"gear_id": "g1"})));
        assert!(!reads_design("create", &json!({"teeth": 30})));
        assert!(!reads_design("list", &json!({})));
        assert!(!reads_design("mate", &Value::Null));
        assert!(reads_components("create", &json!({"gear_id": "g1"})));
        assert!(!reads_components("mate", &json!({"gear_id": "g1"})));
        assert_eq!(empty_reply("mate", &json!({})), mate_says("teeth", ""));
        assert_eq!(empty_reply("create", &json!({"gear_id": "g1"})), json!({"teeth": {"hint": ""}}));
        assert_eq!(empty_reply("create", &json!({})), json!({}));
        assert_eq!(empty_reply("list", &json!({})), json!({}));
    }

    #[test]
    fn create_without_links_says_nothing() {
        let s = storage(&[("g1", json!({"teeth": 20}))], &[]);
        assert_eq!(update_fields("create", &json!({"teeth": 30}), &s, None), json!({}));
        assert_eq!(edit(json!({"gear_id": "g1", "teeth": 30}), &s), json!({"teeth": {"hint": ""}}));
        assert_eq!(update_fields("create", &json!({"teeth": 30}), r#"{"document": null}"#, None), json!({}));
        assert_eq!(update_fields("list", &json!({}), &owner(), None), json!({}));
    }

    #[test]
    fn edit_gives_where_the_gear_stands_as_the_position_default() {
        // g3 saved at x 98 on axis Y, its placement turned 90 deg about z and moved 5 along x
        let s = storage(&[("g1", json!({"teeth": 20})), ("g3", json!({"teeth": 38, "pos_x": 98, "axis": "Y"}))], &[("g1", "g3", "gear")]);
        let turned = json!([[0.0, 1.0, 0.0, 0.0], [-1.0, 0.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [5.0, 0.0, 0.0, 1.0]]);
        let list = json!({"components": [
            {"name": "C g1", "occurrences": [{"id": 2, "name": "C g1:1"}]},
            {"name": "C g3", "occurrences": [{"id": 9, "name": "C g3:1", "transform": turned}]}
        ]})
        .to_string();
        let reply = update_fields("create", &json!({"gear_id": "g3", "teeth": 38}), &s, Some(&list));
        check_reply(&reply);
        // (98, 0, 0) turned to (0, 98, 0), then moved to (5, 98, 0): as Edit's form shows it
        assert_eq!((&reply["pos_x"], &reply["pos_y"], &reply["pos_z"], &reply["axis"]),
                   (&json!({"default": 5.0}), &json!({"default": 98.0}), &json!({"default": 0.0}), &json!({"default": "Y"})));
        let record = record("g3", json!({"teeth": 38, "pos_x": 98, "axis": "Y"}));
        let frame = crate::frame::Frame::new([98.0, 0.0, 0.0], Axis::Y).transformed(&serde_json::from_value(turned.clone()).unwrap());
        let shown = crate::entries::shown_placement(&record, Some(&frame));
        assert_eq!(shown.origin, [5.0, 98.0, 0.0]);
        // an identity placement leaves out its transform: the saved position
        let list = json!({"components": [{"name": "C g3", "occurrences": [{"id": 9, "name": "C g3:1"}]}]}).to_string();
        let reply = update_fields("create", &json!({"gear_id": "g3"}), &s, Some(&list));
        assert_eq!(reply["pos_x"], json!({"default": 98.0}));
        // its placement not found, or found twice: no position default
        for list in [json!({"components": []}), json!({"components": [
            {"name": "C g3", "occurrences": [{"name": "C g3:1"}]}, {"name": "C g3", "occurrences": [{"name": "C g3:1"}]}]})]
        {
            let reply = update_fields("create", &json!({"gear_id": "g3"}), &s, Some(&list.to_string()));
            assert!(reply.get("pos_x").is_none(), "{reply}");
        }
        // among many components of any kind, also printed with spaces: only g3's placement is read
        let mut components: Vec<Value> = (0..2000).map(|i| json!({"name": format!("Part {i}"), "occurrences": [{"id": 100 + i, "name": format!("Part {i}:1"),
            "transform": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [7.0, 0.0, 0.0, 1.0]]}]})).collect();
        components.insert(1000, json!({"name": "C g3", "occurrences": [{"grounded": false, "id": 9, "name": "C g3:1", "parent": 0, "transform": turned}]}));
        let list = json!({"components": components});
        for text in [list.to_string(), serde_json::to_string_pretty(&list).unwrap()] {
            assert!(text.len() > 200_000);
            let reply = update_fields("create", &json!({"gear_id": "g3"}), &s, Some(&text));
            assert_eq!((&reply["pos_x"], &reply["pos_y"]), (&json!({"default": 5.0}), &json!({"default": 98.0})));
        }
        // the name only as a component's, or as another key's value: not a placement
        let list = json!({"components": [{"name": "C g3:1", "occurrences": []}, {"name": "x", "note": "C g3:1", "occurrences": []}]}).to_string();
        assert!(update_fields("create", &json!({"gear_id": "g3"}), &s, Some(&list)).get("pos_x").is_none());
        // a gear with no mesh still gets its position
        let s = storage(&[("g1", json!({"teeth": 20, "pos_z": -4}))], &[]);
        let list = json!({"components": [{"name": "C g1", "occurrences": [{"name": "C g1:1"}]}]}).to_string();
        let reply = update_fields("create", &json!({"gear_id": "g1"}), &s, Some(&list));
        assert_eq!((&reply["teeth"], &reply["pos_z"]), (&json!({"hint": ""}), &json!({"default": -4.0})));
    }

    #[test]
    fn mate_on_the_owners_train() {
        let s = owner();
        let pick = json!([{"type": "body", "name": "g3 Gear"}]);
        assert_eq!(
            mate(json!({"gear": pick, "teeth": 19}), &s),
            mate_says(
                "teeth",
                "This pair: 19 : 38 = 1 : 2 · Whole train g1 → g4: 1 : 1.053, g4 turns the opposite way to g1 · g4 turns 1.053 times for each turn of g1"
            )
        );
        // the owner's own pair, as mate made it
        let s2 = storage(&[("g1", json!({"teeth": 20})), ("g2", json!({"teeth": 20, "pos_x": 40}))], &[("g1", "g2", "gear")]);
        assert_eq!(
            hint(&mate(json!({"gear_id": "g2", "teeth": 38}), &s2), "teeth"),
            "This pair: 38 : 20 = 1.9 : 1 · Whole train g1 → g3: 1.9 : 1, g3 turns the same way as g1 · g1 turns 1.9 times for each turn of g3"
        );
    }

    #[test]
    fn mate_by_ratio_rounds_to_whole_teeth() {
        let s = storage(&[("g1", json!({"teeth": 20}))], &[]);
        let reply = mate(json!({"gear_id": "g1", "size_by": "ratio", "ratio": 1.9}), &s);
        assert_eq!(
            reply,
            mate_says(
                "ratio",
                "Partner: 38 teeth · This pair: 38 : 20 = 1.9 : 1 · Whole train g1 → g2: 1.9 : 1, g2 turns the opposite way to g1 · g1 turns 1.9 times for each turn of g2"
            )
        );
        // near a whole number: rounded, the real ratio shown
        let reply = mate(json!({"gear_id": "g1", "size_by": "ratio", "ratio": 1.9004}), &s);
        assert!(hint(&reply, "ratio").starts_with("Partner: 38 teeth · This pair: 38 : 20 = 1.9 : 1"), "{reply}");
        // not whole: Mate's refusal, with the nearest ratios
        let h = hint(&mate(json!({"gear_id": "g1", "size_by": "ratio", "ratio": 1.93}), &s), "ratio");
        assert!(h.starts_with("A ratio of 1.93 gives 38.6 teeth"), "{h}");
        assert!(h.contains("1.9 (38 teeth)") && h.contains("1.95 (39 teeth)"), "{h}");
    }

    #[test]
    fn mate_rings_racks_shafts_and_crossed() {
        let s = storage(&[("g1", json!({"teeth": 20}))], &[]);
        let one = |extra: Value| {
            let mut v = json!({"gear_id": "g1"});
            v.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            hint(&mate(v.clone(), &s), if v["size_by"] == "ratio" && v["relation"] != "same_shaft" { "ratio" } else { "teeth" })
        };
        assert!(one(json!({"type": "ring", "teeth": 60})).contains("Whole train g1 → g2: 3 : 1, g2 turns the same way as g1"));
        assert_eq!(
            one(json!({"type": "rack", "teeth": 30})),
            "This pair: g2 moves 125.66 mm for each turn of g1 · Whole train g1 → g2: g2 moves 125.66 mm for each turn of g1"
        );
        assert_eq!(one(json!({"type": "rack", "size_by": "ratio", "ratio": 2})), "A rack has no turning ratio: give its tooth count");
        assert_eq!(one(json!({"relation": "same_shaft", "teeth": 30})), "This pair: g2 turns with g1 on one shaft");
        assert_eq!(one(json!({"relation": "crossed", "teeth": 30})), "This pair: 30 : 20 = 1.5 : 1 · Whole train g1 → g2: 1.5 : 1 · g1 turns 1.5 times for each turn of g2");
        // a tooth count out of range, cleared, or with a fraction clears the hint
        for teeth in [json!(2), Value::Null, json!(30.5)] {
            assert_eq!(one(json!({"teeth": teeth})), "");
        }
        assert!(one(json!({"teeth": 30.0})).starts_with("This pair: 30 : 20"));
    }

    #[test]
    fn edit_of_a_train_whose_last_gear_carries_a_stacked_gear() {
        // g1 z20 drives g2 z40; g3 z15 stacked on g2's shaft with nothing mated on it
        let s = storage(
            &[("g1", json!({"teeth": 20})), ("g2", json!({"teeth": 40, "pos_x": 60})), ("g3", json!({"teeth": 15, "pos_x": 60, "pos_z": 10}))],
            &[("g1", "g2", "gear"), ("g2", "g3", "shaft")],
        );
        for id in ["g1", "g2"] {
            let h = hint(&edit(json!({"gear_id": id}), &s), "teeth");
            assert!(h.contains("Whole train g1 → g2: 2 : 1, g2 turns the opposite way to g1 · g1 turns 2 times for each turn of g2"), "{id}: {h}");
        }
    }

    /// A worm is saved with its starts and no teeth: the hook counts its starts as its teeth
    /// (not the 20 a record without teeth means otherwise), so a worm drive reads 40 : 1 whichever
    /// of the two was picked, and the wheel's teeth default to 40 there.
    #[test]
    fn mate_worm_drive_reads_wheel_teeth_to_starts() {
        let s = storage(&[("g1", json!({"type": "worm"}))], &[]);
        let worm = |extra: Value| {
            let mut v = json!({"gear_id": "g1", "relation": "worm_drive"});
            v.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            mate(v, &s)
        };
        let reply = worm(json!({}));
        assert_eq!(
            hint(&reply, "teeth"),
            "This pair: 40 : 1, the worm turns 40 times for each turn of the wheel · Whole train g1 → g2: 40 : 1 · g1 turns 40 times for each turn of g2"
        );
        // a one-start worm keeps the strong wheel: its time on Run (the default width, 12 mm, 3 planes)
        assert_eq!(reply["wheel_kind"], json!({"hint": "Run calculates the strong wheel, about 50 s for 40 teeth; the preview shows the plain one"}));
        assert_eq!(worm(json!({"wheel_kind": "plain"}))["wheel_kind"], json!({"hint": ""}));
        assert!(hint(&worm(json!({"teeth": 30})), "teeth").starts_with("This pair: 30 : 1, the worm turns 30 times"));
        assert_eq!(
            hint(&worm(json!({"size_by": "ratio", "ratio": 50})), "ratio"),
            "Partner: 50 teeth · This pair: 50 : 1, the worm turns 50 times for each turn of the wheel · Whole train g1 → g2: 50 : 1 · g1 turns 50 times for each turn of g2"
        );
        // a worm in another relation: Mate's refusal
        assert_eq!(hint(&worm(json!({"relation": "meshes"})), "teeth"), "A worm meshes only with its wheel: use Worm drive");
        assert!(worm(json!({"relation": "meshes"})).get("wheel_kind").is_none());
        // a two-start worm: the plain wheel by default, and why
        let s2 = storage(&[("g1", json!({"type": "worm", "starts": 2}))], &[]);
        let reply = mate(json!({"gear_id": "g1", "relation": "worm_drive"}), &s2);
        assert!(hint(&reply, "teeth").starts_with("This pair: 40 : 2 = 20 : 1"), "{reply}");
        assert_eq!(reply["wheel_kind"]["default"], "plain");
        assert_eq!(reply["wheel_kind"]["hint"], "The strong wheel is made for 1-start worms: this worm of 2 starts gets the plain wheel");
        // a picked wheel's worm, by its starts; a wheel with its worm, and a spur, refused
        let s3 = storage(
            &[("g1", json!({"type": "worm"})), ("g2", json!({"type": "worm_wheel", "teeth": 40, "pos_x": 50})), ("g3", json!({"type": "helical", "teeth": 40, "pos_x": 200})), ("g4", json!({"pos_x": 300}))],
            &[("g1", "g2", "worm")],
        );
        let say = |values: Value| hint(&mate(values, &s3), "teeth");
        // a picked wheel's worm is sized by its starts: the pair is said there
        let on_starts = |values: Value| hint(&mate(values, &s3), "starts");
        assert_eq!(
            on_starts(json!({"gear_id": "g3", "relation": "worm_drive"})),
            "This pair: 40 : 1, the worm turns 40 times for each turn of the wheel · Whole train g5 → g3: 40 : 1 · g5 turns 40 times for each turn of g3"
        );
        assert!(on_starts(json!({"gear_id": "g3", "relation": "worm_drive", "starts": 2})).starts_with("This pair: 40 : 2 = 20 : 1, the worm turns 20 times"));
        assert_eq!(on_starts(json!({"gear_id": "g2", "relation": "worm_drive"})), "Gear g2 already has its worm g1");
        // what counts only for a picked worm says so for a picked wheel, and the other way round
        let reply = mate(json!({"gear_id": "g3", "relation": "worm_drive"}), &s3);
        for field in ["teeth", "wheel_kind", "own_face_width", "face_width"] {
            assert_eq!(reply[field]["hint"], FOR_A_PICKED_WORM, "{field}: {reply}");
        }
        let reply = mate(json!({"gear_id": "g1", "relation": "worm_drive"}), &s3);
        for field in ["starts", "worm_length"] {
            assert_eq!(reply[field]["hint"], FOR_A_PICKED_WHEEL, "{field}: {reply}");
        }
        // a picked wheel has its teeth: by ratio, Mate's refusal
        let reply = mate(json!({"gear_id": "g3", "relation": "worm_drive", "size_by": "ratio", "ratio": 40}), &s3);
        assert_eq!(reply["ratio"]["hint"], "The wheel has its teeth: choose the worm's starts");
        // a gear another gear drives gets no worm: Mate's refusal on Starts
        let s4 = storage(&[("g1", json!({"type": "helical", "teeth": 40})), ("g2", json!({"type": "helical", "teeth": 40, "pos_x": 80}))], &[("g1", "g2", "gear")]);
        assert_eq!(hint(&mate(json!({"gear_id": "g2", "relation": "worm_drive"}), &s4), "starts"), format!("{}", capitalised(&crate::mate::driven_wheel("g2"))));
        assert!(hint(&mate(json!({"gear_id": "g1", "relation": "worm_drive"}), &s4), "starts").starts_with("This pair: 40 : 1"));
        assert_eq!(say(json!({"gear_id": "g4", "relation": "worm_drive"})), "A worm drive needs a worm, or a helical gear or worm wheel to give a worm to");
        assert_eq!(say(json!({"gear_id": "g2", "relation": "meshes"})), "A worm wheel meshes only with its worm: use Worm drive to give it one, or On the same shaft for a gear beside it");
        // Edit of the wheel: its pair and train with the worm's starts
        let h = hint(&edit(json!({"gear_id": "g2", "teeth": 40}), &s3), "teeth");
        assert_eq!(h, "Pair g1 → g2: 40 : 1, the worm turns 40 times for each turn of the wheel · Whole train g1 → g2: 40 : 1 · g1 turns 40 times for each turn of g2");
    }

    /// The turntable worm in Mate's Worm drive sized by teeth 40: the pair line on Teeth, and the
    /// strong wheel's time on Wheel.
    #[test]
    fn worm_drive_hint() {
        let s = storage(&[("g1", json!({"type": "worm"}))], &[]);
        let reply = mate(json!({"gear_id": "g1", "relation": "worm_drive", "size_by": "teeth", "teeth": 40}), &s);
        assert_eq!(
            hint(&reply, "teeth"),
            "This pair: 40 : 1, the worm turns 40 times for each turn of the wheel · Whole train g1 → g2: 40 : 1 · g1 turns 40 times for each turn of g2"
        );
        assert_eq!(reply["starts"], json!({"hint": FOR_A_PICKED_WHEEL}));
        assert!(hint(&reply, "wheel_kind").starts_with("Run calculates the strong wheel, about "), "{reply}");
        // a wider wheel of its own: 5 planes, longer
        let wide = mate(json!({"gear_id": "g1", "relation": "worm_drive", "teeth": 40, "own_face_width": true, "face_width": 15}), &s);
        assert_eq!(hint(&wide, "wheel_kind"), "Run calculates the strong wheel, about 90 s for 40 teeth; the preview shows the plain one");
    }

    /// Create Gear for a new worm: the lead and lead angle on Pitch diameter, and 10 module as its
    /// default; no design is read.
    #[test]
    fn create_worm_lead_hint() {
        assert!(!reads_design("create", &json!({"type": "worm"})));
        let reply = empty_reply("create", &json!({"type": "worm", "module": 2, "starts": 1, "worm_diameter": 20}));
        assert_eq!(reply, json!({"worm_diameter": {"hint": "Lead 6.283 mm, lead angle 5.71°", "default": 20.0}}));
        let reply = empty_reply("create", &json!({"type": "worm", "module": 1.5}));
        assert_eq!(reply["worm_diameter"]["default"], 15.0);
        assert_eq!(reply["worm_diameter"]["hint"], "Lead 4.712 mm, lead angle 5.71°");
        assert_eq!(empty_reply("create", &json!({"type": "spur"})), json!({}));
        assert_eq!(update_fields("create", &json!({"type": "worm"}), "{}", None)["worm_diameter"]["default"], 20.0);
    }

    /// Edit Gear of a worm: its pair on Starts with the starts in the dialog, and what a new thread
    /// does to its strong wheel.
    #[test]
    fn edit_of_a_worm_says_its_pair_on_starts() {
        let s = storage(&[("g1", json!({"type": "worm"})), ("g2", json!({"type": "worm_wheel", "teeth": 40, "face_width": 12, "pos_x": 50}))], &[("g1", "g2", "worm")]);
        let reply = edit(json!({"gear_id": "g1"}), &s);
        assert_eq!(hint(&reply, "starts"), "Pair g1 → g2: 40 : 1, the worm turns 40 times for each turn of the wheel · Whole train g1 → g2: 40 : 1 · g1 turns 40 times for each turn of g2");
        assert_eq!(reply["teeth"], json!({"hint": ""}));
        let h = hint(&edit(json!({"gear_id": "g1", "worm_diameter": 24}), &s), "starts");
        assert!(h.ends_with("Wheel g2 is calculated again for the new thread and moved: about 105 s"), "{h}");
        let h = hint(&edit(json!({"gear_id": "g1", "starts": 2}), &s), "starts");
        assert!(h.starts_with("Pair g1 → g2: 40 : 2 = 20 : 1") && h.ends_with("Wheel g2 is rebuilt as the plain wheel: the strong wheel is made for 1-start worms; about 55 s"), "{h}");
        // a longer worm moves its strong wheel along it
        assert_eq!(hint(&edit(json!({"gear_id": "g1", "worm_length": 50}), &s), "worm_length"), "Wheel g2 moves along the worm: about 55 s");
        // the wheel's own teeth or width: calculated again and moved
        assert!(hint(&edit(json!({"gear_id": "g2", "teeth": 44}), &s), "teeth").ends_with("The strong wheel is calculated again where it moves to: about 55 s"));
        assert_eq!(hint(&edit(json!({"gear_id": "g2", "face_width": 10}), &s), "face_width"), "The strong wheel is calculated again where it moves to: about 50 s");
        // back to 1 start under a plain wheel: it stays plain, and how to have it calculated
        let p = storage(&[("g1", json!({"type": "worm", "starts": 2})), ("g2", json!({"type": "worm_wheel", "starts": 2, "teeth": 40, "face_width": 12, "wheel_kind": "plain", "pos_x": 50}))], &[("g1", "g2", "worm")]);
        let h = hint(&edit(json!({"gear_id": "g1", "starts": 1}), &p), "starts");
        assert!(h.ends_with("Wheel g2 stays plain: choose Strong on wheel g2 with Edit Gear to have it calculated again"), "{h}");
    }

    #[test]
    fn mate_says_what_it_refuses() {
        let s = storage(
            &[("g1", json!({"teeth": 20})), ("g2", json!({"type": "ring", "teeth": 60})), ("g3", json!({"type": "rack", "teeth": 20}))],
            &[],
        );
        let say = |values: Value| hint(&mate(values, &s), "teeth");
        assert_eq!(say(json!({"gear_id": "g2", "relation": "crossed"})), "A ring gear or a rack meshes only on a parallel axis");
        assert_eq!(say(json!({"gear_id": "g3", "relation": "crossed"})), "A ring gear or a rack meshes only on a parallel axis");
        assert_eq!(say(json!({"gear_id": "g1", "relation": "crossed", "type": "spur"})), "Crossed axes need two helical gears");
        assert_eq!(say(json!({"gear_id": "g2", "type": "ring"})), "A ring gear meshes with a pinion inside it: choose its type or same");
        // refused by Mate in gear-math's words: nothing said here
        for (gear, kind) in [("g3", "ring"), ("g3", "rack"), ("g2", "rack")] {
            assert_eq!(say(json!({"gear_id": gear, "type": kind})), "", "{gear} {kind}");
        }
        // a pinion in the picked ring, on the picked rack
        assert!(say(json!({"gear_id": "g2", "teeth": 20})).contains("Whole train g2 → g4: 1 : 3, g4 turns the same way as g2"));
        assert!(say(json!({"gear_id": "g3", "teeth": 20})).starts_with("This pair: g3 moves 125.66 mm for each turn of g4"));
    }

    /// A helical wheel given its worm by picking the wheel is stored first in the link, but the
    /// worm drives it: a gear on the wheel's shaft is driven too, and gets no worm (Mate refuses it).
    #[test]
    fn a_gear_on_a_picked_wheels_shaft_is_driven() {
        let s = storage(
            &[
                ("g1", json!({"type": "helical", "module": 1.990074, "teeth": 40, "helix_angle": 5.710593, "bore_type": "none"})),
                ("g2", json!({"type": "worm", "pos_x": 50})),
                ("g3", json!({"type": "helical", "teeth": 40, "pos_z": 20})),
            ],
            &[("g1", "g2", "worm"), ("g1", "g3", "shaft")],
        );
        assert_eq!(hint(&mate(json!({"gear_id": "g3", "relation": "worm_drive"}), &s), "starts"), capitalised(&crate::mate::driven_wheel("g3")));
        assert_eq!(hint(&mate(json!({"gear_id": "g1", "relation": "worm_drive"}), &s), "starts"), "Gear g1 already has its worm g2");
    }

    #[test]
    fn a_compound_shaft_in_mate() {
        // g1 z20 - g2 z40, g3 z15 on g2's shaft: a partner of 45 teeth on g3
        let s = storage(
            &[("g1", json!({"teeth": 20})), ("g2", json!({"teeth": 40, "pos_x": 60})), ("g3", json!({"teeth": 15, "pos_x": 60}))],
            &[("g1", "g2", "gear"), ("g2", "g3", "shaft")],
        );
        assert!(hint(&mate(json!({"gear_id": "g3", "teeth": 45}), &s), "teeth").contains("Whole train g1 → g4: 6 : 1, g4 turns the same way as g1"));
    }

    #[test]
    fn an_unreadable_record_leaves_the_others() {
        let mut doc: Value = serde_json::from_str(&owner()).unwrap();
        // g1's teeth as text, and a link without a kind
        doc["document"]["gears"]["g1"]["spec"]["teeth"] = json!("twenty");
        doc["document"]["links"].as_array_mut().unwrap().push(json!({"a": "g2"}));
        let s = doc.to_string();
        // g1 is left out: g2 is the train's root
        assert_eq!(
            hint(&edit(json!({"gear_id": "g3", "teeth": 38}), &s), "teeth"),
            "Pair g2 → g3: 38 : 20 = 1.9 : 1 · Whole train g2 → g3: 1.9 : 1, g3 turns the opposite way to g2 · g2 turns 1.9 times for each turn of g3"
        );
        // and Store reads it the same way: one unreadable record, the others kept
        let store = crate::store::Store::from_reply(&doc).unwrap();
        assert_eq!((store.gears.len(), store.unreadable.len()), (2, 1));
    }

    #[test]
    fn the_largest_designs_read_are_within_the_cap() {
        for (shape, small) in [(Shape::Chain, false), (Shape::Chain, true), (Shape::Star, true)] {
            let n = largest_sample(shape, small);
            let (at, above) = (reply_bytes(&sample_store(n, shape, small)), reply_bytes(&sample_store(n + 1, shape, small)));
            assert!(at <= STORAGE_MAX && above > STORAGE_MAX, "{shape:?} {small}: {n} gears, {at} {above}");
            let mut host = crate::host::FakeHost::default();
            sample_store(n, shape, small).save(&mut host).unwrap();
            let s = json!({"document": host.document, "format": 1, "plugin_format": 1}).to_string();
            let h = hint(&mate(json!({"gear_id": format!("g{n}"), "teeth": 20}), &s), "teeth");
            assert!(h.starts_with("This pair: 20 : "), "{h}");
        }
        // a spur without a bore is the smallest record: the most gears under the cap
        assert!(largest_sample(Shape::Chain, true) > largest_sample(Shape::Chain, false));
    }

    /// `40000` as `40,000`.
    fn thousands(n: usize) -> String {
        let digits = n.to_string();
        let mut out = String::new();
        for (i, c) in digits.chars().enumerate() {
            if i > 0 && (digits.len() - i).is_multiple_of(3) {
                out.push(',');
            }
            out.push(c);
        }
        out
    }

    #[test]
    fn the_documents_quote_the_limits() {
        use crate::ratio::{HINT_MAX, MAX_TRAIN_LINES};
        assert_eq!(thousands(40000), "40,000");
        let (storage, components) = (thousands(STORAGE_MAX), thousands(COMPONENTS_MAX));
        for (doc, text, quoted) in [
            (
                "docs/usage.md",
                include_str!("../../../docs/usage.md"),
                vec![
                    format!("larger than {storage} bytes"),
                    format!("over {components} bytes of placements"),
                    format!("at most {MAX_TRAIN_LINES}, then `and N more`"),
                    format!("at most {MAX_PAIR_LINES}, then `and N more`"),
                    format!("one line of at most {HINT_MAX} bytes"),
                    format!("at most {} bytes (half the limit", thousands(STORAGE_MAX / 2)),
                ],
            ),
            (
                "docs/reference/commands.md",
                include_str!("../../../docs/reference/commands.md"),
                vec![
                    format!("at most {storage} bytes of gears data (`dialog::STORAGE_MAX`"),
                    format!("{components} bytes of placements (`dialog::COMPONENTS_MAX`"),
                    format!("cut to {HINT_MAX}"),
                ],
            ),
        ] {
            for q in quoted {
                assert!(text.contains(&q), "{doc} does not say {q:?}");
            }
        }
    }

    #[test]
    fn unreadable_input_gives_an_empty_reply() {
        let s = owner();
        let empty = mate_says("teeth", "");
        assert_eq!(mate(json!({"gear_id": "g9"}), &s), empty);
        assert_eq!(update_fields("mate", &json!([1, 2]), &s, None), empty);
        assert_eq!(mate(json!({"gear": [{"type": "body", "name": "Body1"}]}), &s), empty);
        assert_eq!(update_fields("mate", &json!({"gear_id": "g1"}), r#"{"document": "x"}"#, None), empty);
        assert_eq!(update_fields("mate", &json!({"gear_id": "g1"}), r#"{"format": 9, "plugin_format": 1}"#, None), empty);
        assert_eq!(mate(json!({"gear_id": "g1", "ratio": "x", "size_by": "ratio"}), &s), empty);
        assert_eq!(update_fields("create", &json!({"gear_id": "g1"}), "not json", Some("not json")), json!({"teeth": {"hint": ""}}));
    }
}
