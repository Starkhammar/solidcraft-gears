//! The dialog hook (`dialog@0.1`): while a person changes the teeth (or the ratio, or the type)
//! in Mate Gear or Edit Gear, the ratio of the pair and of the whole train, as the hint of the
//! field they size it with. SolidCraft calls it with the dialog's current values on every change
//! (and once before a script's run of the entry).
//!
//! It also offers only the choices that work: the relations, partner types and sizing the picked
//! gear can take in Mate Gear, the strong wheel only where it can be made, the types a gear may
//! become in Edit Gear (never a worm wheel in Create Gear); and it greys, saying why, the fields
//! the picked gear sets (a worm drive's) and the fields an edit of a linked gear may not change.
//! It asks the rules the entries apply ([`crate::mate::choice_rules`],
//! [`crate::edit_rules::locks`], [`crate::edit_rules::type_rules`],
//! `gear_math::spec::strong_wheel_for`), which still refuse what a script asks for.
//!
//! It never fails: SolidCraft fails a script's whole run when the hook errs, traps or runs out of
//! fuel (commands.md, "The dialog hook"), so anything it cannot read gives an empty reply.

use crate::edit_rules::{locks, type_rules, EditTies};
use crate::entries::form_number;
use crate::frame::{Axis, Frame};
use crate::mate::{choice_rules, Ties};
use crate::mate_params::Relation;
use crate::params::{read_target, Target};
use crate::ratio::{join, pair_words, train_lines, Net, Wheel, HINT_MAX};
use crate::store::{kinds, names_body};
use gear_math::limits::{STRONG_WHEEL_STARTS_MAX, TEETH_MAX, TEETH_MIN, WORM_STARTS_MAX, WORM_STARTS_MIN};
use gear_math::mesh::teeth_for_ratio_in;
use gear_math::spec::{strong_wheel_for, Form, GearSpec, GearType, SpecError, WheelKind};
use gear_math::wheel_sections::{strong_wheel_edit_seconds, strong_wheel_seconds};
use gear_math::wheel_sections::least_wheel_teeth;
use gear_math::worm::{covered_teeth, default_wheel_width, length_needed_for, mm, thread, worm_length_needed};
use serde::Deserialize;
use serde_json::value::RawValue;
use serde_json::{json, Value};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

/// The hint of a Worm drive field that the picked worm sets (its starts, its length), greyed.
pub const SET_BY_THE_PICKED_WORM: &str = "Set by the picked worm";
/// The hint of a Worm drive field that the picked worm wheel or helical gear sets (the wheel's
/// teeth, width and kind), greyed.
pub const SET_BY_THE_PICKED_WHEEL: &str = "Set by the picked wheel";
/// The hint of Mate's Angle, greyed for a picked rack: a pinion stands along the rack.
pub const PLACED_ALONG_THE_RACK: &str = "A pinion on a rack is placed along it by Offset along the rack";
/// The hint of Mate's Offset along the rack, greyed for any other picked gear.
pub const FOR_A_PICKED_RACK: &str = "Used when a rack is picked";
/// The hint of Mate's Angle for a picked rack while it holds a value other than 0 (then it stays
/// open, so it can be cleared).
pub const ANGLE_NOT_USED: &str = "Not used for a picked rack: set it to 0";
/// The hint of Offset along the rack for another picked gear while it holds a value other than 0.
pub const OFFSET_NOT_USED: &str = "Used only when a rack is picked: set it to 0";

/// Mate's relations, in the dialog's order.
const RELATIONS: [(&str, Relation); 4] =
    [("meshes", Relation::Meshes), ("crossed", Relation::Crossed), ("same_shaft", Relation::SameShaft), ("worm_drive", Relation::WormDrive)];

/// Mate's partner types, in the dialog's order (`same`: the picked gear's).
const PARTNER_TYPES: [(&str, Option<GearType>); 7] = [
    ("same", None),
    ("spur", Some(GearType::Spur)),
    ("helical", Some(GearType::Helical)),
    ("herringbone", Some(GearType::Herringbone)),
    ("double_helical", Some(GearType::DoubleHelical)),
    ("ring", Some(GearType::Ring)),
    ("rack", Some(GearType::Rack)),
];

/// Create Gear's types, in the dialog's order.
const GEAR_TYPES: [(&str, GearType); 8] = [
    ("spur", GearType::Spur),
    ("helical", GearType::Helical),
    ("herringbone", GearType::Herringbone),
    ("double_helical", GearType::DoubleHelical),
    ("ring", GearType::Ring),
    ("rack", GearType::Rack),
    ("worm", GearType::Worm),
    ("worm_wheel", GearType::WormWheel),
];

/// The largest `storage.get` reply the hook reads, in bytes; above it the hook answers nothing
/// (List still gives the trains). Reading it, following the train and the greyed fields' hints
/// cost up to about 120 fuel a byte (Edit of the hub of a star of the smallest records, the most
/// partners), so the hook stays under half of its 10,000,000 fuel with Edit's placements read too:
/// a margin of 2, pinned by `just hook-check` (commands.md, "The dialog hook"). About 60 to 70
/// gears.
pub const STORAGE_MAX: usize = 37_000;

/// The largest `component.list {compact: true}` reply the hook reads, in bytes, components of
/// every kind counted (an empty one is about 190 bytes, a gear's about 290: about 2,000
/// components): for Edit Gear's position and, within [`CONFIRM_MAX`], to confirm the gears near
/// the one in the dialog. The hook looks for names in it, about 2.5 fuel a byte each, and parses
/// only those objects (commands.md, "The dialog hook"); above it nothing is read of it.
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
    #[serde(default, borrow)]
    joint: Cow<'a, str>,
    /// The rigid joint of a gear locked to another's shaft.
    #[serde(default, borrow)]
    lock: Option<Cow<'a, str>>,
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
    #[serde(default = "tenth")]
    backlash: f64,
    #[serde(default = "forty")]
    worm_length: f64,
    #[serde(default)]
    pressure_angle: Option<f64>,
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
fn tenth() -> f64 {
    0.1
}
fn forty() -> f64 {
    40.0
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
    /// The gear's kind as the choice and edit rules read it: its type and form (none for a type
    /// this version does not know).
    fn kind(&self) -> Option<GearSpec> {
        let gear_type = GEAR_TYPES.iter().find(|(name, _)| *name == self.gear_type)?.1.clone();
        let form = match &*self.form {
            "helical" => Form::Helical,
            "herringbone" => Form::Herringbone,
            _ => Form::Straight,
        };
        Some(GearSpec { gear_type, form, ..GearSpec::default() })
    }

    /// A stored worm as gear-math reads its thread (its teeth are its starts).
    fn worm(&self) -> GearSpec {
        worm_spec(self.module, self.teeth(), self.worm_diameter, self.addendum, self.thread_share)
    }

    /// The pressure angle as Create Gear reads it (25° for a worm or worm wheel left without one).
    fn pressure_angle(&self) -> f64 {
        let wormish = matches!(&*self.gear_type, "worm" | "worm_wheel");
        self.pressure_angle.unwrap_or(if wormish { crate::params::WORM_PRESSURE_ANGLE } else { 20.0 })
    }

    /// A stored worm with its length (`face_width`) and pressure angle: what the wheels it covers
    /// read.
    fn worm_with_length(&self) -> GearSpec {
        GearSpec { face_width: self.worm_length, pressure_angle_deg: self.pressure_angle(), ..self.worm() }
    }

    /// A stored worm wheel or helical gear as a worm made for it reads it ([`worm_length_needed`]).
    fn wheel_for_a_worm(&self) -> Option<GearSpec> {
        let gear_type = self.kind()?.gear_type;
        Some(GearSpec {
            gear_type,
            module: self.module,
            teeth: self.teeth(),
            helix_angle_deg: self.helix_angle,
            pressure_angle_deg: self.pressure_angle(),
            addendum: self.addendum,
            worm_diameter: self.worm_diameter,
            worm_starts: self.starts.unwrap_or(1),
            thread_share: self.thread_share,
            shift: gear_math::spec::ShiftMode::None,
            ..GearSpec::default()
        })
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
    /// The gears near the one in the dialog that are gone from the design (deleted by hand since
    /// the gears data was saved), when confirmed against `component.list` ([`Design::confirm`]);
    /// None when that could not be read: no link then narrows or greys anything.
    gone: Option<BTreeSet<String>>,
    /// SolidCraft's joints and links (`joint.list`), read with `gone`: only a link SolidCraft
    /// still holds, and a lock it still holds, narrow or grey anything, as the entries'
    /// `check_links` judges them.
    joints: Option<crate::store::Joints>,
}

impl<'a> Design<'a> {
    /// None when the reply cannot be read, or holds data of a newer Gears.
    fn read(storage: &'a str) -> Option<Design<'a>> {
        let newer = |format: Option<u64>, plugin: Option<u64>| matches!((format, plugin), (Some(d), Some(p)) if d > p);
        let empty = || Design { next_id: 1, gears: BTreeMap::new(), links: Vec::new(), gone: None, joints: None };
        if let Ok(reply) = serde_json::from_str::<WholeReply>(storage) {
            if newer(reply.format, reply.plugin_format) {
                return None;
            }
            return Some(reply.document.map_or_else(empty, |d| Design { next_id: d.next_id, gears: d.gears, links: d.links, gone: None, joints: None }));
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
        Some(Design { next_id: raw.next_id, gears, links, gone: None, joints: None })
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

    /// The links the choice and edit rules read: those whose gears are both still in the design
    /// ([`Design::confirm`]); none when that could not be confirmed (the entries, which reconcile
    /// the gears data with the design first, then judge alone).
    fn rule_links(&self) -> impl Iterator<Item = &StoredLink<'a>> {
        let gone = self.gone.as_ref();
        let joints = self.joints.as_ref();
        let gear = |id: &str| self.gears.get(id).map(|g| (&*g.joint, g.lock.as_deref()));
        self.links.iter().filter(move |l| match (gone, joints) {
            (Some(gone), Some(joints)) => {
                !gone.contains(&*l.a) && !gone.contains(&*l.b) && crate::store::link_held(&l.kind, &l.a, &l.b, gear, joints)
            }
            _ => false,
        })
    }

    /// Whether gear `g` has lost its lock (none when the joints were not read).
    fn lock_lost(&self, g: &str) -> bool {
        let lock = self.gears.get(g).and_then(|g| g.lock.as_deref());
        self.joints.as_ref().is_some_and(|joints| crate::store::lock_lost(lock, joints))
    }

    /// The gears near gear `id` whose links the rules read: those of its shaft (shaft links, and
    /// the gears naming its axis joint) and every gear linked to one of them.
    fn near<'s>(&'s self, id: &'s str) -> BTreeSet<&'s str> {
        let joint = self.gears.get(id).map(|g| &*g.joint).filter(|j| !j.is_empty());
        let mut shaft: Vec<&str> = vec![id];
        shaft.extend(self.gears.iter().filter(|(g, other)| *g != id && joint.is_some_and(|j| other.joint == j)).map(|(g, _)| &**g));
        let mut i = 0;
        while i < shaft.len() {
            for l in self.links.iter().filter(|l| l.kind == kinds::SHAFT) {
                for (x, y) in [(&*l.a, &*l.b), (&*l.b, &*l.a)] {
                    if x == shaft[i] && !shaft.contains(&y) {
                        shaft.push(y);
                    }
                }
            }
            i += 1;
        }
        let mut near: BTreeSet<&str> = shaft.iter().copied().collect();
        for l in &self.links {
            if shaft.contains(&&*l.a) || shaft.contains(&&*l.b) {
                near.insert(&l.a);
                near.insert(&l.b);
            }
        }
        near
    }

    /// Confirms against `components` (a `component.list {compact: true}` reply) which gears near
    /// gear `id` are still there, as `Store::reconcile` judges it (`store::gear_is_there`); the
    /// others are `gone`. With no `components`, or more to look through than [`CONFIRM_MAX`],
    /// nothing is confirmed.
    fn confirm(&mut self, id: &str, components: Option<&str>, joint_list: &mut dyn FnMut() -> Option<String>) {
        let Some(components) = components else { return };
        let near: Vec<&str> = self.near(id).into_iter().filter(|g| *g != id && self.gears.contains_key(*g)).collect();
        if near.len() * components.len() > CONFIRM_MAX {
            return;
        }
        // SolidCraft's links and locks, as the entries read them (`store::read_joints`), for the
        // joints of the gear and the gears near it
        let names: BTreeSet<&str> = self
            .near(id)
            .into_iter()
            .filter_map(|g| self.gears.get(g))
            .flat_map(|g| [Some(&*g.joint), g.lock.as_deref()])
            .flatten()
            .filter(|n| !n.is_empty())
            .collect();
        let Some(text) = joint_list() else { return };
        if near.len() * components.len() + names.len() * text.len() > CONFIRM_MAX {
            return;
        }
        let Some(joints) = read_joint_list(&text, &names) else { return };
        let gone: BTreeSet<String> = near
            .into_iter()
            .filter(|g| {
                let gear = &self.gears[*g];
                let Ok(quoted) = serde_json::to_string(&*gear.component) else { return false };
                let found = find_named(components, &quoted);
                let listed: Vec<crate::store::Listed> = found
                    .iter()
                    .filter_map(|c| {
                        let ids = c.occurrences.as_ref()?.iter().filter_map(|o| o.id).collect();
                        Some(crate::store::Listed { name: &c.name, bodies: c.bodies, occurrences: ids })
                    })
                    .collect();
                !crate::store::gear_is_there(&gear.component, gear.occurrence_id, &listed)
            })
            .map(String::from)
            .collect();
        self.gone = Some(gone);
        self.joints = Some(joints);
    }

    /// The gear a `worm` link joins gear `id` to, either way round.
    fn worm_of(&self, id: &str) -> Option<String> {
        self.rule_links().filter(|l| l.kind == kinds::WORM).find_map(|l| {
            if l.a == id {
                Some(l.b.to_string())
            } else if l.b == id {
                Some(l.a.to_string())
            } else {
                None
            }
        })
    }

    /// What Mate's choice rules read of picked gear `id` besides its kind, as Mate reads them
    /// (`mate::picked_ties`): its worm by a confirmed link, and whether a link SolidCraft holds
    /// drives its axis joint; nothing unconfirmed.
    fn ties(&self, id: &str) -> Ties {
        let driven = match (&self.joints, self.gears.get(id)) {
            (Some(joints), Some(gear)) => crate::store::joint_driven(&gear.joint, joints),
            _ => false,
        };
        Ties { worm: self.worm_of(id), driven }
    }

    /// The ties a hint names: [`Design::ties`] when they are confirmed, else read from the saved
    /// links (only words: nothing is narrowed or greyed by them).
    fn hint_ties(&self, id: &str) -> Ties {
        if self.joints.is_some() {
            return self.ties(id);
        }
        let worm = self.links.iter().filter(|l| l.kind == kinds::WORM).find_map(|l| {
            if l.a == id {
                Some(l.b.to_string())
            } else if l.b == id {
                Some(l.a.to_string())
            } else {
                None
            }
        });
        Ties { worm, driven: driven(self, id) }
    }

    /// What the edit rules read of gear `id`'s links and shaft (no untracked link: the hook reads
    /// no joints).
    fn edit_ties(&self, id: &str) -> Option<EditTies> {
        let gear = self.gears.get(id)?;
        // as `Store::shaft_members` (held to it by `the_hook_greys_what_an_edit_refuses`): the
        // other gears naming its joint that are still there
        // (a gear that lost its lock is on no shaft, nor counts on one; nothing unconfirmed counts)
        let there = |g: &str| self.gone.as_ref().is_some_and(|gone| !gone.contains(g)) && !self.lock_lost(g);
        let shared = gear.lock.is_some()
            || (there(id) && self.gears.iter().any(|(g, other)| g != id && !gear.joint.is_empty() && other.joint == gear.joint && there(g)));
        let links = self.rule_links().map(|l| (&*l.a, &*l.b, &*l.kind));
        Some(EditTies::from_links(id, gear.joint.to_string(), links, shared, None))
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
    /// {compact: true}` reply, [`find_named`]), rounded the same way, and its saved axis. None when its placement cannot be found, or
    /// is found twice.
    fn standing(&self, id: &str, components: &str) -> Option<([f64; 3], Axis)> {
        let gear = self.gears.get(id)?;
        let listed = find_named(components, &serde_json::to_string(&*gear.occurrence).ok()?);
        let mut found = listed.iter().filter(|o| {
            o.occurrences.is_none() && o.name == gear.occurrence && gear.occurrence_id.is_none_or(|oid| o.id == Some(oid))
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

/// What the hook reads of a component or a placement in `component.list {compact: true}`: its
/// name; a placement's id and transform (left out when it is the identity); a component's body
/// count and placements (a component named like a placement is not it).
#[derive(Deserialize)]
struct Listed<'a> {
    #[serde(default)]
    id: Option<u64>,
    #[serde(default, borrow)]
    name: Cow<'a, str>,
    #[serde(default)]
    transform: Option<[[f64; 4]; 4]>,
    #[serde(default)]
    bodies: usize,
    #[serde(default)]
    occurrences: Option<Vec<ListedPlacement>>,
}

#[derive(Deserialize)]
struct ListedPlacement {
    #[serde(default)]
    id: Option<u64>,
}

/// The objects of `components` (a `component.list {compact: true}` reply) named `quoted` (a JSON
/// string): the name is looked for in the text, preceded by the key `"name"` (an object is
/// `{"bodies", ..., "id", "name", ...}` or `{"grounded", "id", "name", ...}`, so the `{` before its
/// `"name"` opens it), and only those objects are parsed. Looking costs about 2.5 fuel a byte of
/// the reply (commands.md, "The dialog hook").
fn find_named<'c>(components: &'c str, quoted: &str) -> Vec<Listed<'c>> {
    components
        .match_indices(quoted)
        .filter_map(|(at, _)| {
            let key = components[..at].trim_end().strip_suffix(':')?.trim_end();
            if !key.ends_with("\"name\"") {
                return None;
            }
            let start = components[..at].rfind('{')?;
            serde_json::Deserializer::from_str(&components[start..]).into_iter::<Listed>().next()?.ok()
        })
        .collect()
}

/// The most bytes of `component.list` and `joint.list` the hook looks through to confirm the gears
/// near the one in the dialog and their links, all the names it looks for together
/// ([`Design::confirm`]): about 500,000 fuel. In a
/// larger design, or for a gear with many partners, nothing is confirmed, so no link narrows or
/// greys anything there and the entries' refusals stay the guard (`just hook-check` pins the fuel).
pub const CONFIRM_MAX: usize = 200_000;

/// The largest `joint.list` reply the hook reads to confirm SolidCraft's links and locks, in
/// bytes (each placement about 27 bytes, each joint about 800, each link about 100); above it
/// nothing is confirmed ([`Design::confirm`]).
pub const JOINTS_MAX: usize = 400_000;

#[derive(Deserialize)]
struct ListedLink<'a> {
    a: u64,
    b: u64,
    #[serde(borrow)]
    coupling: Coupling<'a>,
}

#[derive(Deserialize)]
struct Coupling<'a> {
    #[serde(rename = "type", borrow)]
    kind: Cow<'a, str>,
}

/// What the entries read of `joint.list` (`store::read_joints`), for the joints named `names`
/// only: each one's id, found by its name in the text (a joint object is `{..., "id": N, "name":
/// ...}`, its id the key before its name; about 2.5 fuel a byte for each name), and every link
/// (the `links` array, parsed alone). A name not found is a joint SolidCraft no longer holds. None
/// when the text cannot be read so.
fn read_joint_list(text: &str, names: &BTreeSet<&str>) -> Option<crate::store::Joints> {
    let mut ids = BTreeMap::new();
    for name in names {
        let quoted = serde_json::to_string(name).ok()?;
        for (at, _) in text.match_indices(quoted.as_str()) {
            let Some(key) = text[..at].trim_end().strip_suffix(':').map(str::trim_end) else { continue };
            let Some(before) = key.strip_suffix("\"name\"") else { continue };
            let before = before.trim_end().strip_suffix(',')?.trim_end();
            let digits = before.rsplit(':').next()?.trim();
            let id: u64 = digits.parse().ok()?;
            if !before[..before.len() - digits.len()].trim_end().strip_suffix(':')?.trim_end().ends_with("\"id\"") {
                return None;
            }
            ids.insert(name.to_string(), id);
        }
    }
    let at = text.find("\"links\"")?;
    let rest = text[at + 7..].trim_start().strip_prefix(':')?;
    let links: Vec<ListedLink> = serde_json::Deserializer::from_str(rest).into_iter().next()?.ok()?;
    let links = links.iter().map(|l| (l.a, l.b, l.coupling.kind.to_string())).collect();
    Some(crate::store::Joints { ids, links, ratios: Vec::new() })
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

/// Whether the hook also reads `component.list {compact: true}`: for Mate Gear and Edit Gear, to
/// confirm that the gears the picked or edited gear is linked to are still in the design before a
/// link narrows or greys anything ([`Design::confirm`]), and for Edit Gear where the gear stands,
/// to give a script that leaves out the position the gear's own.
pub fn reads_components(entry: &str, values: &Value) -> bool {
    match entry {
        "mate" => values.is_object(),
        "create" => edit_id(values).is_some(),
        _ => false,
    }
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
        "create" => {
            let mut reply = create_worm_patch(values).unwrap_or_else(|| json!({}));
            // a worm wheel is made by Mate Gear from its worm (Create's own refusal says so); but
            // a dialog already on Worm wheel keeps it (the Edit form of a wheel, should the app not
            // pass its gear_id): the list never leaves out the value the dialog holds unless the
            // entry refuses it for certain
            if !cfg!(feature = "wheel-check") && text(values, "type", "spur") != "worm_wheel" {
                let types: Vec<&str> = GEAR_TYPES.iter().map(|(name, _)| *name).filter(|t| *t != "worm_wheel").collect();
                reply["type"] = json!({"choices": types});
            }
            reply
        }
        _ => json!({}),
    }
}

/// Create Gear for a new worm (no design read): its lead and lead angle as the hint of Pitch
/// diameter (`Lead 6.283 mm, lead angle 5.71°`), and 10 module as the field's default (the
/// turntable's 20 at module 2; SolidCraft applies a default only to a value not given); and as
/// Length's default what Mate's default wheel of 40 teeth needs ([`covering_length`]: 40 at the
/// turntable's values), with the wheels it covers as its hint. None for another type, or a module
/// or starts that cannot be read.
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
    let mut reply = json!({"worm_diameter": {"hint": hint, "default": default}});
    // its length: what Mate's default wheel (40 teeth) needs, for the pitch diameter in the dialog
    if let Some(d) = diameter {
        let worm = GearSpec {
            pressure_angle_deg: number("pressure_angle", 25.0).unwrap_or(25.0),
            ..worm_spec(module, starts, d, addendum, share)
        };
        let length = covering_length(length_needed_for(&worm, crate::params::WORM_WHEEL_TEETH));
        let given = GearSpec { face_width: number("worm_length", length).unwrap_or(length), ..worm };
        reply["worm_length"] = json!({"default": length, "hint": covers_words(&given)});
    }
    Some(reply)
}

/// The length a worm is given by default to cover teeth that reach `needed` mm of it: with 0.5 mm
/// to spare, rounded up to 5 mm, and never under the schema's 40 (the turntable's wheel reaches
/// 35.69 mm), so a script that leaves the length out and was taken before gets the same worm.
fn covering_length(needed: f64) -> f64 {
    (((needed + 0.5) / 5.0).ceil() * 5.0).max(WORM_LENGTH)
}

/// Length's schema default (Create's and Mate's `worm_length`).
const WORM_LENGTH: f64 = 40.0;

/// What worm `worm` (its length its `face_width`) covers: the most teeth of a wheel made for it
/// (`covered_teeth`, Mate's own rule).
fn covers_words(worm: &GearSpec) -> String {
    match covered_teeth(worm) {
        Some(z) => format!("This worm covers wheels of up to {z} teeth; a longer worm takes more"),
        None => format!("This worm covers no wheel: give it at least {} mm", mm((length_needed_for(worm, least_wheel_teeth(worm)) * 100.0).ceil() / 100.0)),
    }
}

/// The hook's reply for `entry` with the dialog's `values`, the text of the design's
/// `storage.get` reply and, for Edit Gear, of `component.list {compact: true}`.
pub fn update_fields(entry: &str, values: &Value, storage: &str, components: Option<&str>, joint_list: &mut dyn FnMut() -> Option<String>) -> Value {
    let mut reply = empty_reply(entry, values);
    let Some(mut design) = Design::read(storage) else { return reply };
    // the gear in the dialog: the gears near it are confirmed in the design
    let focus = match entry {
        "mate" => picked_id(&design, values),
        _ => edit_id(values).map(String::from),
    };
    if let Some(id) = &focus {
        design.confirm(id, components, joint_list);
    }
    match entry {
        "mate" => {
            mate_choices(&design, values, &mut reply);
            // A relation the picked gear does not take moves to the default the reply gives it (in
            // a script that left it out, before the entry runs): the fields of that relation are
            // worked out for it in this same reply, as the hook runs once for a script.
            let dialog_relation = text(values, "relation", "meshes").to_string();
            let offered = reply["relation"]["choices"].as_array().is_none_or(|c| c.iter().any(|v| v == text(values, "relation", "meshes")));
            let moved = reply["relation"]["default"].as_str().filter(|_| !offered).map(String::from);
            // (The ratio's hint stays on the dialog's own relation: it says why that one is left out.)
            if text(values, "relation", "meshes") == "worm_drive" {
                reply["starts"] = json!({"hint": ""});
            }
            if let Some((field, lines)) = mate_hint(&design, values) {
                reply[field]["hint"] = json!(join(&lines));
            }
            let effective;
            let values = match moved {
                Some(relation) => {
                    effective = {
                        let mut v = values.clone();
                        v["relation"] = json!(relation);
                        v
                    };
                    &effective
                }
                None => values,
            };
            if let Some(patch) = wheel_kind_patch(&design, values) {
                reply["wheel_kind"] = patch;
            }
            worm_drive_fields(&design, values, &mut reply);
            worm_lengths(&design, values, &dialog_relation, &mut reply);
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
            edit_fields(&design, id, values, &mut reply);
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

/// Mate Gear's Wheel field in a worm drive. For a picked worm: the strong wheel offered only
/// where `strong_wheel_for` passes (a 1-start worm with enough backlash), else the plain wheel
/// alone, as the default, and why; with the strong wheel chosen, its time on Run. For a picked
/// wheel: greyed, the wheel's kind is its own. None outside a worm drive.
fn wheel_kind_patch(design: &Design, values: &Value) -> Option<Value> {
    if text(values, "relation", "meshes") != "worm_drive" {
        return None;
    }
    let picked = picked_id(design, values).and_then(|id| design.gears.get(id.as_str()));
    let Some(gear) = picked.filter(|g| g.spec.gear_type == "worm") else {
        let wheel = picked.and_then(|g| g.spec.kind()).is_some_and(|k| crate::mate::takes_a_worm(&k.gear_type));
        return Some(if wheel { json!({"enabled": false, "hint": SET_BY_THE_PICKED_WHEEL}) } else { json!({"hint": ""}) });
    };
    let worm = gear.spec.worm();
    if let Err(e) = strong_wheel_for(worm.worm_starts, gear.spec.backlash) {
        return Some(json!({"choices": ["plain"], "default": "plain", "hint": cut(&capitalised(&e.reason))}));
    }
    let starts = worm.worm_starts;
    let offered = json!(["strong", "plain"]);
    if text(values, "wheel_kind", "strong") != "strong" {
        return Some(json!({"choices": offered, "hint": ""}));
    }
    // the wheel's teeth, as Mate sizes it, and its width
    let teeth = if text(values, "size_by", "teeth") == "ratio" {
        values.get("ratio").map_or(Some(1.0), Value::as_f64).and_then(|r| teeth_for_ratio_in(starts, r, &crate::mate::wheel_teeth(&gear.spec.worm_with_length())).ok())
    } else {
        match teeth(values) {
            Teeth::Absent => Some(crate::params::WORM_WHEEL_TEETH),
            Teeth::Valid(z) => Some(z),
            Teeth::Invalid => None,
        }
    };
    let own = values.get("own_face_width").and_then(Value::as_bool).unwrap_or(false);
    let width = if own { values.get("face_width").map_or(Some(10.0), Value::as_f64) } else { Some(default_wheel_width(&worm)) };
    let hint = match (teeth, width) {
        (Some(z), Some(w)) => strong_wheel_hint(&worm, z, w),
        _ => String::new(),
    };
    Some(json!({"choices": offered, "hint": hint}))
}

/// Mate Gear's Worm drive: the fields the picked gear sets are greyed and say so (a picked worm's
/// Starts and Length; a picked wheel's Teeth, its width and the own-width switch), as Mate does
/// not use them there.
fn worm_drive_fields(design: &Design, values: &Value, reply: &mut Value) {
    if text(values, "relation", "meshes") != "worm_drive" {
        return;
    }
    let Some(picked) = picked_id(design, values).and_then(|id| design.gears.get(id.as_str())) else { return };
    let Some(kind) = picked.spec.kind() else { return };
    let (fields, hint): (&[&str], &str) = match kind.gear_type {
        GearType::Worm => (&["starts", "worm_length"], SET_BY_THE_PICKED_WORM),
        ref t if crate::mate::takes_a_worm(t) => (&["teeth", "own_face_width", "face_width"], SET_BY_THE_PICKED_WHEEL),
        _ => return,
    };
    for field in fields {
        reply[*field] = json!({"enabled": false, "hint": hint});
    }
}

/// Mate Gear's Worm drive and the worm's length. A picked worm: Teeth's hint names the most teeth
/// its length covers ([`covered_teeth`], the rule Mate refuses by), first when the teeth in the
/// dialog are more. A picked worm wheel or helical gear: Length's default is what its teeth need
/// of the worm of the starts in the dialog ([`worm_length_needed`], [`covering_length`]).
fn worm_lengths(design: &Design, values: &Value, dialog_relation: &str, reply: &mut Value) {
    if text(values, "relation", "meshes") != "worm_drive" {
        return;
    }
    let Some(picked) = picked_id(design, values).and_then(|id| design.gears.get(id.as_str())).map(|g| &g.spec) else { return };
    match &*picked.gear_type {
        // (on the dialog's own relation, as the pair's hint is)
        "worm" if dialog_relation == "worm_drive" && text(values, "size_by", "teeth") == "teeth" => {
            let worm = picked.worm_with_length();
            let asked = match teeth(values) {
                Teeth::Absent => crate::params::WORM_WHEEL_TEETH,
                Teeth::Valid(z) => z,
                Teeth::Invalid => return,
            };
            let mut lines: Vec<String> = reply["teeth"]["hint"]
                .as_str()
                .filter(|h| !h.is_empty())
                .map(|h| h.split(crate::ratio::SEPARATOR).map(String::from).collect())
                .unwrap_or_default();
            match covered_teeth(&worm) {
                Some(z) if asked <= z => lines.push(covers_words(&worm)),
                covered => {
                    let length = mm(worm.face_width);
                    let first = match covered {
                        Some(z) => format!("This worm, {length} mm long, covers wheels of up to {z} teeth: give it fewer teeth, or make the worm longer with Edit Gear"),
                        None => covers_words(&worm),
                    };
                    lines.insert(0, first);
                }
            }
            reply["teeth"]["hint"] = json!(join(&lines));
        }
        "worm_wheel" | "helical" if reply["worm_length"].get("enabled").is_none() => {
            // a whole count also as 2.0 (Starts is a number field); none for one that is not
            let starts = match starts(values) {
                Teeth::Valid(z) => z,
                Teeth::Absent => 1,
                Teeth::Invalid => return,
            };
            let Some(needed) = picked.wheel_for_a_worm().and_then(|wheel| worm_length_needed(&wheel, starts)) else { return };
            let hint = format!("The wheel's teeth reach {} mm of the worm", mm(needed));
            reply["worm_length"] = json!({"default": covering_length(needed), "hint": hint});
        }
        _ => {}
    }
}

/// `text` cut to a hint's limit of [`HINT_MAX`] bytes (SolidCraft ignores a reply with a longer
/// hint whole), at a character's boundary.
/// `text` (one line) cut to a hint's limit of [`HINT_MAX`] bytes (SolidCraft ignores a reply
/// with a longer hint whole) after a whole word, with `...`.
fn cut(text: &str) -> String {
    if text.len() <= HINT_MAX {
        return text.to_string();
    }
    let mut end = HINT_MAX - 3;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let end = text[..end].rfind(' ').unwrap_or(end);
    format!("{}...", &text[..end])
}

/// The distinct reasons in `refusals`, capitalised and joined as hint lines, cut to the limit.
fn reasons<'a>(refusals: impl Iterator<Item = &'a str>) -> String {
    let mut lines: Vec<String> = Vec::new();
    for reason in refusals {
        let line = capitalised(reason);
        if !lines.contains(&line) {
            lines.push(line);
        }
    }
    join(&lines)
}

/// Mate Gear with a picked gear: only the relations it can take (each with a partner type that
/// passes [`choice_rules`]), the partner types the current relation allows, and Ratio as a way to
/// size the partner only where it is allowed; each with the reasons of what is left out as its
/// hint, and its default where the schema's is left out. A type or size is not narrowed while the
/// dialog's relation (or type) is itself one left out: SolidCraft would ignore the whole reply for
/// choices its own conditions do not allow, and the next answer, after the dialog moves to an
/// offered one, narrows them. Angle is greyed for a picked rack, Offset along the rack for any
/// other picked gear (Mate does not use either there). Nothing is narrowed without a pick.
fn mate_choices(design: &Design, values: &Value, reply: &mut Value) {
    let Some(id) = picked_id(design, values) else { return };
    let Some(picked) = design.gears.get(id.as_str()).and_then(|g| g.spec.kind()) else { return };
    let ties = design.ties(&id);
    let rules = |relation: Relation, gear_type: Option<&GearType>, by_ratio: bool| {
        choice_rules(&id, &picked, &ties, relation, gear_type, by_ratio, "gear")
    };
    let types = |relation: Relation| if relation == Relation::WormDrive { &PARTNER_TYPES[..1] } else { &PARTNER_TYPES[..] };
    // a relation is offered when a partner type passes; else the reason of its first type
    let judged: Vec<(&str, Result<(), String>)> = RELATIONS
        .iter()
        .map(|(name, relation)| {
            let open = types(*relation).iter().map(|(_, t)| rules(*relation, t.as_ref(), false)).collect::<Vec<_>>();
            let verdict = if open.iter().any(Result::is_ok) { Ok(()) } else { Err(open[0].clone().unwrap_err().reason) };
            (*name, verdict)
        })
        .collect();
    let offered: Vec<&str> = judged.iter().filter(|(_, v)| v.is_ok()).map(|(n, _)| *n).collect();
    let current = text(values, "relation", "meshes");
    if !offered.is_empty() {
        let default = if offered.contains(&"meshes") { "meshes" } else { offered[0] };
        let hint = reasons(judged.iter().filter_map(|(_, v)| v.as_ref().err().map(String::as_str)));
        reply["relation"] = json!({"choices": offered, "default": default, "hint": hint});
    }
    let Some(&(_, relation)) = RELATIONS.iter().find(|(name, _)| *name == current).filter(|(name, _)| offered.contains(name)) else { return };
    if relation == Relation::Meshes {
        let (field, hint, clear) = if picked.gear_type == GearType::Rack {
            ("angle", PLACED_ALONG_THE_RACK, ANGLE_NOT_USED)
        } else {
            ("rack_offset", FOR_A_PICKED_RACK, OFFSET_NOT_USED)
        };
        // greyed only while it holds 0: a value left in it stays open, so it can be cleared once
        // (Mate does not use it, and says so: angle_ignored, rack_offset_ignored)
        let zero = values.get(field).is_none_or(|v| v.as_f64() == Some(0.0));
        reply[field] = if zero { json!({"enabled": false, "hint": hint}) } else { json!({"hint": clear}) };
    }
    let partner = if relation == Relation::WormDrive {
        None
    } else {
        let judged: Vec<(&str, &Option<GearType>, Result<(), SpecError>)> =
            PARTNER_TYPES.iter().map(|(name, t)| (*name, t, rules(relation, t.as_ref(), false))).collect();
        let offered: Vec<&str> = judged.iter().filter(|(_, _, v)| v.is_ok()).map(|(n, _, _)| *n).collect();
        if offered.is_empty() {
            return;
        }
        let default = if offered.contains(&"same") { "same" } else { offered[0] };
        let hint = reasons(judged.iter().filter_map(|(_, _, v)| v.as_ref().err().map(|e| e.reason.as_str())));
        reply["type"] = json!({"choices": offered, "default": default, "hint": hint});
        let current = text(values, "type", "same");
        match judged.iter().find(|(name, _, v)| *name == current && v.is_ok()) {
            Some((_, t, _)) => Some((*t).clone()),
            None => return,
        }
    };
    if relation != Relation::SameShaft {
        let by_ratio = rules(relation, partner.as_ref().and_then(Option::as_ref), true);
        let offered: &[&str] = if by_ratio.is_ok() { &["teeth", "ratio"] } else { &["teeth"] };
        let hint = by_ratio.err().map_or_else(String::new, |e| cut(&capitalised(&e.reason)));
        reply["size_by"] = json!({"choices": offered, "default": "teeth", "hint": hint});
    }
}

/// Edit Gear (the Create Gear form with the gear's id): every field an edit of the gear may not
/// change while it is linked ([`locks`]) greyed, saying why; Type offering only the types the
/// gear may become ([`type_rules`]), greyed when that is its own alone; a worm wheel's Wheel
/// offering the strong wheel only where `strong_wheel_for` passes; and where a new tooth count
/// moves the gear's partners, Teeth's hint says so.
fn edit_fields(design: &Design, id: &str, values: &Value, reply: &mut Value) {
    let Some(gear) = design.gears.get(id) else { return };
    let Some(old) = gear.spec.kind() else { return };
    let Some(ties) = design.edit_ties(id) else { return };
    let locked = locks(id, &old, &ties);
    for lock in &locked {
        for field in &crate::edit_rules::dialog_fields(lock.key, &old.gear_type) {
            if reply[*field].get("enabled").is_none() {
                reply[*field] = json!({"enabled": false, "hint": cut(&capitalised(&lock.reason))});
            }
        }
    }
    if reply["type"].get("enabled").is_none() {
        let judged: Vec<(&str, Result<(), SpecError>)> =
            GEAR_TYPES.iter().map(|(name, t)| (*name, type_rules(id, &old.gear_type, t, ties.on_shaft))).collect();
        let offered: Vec<&str> = judged.iter().filter(|(_, v)| v.is_ok()).map(|(n, _)| *n).collect();
        let hint = reasons(judged.iter().filter_map(|(_, v)| v.as_ref().err().map(|e| e.reason.as_str())));
        reply["type"] = if offered.len() > 1 { json!({"choices": offered, "hint": hint}) } else { json!({"enabled": false, "hint": hint}) };
    }
    if old.gear_type == GearType::WormWheel && reply["wheel_kind"].get("enabled").is_none() {
        let number = |key: &str| values.get(key).and_then(Value::as_f64);
        let starts = number("starts").map_or(gear.spec.starts.unwrap_or(1), |s| s as u32);
        let backlash = number("backlash").unwrap_or(gear.spec.backlash);
        reply["wheel_kind"] = match strong_wheel_for(starts, backlash) {
            Ok(()) => json!({"choices": ["strong", "plain"], "hint": ""}),
            Err(e) => json!({"choices": ["plain"], "default": "plain", "hint": cut(&capitalised(&e.reason))}),
        };
    }
    // a new tooth count moves the partners to fit (crate::follow), unless the teeth are locked; a
    // worm wheel's moves the wheel itself to its worm
    let moves = ties.meshes && !locked.iter().any(|l| l.key == "teeth");
    // first, so a hint cut to its limit keeps it
    if moves {
        if let Some(h) = reply["teeth"]["hint"].as_str().filter(|h| !h.is_empty()) {
            let lines: Vec<String> = std::iter::once(MOVES_THE_PARTNERS.to_string()).chain(h.split(crate::ratio::SEPARATOR).map(String::from)).collect();
            reply["teeth"]["hint"] = json!(join(&lines));
        }
    }
}

/// The end of Edit's Teeth hint for a gear whose partners a new tooth count moves.
pub const MOVES_THE_PARTNERS: &str = "A new tooth count moves the partners to fit";

/// Whether gear `id`'s shaft (it and the gears joined to it by shaft links) is turned by another
/// gear: a mesh link's `b` is on it, or a worm link's wheel, whichever end the link stores first
/// (SolidCraft's link always has the worm drive: a picked wheel is stored as `a`). Mate reads this
/// from SolidCraft's links on the axis joint, which the hook does not read (`mate::picked_ties`);
/// `the_hook_offers_what_mate_takes` holds the two to each other.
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
/// for the field the partner is sized with; Mate's own refusal ([`choice_rules`]) for a choice it
/// would refuse (a picked wheel's worm drive on Starts, where its pair is said).
fn mate_hint(design: &Design, values: &Value) -> Option<(&'static str, Vec<String>)> {
    let picked_id = picked_id(design, values)?;
    let picked_spec = &design.gears.get(picked_id.as_str())?.spec;
    let relation = text(values, "relation", "meshes");
    let same_shaft = relation == "same_shaft";
    let crossed = relation == "crossed";
    let worm_drive = relation == "worm_drive";
    let by_ratio = !same_shaft && text(values, "size_by", "teeth") == "ratio";
    let field = if by_ratio { "ratio" } else { "teeth" };
    let gear_type = text(values, "type", "same");
    let wheel_picked = picked_spec.kind().is_some_and(|k| crate::mate::takes_a_worm(&k.gear_type));
    if let (Some(kind), Some((_, r))) = (picked_spec.kind(), RELATIONS.iter().find(|(name, _)| *name == relation)) {
        let partner = PARTNER_TYPES.iter().find(|(name, _)| *name == gear_type).and_then(|(_, t)| t.as_ref()).filter(|_| !worm_drive);
        if let Err(e) = choice_rules(&picked_id, &kind, &design.hint_ties(&picked_id), *r, partner, by_ratio, "gear") {
            // a picked wheel's worm drive is sized by the worm's starts: said there
            let on = if worm_drive && wheel_picked && !by_ratio { "starts" } else { field };
            return Some((on, vec![capitalised(&e.reason)]));
        }
    }
    if worm_drive {
        return worm_drive_hint(design, &picked_id, values, by_ratio, if wheel_picked { "starts" } else { field });
    }
    let picked_ring = picked_spec.gear_type == "ring";
    let picked_rack = picked_spec.gear_type == "rack";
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
        let Some(r) = values.get("ratio").map_or(Some(1.0), Value::as_f64) else { return Some((field, Vec::new())) };
        // the partner's tooth range as Mate sizes it by ratio
        let relation = RELATIONS.iter().find(|(name, _)| *name == relation).map_or(Relation::Meshes, |(_, r)| *r);
        let partner_type = PARTNER_TYPES.iter().find(|(name, _)| *name == gear_type).and_then(|(_, t)| t.as_ref());
        let picked_type = picked_spec.kind().map_or(GearType::Spur, |k| k.gear_type);
        let range = crate::mate::ratio_partner(&picked_type, picked.teeth, relation, partner_type);
        match teeth_for_ratio_in(picked.teeth, r, &range) {
            Ok(z) => {
                lines.push(format!("Partner: {z} teeth"));
                z
            }
            Err(e) => return Some((field, vec![capitalised(&e.reason)])),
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

/// Mate Gear's Worm drive, its choices passed: the wheel for a picked worm, sized by its teeth
/// (40 when left out) or by the ratio to the worm's starts; the worm of `starts` for a picked worm
/// wheel or helical gear, said on `field` (Starts). The pair reads as wheel teeth : starts
/// whichever was picked.
fn worm_drive_hint(design: &Design, picked_id: &str, values: &Value, by_ratio: bool, field: &'static str) -> Option<(&'static str, Vec<String>)> {
    let picked = design.gears.get(picked_id)?.spec.wheel();
    let mut lines = Vec::new();
    let partner_teeth = match &*design.gears.get(picked_id)?.spec.gear_type {
        "worm" if by_ratio => {
            let Some(r) = values.get("ratio").map_or(Some(1.0), Value::as_f64) else { return Some((field, Vec::new())) };
            let range = crate::mate::wheel_teeth(&design.gears.get(picked_id)?.spec.worm_with_length());
            match teeth_for_ratio_in(picked.teeth, r, &range) {
                Ok(z) => {
                    lines.push(format!("Partner: {z} teeth"));
                    z
                }
                Err(e) => return Some((field, vec![capitalised(&e.reason)])),
            }
        }
        "worm" => match teeth(values) {
            Teeth::Absent => crate::params::WORM_WHEEL_TEETH,
            Teeth::Valid(z) => z,
            Teeth::Invalid => return Some((field, Vec::new())),
        },
        _ => {
            let starts = values.get("starts").map_or(Some(1), |v| v.as_u64().or_else(|| v.as_f64().filter(|f| f.fract() == 0.0).map(|f| f as u64)));
            match starts.filter(|s| (u64::from(WORM_STARTS_MIN)..=u64::from(WORM_STARTS_MAX)).contains(s)) {
                Some(s) => s as u32,
                None => return Some((field, Vec::new())),
            }
        }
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

/// Edit Gear of a worm pair, what an edit that moves the pair without a new thread (that one
/// [`rethread_lines`] says) moves, and how long a strong wheel takes. The gear that was mated (a
/// link's `b`) moves: along the other's axis when the other changes, along its own when it
/// changes itself (`crate::follow`). So a picked worm's new length moves its wheel along the worm
/// (a strong one takes `strong_wheel_edit_seconds`), and a worm mated to a picked wheel moves
/// itself (on Length); a strong wheel's new teeth or width calculate it again
/// (`strong_wheel_seconds`: built after its move, which then adds nothing), where it moves to when
/// it was mated, else its worm moves (on Teeth or Face width; this line first).
fn strong_wheel_time(design: &Design, id: &str, values: &Value, reply: &mut Value) {
    let Some(stored) = design.gears.get(id).map(|g| &g.spec) else { return };
    // each worm link: the other gear, and whether this one was mated (the link's `b`)
    let pairs: Vec<(&str, bool)> = design
        .rule_links()
        .filter(|l| l.kind == kinds::WORM && (l.a == id || l.b == id))
        .map(|l| if l.a == id { (&*l.b, false) } else { (&*l.a, true) })
        .collect();
    let number = |key: &str| values.get(key).and_then(Value::as_f64);
    match &*stored.gear_type {
        "worm" if number("worm_length").is_some_and(|l| l != stored.face_width) => {
            let lines: Vec<String> = pairs
                .iter()
                .filter_map(|&(w, mated)| {
                    let g = design.gears.get(w)?;
                    if mated {
                        return Some(format!("This worm moves along its axis to keep its middle on wheel {w}'s mid-plane"));
                    }
                    if g.spec.gear_type == "worm_wheel" && g.spec.wheel_kind == "strong" {
                        let wheel = GearSpec { gear_type: GearType::WormWheel, teeth: g.spec.teeth(), face_width: g.spec.face_width, ..GearSpec::default() };
                        return Some(format!("Wheel {w} moves along the worm: about {} s", strong_wheel_edit_seconds(&wheel, false)));
                    }
                    Some(format!("Gear {w} moves along the worm"))
                })
                .collect();
            if !lines.is_empty() {
                reply["worm_length"] = json!({"hint": join(&lines)});
            }
        }
        "worm_wheel" if stored.wheel_kind == "strong" && !pairs.is_empty() => {
            let teeth = match teeth(values) {
                Teeth::Valid(z) => z,
                _ => stored.teeth(),
            };
            let width = number("face_width").unwrap_or(stored.face_width);
            let field = if teeth != stored.teeth() { "teeth" } else if width != stored.face_width { "face_width" } else { return };
            let wheel = GearSpec { gear_type: GearType::WormWheel, teeth, face_width: width, ..GearSpec::default() };
            let seconds = strong_wheel_seconds(&wheel);
            let line = match pairs.iter().find(|(_, mated)| !mated) {
                Some((worm, _)) => format!("The strong wheel is calculated again: about {seconds} s; worm {worm} moves to fit"),
                None => format!("The strong wheel is calculated again where it moves to: about {seconds} s"),
            };
            let mut lines = vec![line];
            lines.extend(reply[field]["hint"].as_str().filter(|h| !h.is_empty()).map(|h| h.split(crate::ratio::SEPARATOR).map(String::from).collect::<Vec<_>>()).unwrap_or_default());
            reply[field] = json!({"hint": join(&lines)});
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
/// document included). Its `name` is the plugin's name as the design records it, which SolidCraft
/// writes when the plugin saves: Gearwright (a design last saved by Gears 0.3.0 or earlier says
/// Gears, 5 bytes fewer, so this counts the longer).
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
    json!({"blobs": [], "document": keep.0, "format": 1, "name": "Gearwright", "plugin": "gears", "plugin_format": 1,
           "plugin_version": env!("CARGO_PKG_VERSION"), "read_only": false})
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
    // with the relation and teeth the entry was given (the hook's defaults among them)
    params.get("probe").map(|p| json!({"probe": p, "relation": params.get("relation"), "teeth": params.get("teeth"), "wheel_kind": params.get("wheel_kind")}))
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

/// Holds a hook reply for `entry` with the dialog's `values` to SolidCraft's rules (plugins.md,
/// "Computed fields"; commands.md, "The dialog hook"), for the tests: each patch names a field of
/// the entry's schema and only `hint` (one printable line of at most [`HINT_MAX`] bytes),
/// `enabled` (only ever false: the hook never enables what the schema greys), `choices` (an
/// ordered subset of the options the schema's own conditions offer with those values, never
/// empty) and `default` (one of the choices, or of the field's options, of the field's type).
#[cfg(test)]
pub(crate) fn check_reply(entry: &str, values: &Value, reply: &Value) {
    let manifest: Value = serde_json::from_str(include_str!("../../../gears/plugin.json")).unwrap();
    let schema = manifest["runtime"]["entries"].as_array().unwrap().iter().find(|e| e["name"] == entry).unwrap();
    let props = schema["input_schema"]["properties"].as_object().unwrap();
    let held = crate::params::tests::held(props, values.as_object().unwrap_or(&serde_json::Map::new()));
    for (field, patch) in reply.as_object().unwrap() {
        let property = props.get(field).unwrap_or_else(|| panic!("{entry} has no field {field}: {reply}"));
        let patch = patch.as_object().unwrap();
        let options = crate::params::tests::available(props, &held, field);
        for (key, value) in patch {
            match key.as_str() {
                "hint" => {
                    let hint = value.as_str().unwrap();
                    assert!(hint.len() <= HINT_MAX && !hint.chars().any(char::is_control), "{field}: {hint}");
                }
                "enabled" => assert_eq!(value, &json!(false), "{field}: {patch:?}"),
                "choices" => {
                    let choices: Vec<&str> = value.as_array().unwrap().iter().map(|c| c.as_str().unwrap()).collect();
                    assert!(!choices.is_empty(), "{field}: {patch:?}");
                    let mut rest = options.iter();
                    for c in &choices {
                        assert!(rest.any(|o| o == c), "{field}: {c} is not offered by the schema with {held:?}, or out of order: {choices:?} of {options:?}");
                    }
                }
                "default" => {
                    match patch.get("choices") {
                        Some(choices) => assert!(choices.as_array().unwrap().contains(value), "{field}: {patch:?}"),
                        None if property.get("oneOf").is_some() => assert!(options.iter().any(|o| value == o), "{field}: {patch:?}"),
                        None => {}
                    }
                    let typed = match property["type"].as_str().unwrap() {
                        "number" => value.is_f64() || value.is_i64() || value.is_u64(),
                        "integer" => value.is_u64() || value.is_i64(),
                        "string" => value.is_string(),
                        "boolean" => value.is_boolean(),
                        _ => false,
                    };
                    assert!(typed, "{field}: {patch:?}");
                }
                _ => panic!("{field}: {key} is no patch SolidCraft takes"),
            }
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

    /// A `component.list {compact: true}` reply of the gears in `s` (a `storage.get` reply), each
    /// in its component with one body, but those in `gone` (deleted by hand).
    fn listing_without(s: &str, gone: &[&str]) -> String {
        let doc: Value = serde_json::from_str(s).unwrap();
        let components: Vec<Value> = doc["document"]["gears"]
            .as_object()
            .map(|g| g.iter().filter(|(id, _)| !gone.contains(&id.as_str())).collect::<Vec<_>>())
            .unwrap_or_default()
            .into_iter()
            .enumerate()
            .map(|(i, (_, r))| {
                json!({"bodies": 1, "id": 2 * i + 1, "name": r["component"], "occurrences": [{"grounded": false, "id": 2 * i + 2, "name": r["occurrence"], "parent": 0}], "parent": 0})
            })
            .collect();
        json!({"components": components}).to_string()
    }

    /// A `joint.list` reply of the gears and links in `s` as Gears makes them: each gear's axis
    /// joint (and its lock), and SolidCraft's coupling of each meshing link.
    fn joint_list(s: &str) -> String {
        let doc: Value = serde_json::from_str(s).unwrap();
        let gears = doc["document"]["gears"].as_object().cloned().unwrap_or_default();
        let mut names: Vec<String> = Vec::new();
        for r in gears.values() {
            for key in ["joint", "lock"] {
                if let Some(n) = r[key].as_str().filter(|n| !names.contains(&n.to_string())) {
                    names.push(n.to_string());
                }
            }
        }
        let id = |name: &str| names.iter().position(|n| n == name).map(|i| i as u64 + 1);
        let joints: Vec<Value> = names.iter().map(|n| json!({"id": id(n), "name": n})).collect();
        let links: Vec<Value> = doc["document"]["links"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|l| {
                let coupling = crate::store::coupling_of(l["kind"].as_str()?)?;
                let joint = |g: &str| gears.get(g).and_then(|r| id(r["joint"].as_str()?));
                let (mut a, mut b) = (l["a"].as_str()?, l["b"].as_str()?);
                // SolidCraft's worm link starts at the worm, whichever gear was picked
                if gears.get(b).is_some_and(|r| r["spec"]["type"] == "worm") {
                    std::mem::swap(&mut a, &mut b);
                }
                Some(json!({"a": joint(a)?, "b": joint(b)?, "coupling": {"type": coupling}}))
            })
            .collect();
        json!({"joints": joints, "links": links}).to_string()
    }

    fn listing(s: &str) -> String {
        listing_without(s, &[])
    }

    fn mate(values: Value, s: &str) -> Value {
        let reply = update_fields("mate", &values, s, Some(&listing(s)), &mut || Some(joint_list(s)));
        check_reply("mate", &values, &reply);
        reply
    }

    fn edit(values: Value, s: &str) -> Value {
        let reply = update_fields("create", &values, s, Some(&listing(s)), &mut || Some(joint_list(s)));
        check_reply("create", &values, &reply);
        reply
    }

    fn hint(reply: &Value, field: &str) -> String {
        reply[field]["hint"].as_str().unwrap_or_else(|| panic!("no hint on {field}: {reply}")).to_string()
    }

    /// The size fields of a reply (Teeth and Ratio), the hints of the pair and the train.
    fn sizes(reply: &Value) -> Value {
        json!({"teeth": reply["teeth"], "ratio": reply["ratio"]})
    }

    /// Create Gear's types without the worm wheel, as the hook offers them for a new gear.
    fn create_types() -> Value {
        json!({"type": {"choices": ["spur", "helical", "herringbone", "double_helical", "ring", "rack", "worm"]}})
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
            "A new tooth count moves the partners to fit · Pair g2 → g3: 38 : 20 = 1.9 : 1 · Whole train g1 → g3: 1.9 : 1, g3 turns the same way as g1 · g1 turns 1.9 times for each turn of g3"
        );
        // the new teeth in the dialog, also as a number with no fraction
        for teeth in [json!(30), json!(30.0)] {
            let h = hint(&edit(json!({"gear_id": "g3", "teeth": teeth}), &s), "teeth");
            assert!(h.starts_with("A new tooth count moves the partners to fit · Pair g2 → g3: 30 : 20 = 1.5 : 1 · Whole train g1 → g3: 1.5 : 1"), "{h}");
        }
        // the middle gear is an idler: both its pairs, the train unchanged
        assert_eq!(
            hint(&edit(json!({"gear_id": "g2", "teeth": 40}), &s), "teeth"),
            "A new tooth count moves the partners to fit · Pair g1 → g2: 40 : 20 = 2 : 1 · Pair g2 → g3: 38 : 40 = 1 : 1.053 · Whole train g1 → g3: 1.9 : 1, g3 turns the same way as g1 · g1 turns 1.9 times for each turn of g3"
        );
        // a cleared field, or one that is not a whole tooth count: the hint cleared
        for teeth in [Value::Null, json!(30.5), json!(2), json!("30")] {
            assert_eq!(edit(json!({"gear_id": "g3", "teeth": teeth}), &s)["teeth"], json!({"hint": ""}), "{teeth}");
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
            h.starts_with("A new tooth count moves the partners to fit · Pair g1 → g2: 38 : 20 = 1.9 : 1 · Pair g1 → g3: 38 : 20 = 1.9 : 1 · Pair g1 → g4: 38 : 20 = 1.9 : 1 · and 6 more · Whole train g1 → g2: 1.9 : 1"),
            "{h}"
        );
        assert!(h.starts_with("A new tooth count moves the partners to fit · Pair g1 → g2"), "{h}");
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
        assert!(reads_components("mate", &json!({"gear_id": "g1"})));
        assert_eq!(empty_reply("mate", &json!({})), mate_says("teeth", ""));
        assert_eq!(empty_reply("create", &json!({"gear_id": "g1"})), json!({"teeth": {"hint": ""}}));
        assert_eq!(empty_reply("create", &json!({})), create_types());
        assert_eq!(empty_reply("list", &json!({})), json!({}));
    }

    #[test]
    fn create_without_links_says_nothing() {
        let s = storage(&[("g1", json!({"teeth": 20}))], &[]);
        assert_eq!(update_fields("create", &json!({"teeth": 30}), &s, None, &mut || None), create_types());
        assert_eq!(edit(json!({"gear_id": "g1", "teeth": 30}), &s)["teeth"], json!({"hint": ""}));
        assert_eq!(update_fields("create", &json!({"teeth": 30}), r#"{"document": null}"#, None, &mut || None), create_types());
        assert_eq!(update_fields("list", &json!({}), &owner(), None, &mut || None), json!({}));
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
        let reply = update_fields("create", &json!({"gear_id": "g3", "teeth": 38}), &s, Some(&list), &mut || None);
        check_reply("create", &json!({"gear_id": "g3", "teeth": 38}), &reply);
        // (98, 0, 0) turned to (0, 98, 0), then moved to (5, 98, 0): as Edit's form shows it
        assert_eq!((&reply["pos_x"], &reply["pos_y"], &reply["pos_z"], &reply["axis"]),
                   (&json!({"default": 5.0}), &json!({"default": 98.0}), &json!({"default": 0.0}), &json!({"default": "Y"})));
        let record = record("g3", json!({"teeth": 38, "pos_x": 98, "axis": "Y"}));
        let frame = crate::frame::Frame::new([98.0, 0.0, 0.0], Axis::Y).transformed(&serde_json::from_value(turned.clone()).unwrap());
        let shown = crate::entries::shown_placement(&record, Some(&frame));
        assert_eq!(shown.origin, [5.0, 98.0, 0.0]);
        // an identity placement leaves out its transform: the saved position
        let list = json!({"components": [{"name": "C g3", "occurrences": [{"id": 9, "name": "C g3:1"}]}]}).to_string();
        let reply = update_fields("create", &json!({"gear_id": "g3"}), &s, Some(&list), &mut || None);
        assert_eq!(reply["pos_x"], json!({"default": 98.0}));
        // its placement not found, or found twice: no position default
        for list in [json!({"components": []}), json!({"components": [
            {"name": "C g3", "occurrences": [{"name": "C g3:1"}]}, {"name": "C g3", "occurrences": [{"name": "C g3:1"}]}]})]
        {
            let reply = update_fields("create", &json!({"gear_id": "g3"}), &s, Some(&list.to_string()), &mut || None);
            assert!(reply.get("pos_x").is_none(), "{reply}");
        }
        // among many components of any kind, also printed with spaces: only g3's placement is read
        let mut components: Vec<Value> = (0..2000).map(|i| json!({"name": format!("Part {i}"), "occurrences": [{"id": 100 + i, "name": format!("Part {i}:1"),
            "transform": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [7.0, 0.0, 0.0, 1.0]]}]})).collect();
        components.insert(1000, json!({"name": "C g3", "occurrences": [{"grounded": false, "id": 9, "name": "C g3:1", "parent": 0, "transform": turned}]}));
        let list = json!({"components": components});
        for text in [list.to_string(), serde_json::to_string_pretty(&list).unwrap()] {
            assert!(text.len() > 200_000);
            let reply = update_fields("create", &json!({"gear_id": "g3"}), &s, Some(&text), &mut || None);
            assert_eq!((&reply["pos_x"], &reply["pos_y"]), (&json!({"default": 5.0}), &json!({"default": 98.0})));
        }
        // the name only as a component's, or as another key's value: not a placement
        let list = json!({"components": [{"name": "C g3:1", "occurrences": []}, {"name": "x", "note": "C g3:1", "occurrences": []}]}).to_string();
        assert!(update_fields("create", &json!({"gear_id": "g3"}), &s, Some(&list), &mut || None).get("pos_x").is_none());
        // a gear with no mesh still gets its position
        let s = storage(&[("g1", json!({"teeth": 20, "pos_z": -4}))], &[]);
        let list = json!({"components": [{"name": "C g1", "occurrences": [{"name": "C g1:1"}]}]}).to_string();
        let reply = update_fields("create", &json!({"gear_id": "g1"}), &s, Some(&list), &mut || None);
        assert_eq!((&reply["teeth"], &reply["pos_z"]), (&json!({"hint": ""}), &json!({"default": -4.0})));
    }

    #[test]
    fn mate_on_the_owners_train() {
        let s = owner();
        let pick = json!([{"type": "body", "name": "g3 Gear"}]);
        assert_eq!(
            sizes(&mate(json!({"gear": pick, "teeth": 19}), &s)),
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
            sizes(&reply),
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
        // a spur gear has no crossed partner: Mate's refusal
        assert_eq!(one(json!({"relation": "crossed", "teeth": 30})), "Crossed axes need two helical gears");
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
            "This pair: 40 : 1, the worm turns 40 times for each turn of the wheel · Whole train g1 → g2: 40 : 1 · g1 turns 40 times for each turn of g2 · This worm covers wheels of up to 50 teeth; a longer worm takes more"
        );
        // a one-start worm keeps the strong wheel: its time on Run (the default width, 12 mm, 3 planes)
        assert_eq!(
            reply["wheel_kind"],
            json!({"choices": ["strong", "plain"], "hint": "Run calculates the strong wheel, about 50 s for 40 teeth; the preview shows the plain one"})
        );
        assert_eq!(worm(json!({"wheel_kind": "plain"}))["wheel_kind"], json!({"choices": ["strong", "plain"], "hint": ""}));
        assert!(hint(&worm(json!({"teeth": 30})), "teeth").starts_with("This pair: 30 : 1, the worm turns 30 times"));
        assert_eq!(
            hint(&worm(json!({"size_by": "ratio", "ratio": 50})), "ratio"),
            "Partner: 50 teeth · This pair: 50 : 1, the worm turns 50 times for each turn of the wheel · Whole train g1 → g2: 50 : 1 · g1 turns 50 times for each turn of g2"
        );
        // a worm in another relation: Mate's refusal
        assert_eq!(hint(&worm(json!({"relation": "meshes"})), "teeth"), "A worm meshes only with its wheel: use Worm drive");
        // (the relation moves to Worm drive: the wheel is worked out for it)
        assert_eq!(worm(json!({"relation": "meshes"}))["wheel_kind"]["choices"], json!(["strong", "plain"]));
        // a two-start worm: the plain wheel by default, and why
        let s2 = storage(&[("g1", json!({"type": "worm", "starts": 2}))], &[]);
        let reply = mate(json!({"gear_id": "g1", "relation": "worm_drive"}), &s2);
        assert!(hint(&reply, "teeth").starts_with("This pair: 40 : 2 = 20 : 1"), "{reply}");
        assert_eq!(
            reply["wheel_kind"],
            json!({"choices": ["plain"], "default": "plain", "hint": "The strong wheel is made for 1-start worms: choose the plain wheel, or a worm of 1 start"})
        );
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
        // what the picked wheel sets is greyed and says so, and what the picked worm sets
        let reply = mate(json!({"gear_id": "g3", "relation": "worm_drive"}), &s3);
        for field in ["teeth", "wheel_kind", "own_face_width", "face_width"] {
            assert_eq!(reply[field], json!({"enabled": false, "hint": SET_BY_THE_PICKED_WHEEL}), "{field}: {reply}");
        }
        let reply = mate(json!({"gear_id": "g1", "relation": "worm_drive"}), &s3);
        for field in ["starts", "worm_length"] {
            assert_eq!(reply[field], json!({"enabled": false, "hint": SET_BY_THE_PICKED_WORM}), "{field}: {reply}");
        }
        // a picked wheel has its teeth: by ratio, Mate's refusal
        let reply = mate(json!({"gear_id": "g3", "relation": "worm_drive", "size_by": "ratio", "ratio": 40}), &s3);
        assert_eq!(reply["ratio"]["hint"], "The wheel has its teeth: choose the worm's starts");
        // a gear another gear drives gets no worm: Mate's refusal on Starts
        let s4 = storage(&[("g1", json!({"type": "helical", "teeth": 40})), ("g2", json!({"type": "helical", "teeth": 40, "pos_x": 80}))], &[("g1", "g2", "gear")]);
        assert_eq!(hint(&mate(json!({"gear_id": "g2", "relation": "worm_drive"}), &s4), "starts"), capitalised(&crate::mate::driven_wheel("g2")));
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
            "This pair: 40 : 1, the worm turns 40 times for each turn of the wheel · Whole train g1 → g2: 40 : 1 · g1 turns 40 times for each turn of g2 · This worm covers wheels of up to 50 teeth; a longer worm takes more"
        );
        assert_eq!(reply["starts"], json!({"enabled": false, "hint": SET_BY_THE_PICKED_WORM}));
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
        assert_eq!(reply["worm_diameter"], json!({"hint": "Lead 6.283 mm, lead angle 5.71°", "default": 20.0}));
        let reply = empty_reply("create", &json!({"type": "worm", "module": 1.5}));
        assert_eq!(reply["worm_diameter"]["default"], 15.0);
        assert_eq!(reply["worm_diameter"]["hint"], "Lead 4.712 mm, lead angle 5.71°");
        assert_eq!(empty_reply("create", &json!({"type": "spur"})), create_types());
        assert_eq!(update_fields("create", &json!({"type": "worm"}), "{}", None, &mut || None)["worm_diameter"]["default"], 20.0);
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
        assert!(hint(&edit(json!({"gear_id": "g2", "teeth": 44}), &s), "teeth").starts_with("The strong wheel is calculated again where it moves to: about 55 s · Pair g1 → g2"));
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
        // refused by Mate in gear-math's words
        for (gear, kind, words) in [
            ("g3", "ring", "Only spur and helical gears mesh with a rack in this version"),
            ("g3", "rack", "Only spur and helical gears mesh with a rack in this version"),
            ("g2", "rack", "A ring gear meshes with a spur, helical or herringbone pinion inside it"),
        ] {
            assert_eq!(say(json!({"gear_id": gear, "type": kind})), words, "{gear} {kind}");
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
        // g3 turns on g1's axis joint, locked to it, as Mate makes a gear on a shaft
        let mut doc: Value = serde_json::from_str(&s).unwrap();
        doc["document"]["gears"]["g3"]["joint"] = json!("g1 Axis");
        doc["document"]["gears"]["g3"]["lock"] = json!("g3 Shaft");
        let s = doc.to_string();
        assert_eq!(hint(&mate(json!({"gear_id": "g3", "relation": "worm_drive"}), &s), "starts"), capitalised(&crate::mate::driven_wheel("g3")));
        assert_eq!(hint(&mate(json!({"gear_id": "g1", "relation": "worm_drive"}), &s), "starts"), "Gear g1 already has its worm g2");
    }

    /// Mate's choices for each kind of picked gear: the relations, the partner types for Meshes
    /// with, the sizing, and the worm drive's fields the pick sets, greyed.
    #[test]
    fn mate_offers_only_what_the_picked_gear_takes() {
        let s = storage(
            &[
                ("g1", json!({"teeth": 20})),
                ("g2", json!({"type": "helical", "module": 1.990074, "teeth": 40, "helix_angle": 5.710593, "bore_type": "none", "pos_x": 100})),
                ("g3", json!({"type": "ring", "form": "straight", "teeth": 60, "pos_x": 200})),
                ("g4", json!({"type": "rack", "form": "straight", "teeth": 20, "pos_x": 300})),
                ("g5", json!({"type": "worm", "pos_x": 400})),
                ("g6", json!({"type": "worm", "starts": 2, "pos_x": 500})),
                ("g7", json!({"type": "worm_wheel", "teeth": 40, "face_width": 12, "pos_x": 450})),
                ("g8", json!({"type": "worm_wheel", "teeth": 40, "face_width": 12, "pos_x": 600})),
                ("g9", json!({"type": "helical", "teeth": 30, "pos_x": 700})),
            ],
            &[("g5", "g7", "worm"), ("g1", "g9", "gear")],
        );
        let choices = |id: &str, extra: Value| {
            let mut values = json!({"gear_id": id});
            values.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            let reply = mate(values, &s);
            let field = |f: &str| reply[f]["choices"].clone();
            (field("relation"), field("type"), field("size_by"), reply)
        };
        let (relation, types, sizes, reply) = choices("g1", json!({}));
        assert_eq!((relation, types, sizes), (json!(["meshes", "same_shaft"]), json!(["same", "spur", "ring", "rack"]), json!(["teeth", "ratio"])));
        assert_eq!(reply["rack_offset"], json!({"enabled": false, "hint": FOR_A_PICKED_RACK}));
        assert_eq!(reply["relation"]["default"], "meshes");
        // a helical gear: every relation; crossed takes a helical partner, a ring or rack none
        let (relation, types, _, _) = choices("g2", json!({}));
        assert_eq!((relation, types), (json!(["meshes", "crossed", "same_shaft", "worm_drive"]), json!(["same", "helical", "ring", "rack"])));
        assert_eq!(choices("g2", json!({"relation": "crossed"})).1, json!(["same", "helical"]));
        assert_eq!(choices("g2", json!({"relation": "same_shaft"})).1, json!(["same", "spur", "helical", "herringbone", "double_helical"]));
        // a ring takes a pinion of its form; a rack too, sized by teeth, placed along it
        let (relation, types, sizes, _) = choices("g3", json!({}));
        assert_eq!((relation, types, sizes), (json!(["meshes"]), json!(["same", "spur"]), json!(["teeth", "ratio"])));
        let (relation, types, sizes, reply) = choices("g4", json!({}));
        assert_eq!((relation, types, sizes), (json!(["meshes"]), json!(["same", "spur"]), json!(["teeth"])));
        assert_eq!(reply["angle"], json!({"enabled": false, "hint": PLACED_ALONG_THE_RACK}));
        // a worm: worm drive alone, its default; its starts and length greyed; strong for 1 start only
        let (relation, _, sizes, reply) = choices("g5", json!({"relation": "worm_drive"}));
        assert_eq!((relation, sizes), (json!(["worm_drive"]), json!(["teeth", "ratio"])));
        assert_eq!(reply["relation"]["default"], "worm_drive");
        assert_eq!(reply["wheel_kind"]["choices"], json!(["strong", "plain"]));
        for field in ["starts", "worm_length"] {
            assert_eq!(reply[field], json!({"enabled": false, "hint": SET_BY_THE_PICKED_WORM}));
        }
        assert_eq!(choices("g6", json!({"relation": "worm_drive"})).3["wheel_kind"]["choices"], json!(["plain"]));
        // a worm wheel with its worm: only a gear on its shaft, of a type of its own
        let (relation, types, _, _) = choices("g7", json!({"relation": "same_shaft"}));
        assert_eq!((relation, types), (json!(["same_shaft"]), json!(["spur", "helical", "herringbone", "double_helical"])));
        // without one: a worm too, sized by its starts, the wheel's fields greyed
        let (relation, _, sizes, reply) = choices("g8", json!({"relation": "worm_drive"}));
        assert_eq!((relation, sizes), (json!(["same_shaft", "worm_drive"]), json!(["teeth"])));
        for field in ["teeth", "wheel_kind", "own_face_width", "face_width"] {
            assert_eq!(reply[field], json!({"enabled": false, "hint": SET_BY_THE_PICKED_WHEEL}), "{field}");
        }
        // a helical gear another gear drives: no worm
        assert_eq!(choices("g9", json!({})).0, json!(["meshes", "crossed", "same_shaft"]));
        // nothing picked: nothing narrowed or greyed
        let reply = mate(json!({"relation": "worm_drive"}), &s);
        assert!(reply.as_object().unwrap().values().all(|p| p.get("choices").is_none() && p.get("enabled").is_none()), "{reply}");
    }

    /// Edit Gear: a gear's linked fields greyed with the rule's reason, the types it may become.
    #[test]
    fn edit_greys_what_its_links_lock() {
        let s = storage(
            &[
                ("g1", json!({"teeth": 20})),
                ("g2", json!({"teeth": 20, "pos_x": 40})),
                ("g3", json!({"type": "rack", "form": "straight", "teeth": 20, "pos_x": 100})),
                ("g4", json!({"type": "worm", "pos_x": 200})),
                ("g5", json!({"type": "worm_wheel", "teeth": 40, "face_width": 12, "pos_x": 250})),
            ],
            &[("g1", "g2", "gear"), ("g4", "g5", "worm")],
        );
        let reply = edit(json!({"gear_id": "g1"}), &s);
        for field in ["type", "module", "pressure_angle", "addendum", "dedendum", "backlash"] {
            assert_eq!(reply[field]["enabled"], false, "{field}: {reply}");
        }
        assert!(reply["module"]["hint"].as_str().unwrap().starts_with("Gear g1 meshes with g2, so its module cannot change"));
        assert!(reply["teeth"].get("enabled").is_none() && reply["teeth"]["hint"].as_str().unwrap().starts_with(MOVES_THE_PARTNERS));
        // a free rack stays a rack; a free spur becomes anything but a rack or a worm wheel
        assert_eq!(edit(json!({"gear_id": "g3"}), &s)["type"]["enabled"], false);
        let free = storage(&[("g1", json!({"teeth": 20}))], &[]);
        assert_eq!(edit(json!({"gear_id": "g1"}), &free)["type"]["choices"], json!(["spur", "helical", "herringbone", "double_helical", "ring", "worm"]));
        // a worm and its wheel: what they share; the wheel's starts and pitch diameter are its worm's
        let worm = edit(json!({"gear_id": "g4"}), &s);
        for field in ["type", "module", "hand", "thread_share", "backlash"] {
            assert_eq!(worm[field]["enabled"], false, "{field}: {worm}");
        }
        assert!(worm["starts"].get("enabled").is_none() && worm["worm_diameter"].get("enabled").is_none());
        let wheel = edit(json!({"gear_id": "g5"}), &s);
        for field in ["type", "starts", "worm_diameter", "thread_share"] {
            assert_eq!(wheel[field]["enabled"], false, "{field}: {wheel}");
        }
        assert_eq!(wheel["wheel_kind"]["choices"], json!(["strong", "plain"]));
        assert!(wheel["teeth"].get("enabled").is_none() && wheel["face_width"].get("enabled").is_none());
    }

    /// A script's Mate on a worm that leaves out the relation runs as Worm drive (the hook's
    /// default): the wheel's kind is worked out for it in the same reply, so a worm of 2 starts or
    /// one without backlash gets the plain wheel, not the schema's strong one.
    #[test]
    fn a_moved_relation_takes_its_wheel_kind_along() {
        let s = storage(&[("g1", json!({"type": "worm", "starts": 2})), ("g2", json!({"type": "worm", "backlash": 0, "pos_x": 100})), ("g3", json!({"type": "worm", "pos_x": 200}))], &[]);
        for id in ["g1", "g2"] {
            let reply = mate(json!({"gear_id": id, "relation": "meshes"}), &s);
            assert_eq!(reply["relation"]["default"], "worm_drive", "{reply}");
            assert_eq!((&reply["wheel_kind"]["choices"], &reply["wheel_kind"]["default"]), (&json!(["plain"]), &json!("plain")), "{id}: {reply}");
            assert_eq!(reply["starts"]["enabled"], false, "{reply}");
        }
        assert_eq!(mate(json!({"gear_id": "g3", "relation": "meshes"}), &s)["wheel_kind"]["choices"], json!(["strong", "plain"]));
    }

    /// The type list never leaves out the dialog's own Worm wheel (an Edit form of a wheel whose
    /// gear_id the hook does not see): Create's own refusal stays behind it.
    #[test]
    fn create_keeps_a_worm_wheel_it_holds() {
        assert!(empty_reply("create", &json!({"type": "worm_wheel"})).get("type").is_none());
        assert_eq!(empty_reply("create", &json!({"type": "helical"}))["type"]["choices"].as_array().unwrap().len(), 7);
    }

    /// Edit of a worm pair says what really moves: a picked worm made longer moves its wheel (a
    /// strong one's time said); a worm mated to a picked wheel moves itself, and no time is said;
    /// a picked strong wheel's teeth calculate it again where it stands, its worm moving.
    #[test]
    fn edit_says_which_gear_of_a_worm_pair_moves() {
        let picked_worm = storage(&[("g1", json!({"type": "worm"})), ("g2", json!({"type": "worm_wheel", "teeth": 40, "face_width": 12, "pos_x": 50}))], &[("g1", "g2", "worm")]);
        assert_eq!(hint(&edit(json!({"gear_id": "g1", "worm_length": 50}), &picked_worm), "worm_length"), "Wheel g2 moves along the worm: about 55 s");
        let picked_wheel = storage(&[("g1", json!({"type": "worm_wheel", "teeth": 40, "face_width": 12})), ("g2", json!({"type": "worm", "pos_x": 50}))], &[("g1", "g2", "worm")]);
        assert_eq!(
            hint(&edit(json!({"gear_id": "g2", "worm_length": 50}), &picked_wheel), "worm_length"),
            "This worm moves along its axis to keep its middle on wheel g1's mid-plane"
        );
        assert!(hint(&edit(json!({"gear_id": "g1", "teeth": 44}), &picked_wheel), "teeth").starts_with("The strong wheel is calculated again: about 55 s; worm g2 moves to fit"));
    }

    /// A hint over the limit is cut after a whole word (one line) or a whole line (several), so
    /// what comes first stays whole.
    #[test]
    fn a_long_hint_is_cut_at_a_boundary() {
        let long = "word ".repeat(300);
        let cut_text = cut(&long);
        assert!(cut_text.len() <= HINT_MAX && cut_text.ends_with("word...") , "{cut_text}");
        let lines: Vec<String> = (0..60).map(|i| if i == 0 { "first".to_string() } else { format!("a line of a hint that is long enough, number {i}") }).collect();
        let joined = reasons(lines.iter().map(String::as_str));
        assert!(joined.starts_with("First · A line") && joined.len() <= HINT_MAX && joined.ends_with(" more"), "{joined}");
    }

    /// Angle for a picked rack (and Offset along the rack for another gear) is greyed only while
    /// it holds 0: a value left in it stays open with a hint, so the person can clear it.
    #[test]
    fn a_greyed_field_holding_a_value_stays_open() {
        let s = storage(&[("g1", json!({"teeth": 20})), ("g2", json!({"type": "rack", "form": "straight", "teeth": 20, "pos_x": 100}))], &[]);
        assert_eq!(mate(json!({"gear_id": "g2"}), &s)["angle"], json!({"enabled": false, "hint": PLACED_ALONG_THE_RACK}));
        assert_eq!(mate(json!({"gear_id": "g2", "angle": 30}), &s)["angle"], json!({"hint": ANGLE_NOT_USED}));
        assert_eq!(mate(json!({"gear_id": "g1", "rack_offset": 0}), &s)["rack_offset"], json!({"enabled": false, "hint": FOR_A_PICKED_RACK}));
        assert_eq!(mate(json!({"gear_id": "g1", "rack_offset": 5}), &s)["rack_offset"], json!({"hint": OFFSET_NOT_USED}));
    }

    /// With nothing confirmed (no components or joints read) nothing is narrowed, but the hint
    /// still names the ties from the saved links: a wheel that has its worm says so under Worm drive.
    #[test]
    fn unconfirmed_ties_still_say_why() {
        let s = storage(&[("g1", json!({"type": "worm"})), ("g2", json!({"type": "worm_wheel", "teeth": 40, "face_width": 12, "pos_x": 50}))], &[("g1", "g2", "worm")]);
        let reply = update_fields("mate", &json!({"gear_id": "g2", "relation": "worm_drive"}), &s, None, &mut || None);
        assert_eq!(reply["starts"]["hint"], "Gear g2 already has its worm g1", "{reply}");
        assert!(reply["relation"]["choices"].as_array().unwrap().contains(&json!("worm_drive")), "{reply}");
    }

    /// A worm's length covers the default wheel: Create gives Length what Mate's 40-tooth wheel
    /// needs for the module and pitch diameter (40 at the turntable's, 55 at module 3), Mate's
    /// Teeth says how many teeth a picked worm covers, first when the dialog asks more, and a
    /// picked wheel's worm gets the length its teeth reach.
    /// Length's default is never under the schema's 40, which `covering_length` keeps.
    #[test]
    fn the_length_default_is_the_schemas_at_least() {
        let manifest: Value = serde_json::from_str(include_str!("../../../gears/plugin.json")).unwrap();
        for entry in manifest["runtime"]["entries"].as_array().unwrap().iter().filter(|e| e["name"] == "create" || e["name"] == "mate") {
            assert_eq!(entry["input_schema"]["properties"]["worm_length"]["default"], WORM_LENGTH);
        }
        assert_eq!(covering_length(10.0), 40.0);
        assert_eq!(empty_reply("create", &json!({"type": "worm", "module": 1.25}))["worm_length"]["default"], 40.0);
    }

    #[test]
    fn a_worm_is_long_enough_for_its_wheel() {
        let create = |values: Value| empty_reply("create", &values);
        assert_eq!(create(json!({"type": "worm"}))["worm_length"]["default"], 40.0);
        assert_eq!(create(json!({"type": "worm", "module": 2, "pressure_angle": 25}))["worm_length"]["default"], 40.0);
        let m3 = create(json!({"type": "worm", "module": 3, "pressure_angle": 25}));
        assert_eq!((&m3["worm_diameter"]["default"], &m3["worm_length"]["default"]), (&json!(30.0), &json!(55.0)));
        assert_eq!(m3["worm_length"]["hint"], "This worm covers wheels of up to 42 teeth; a longer worm takes more");
        let s = storage(&[("g1", json!({"type": "worm"})), ("g2", json!({"type": "helical", "module": 1.990074, "teeth": 40, "helix_angle": 5.710593, "bore_type": "none", "pos_x": 100}))], &[]);
        let worm = |teeth: u32| hint(&mate(json!({"gear_id": "g1", "relation": "worm_drive", "teeth": teeth}), &s), "teeth");
        assert!(worm(50).ends_with("This worm covers wheels of up to 50 teeth; a longer worm takes more"), "{}", worm(50));
        assert!(worm(51).starts_with("This worm, 40 mm long, covers wheels of up to 50 teeth: give it fewer teeth, or make the worm longer with Edit Gear · This pair: 51 : 1"), "{}", worm(51));
        let reply = mate(json!({"gear_id": "g2", "relation": "worm_drive"}), &s);
        assert_eq!(reply["worm_length"], json!({"default": 40.0, "hint": "The wheel's teeth reach 35.69 mm of the worm"}));
        // Starts is a number field: the app may send a whole count as 2.0, read as 2 (a wheel
        // whose worm was deleted, made for 2 starts)
        let s = storage(&[("g2", json!({"type": "worm_wheel", "starts": 2, "teeth": 40, "face_width": 12, "wheel_kind": "plain"}))], &[]);
        let by = |starts: Value| mate(json!({"gear_id": "g2", "relation": "worm_drive", "starts": starts}), &s)["worm_length"].clone();
        assert!(by(json!(2)).get("default").is_some(), "{}", by(json!(2)));
        assert_eq!(by(json!(2.0)), by(json!(2)));
        // one that is not whole gives no length
        assert!(by(json!(2.5)).get("default").is_none(), "{}", by(json!(2.5)));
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
            "A new tooth count moves the partners to fit · Pair g2 → g3: 38 : 20 = 1.9 : 1 · Whole train g2 → g3: 1.9 : 1, g3 turns the opposite way to g2 · g2 turns 1.9 times for each turn of g3"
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
        assert_eq!(update_fields("mate", &json!([1, 2]), &s, None, &mut || None), empty);
        assert_eq!(mate(json!({"gear": [{"type": "body", "name": "Body1"}]}), &s), empty);
        assert_eq!(update_fields("mate", &json!({"gear_id": "g1"}), r#"{"document": "x"}"#, None, &mut || None), empty);
        assert_eq!(update_fields("mate", &json!({"gear_id": "g1"}), r#"{"format": 9, "plugin_format": 1}"#, None, &mut || None), empty);
        // a ratio that cannot be read: no pair, but the choices of the picked gear
        assert_eq!(sizes(&mate(json!({"gear_id": "g1", "ratio": "x", "size_by": "ratio"}), &s)), empty);
        assert_eq!(update_fields("create", &json!({"gear_id": "g1"}), "not json", Some("not json"), &mut || None), json!({"teeth": {"hint": ""}}));
    }
}
