//! What an edit (a rebuild through `create` with `gear_id`) may change on a gear that is linked to
//! others, so that a mesh or a shaft made by Mate is never silently broken. A rebuild keeps the
//! gear's links, joints and partners as they are, except that a new tooth count or profile shift
//! on parallel axes moves the partners to fit ([`crate::follow`]), which these rules check first.

use crate::build::assembly::component_frame_from;
use crate::frame::{dot, Frame};
use crate::bounds::shapes_overlap;
use crate::mate::hub_height;
use crate::store::{kinds, Store, Untracked};
use gear_math::dims::cyl_dims;
use crate::mate::rack_offset_range;
use gear_math::internal::{check_internal_within, internal_geometry};
use gear_math::mesh::{check_external_within, parallel_geometry, PairRefusal};
use gear_math::mesh_check::{RunWork, RUN_WORK};
use gear_math::rack::{rack_length, rack_shear, rack_space_x};
use gear_math::rack_pair::{check_rack_within, rack_geometry, rack_holds_pinion_both_ways, rack_too_short, RackCause};
use gear_math::limits::STRONG_WHEEL_STARTS_MAX;
use gear_math::spec::{GearSpec, GearType, ShiftMode, SpecError, WheelKind};
use gear_math::warnings::warnings;
use gear_math::worm::{check_worm, lead_angle, mm, worm_geometry};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// The ids of the gears linked to gear `id` by a link of any kind, sorted, each once.
pub fn linked(store: &Store, id: &str) -> Vec<String> {
    let mut ids: Vec<String> = store
        .links
        .iter()
        .filter_map(|l| if l.a == id { Some(l.b.clone()) } else if l.b == id { Some(l.a.clone()) } else { None })
        .collect();
    ids.sort();
    ids.dedup();
    ids
}

/// Where each readable gear of `ids` now stands, from a `component.list` reply. An id that is
/// not a readable gear, or whose placement cannot be found there, is left out.
pub fn gear_frames(list: &Value, store: &Store, ids: &[String]) -> BTreeMap<String, Frame> {
    ids.iter()
        .filter_map(|id| Some((id.clone(), component_frame_from(list, id, store.gears.get(id)?).ok()?)))
        .collect()
}

/// "g2", "g2 and g3", "g2, g3 and g4".
fn joined(ids: &[String]) -> String {
    match ids {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// Whether an edit from `old` to `new` changes one locked field.
type Changes = fn(&GearSpec, &GearSpec) -> bool;

/// The profile shift a gear is built with (an automatic one resolved).
fn shift(s: &GearSpec) -> f64 {
    cyl_dims(s).x
}

/// The fields a meshing gear must keep, in the order of the rules, each with the test of whether
/// an edit changes it: the tooth shape both gears of a mesh share, and a ring's or rack's form.
/// [`locks`] applies this list, and the manual's Editing linked gears page lists it.
///
/// The tooth count and the profile shift ([`MOVING_FIELDS`]) are not locked: they set the
/// centre distance, and the partners move to fit ([`crate::follow`]). A rack's tooth count is
/// its length (its spaces stay at k p from its start, and the rack and pinion coupling holds the
/// pinion's radius, not the rack's teeth): [`check_edit`] keeps each pinion over it instead.
/// Both stay locked on a gear with a crossed mate, or with a coupling no stored link explains (no
/// partner is known to move, and no pinion to keep over a rack).
pub(crate) const LOCKED_FIELDS: [(&str, Changes); 10] = [
    ("type", |old, new| old.gear_type != new.gear_type),
    ("form", |old, new| old.form != new.form),
    ("module", |old, new| old.module != new.module),
    ("pressure_angle", |old, new| old.pressure_angle_deg != new.pressure_angle_deg),
    ("helix_angle", |old, new| old.helix_angle_deg != new.helix_angle_deg),
    ("hand", |old, new| old.hand != new.hand),
    ("addendum", |old, new| old.addendum != new.addendum),
    ("dedendum", |old, new| old.dedendum != new.dedendum),
    ("backlash", |old, new| old.print.backlash != new.print.backlash),
    ("groove_width", |old, new| old.gear_type == GearType::DoubleHelical && old.groove_width != new.groove_width),
];

/// The fields a meshing gear may change on parallel axes, its partners moving to fit: its tooth
/// count and its effective profile shift (the manual's Editing linked gears page lists them).
pub(crate) const MOVING_FIELDS: [(&str, Changes); 2] = [
    ("teeth", |old, new| old.teeth != new.teeth),
    ("profile_shift", |old, new| (shift(old) - shift(new)).abs() > 1e-9),
];

/// The fields a worm and its wheel (a gear with a `worm` link, either end) must keep, each with
/// the test of whether an edit changes it: what the two share (the wheel is made for its worm's
/// thread). [`check_edit`] applies this list; on a worm wheel its `starts` and `worm_diameter`
/// are its worm's too, and on a helical gear made with Create that a worm meshes with its
/// `helix_angle` (the worm's lead angle). What may change moves the pair to fit
/// ([`crate::follow`]): the wheel's teeth and width, the worm's starts, pitch diameter and length
/// (a new thread rebuilds the wheel, [`rethreaded_wheels`]).
pub(crate) const WORM_LOCKED_FIELDS: [(&str, Changes); 8] = [
    ("type", |old, new| old.gear_type != new.gear_type),
    ("module", |old, new| old.module != new.module),
    ("pressure_angle", |old, new| old.pressure_angle_deg != new.pressure_angle_deg),
    ("hand", |old, new| old.hand != new.hand),
    ("addendum", |old, new| old.addendum != new.addendum),
    ("dedendum", |old, new| old.dedendum != new.dedendum),
    ("backlash", |old, new| old.print.backlash != new.print.backlash),
    ("thread_share", |old, new| old.thread_share != new.thread_share),
];

/// What the edit rules read of gear `id`'s place in the design: its links and its shaft. Made
/// from the stored data ([`EditTies::of`]) by an edit, and from the same data by the dialog hook
/// (`crate::dialog`), which has no joints to read: its `untracked` is always None.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct EditTies {
    /// Its axis joint (a rack's slider).
    pub joint: String,
    /// The gears it meshes with (a link of any kind but `shaft`), sorted.
    pub mates: Vec<String>,
    /// Whether it meshes otherwise than with a worm (a link of any kind but `shaft` and `worm`).
    pub meshes: bool,
    /// The other gear of each of its `worm` links, in link order.
    pub worm_partners: Vec<String>,
    /// Its first mesh link, in link order, whose partner a change of teeth cannot move: that
    /// partner, and whether the link is crossed (else of a kind this version does not know).
    pub fixed: Option<(String, bool)>,
    /// Whether it is on a shaft with another gear (locked to one, owning one, or in a shaft link).
    pub on_shaft: bool,
    /// A gear link SolidCraft holds on its joint that no stored link explains.
    pub untracked: Option<Untracked>,
}

impl EditTies {
    /// Gear `id`'s ties in `store`.
    pub(crate) fn of(store: &Store, id: &str) -> EditTies {
        let joint = store.gears.get(id).map(|r| r.joint.clone()).unwrap_or_default();
        let shared = store.gears.get(id).is_some_and(|r| r.lock.is_some()) || !store.shaft_members(id).is_empty();
        let untracked = store.untracked.iter().find(|u| u.joints.contains(&joint)).cloned();
        let links = store.links.iter().map(|l| (l.a.as_str(), l.b.as_str(), l.kind.as_str()));
        EditTies::from_links(id, joint, links, shared, untracked)
    }

    /// Gear `id`'s ties from its axis `joint`, the design's links (`a`, `b`, kind, in stored
    /// order), whether it shares its joint with another gear (`shared`: locked to one, or owning
    /// one) and the untracked link on its joint.
    pub(crate) fn from_links<'a>(
        id: &str,
        joint: String,
        links: impl Iterator<Item = (&'a str, &'a str, &'a str)>,
        shared: bool,
        untracked: Option<Untracked>,
    ) -> EditTies {
        let mut ties = EditTies { joint, on_shaft: shared, untracked, ..EditTies::default() };
        for (a, b, kind) in links {
            let other = if a == id { b } else if b == id { a } else { continue };
            match kind {
                kinds::SHAFT => ties.on_shaft = true,
                kinds::WORM => ties.worm_partners.push(other.to_string()),
                _ => ties.meshes = true,
            }
            if kind != kinds::SHAFT {
                ties.mates.push(other.to_string());
                if ties.fixed.is_none() && ![kinds::GEAR, kinds::INTERNAL, kinds::RACK, kinds::WORM].contains(&kind) {
                    ties.fixed = Some((other.to_string(), kind == kinds::CROSSED));
                }
            }
        }
        ties.mates.sort();
        ties
    }
}

/// A value an edit of a linked gear may not change: its rule key (a key of [`LOCKED_FIELDS`],
/// [`MOVING_FIELDS`], [`WORM_LOCKED_FIELDS`], or a worm wheel's `starts` and `worm_diameter`, a
/// worm's helical wheel's `helix_angle`, a meshing herringbone's `face_width`), why, and the test of
/// whether an edit changes it.
pub(crate) struct Lock {
    pub key: &'static str,
    pub reason: String,
    changes: Changes,
}

impl Lock {
    pub(crate) fn changes(&self, old: &GearSpec, new: &GearSpec) -> bool {
        (self.changes)(old, new)
    }
}

/// Why Edit refuses to make another gear a worm wheel.
pub(crate) const NOT_INTO_WORM_WHEEL: &str = "a worm wheel is made by Mate Gear from its worm (relation Worm drive): \
     another gear cannot be changed into one";

/// The dialog fields that show a rule key of the edit rules for a gear of `gear_type`: the shift
/// is its mode and its amount (named by a refusal when the shift is manual, [`check_edit`]); a
/// worm's teeth are its starts, its helix its pitch diameter's lead angle (a wheel's too) and its
/// face width its length; any other key is its own field. The dialog hook greys them.
pub(crate) fn dialog_fields(key: &'static str, gear_type: &GearType) -> Vec<&'static str> {
    match (key, gear_type) {
        ("profile_shift", _) => vec!["profile_shift_mode", "profile_shift"],
        ("teeth", GearType::Worm) => vec!["starts"],
        ("helix_angle", GearType::Worm | GearType::WormWheel) => vec!["worm_diameter"],
        ("face_width", GearType::Worm) => vec!["worm_length"],
        _ => vec![key],
    }
}

/// The type rules of an edit of gear `id` from `old` to `new` (on a shaft or not): a worm wheel is
/// made by Mate only; the joint is kept, and a rack slides where every other gear turns; a ring
/// has no bore, so it is on no shaft; no worm or worm wheel shares a shaft in this version. A
/// linked gear's type is also locked ([`locks`]).
pub(crate) fn type_rules(id: &str, old: &GearType, new: &GearType, on_shaft: bool) -> Result<(), SpecError> {
    let refuse = |reason: String| Err(SpecError { field: "type", reason });
    if *new == GearType::WormWheel && *old != GearType::WormWheel {
        return refuse(NOT_INTO_WORM_WHEEL.into());
    }
    let rack = |t: &GearType| *t == GearType::Rack;
    if rack(old) != rack(new) {
        return refuse(format!(
            "a rack slides on a slider joint and every other gear turns on a revolute joint, so gear {id} cannot change \
             to or from a rack: create a new gear instead"
        ));
    }
    let ring = |t: &GearType| *t == GearType::Ring;
    if ring(old) != ring(new) && on_shaft {
        return refuse(format!("gear {id} is on a shaft, and a ring gear cannot be on a shaft, so its type cannot change to or from ring"));
    }
    let worm = |t: &GearType| matches!(t, GearType::Worm | GearType::WormWheel);
    if worm(new) && !worm(old) && on_shaft {
        let what = if *new == GearType::Worm { "a worm" } else { "a worm wheel" };
        return refuse(format!("gear {id} is on a shaft with another gear, and in this version {what} cannot share a shaft"));
    }
    Ok(())
}

/// What an edit of gear `id` (now `old`) may not change while it is linked as `ties` says, in the
/// order the rules judge them, each with why ([`check_edit`] refuses the first one an edit
/// changes; the dialog hook greys them):
///
/// - a worm and its wheel keep what they share ([`WORM_LOCKED_FIELDS`]); a worm wheel its worm's
///   starts and pitch diameter, a helical gear made with Create its helix angle (its worm's lead
///   angle);
/// - a gear that meshes otherwise, or has a gear link no stored link explains, keeps its tooth
///   shape ([`LOCKED_FIELDS`]); its teeth and shift ([`MOVING_FIELDS`]) too when no follow can
///   move its partners (a crossed mate, a link of a kind this version does not know, an untracked
///   link); a meshing herringbone or double helical gear (a herringbone ring too) its face width.
pub(crate) fn locks(id: &str, old: &GearSpec, ties: &EditTies) -> Vec<Lock> {
    let mut out = Vec::new();
    let mut lock = |key: &'static str, reason: String, changes: Changes| out.push(Lock { key, reason, changes });
    if !ties.worm_partners.is_empty() {
        let others = &ties.worm_partners;
        for (field, changes) in WORM_LOCKED_FIELDS {
            let reason = if old.gear_type == GearType::Worm {
                format!(
                    "gear {id} is the worm of {}, which is made for it, so its {} cannot change; its starts, pitch diameter, length and centre features can",
                    wheels_words(others),
                    field.replace('_', " ")
                )
            } else {
                format!(
                    "gear {id} is the wheel of worm {}, made for it, so its {} cannot change; its teeth, width, kind and centre features can",
                    joined(others),
                    field.replace('_', " ")
                )
            };
            lock(field, reason, changes);
        }
        if old.gear_type == GearType::WormWheel {
            let reason = format!(
                "the starts and pitch diameter of wheel {id} are its worm's: edit worm {} and the wheel is made for it again",
                joined(others)
            );
            lock("starts", reason.clone(), |old, new| old.worm_starts != new.worm_starts);
            lock("worm_diameter", reason, |old, new| old.worm_diameter != new.worm_diameter);
        }
        if old.gear_type == GearType::Helical {
            let reason = format!("gear {id}'s helix angle is the lead angle of its worm {}, so it cannot change", joined(others));
            lock("helix_angle", reason, |old, new| old.helix_angle_deg != new.helix_angle_deg);
        }
    }
    if !ties.meshes && ties.untracked.is_none() {
        return out;
    }
    let mates = joined(&ties.mates);
    let keeps = |field: &str| {
        format!(
            "gear {id} meshes with {mates}, so its {} cannot change; face width, centre features, body style and the other print settings can",
            field.replace('_', " ")
        )
    };
    // A gear link SolidCraft holds on this gear's axis joint that no stored link explains (its
    // mate was deleted by hand) is taken as a mesh mate.
    let untracked_keeps = |u: &Untracked, field: &str| {
        let joint = &ties.joint;
        let other = if u.joints[0] == *joint { 1 } else { 0 };
        let kind = if u.coupling == "rack_pinion" { "a rack and pinion link" } else { "a gear link" };
        let own = if old.gear_type == GearType::Rack { "slider joint" } else { "axis joint" };
        format!(
            "gear {id}'s {own} {joint} has {kind} to {} (gear {}) that Gearwright does not track, so its {} cannot change: \
             delete that link in SolidCraft (joint.delete with its link index from joint.list), or delete the other gear's component and mate again",
            u.joints[other],
            u.gears[other],
            field.replace('_', " ")
        )
    };
    let because = |field: &str| match (ties.mates.is_empty(), &ties.untracked) {
        (true, Some(u)) => untracked_keeps(u, field),
        _ => keeps(field),
    };
    for (field, changes) in LOCKED_FIELDS {
        lock(field, because(field), changes);
    }
    // The teeth and shift move the partners, which only a stored link on a parallel axis (or a
    // worm's) can say how to do; a rack's tooth count is its length and moves nothing.
    for (field, changes) in MOVING_FIELDS {
        let reason = match (&ties.untracked, &ties.fixed) {
            (Some(u), _) => untracked_keeps(u, field),
            (None, Some((other, true))) => format!(
                "gear {id} meshes with gear {other} on a crossed axis, so its {} cannot change: Gearwright moves the partners of a changed gear \
                 only on parallel axes; delete gear {other}'s component, change gear {id} and mate again",
                field.replace('_', " ")
            ),
            (None, Some((_, false))) => keeps(field),
            (None, None) => continue,
        };
        lock(field, reason, changes);
    }
    if matches!(old.family(), GearType::Herringbone | GearType::DoubleHelical) {
        lock("face_width", because("face_width"), |old, new| old.face_width != new.face_width);
    }
    out
}

/// A wheel an edited worm's new thread rebuilds: its id, its new spec, and whether it was a
/// strong wheel made plain (the strong wheel is made for 1-start worms).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Rethreaded {
    pub gear: String,
    pub spec: GearSpec,
    pub made_plain: bool,
}

/// The wheels gear `id`'s edit to `new` must rebuild: when `id` is a worm whose thread (starts or
/// pitch diameter) changes, each worm wheel it drives (either end of a `worm` link), made for the
/// new thread: the worm's new starts, pitch diameter and lead angle as its helix, its own teeth,
/// width, kind and centre features, a strong wheel made plain when the worm now has more starts
/// than the strong wheel is made for. A helical gear made with Create keeps its helix angle, so it
/// stays only when the new thread has the same lead angle (then it needs no rebuild). Refused
/// (on `starts` or `worm_diameter`): a worm with more than one wheel (each would be rebuilt), a
/// wheel that also meshes with another gear (that gear's helix would no longer match the
/// wheel's), a gear on the wheel's shaft that meshes on (the wheel's move would carry that train),
/// a helical gear the new thread does not fit, a wheel whose
/// saved data cannot be read, and a wheel the new thread's rules refuse (its width, its teeth),
/// saying why.
pub(crate) fn rethreaded_wheels(store: &Store, id: &str, new: &GearSpec) -> Result<Vec<Rethreaded>, SpecError> {
    let Some(old) = store.gears.get(id).map(|r| &r.spec) else { return Ok(Vec::new()) };
    if old.gear_type != GearType::Worm || (old.worm_starts == new.worm_starts && old.worm_diameter == new.worm_diameter) {
        return Ok(Vec::new());
    }
    let field = if old.worm_starts != new.worm_starts { "starts" } else { "worm_diameter" };
    let what = if field == "starts" { "number of starts" } else { "pitch diameter" };
    let as_was = if field == "starts" { "leave the starts as they were" } else { "leave the pitch diameter as it was" };
    let refuse = |reason: String| Err(SpecError { field, reason });
    let worm_links: Vec<&crate::store::Link> = store.links.iter().filter(|l| l.kind == kinds::WORM && (l.a == id || l.b == id)).collect();
    // one wheel rebuilt at most: a strong wheel takes up to about 2 minutes
    if worm_links.len() > 1 {
        let wheels: Vec<String> = worm_links.iter().map(|l| if l.a == id { l.b.clone() } else { l.a.clone() }).collect();
        return refuse(format!(
            "gear {id} drives the wheels {}, and a new {what} would rebuild each of them: delete all but one wheel, or {as_was}",
            joined(&wheels)
        ));
    }
    let mut rebuilt = Vec::new();
    for link in worm_links {
        let w = if link.a == id { &link.b } else { &link.a };
        let Some(wheel) = store.gears.get(w) else {
            return refuse(format!("the saved data of its wheel gear {w} cannot be read, so the wheel cannot be made for a new thread: {as_was}"));
        };
        // the gears on the wheel's shaft that mesh on would be carried by the wheel's move
        let carried: Vec<(String, String)> = store
            .shaft_members(w)
            .into_iter()
            .flat_map(|g| store.mates_of(&g).into_iter().map(move |m| (g.clone(), m)))
            .collect();
        if let Some((g, m)) = carried.first() {
            return refuse(format!(
                "gear {g} on wheel {w}'s shaft meshes with {m}, and a new {what} moves the wheel's shaft to a new centre distance, \
                 which would carry that train with it: delete gear {m}'s component first, or {as_was}"
            ));
        }
        let others: Vec<String> = store.mates_of(w).into_iter().filter(|g| g != id).collect();
        if !others.is_empty() {
            return refuse(format!(
                "wheel {w} also meshes with {}, whose helix angle must match the wheel's: a new {what} gives the wheel another helix angle, \
                 so it cannot change while wheel {w} meshes with another gear; delete {} first, or {as_was}",
                joined(&others),
                if others.len() == 1 { format!("gear {}'s component", others[0]) } else { format!("the components of gears {}", joined(&others)) }
            ));
        }
        if wheel.spec.gear_type != GearType::WormWheel {
            // a helical gear made with Create: a thread of its own lead angle fits it as it is
            if check_worm(new, &wheel.spec).is_ok() {
                continue;
            }
            return refuse(format!(
                "gear {w} is a helical gear made with Create Gear, whose helix angle and module are set for this worm's thread, \
                 and Gearwright does not change them: {as_was}"
            ));
        }
        let made_plain = wheel.spec.wheel_kind == WheelKind::Strong && new.worm_starts > STRONG_WHEEL_STARTS_MAX;
        let lead = lead_angle(new.module, new.worm_starts, new.worm_diameter).to_degrees();
        let spec = GearSpec {
            worm_starts: new.worm_starts,
            worm_diameter: new.worm_diameter,
            helix_angle_deg: if lead.is_finite() { lead } else { 0.0 },
            wheel_kind: if made_plain { WheelKind::Plain } else { wheel.spec.wheel_kind.clone() },
            ..wheel.spec.clone()
        };
        if let Err(e) = spec.validate().and_then(|_| check_worm(new, &spec).map(|_| ())) {
            return refuse(format!("wheel {w} cannot be made for this thread ({}): {as_was}", e.reason));
        }
        rebuilt.push(Rethreaded { gear: w.clone(), spec, made_plain });
    }
    Ok(rebuilt)
}

/// The worm rules of an edit of gear `id` (to `new`) with `worm_links` (its `worm` links), after
/// the shared fields ([`locks`]): a wheel's new teeth or shift still meshing with its worm, the worm still
/// covering each wheel, and a new thread fitting each wheel ([`rethreaded_wheels`]). Ok: the
/// warnings of the wheels rebuilt (one made plain says so; a wheel's own warnings, named).
fn check_worm_edit(store: &Store, id: &str, old: &GearSpec, new: &GearSpec, worm_links: &[&crate::store::Link]) -> Result<Vec<Value>, SpecError> {
    let refuse = |field: &'static str, reason: String| Err(SpecError { field, reason });
    let worm = old.gear_type == GearType::Worm;
    let mut notes = Vec::new();
    let rethreaded = if worm { rethreaded_wheels(store, id, new)? } else { Vec::new() };
    for link in worm_links {
        let other = if link.a == id { &link.b } else { &link.a };
        let Some(record) = store.gears.get(other) else { continue };
        if worm {
            let wheel = rethreaded.iter().find(|r| r.gear == *other).map_or(&record.spec, |r| &r.spec);
            let needed = worm_geometry(new, wheel).length_needed;
            if new.face_width < needed - 1e-9 {
                let field = if old.face_width != new.face_width {
                    "worm_length"
                } else if old.worm_starts != new.worm_starts {
                    "starts"
                } else {
                    "worm_diameter"
                };
                let reason = format!(
                    "a worm {} mm long does not cover wheel {other}, whose teeth reach {} mm of it: make it at least {} mm long",
                    mm(new.face_width),
                    mm(needed),
                    mm((needed * 100.0).ceil() / 100.0)
                );
                return refuse(field, reason);
            }
        } else if old.teeth != new.teeth || (cyl_dims(old).x - cyl_dims(new).x).abs() > 1e-9 {
            // a wheel of other teeth: still meshing with its worm, which still covers it
            let teeth_field = if old.teeth != new.teeth { "teeth" } else if matches!(new.shift, ShiftMode::Manual(_)) { "profile_shift" } else { "profile_shift_mode" };
            if let Err(e) = check_worm(&record.spec, new) {
                let field = if matches!(e.field, "teeth" | "face_width") { e.field } else { teeth_field };
                return refuse(field, format!("with this change gear {id} no longer meshes with its worm {other}: {}", e.reason.replace("the picked gear", &format!("gear {id}"))));
            }
            let needed = worm_geometry(&record.spec, new).length_needed;
            if record.spec.face_width < needed - 1e-9 {
                let reason = format!(
                    "worm {other}, {} mm long, would not cover a wheel of {} teeth, whose teeth reach {} mm of it: make worm {other} at least {} mm long with Edit Gear first, \
                     or give the wheel fewer teeth",
                    mm(record.spec.face_width),
                    new.teeth,
                    mm(needed),
                    mm((needed * 100.0).ceil() / 100.0)
                );
                return refuse(teeth_field, reason);
            }
        }
    }
    for r in rethreaded {
        if r.made_plain {
            let message = format!(
                "wheel {} is rebuilt as the plain wheel: the strong wheel is made for {STRONG_WHEEL_STARTS_MAX}-start worms, and gear {id} now has {} starts",
                r.gear, new.worm_starts
            );
            notes.push(json!({"code": "wheel_made_plain", "message": message}));
        }
        for w in warnings(&r.spec, &cyl_dims(&r.spec)) {
            notes.push(json!({"code": w.code, "message": format!("wheel {}: {}", r.gear, w.message)}));
        }
    }
    Ok(notes)
}

/// "wheel g2", "wheels g2 and g3".
fn wheels_words(ids: &[String]) -> String {
    if ids.len() == 1 {
        format!("wheel {}", ids[0])
    } else {
        format!("wheels {}", joined(ids))
    }
}

/// How far the ranges `[a0, a1]` and `[b0, b1]` overlap (negative: the gap between them).
fn overlap(a: (f64, f64), b: (f64, f64)) -> f64 {
    a.1.min(b.1) - a.0.max(b.0)
}

/// Ok(warnings to add to the reply) or the refusal. Called by create with gear_id after reconcile and
/// check_links, before any build command.
///
/// Only the links in `store` count (those `check_links` kept), either way round. A gear that
/// meshes (a link of any kind but `shaft`), or has a gear link on its axis joint that no stored
/// link explains (`store.untracked`), keeps its tooth shape ([`locked_change`]), and a meshing
/// herringbone or double helical gear (a herringbone ring too) its face width (its apex or rows
/// stay matched to the mate's); a change of its tooth profile (root fillet, tooth chamfer) must
/// still pass the pair check with each parallel mate. Every meshing pair on a parallel axis is
/// re-judged by the check the mate used (`check_external`, `check_internal`, `check_rack`, the
/// pinion first) when the edit changes a value that check reads (root fillet, tooth chamfer, face
/// width, a rack's tooth count), an external pair in the order it was mated in (a link's `a` is
/// the gear that was picked: the check's work differs a little with the order, and a pair the mate
/// accepted just under its limit must not be refused for cost on an edit). A refusal names that
/// field, and a check that gives up at its work limit (its typed cost) is refused as one that
/// cannot be made, not as a misfit. Every re-check of the run spends one budget
/// ([`RunWork`], these are the only checks an edit makes): a gear whose partners together need
/// more than a run may spend is refused the same way, saying so, never accepted. A rack's tooth
/// count is free only when every lock on it is a stored link; a rack whose tooth count changes, or
/// whose slanting teeth change width, must still hold each pinion where it now stands along it
/// ([`rack_holds_pinion_both_ways`]); so must a pinion of other teeth or shift, where its foot now
/// is. Apart from a change of teeth or shift (whose partners [`crate::follow`] moves and turns to
/// mesh), what an edit may change leaves the pair's phase as it was (teeth are built up from the
/// lower face, a rack's spaces from its start). The teeth and shift stay with a crossed mate or a
/// coupling no stored link explains. `after`, when the partners move, is where every gear will
/// stand: the overlap warnings read it. A face width change must leave at least 1 mm of axial overlap
/// with a parallel mate (a ring or rack too), and a helical pair's contact ratio, its overlap
/// ratio counted over only the length the two share, at least 1; and the contact with a crossed mate at least 1 mm inside the teeth. A gear
/// may not grow into another gear on its shaft (the gears naming its axis joint, whatever the
/// links say; neighbours are not moved); a changed gap to the next gear up is warned. Any other
/// gear whose bounds the edited gear's now overlap ([`shapes_overlap`]), and did not before, is warned
/// (`overlaps_gear`), as `mate` warns. Where a gear stands is read from `frames`: a linked gear or
/// shaft neighbour missing there is refused, any other is not checked against.
pub fn check_edit(
    store: &Store,
    id: &str,
    new: &GearSpec,
    frames: &BTreeMap<String, Frame>,
    after: Option<&BTreeMap<String, Frame>>,
) -> Result<Vec<Value>, SpecError> {
    let Some(old) = store.gears.get(id).map(|r| &r.spec) else { return Ok(Vec::new()) };
    let ties = EditTies::of(store, id);
    let mates = &ties.mates;
    let refuse = |field: &'static str, reason: String| Err(SpecError { field, reason });
    type_rules(id, &old.gear_type, &new.gear_type, ties.on_shaft)?;
    // The shift's value is shown only for a manual shift; a worm's teeth are its starts, its
    // helix its pitch diameter's lead angle and its face width its length.
    let shown = |field: &'static str| match dialog_fields(field, &old.gear_type)[..] {
        [mode, amount] if matches!(new.shift, ShiftMode::Manual(_)) && mode == "profile_shift_mode" => amount,
        [first, ..] => first,
        [] => field,
    };
    if let Some(lock) = locks(id, old, &ties).into_iter().find(|l| l.changes(old, new)) {
        return refuse(shown(lock.key), lock.reason);
    }
    // A worm pair keeps what the worm and its wheel share; the rest moves the pair to fit.
    let worm_links: Vec<&crate::store::Link> = store.links.iter().filter(|l| l.kind == kinds::WORM && (l.a == id || l.b == id)).collect();
    let worm_notes = if worm_links.is_empty() { Vec::new() } else { check_worm_edit(store, id, old, new, &worm_links)? };
    let Some(f) = frames.get(id) else { return Ok(Vec::new()) };
    let members = store.shaft_members(id);
    let neighbours = linked(store, id).into_iter().chain(members.iter().cloned());
    if let Some(gone) = neighbours.filter(|g| store.gears.contains_key(g)).find(|g| !frames.contains_key(g)) {
        return refuse("gear_id", format!("the placement of gear {gone}, linked to gear {id}, cannot be found"));
    }
    let width_changed = old.face_width != new.face_width;
    // The first changed value a pair's check reads (the overlap ratio reads the width): a
    // refusal of the check names it.
    let rechecked = [
        ("root_fillet", old.print.root_fillet != new.print.root_fillet),
        ("tooth_chamfer", old.print.tooth_chamfer != new.print.tooth_chamfer),
        ("face_width", width_changed),
        ("teeth", old.teeth != new.teeth),
        ("profile_shift", MOVING_FIELDS[1].1(old, new)),
    ]
    .into_iter()
    .find(|(_, changed)| *changed)
    .map(|(key, _)| shown(key));
    // the changed tooth count or shift, as a refusal names it
    let moving = MOVING_FIELDS.iter().find(|(_, changes)| changes(old, new)).map(|(key, _)| shown(key));
    let towards = |m: &Frame| dot(std::array::from_fn(|i| m.origin[i] - f.origin[i]), f.z);
    // The work every re-check of this run may spend together, and what each partner's spent.
    let run = RunWork::new();
    let mut spent: Vec<(String, u64)> = Vec::new();
    for link in &store.links {
        let other = if link.a == id { &link.b } else if link.b == id { &link.a } else { continue };
        let (Some(m), Some(mate)) = (frames.get(other), store.gears.get(other)) else { continue };
        let before = run.spent();
        // A pair judged unfit no longer meshes; a pair whose check gave up at its work limit, or
        // at the run's, could not be judged, and the edit is refused for that, not for a misfit.
        let judged = |field: &'static str, too_long: bool, e: SpecError| {
            let reason = if too_long {
                cost_reason(id, other, field, run.exhausted(), &spent, mates)
            } else {
                format!("with this change gear {id} no longer meshes with gear {other}: {}", e.reason)
            };
            SpecError { field, reason }
        };
        // The axial length the two share as they now stand (the edit keeps this gear's lower
        // face). Mate puts the narrower face mid-plane to mid-plane inside the wider, so as
        // mated they share the narrower face; a width edit can leave them less.
        let s = towards(m);
        let shared = overlap((0.0, new.face_width), (s, s + mate.spec.face_width));
        // A face narrowed until a helical pair's overlap no longer makes up the contact ratio:
        // the teeth and shift that could raise it are locked while the gears mesh. The pair's
        // overlap ratio is that of its narrower face (row); only the shared length of it
        // counts. A herringbone or double helical pair's widths are locked while they mesh, so
        // its factor stays 1 as mated.
        let narrower = new.face_width.min(mate.spec.face_width);
        let in_contact = (shared / narrower).clamp(0.0, 1.0);
        // (a change of teeth or shift too: it changes the transverse contact ratio of a pair that
        // may share less than its narrower face)
        let narrowed = |contact_ratio: f64, overlap_ratio: f64| -> Result<(), SpecError> {
            let total = contact_ratio + overlap_ratio * in_contact;
            if (width_changed || moving.is_some()) && (total < 1.0 || total.is_nan()) {
                let start = format!("with this change gear {id} and gear {other} would mesh with a contact ratio of {total:.2}, under 1");
                return Err(match moving {
                    Some(field) if !width_changed => SpecError { field, reason: format!("{start}, over the length of the teeth they share") },
                    _ => SpecError {
                        field: "face_width",
                        reason: format!("{start}: the face is too narrow for the teeth to overlap enough at this helix angle, so keep it wider"),
                    },
                });
            }
            Ok(())
        };
        let pair = |field: &'static str, checked: Result<(), PairRefusal>| checked.map_err(|r| judged(field, r.too_long, r.error));
        match link.kind.as_str() {
            kinds::GEAR | kinds::INTERNAL | kinds::RACK => {
                if width_changed && shared < 1.0 {
                    let reason = format!("gear {id} would overlap gear {other} by only {shared:.2} mm along the axis (at least 1 mm)");
                    return refuse("face_width", reason);
                }
                match (link.kind.as_str(), rechecked) {
                    (_, None) => {}
                    (kinds::GEAR, Some(field)) => {
                        // As the mate checked it: the picked gear (the link's `a`) first.
                        let (picked, partner) = if link.a == id { (new, &mate.spec) } else { (&mate.spec, new) };
                        let g = parallel_geometry(picked, partner);
                        narrowed(g.contact_ratio, g.overlap_ratio)?;
                        pair(field, check_external_within(picked, partner, &run).map(|_| ()))?;
                    }
                    (kinds::INTERNAL, Some(field)) => {
                        let (pinion, ring) = if new.gear_type == GearType::Ring { (&mate.spec, new) } else { (new, &mate.spec) };
                        let g = internal_geometry(pinion, ring);
                        narrowed(g.contact_ratio, g.overlap_ratio)?;
                        pair(field, check_internal_within(pinion, ring, &run).map(|_| ()))?;
                    }
                    (_, Some(field)) => {
                        let edits_rack = new.gear_type == GearType::Rack;
                        let (pinion, rack) = if edits_rack { (&mate.spec, new) } else { (new, &mate.spec) };
                        // A rack's hold on its pinion changes with its length, and with its
                        // width only when its teeth slant.
                        let slant_changed = width_changed && (rack_shear(old) != 0.0 || rack_shear(new) != 0.0);
                        if edits_rack && (old.teeth != new.teeth || slant_changed) {
                            // The pinion's foot on the rack's reference line, where both now
                            // stand (the slider's travel included): the rack's own x from its origin.
                            let foot = dot(std::array::from_fn(|i| m.origin[i] - f.origin[i]), f.x);
                            let shift = rack_space_x(rack, rack.teeth / 2) - foot;
                            if !rack_holds_pinion_both_ways(pinion, rack, shift) {
                                return refuse(field, off_the_rack(other, foot, pinion, rack));
                            }
                        }
                        // A pinion of other teeth moves at right angles to the rack, its foot where
                        // it was: the rack must still hold it there.
                        if !edits_rack && MOVING_FIELDS.iter().any(|(_, changes)| changes(old, new)) {
                            let foot = dot(std::array::from_fn(|i| f.origin[i] - m.origin[i]), m.x);
                            let shift = rack_space_x(rack, rack.teeth / 2) - foot;
                            if !rack_holds_pinion_both_ways(pinion, rack, shift) {
                                let reason = format!("with this change gear {id} no longer fits on rack gear {other}: {}", off_the_rack(id, foot, pinion, rack));
                                return refuse(field, reason);
                            }
                        }
                        let g = rack_geometry(pinion, rack);
                        narrowed(g.contact_ratio, g.overlap_ratio)?;
                        if let Err(r) = check_rack_within(pinion, rack, &run) {
                            return Err(judged(field, r.cause == RackCause::Cost, r.error));
                        }
                    }
                }
                spent.push((other.clone(), run.spent() - before));
            }
            kinds::CROSSED if width_changed => {
                // The foot of the common perpendicular on this gear's axis.
                let c = dot(f.z, m.z);
                let along: [f64; 3] = std::array::from_fn(|i| f.z[i] - c * m.z[i]);
                let t = dot(std::array::from_fn(|i| m.origin[i] - f.origin[i]), along) / (1.0 - c * c);
                if t < 1.0 || t > new.face_width - 1.0 {
                    return refuse("face_width", format!("the contact with gear {other} would leave the teeth of gear {id}"));
                }
            }
            _ => {}
        }
    }

    let mut warnings = worm_notes;
    let (old_top, new_top) = (old.face_width + hub_height(old), new.face_width + hub_height(new));
    if old_top != new_top {
        // Every gear on the shaft, as a range along this gear's axis.
        let ranges: Vec<(&String, (f64, f64))> = members
            .iter()
            .map(|g| {
                let (s, spec) = (towards(&frames[g]), &store.gears[g].spec);
                (g, (s, s + spec.face_width + hub_height(spec)))
            })
            .collect();
        if let Some((other, _)) = ranges.iter().find(|(_, theirs)| overlap((0.0, new_top), *theirs) > 1e-6) {
            let field = if new.face_width > old.face_width { "face_width" } else { "hub_height" };
            return refuse(field, format!("gear {id} would run into gear {other} on the same shaft"));
        }
        let above = ranges.iter().filter(|(_, (start, _))| *start >= old_top - 1e-9).min_by(|a, b| a.1 .0.total_cmp(&b.1 .0));
        if let Some((other, (start, _))) = above {
            let message = format!("the gap to gear {other} on the same shaft is now {:.2} mm", start - new_top);
            warnings.push(json!({"code": "shaft_gap", "message": message}));
        }
    }
    // where the gears stand after the edit: moved to fit a change of teeth, or as they are
    let after = after.unwrap_or(frames);
    let f_after = after.get(id).unwrap_or(f);
    for (other, record) in &store.gears {
        if other == id || mates.contains(other) || members.contains(other) {
            continue;
        }
        let (Some(o), Some(o_after)) = (frames.get(other), after.get(other)) else { continue };
        if shapes_overlap(f_after, new, o_after, &record.spec) && !shapes_overlap(f, old, o, &record.spec) {
            warnings.push(json!({"code": "overlaps_gear", "message": format!("gear {id} now overlaps gear {other}")}));
        }
    }
    Ok(warnings)
}

/// Why an edit of gear `id` that changes `field` cannot be checked: its re-check with gear
/// `other` gave up for cost, after the re-checks of the partners in `spent` (each with the work
/// it spent of the run's budget, in order). When the run's budget ran out (`exhausted`) after
/// earlier re-checks spent a hundredth of it or more, the partners are too many together. Named
/// are those that cost a hundredth or more and `other`; when none of the earlier ones did by
/// itself, every earlier one that spent any work (together they made up the cost). Otherwise the
/// pair with `other` had (nearly) the whole budget, its own check's limit, and is too large by
/// itself.
///
/// The way out, besides leaving the value: backlash makes the checks quick, but it is locked
/// while the gear meshes and a partner copies the picked gear's, so every gear meshing with `id`
/// (`mates`) must go first, by its component (deleting only its body leaves SolidCraft's link,
/// which locks the teeth as an untracked link); then `id` takes some backlash with Edit Gear and
/// is mated again (`a_gear_refused_for_cost_takes_the_way_out_its_refusal_names`).
fn cost_reason(id: &str, other: &str, field: &str, exhausted: bool, spent: &[(String, u64)], mates: &[String]) -> String {
    let as_was = format!("leave the {} as {}", field.replace('_', " "), if field == "teeth" { "they were" } else { "it was" });
    let earlier: u64 = spent.iter().map(|(_, w)| w).sum();
    if exhausted && earlier >= RUN_WORK / 100 {
        let mut costly: Vec<String> = spent.iter().filter(|(_, w)| *w >= RUN_WORK / 100).map(|(g, _)| g.clone()).collect();
        if costly.is_empty() {
            costly = spent.iter().filter(|(_, w)| *w > 0).map(|(g, _)| g.clone()).collect();
        }
        costly.push(other.to_string());
        let gears = |ids: &[String]| format!("{} {}", if ids.len() == 1 { "gear" } else { "gears" }, joined(ids));
        format!(
            "this change cannot be checked: gear {id}'s partners {} together take longer to re-check than one plugin run may, \
             so nothing was changed (each pair as it stands was accepted when it was mated): {as_was}, or delete the components of \
             {} (every gear meshing with gear {id}: its backlash cannot change while it meshes), give gear {id} some backlash with \
             Edit Gear (the default 0.1 mm makes the checks quick) and mate again",
            joined(&costly),
            gears(mates)
        )
    } else {
        format!(
            "this change cannot be checked: gear {id} and gear {other} are too large a pair to re-check within a plugin run, \
             so nothing was changed (the pair as it stands was accepted when it was mated); {as_was}"
        )
    }
}

/// Why pinion `other`, its foot `foot` mm along `rack`, would no longer stand over it: which end
/// is too near, and where along a rack of that length it must stand ([`rack_offset_range`]), or
/// that it can stand nowhere on it. An edit never moves the pinion, so when the pair check would
/// refuse the rack wherever the pinion stood ([`rack_too_short`]) the refusal names the least
/// tooth count instead of a place.
fn off_the_rack(other: &str, foot: f64, pinion: &GearSpec, rack: &GearSpec) -> String {
    let (teeth, length) = (rack.teeth, rack_length(rack));
    if let Some(remedy) = rack_too_short(pinion, rack) {
        return format!(
            "a rack of {teeth} teeth ({length:.2} mm long) is too short to keep gear {other} in mesh through one tooth of travel wherever it stands: {remedy}"
        );
    }
    let why = "so that its contact stays on the teeth through one tooth of travel either way";
    // The middle space under the pitch point (shift 0) is where a rack holds a pinion if it holds
    // it anywhere ([`rack_offset_range`]).
    if !rack_holds_pinion_both_ways(pinion, rack, 0.0) {
        return format!("gear {other} can stand nowhere on a rack of {teeth} teeth ({length:.2} mm long), {why}");
    }
    let (low, high) = rack_offset_range(rack, pinion);
    let (from, to) = (length / 2.0 + low, length / 2.0 + high);
    let end = if foot < (from + to) / 2.0 { "start" } else { "end" };
    format!(
        "gear {other} would stand {foot:.2} mm along the rack, too near its {end}: on a rack of {teeth} teeth ({length:.2} mm long) \
         it must stand {from:.2} to {to:.2} mm along it, {why}"
    )
}

#[cfg(test)]
mod tests {
    use crate::entries::{execute, EntryError};
    use crate::host::FakeHost;
    use gear_math::spec::SpecError;
    use serde_json::{json, Value};

    fn with(params: &Value, extra: Value) -> Value {
        let mut p = params.clone();
        p.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        p
    }

    /// g1 made by `create` with `g1`, then g2 by `mate` with `mate` (teeth 40 unless it says).
    fn pair(g1: Value, mate: Value) -> FakeHost {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &g1).unwrap();
        let params = with(&json!({"gear_id": "g1", "size_by": "teeth", "teeth": 40}), mate);
        execute(&mut host, "mate", &params).unwrap();
        host.calls.clear();
        host
    }

    /// `create` with `gear_id` and `params`.
    fn edit(host: &mut FakeHost, gear_id: &str, params: Value) -> Result<Value, EntryError> {
        execute(host, "create", &with(&json!({"gear_id": gear_id}), params))
    }

    fn refused(result: Result<Value, EntryError>) -> SpecError {
        match result {
            Err(EntryError::Invalid(e)) => e,
            other => panic!("expected a refusal, got {other:?}"),
        }
    }

    fn built_nothing(host: &FakeHost) -> bool {
        host.calls.iter().all(|(c, _)| !c.starts_with("sketch.") && !c.starts_with("solid.") && c != "timeline.delete")
    }

    /// The single source of the edit rules: for gears of each kind of tie (a free spur, rack and
    /// ring, each gear of a spur pair, a meshing herringbone, a crossed pair, a worm and its strong
    /// wheel, a helical gear made with Create that a worm drives, a gear on a shaft), the dialog
    /// hook greys exactly the fields an edit may not change: an edit changing a greyed field is
    /// refused naming it, with the hint's reason; one changing a field left free is not refused
    /// for a lock. Type offers exactly the types an edit does not refuse on `type`.
    #[test]
    fn the_hook_greys_what_an_edit_refuses() {
        let lead = json!({"type": "helical", "module": 1.990074, "teeth": 40, "helix_angle": 5.710593, "bore_type": "none"});
        let mut cases: Vec<(&str, FakeHost, &str)> = Vec::new();
        for (what, g1) in [
            ("a free spur", json!({"bore_type": "none"})),
            ("a free rack", json!({"type": "rack", "form": "straight", "teeth": 20})),
            ("a free ring", json!({"type": "ring", "form": "straight", "teeth": 60})),
        ] {
            let mut host = FakeHost::default();
            execute(&mut host, "create", &g1).unwrap();
            cases.push((what, host, "g1"));
        }
        cases.push(("the picked gear of a spur pair", pair(json!({"bore_type": "none"}), json!({"bore_type": "none"})), "g1"));
        cases.push(("the mated gear of a spur pair", pair(json!({"bore_type": "none"}), json!({"bore_type": "none"})), "g2"));
        cases.push(("a meshing herringbone", pair(json!({"type": "herringbone", "bore_type": "none"}), json!({"bore_type": "none"})), "g1"));
        cases.push((
            "a gear of a crossed pair",
            pair(json!({"type": "helical", "bore_type": "none"}), json!({"relation": "crossed", "helix_angle": 25, "hand": "right", "bore_type": "none"})),
            "g1",
        ));
        let worm_pair = || pair(json!({"type": "worm", "bore_type": "none"}), json!({"relation": "worm_drive", "bore_type": "none"}));
        cases.push(("a worm", worm_pair(), "g1"));
        cases.push(("a strong wheel", worm_pair(), "g2"));
        cases.push(("a helical gear a worm drives", pair(lead.clone(), json!({"relation": "worm_drive"})), "g1"));
        cases.push((
            "a gear on a shaft",
            pair(json!({"bore_type": "none"}), json!({"relation": "same_shaft", "teeth": 18, "face_width": 10, "type": "helical", "bore_type": "none"})),
            "g2",
        ));
        let changes = |p: &Value| -> Vec<(&'static str, Value)> {
            let f = |k: &str| p[k].as_f64().unwrap_or(0.0);
            vec![
                ("form", json!({"form": if p["form"] == "helical" { "straight" } else { "helical" }})),
                ("module", json!({"module": f("module") + 0.5})),
                ("pressure_angle", json!({"pressure_angle": if f("pressure_angle") == 25.0 { 20 } else { 25 }})),
                ("helix_angle", json!({"helix_angle": f("helix_angle") + 5.0})),
                ("hand", json!({"hand": if p["hand"] == "left" { "right" } else { "left" }})),
                ("addendum", json!({"addendum": 1.1})),
                ("dedendum", json!({"dedendum": 1.3})),
                ("backlash", json!({"backlash": 0.2})),
                ("thread_share", json!({"thread_share": if f("thread_share") == 0.5 { 0.45 } else { 0.5 }})),
                // (a wheel of 2 starts is plain: the strong wheel is made for 1-start worms)
                ("starts", if p.get("wheel_kind").is_some() { json!({"starts": 2, "wheel_kind": "plain"}) } else { json!({"starts": 2}) }),
                ("worm_diameter", json!({"worm_diameter": 24})),
                ("teeth", json!({"teeth": f("teeth") + 2.0})),
                ("profile_shift_mode", json!({"profile_shift_mode": "manual", "profile_shift": 0.2})),
                ("face_width", json!({"face_width": f("face_width") + 2.0})),
                ("worm_length", json!({"worm_length": f("worm_length") + 10.0})),
            ]
        };
        let types = ["spur", "helical", "herringbone", "double_helical", "ring", "rack", "worm", "worm_wheel"];
        let (mut greyed, mut free) = (0, 0);
        for (what, host, id) in &cases {
            let mut host = host.clone();
            let form = execute(&mut host, "edit", &json!({"gear_id": id})).unwrap()["params"].clone();
            let storage = json!({"document": host.document, "format": 1, "plugin_format": 1, "read_only": false}).to_string();
            let values = with(&form, json!({"gear_id": id}));
            let listed = crate::host::Host::run(&mut host, "component.list", json!({"compact": true})).unwrap().to_string();
            let joints = crate::host::Host::run(&mut host, "joint.list", json!({})).unwrap().to_string();
            let reply = crate::dialog::update_fields("create", &values, &storage, Some(&listed), &mut || Some(joints.clone()));
            crate::dialog::check_reply("create", &values, &reply);
            let hints: Vec<&str> = reply.as_object().unwrap().values().filter(|p| p["enabled"] == false).filter_map(|p| p["hint"].as_str()).collect();
            let run = |change: &Value| {
                let mut run = host.clone();
                edit(&mut run, id, with(&form, change.clone()))
            };
            for (field, change) in changes(&form) {
                // a field the form does not show for this gear is not judged
                if form.get(field).is_none() && !(field == "profile_shift_mode" && form.get("profile_shift").is_some()) {
                    continue;
                }
                let result = run(&change);
                if reply[field]["enabled"] == false {
                    greyed += 1;
                    let e = refused(result);
                    assert!(e.field == field || (field == "profile_shift_mode" && e.field == "profile_shift"), "{what}: {field} greyed, refused on {}", e.field);
                    let hint = reply[field]["hint"].as_str().unwrap().to_lowercase();
                    assert_eq!(hint, e.reason.to_lowercase(), "{what}: {field}");
                } else {
                    free += 1;
                    if let Err(EntryError::Invalid(e)) = result {
                        assert!(!hints.iter().any(|h| h.to_lowercase() == e.reason.to_lowercase()), "{what}: {field} free, refused for a lock: {}", e.reason);
                    }
                }
            }
            let own = form["type"].as_str().unwrap();
            for t in types.iter().filter(|t| **t != own) {
                let offered = reply["type"]["enabled"] != false && reply["type"]["choices"].as_array().is_none_or(|c| c.iter().any(|v| v == t));
                let refused_on_type = matches!(run(&json!({"type": t})), Err(EntryError::Invalid(e)) if e.field == "type");
                assert_eq!(offered, !refused_on_type, "{what}: type {t}, offered {offered}: {reply}");
            }
        }
        assert!(greyed > 40 && free > 40, "{greyed} greyed, {free} free");
    }

    #[test]
    fn a_meshing_gear_refuses_locked_fields() {
        let cases = [
            (json!({"module": 2.5}), "module"),
            (json!({"pressure_angle": 25}), "pressure_angle"),
            (json!({"type": "helical"}), "type"),
            (json!({"addendum": 0.9}), "addendum"),
            (json!({"dedendum": 1.3}), "dedendum"),
            (json!({"backlash": 0.2}), "backlash"),
        ];
        for (params, field) in cases {
            let mut host = pair(json!({}), json!({}));
            let e = refused(edit(&mut host, "g1", params.clone()));
            assert_eq!(e.field, field, "{params}: {}", e.reason);
            assert!(e.reason.contains("meshes with g2"), "{params}: {}", e.reason);
            assert!(built_nothing(&host), "{params}: {:?}", host.calls);
        }
        // the whole message, for one key in words
        let mut host = pair(json!({}), json!({}));
        let e = refused(edit(&mut host, "g1", json!({"pressure_angle": 25})));
        assert_eq!(
            e.reason,
            "gear g1 meshes with g2, so its pressure angle cannot change; face width, centre features, body style and the other print settings can"
        );
    }

    #[test]
    fn the_partner_names_the_picked_gear() {
        let mut host = pair(json!({}), json!({}));
        let e = refused(edit(&mut host, "g2", json!({"teeth": 40, "module": 2.5})));
        assert_eq!(e.field, "module");
        assert!(e.reason.contains("gear g2 meshes with g1"), "{}", e.reason);
    }

    #[test]
    fn several_mates_are_named_together() {
        let mut host = pair(json!({}), json!({}));
        execute(&mut host, "mate", &json!({"gear_id": "g1", "size_by": "teeth", "teeth": 30, "angle": 180})).unwrap();
        execute(&mut host, "mate", &json!({"gear_id": "g1", "size_by": "teeth", "teeth": 20, "angle": 90})).unwrap();
        let e = refused(edit(&mut host, "g1", json!({"backlash": 0.2})));
        assert!(e.reason.contains("meshes with g2, g3 and g4, so"), "{}", e.reason);
    }

    #[test]
    fn a_meshing_gear_may_change_width_centre_and_print() {
        let mut host = pair(json!({}), json!({}));
        let params = json!({"face_width": 12, "hub": true, "bore_type": "d", "root_fillet": false, "bore_oversize": 0.3, "tooth_chamfer": 0.2});
        let reply = edit(&mut host, "g1", params).unwrap();
        assert_eq!(reply["gear"], "g1");
        // the link and the partner are kept
        let store = crate::store::Store::load(&mut host).unwrap();
        assert_eq!(store.links.len(), 1);
        assert_eq!(store.gears["g1"].spec.face_width, 12.0);
        assert!(host.calls.iter().all(|(c, _)| c != "joint.gear" && c != "joint.delete" && c != "occurrence.move"));
    }

    #[test]
    fn shift_none_and_manual_zero_are_the_same() {
        // g1's auto shift is 0 at 20 teeth
        let mut host = pair(json!({}), json!({}));
        edit(&mut host, "g1", json!({"profile_shift_mode": "none"})).unwrap();
        edit(&mut host, "g1", json!({"profile_shift_mode": "manual", "profile_shift": 0})).unwrap();
    }

    #[test]
    fn a_meshing_herringbone_keeps_its_width() {
        let mut host = pair(json!({"type": "herringbone"}), json!({}));
        let e = refused(edit(&mut host, "g1", json!({"type": "herringbone", "face_width": 12})));
        assert_eq!(e.field, "face_width");
        assert!(e.reason.contains("meshes with g2, so its face width cannot change"), "{}", e.reason);
        assert!(built_nothing(&host));
        let mut host = pair(json!({"type": "double_helical"}), json!({}));
        let e = refused(edit(&mut host, "g2", json!({"type": "double_helical", "hand": "left", "teeth": 40, "profile_shift_mode": "none", "face_width": 9})));
        assert_eq!(e.field, "face_width", "{}", e.reason);
        // the groove is locked too
        let e = refused(edit(&mut host, "g1", json!({"type": "double_helical", "groove_width": 4})));
        assert_eq!(e.field, "groove_width", "{}", e.reason);
        // its bore is free
        edit(&mut host, "g1", json!({"type": "double_helical", "bore_type": "none"})).unwrap();
    }

    #[test]
    fn under_1mm_overlap_is_refused() {
        // g2 4 wide, mid-plane to mid-plane: z 3..7
        let mut host = pair(json!({}), json!({"own_face_width": true, "face_width": 4}));
        let e = refused(edit(&mut host, "g1", json!({"face_width": 3.5})));
        assert_eq!(e.field, "face_width");
        assert!(e.reason.contains("would overlap gear g2 by only 0.50 mm along the axis (at least 1 mm)"), "{}", e.reason);
        assert!(built_nothing(&host));
        edit(&mut host, "g1", json!({"face_width": 4.5})).unwrap();
    }

    fn crossed_pair(g2_extra: Value) -> FakeHost {
        let mate = with(&json!({"relation": "crossed", "helix_angle": 25, "hand": "right", "teeth": 15}), g2_extra);
        pair(json!({"type": "helical", "bore_type": "none"}), mate)
    }

    #[test]
    fn crossed_contact_must_stay_on_the_teeth() {
        // the contact is 5 up g1's axis
        let mut host = crossed_pair(json!({}));
        let e = refused(edit(&mut host, "g1", json!({"type": "helical", "bore_type": "none", "face_width": 5.5})));
        assert_eq!(e.field, "face_width");
        assert_eq!(e.reason, "the contact with gear g2 would leave the teeth of gear g1");
        assert!(built_nothing(&host));
        edit(&mut host, "g1", json!({"type": "helical", "bore_type": "none", "face_width": 6.5})).unwrap();
        // the tilted partner: its contact is at its own mid-width
        let g2 = json!({"type": "helical", "helix_angle": 25, "teeth": 15, "profile_shift_mode": "none", "bore_type": "none"});
        let e = refused(edit(&mut host, "g2", with(&g2, json!({"face_width": 5.5}))));
        assert_eq!(e.reason, "the contact with gear g1 would leave the teeth of gear g2");
        edit(&mut host, "g2", with(&g2, json!({"face_width": 10, "bore_type": "round"}))).unwrap();
    }

    /// A worm cannot share a shaft in this version: neither gear of a shaft becomes one by an
    /// edit (refused on `type`, nothing built).
    #[test]
    fn no_gear_on_a_shaft_becomes_a_worm() {
        let mut host = pair(json!({}), json!({"relation": "same_shaft", "side": "above", "gap": 0}));
        for id in ["g1", "g2"] {
            let e = refused(edit(&mut host, id, json!({"type": "worm"})));
            assert_eq!(e.field, "type", "{id}: {}", e.reason);
            assert_eq!(e.reason, format!("gear {id} is on a shaft with another gear, and in this version a worm cannot share a shaft"));
            assert!(built_nothing(&host));
            assert!(host.calls.iter().all(|(c, _)| c != "timeline.delete"));
        }
    }

    #[test]
    fn shaft_growth_is_refused_and_a_gap_warned() {
        // g2 on g1's shaft, above it with no gap: z 10..20
        let mut host = pair(json!({}), json!({"relation": "same_shaft", "side": "above", "gap": 0}));
        let e = refused(edit(&mut host, "g1", json!({"face_width": 12})));
        assert_eq!((e.field, e.reason.as_str()), ("face_width", "gear g1 would run into gear g2 on the same shaft"));
        assert!(built_nothing(&host));
        let e = refused(edit(&mut host, "g1", json!({"hub": true, "hub_height": 2})));
        assert_eq!(e.field, "hub_height");
        let reply = edit(&mut host, "g1", json!({"face_width": 8})).unwrap();
        assert_eq!(
            reply["warnings"],
            json!([{"code": "shaft_gap", "message": "the gap to gear g2 on the same shaft is now 2.00 mm"}])
        );
        // g2 rebuilt from its own side: g1 is below it, so its growth upwards is free; no gap change, no warning
        let reply = edit(&mut host, "g2", json!({"teeth": 40, "face_width": 14})).unwrap();
        assert_eq!(reply["warnings"], json!([]));
        // the neighbour was not moved
        assert!(host.calls.iter().all(|(c, _)| c != "occurrence.move"));
    }

    /// g1 spur m2 z20 (z 0..10, tip radius 22); g2 m1.5 z18 on its shaft below (z -10..0); g3 z40
    /// meshing g2 (tip radius 31.5, 43.5 from the axis, z -10..0). Without `with_g1`, g2 is made
    /// by create at z -10 instead (no g1).
    fn train_below(with_g1: bool) -> FakeHost {
        let mut host = FakeHost::default();
        if with_g1 {
            execute(&mut host, "create", &json!({})).unwrap();
            let below = json!({"gear_id": "g1", "relation": "same_shaft", "side": "below", "gap": 0, "type": "spur", "module": 1.5, "teeth": 18});
            execute(&mut host, "mate", &below).unwrap();
            execute(&mut host, "mate", &json!({"gear_id": "g2", "size_by": "teeth", "teeth": 40})).unwrap();
        } else {
            execute(&mut host, "create", &json!({"module": 1.5, "teeth": 18, "pos_z": -10})).unwrap();
            execute(&mut host, "mate", &json!({"gear_id": "g1", "size_by": "teeth", "teeth": 40})).unwrap();
        }
        host.calls.clear();
        host
    }

    fn g3_wider() -> Value {
        json!({"module": 1.5, "teeth": 40, "profile_shift_mode": "none", "face_width": 14})
    }

    #[test]
    fn an_edit_that_grows_into_a_gear_one_link_away_warns() {
        let mut host = train_below(true);
        // 10 mm overlap with g2 is kept, but g3 (z -10..4) now reaches g1 (z 0..10): 22 + 31.5 > 43.5
        let reply = edit(&mut host, "g3", g3_wider()).unwrap();
        assert_eq!(reply["warnings"], json!([{"code": "overlaps_gear", "message": "gear g3 now overlaps gear g1"}]));
        // the same edit with no g1 in the design
        let mut host = train_below(false);
        let reply = edit(&mut host, "g2", g3_wider()).unwrap();
        assert_eq!(reply["warnings"], json!([]));
        // a hub growing upwards does it too
        let mut host = train_below(true);
        let hub = json!({"module": 1.5, "teeth": 40, "profile_shift_mode": "none", "hub": true, "hub_height": 3});
        let reply = edit(&mut host, "g3", hub).unwrap();
        assert_eq!(reply["warnings"][0]["code"], "overlaps_gear");
    }

    #[test]
    fn an_overlap_that_was_there_before_is_not_reported_again() {
        // g2 and g3 both on +x of g1: they overlap each other from the start
        let mut host = pair(json!({}), json!({"teeth": 20}));
        execute(&mut host, "mate", &json!({"gear_id": "g1", "size_by": "teeth", "teeth": 20})).unwrap();
        let reply = edit(&mut host, "g3", json!({"profile_shift_mode": "none", "face_width": 12})).unwrap();
        assert_eq!(reply["warnings"], json!([]));
    }

    #[test]
    fn a_shaft_gear_whose_middle_neighbour_was_deleted_still_counts() {
        // g2 on g1's shaft (z 10..20), g3 on g2's (z 20..30), both locked to g1; then g2 is deleted
        let mut host = pair(json!({}), json!({"relation": "same_shaft", "side": "above", "gap": 0}));
        execute(&mut host, "mate", &json!({"gear_id": "g2", "relation": "same_shaft", "side": "above", "gap": 0, "teeth": 30})).unwrap();
        host.parts.retain(|p| p.name != "Spur m2 z40 (g2)");
        host.joints.retain(|j| j.name != "g2 Shaft");
        let e = refused(edit(&mut host, "g1", json!({"face_width": 25})));
        assert_eq!((e.field, e.reason.as_str()), ("face_width", "gear g1 would run into gear g3 on the same shaft"));
        let reply = edit(&mut host, "g1", json!({"face_width": 8})).unwrap();
        assert_eq!(reply["warnings"][0]["message"], "the gap to gear g3 on the same shaft is now 12.00 mm");
        let listed = execute(&mut host, "list", &json!({})).unwrap();
        let g3 = listed["gears"].as_array().unwrap().iter().find(|g| g["gear"] == "g3").unwrap().clone();
        assert_eq!(g3["shaft_of"], "g1");
    }

    /// A gear with a crossed mate keeps its teeth and shift: its partners move only on parallel
    /// axes.
    #[test]
    fn a_crossed_gear_keeps_its_teeth_and_shift() {
        let g1 = json!({"type": "helical", "bore_type": "none"});
        let mut host = crossed_pair(json!({}));
        let e = refused(edit(&mut host, "g1", with(&g1, json!({"teeth": 21}))));
        assert_eq!(e.field, "teeth");
        assert_eq!(
            e.reason,
            "gear g1 meshes with gear g2 on a crossed axis, so its teeth cannot change: Gearwright moves the partners of a changed gear \
             only on parallel axes; delete gear g2's component, change gear g1 and mate again"
        );
        let e = refused(edit(&mut host, "g1", with(&g1, json!({"profile_shift_mode": "manual", "profile_shift": 0.3}))));
        assert_eq!(e.field, "profile_shift");
        assert!(e.reason.contains("on a crossed axis, so its profile shift cannot change"), "{}", e.reason);
        assert!(built_nothing(&host));
    }

    /// A change of shift is checked as Mate checks a pair, and a refusal names the mode unless the
    /// shift is manual: an 8-tooth pinion (Auto: shift above 0) without shift is undercut and
    /// collides with its 40-tooth partner.
    #[test]
    fn a_shift_refusal_names_the_mode_unless_it_is_manual() {
        let mut host = pair(json!({"teeth": 8}), json!({}));
        let e = refused(edit(&mut host, "g1", json!({"teeth": 8, "profile_shift_mode": "none"})));
        assert_eq!(e.field, "profile_shift_mode", "{}", e.reason);
        assert!(e.reason.starts_with("with this change gear g1 no longer meshes with gear g2: the teeth of this pair would collide"), "{}", e.reason);
        let e = refused(edit(&mut host, "g1", json!({"teeth": 8, "profile_shift_mode": "manual", "profile_shift": -0.2})));
        assert_eq!(e.field, "profile_shift", "{}", e.reason);
        assert!(built_nothing(&host));
        // more shift than Auto gives moves the partner out
        let reply = edit(&mut host, "g1", json!({"teeth": 8, "profile_shift_mode": "manual", "profile_shift": 0.5})).unwrap();
        assert_eq!(reply["moved"][0]["gear"], "g2", "{reply}");
    }

    #[test]
    fn a_profile_change_that_breaks_the_pair_is_refused() {
        let mut host = pair(json!({}), json!({}));
        // a mate whose stored spec no longer meshes with g1 (saved specs are read unvalidated)
        // (g2's tips, 1.5 module, would reach into g1's root)
        host.document["gears"]["g2"]["spec"]["addendum"] = json!(1.5);
        host.document["gears"]["g2"]["spec"]["dedendum"] = json!(2.0);
        let e = refused(edit(&mut host, "g1", json!({"root_fillet": false})));
        assert_eq!(e.field, "root_fillet", "{}", e.reason);
        assert!(e.reason.starts_with("with this change gear g1 no longer meshes with gear g2: "), "{}", e.reason);
        assert!(built_nothing(&host));
        // a change that leaves the tooth profile alone does not re-run the pair check
        edit(&mut host, "g1", json!({"bore_type": "none"})).unwrap();
    }

    #[test]
    fn a_mate_whose_placement_is_gone_is_a_refusal() {
        let mut host = pair(json!({}), json!({}));
        host.document["gears"]["g2"]["occurrence"] = json!("Elsewhere:1");
        let e = refused(edit(&mut host, "g1", json!({"face_width": 12})));
        assert_eq!((e.field, e.reason.as_str()), ("gear_id", "the placement of gear g2, linked to gear g1, cannot be found"));
        assert!(built_nothing(&host));
    }

    #[test]
    fn a_link_of_an_unknown_kind_locks_the_teeth() {
        // g2 made by create, then a link of a later version's kind saved between g1 and g2
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        execute(&mut host, "create", &json!({"pos_x": 100})).unwrap();
        host.document["links"] = json!([{"a": "g1", "b": "g2", "kind": "bevel"}]);
        host.calls.clear();
        let e = refused(edit(&mut host, "g2", json!({"teeth": 21})));
        assert_eq!(e.field, "teeth", "{}", e.reason);
        assert!(e.reason.starts_with("gear g2 meshes with g1, so its teeth cannot change"), "{}", e.reason);
        assert!(built_nothing(&host));
        edit(&mut host, "g2", json!({"bore_type": "none"})).unwrap();
    }

    /// A linked worm or worm wheel keeps its type: Edit refuses to make either another type (the
    /// worm link would be left between gears that are no worm pair) before anything is built.
    #[test]
    fn a_linked_worm_or_wheel_keeps_its_type() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({"type": "worm"})).unwrap();
        execute(&mut host, "mate", &json!({"gear_id": "g1", "relation": "worm_drive", "size_by": "teeth", "teeth": 40, "wheel_kind": "plain"})).unwrap();
        host.calls.clear();
        for (id, params) in [
            ("g1", json!({"type": "helical", "teeth": 20})),
            ("g1", json!({"type": "spur"})),
            ("g2", json!({"type": "helical", "teeth": 40})),
            ("g2", json!({"type": "worm"})),
        ] {
            let e = refused(edit(&mut host, id, params.clone()));
            assert_eq!(e.field, "type", "{id} {params}: {}", e.reason);
            assert!(e.reason.contains("so its type cannot change"), "{}", e.reason);
            assert!(built_nothing(&host), "{id} {params}");
        }
    }

    /// A gear with a gear link on its axis joint that no stored link explains (its mate was
    /// deleted by hand) keeps its teeth, as if it had a mesh mate.
    #[test]
    fn an_untracked_link_locks_the_teeth() {
        let mut host = crate::entries::tests::compound_train();
        host.parts[1].bodies.clear();
        let e = refused(edit(&mut host, "g3", json!({"module": 1.5, "teeth": 41})));
        assert_eq!(e.field, "teeth", "{}", e.reason);
        assert_eq!(
            e.reason,
            "gear g3's axis joint g3 Axis has a gear link to g1 Axis (gear g1) that Gearwright does not track, so its teeth cannot \
             change: delete that link in SolidCraft (joint.delete with its link index from joint.list), or delete the other gear's component and mate again"
        );
        assert!(built_nothing(&host));
        let e = refused(edit(&mut host, "g1", json!({"teeth": 21})));
        assert!(e.reason.starts_with("gear g1's axis joint g1 Axis has a gear link to g3 Axis (gear g3)"), "{}", e.reason);
        // what a mesh mate may change, it may
        edit(&mut host, "g3", json!({"module": 1.5, "teeth": 40, "profile_shift_mode": "none", "bore_type": "none"})).unwrap();
        // the link deleted: free
        host.motion_links.clear();
        edit(&mut host, "g3", json!({"module": 1.5, "teeth": 41})).unwrap();
    }

    /// A pinion whose rack was deleted by hand keeps its teeth while SolidCraft's rack and pinion
    /// coupling still joins its axis to the rack's slider.
    #[test]
    fn an_untracked_rack_link_locks_the_teeth() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        execute(&mut host, "mate", &json!({"gear_id": "g1", "relation": "meshes", "size_by": "teeth", "type": "rack", "teeth": 10})).unwrap();
        host.parts[1].bodies.clear();
        host.calls.clear();
        let e = refused(edit(&mut host, "g1", json!({"teeth": 21})));
        assert_eq!(e.field, "teeth", "{}", e.reason);
        assert_eq!(
            e.reason,
            "gear g1's axis joint g1 Axis has a rack and pinion link to g2 Slide (gear g2) that Gearwright does not track, so its teeth \
             cannot change: delete that link in SolidCraft (joint.delete with its link index from joint.list), or delete the other gear's component and mate again"
        );
        assert!(built_nothing(&host));
        host.motion_links.clear();
        edit(&mut host, "g1", json!({"teeth": 21})).unwrap();
    }

    /// A rack whose pinion was deleted by hand: its joint is named as the slider it is.
    #[test]
    fn an_untracked_rack_link_names_the_rack_s_slider() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        execute(&mut host, "mate", &json!({"gear_id": "g1", "relation": "meshes", "size_by": "teeth", "type": "rack", "teeth": 10})).unwrap();
        host.parts[0].bodies.clear();
        host.calls.clear();
        let e = refused(edit(&mut host, "g2", json!({"type": "rack", "form": "straight", "teeth": 10, "module": 2.5})));
        assert_eq!(e.field, "module", "{}", e.reason);
        assert!(
            e.reason.starts_with("gear g2's slider joint g2 Slide has a rack and pinion link to g1 Axis (gear g1) that Gearwright does not track"),
            "{}",
            e.reason
        );
    }

    fn ring_g2() -> Value {
        json!({"type": "ring", "form": "straight", "teeth": 60, "ring_rim": 5})
    }

    fn rack_g2() -> Value {
        json!({"type": "rack", "form": "straight", "teeth": 10, "rack_height": 12})
    }

    /// Spur g1 (z20) and its ring g2 (z60, rim 5) made by mate: g2 keeps its tooth shape and its
    /// form; its rim is free; a change of g1's root fillet re-runs the ring check (the pair still
    /// fits with the fillet, Appendix B). A change of teeth moves the pinion (crate::follow), and
    /// a ring too small for the pinion is refused by the ring check, naming the ring.
    #[test]
    fn a_meshing_ring_keeps_its_form() {
        let mut host = pair(json!({"root_fillet": false}), json!({"type": "ring", "teeth": 60, "ring_rim": 5}));
        let e = refused(edit(&mut host, "g2", with(&ring_g2(), json!({"form": "helical", "helix_angle": 20, "hand": "right"}))));
        assert_eq!(e.field, "form", "{}", e.reason);
        assert!(e.reason.contains("meshes with g1, so its form cannot change"), "{}", e.reason);
        let e = refused(edit(&mut host, "g2", with(&ring_g2(), json!({"teeth": 24}))));
        assert_eq!(e.field, "teeth", "{}", e.reason);
        assert!(e.reason.starts_with("with this change gear g2 no longer meshes with gear g1: "), "{}", e.reason);
        assert!(built_nothing(&host));
        edit(&mut host, "g2", with(&ring_g2(), json!({"ring_rim": 8}))).unwrap();
        edit(&mut host, "g1", json!({"root_fillet": true})).unwrap();
        edit(&mut host, "g1", json!({"root_fillet": false, "face_width": 12})).unwrap();
    }

    /// A pinion whose ring no longer takes it with the new root fillet is refused on that field,
    /// naming the ring (its saved spec made unfit by hand: specs are read unvalidated).
    #[test]
    fn a_profile_change_that_breaks_a_ring_pair_is_refused() {
        let mut host = pair(json!({"root_fillet": false}), json!({"type": "ring", "teeth": 60, "ring_rim": 5}));
        host.document["gears"]["g2"]["spec"]["addendum"] = json!(1.5);
        host.document["gears"]["g2"]["spec"]["dedendum"] = json!(1.6);
        let e = refused(edit(&mut host, "g1", json!({"root_fillet": true})));
        assert_eq!(e.field, "root_fillet", "{}", e.reason);
        assert!(e.reason.starts_with("with this change gear g1 no longer meshes with gear g2: "), "{}", e.reason);
        assert!(built_nothing(&host));
        // a change the ring check does not read does not re-run it
        edit(&mut host, "g1", json!({"root_fillet": false, "bore_type": "none"})).unwrap();
    }

    /// A ring pair whose re-check needs more work than a run may spend is refused on the edited
    /// field, never accepted, and said to be uncheckable rather than unfit: the saved specs made
    /// m1 z398 helical in z400 at 25 degrees with short teeth by hand (the check gives up past
    /// its work limit, gear-math's `a_pair_too_long_to_check_is_refused`), then g1 rebuilt wider.
    #[test]
    fn a_ring_pair_too_long_to_check_is_refused_on_the_edited_field() {
        let mut host = pair(json!({"type": "helical", "hand": "right"}), json!({"type": "ring", "teeth": 60, "ring_rim": 5}));
        let short = json!({"module": 1, "pressure_angle": 25, "addendum": 0.5, "dedendum": 0.75});
        for (id, teeth) in [("g1", 398), ("g2", 400)] {
            let spec = host.document["gears"][id]["spec"].as_object_mut().unwrap();
            spec.extend(short.as_object().unwrap().clone());
            spec.insert("teeth".into(), json!(teeth));
        }
        let g1 = with(&short, json!({"type": "helical", "hand": "right", "teeth": 398, "profile_shift_mode": "none"}));
        let e = refused(edit(&mut host, "g1", with(&g1, json!({"face_width": 12}))));
        assert_eq!(e.field, "face_width", "{}", e.reason);
        assert_eq!(
            e.reason,
            "this change cannot be checked: gear g1 and gear g2 are too large a pair to re-check within a plugin run, \
             so nothing was changed (the pair as it stands was accepted when it was mated); leave the face width as it was"
        );
        assert!(built_nothing(&host));
    }

    /// An external pair too large to re-check, by the same rule (its check's typed cost): spur m0.4
    /// z400 at 25 degrees, addendum 1.5, dedendum 1.6, shift 0.5, backlash 0, with its twin
    /// (gear-math's `worst_cost_inputs_of_the_three_checks`, plugin case
    /// `mate-m04-400-too-long-to-check`), saved by hand over a mated pair, then g1 rebuilt wider.
    #[test]
    fn an_external_pair_too_long_to_check_is_refused_on_the_edited_field() {
        let mut host = pair(json!({"bore_type": "none"}), json!({}));
        let heavy = json!({"module": 0.4, "teeth": 400, "pressure_angle": 25, "addendum": 1.5, "dedendum": 1.6,
            "profile_shift_mode": "manual", "profile_shift": 0.5, "backlash": 0});
        for id in ["g1", "g2"] {
            host.document["gears"][id]["spec"].as_object_mut().unwrap().extend(heavy.as_object().unwrap().clone());
        }
        let e = refused(edit(&mut host, "g1", with(&heavy, json!({"bore_type": "none", "face_width": 12}))));
        assert_eq!(e.field, "face_width", "{}", e.reason);
        assert!(e.reason.starts_with("this change cannot be checked: gear g1 and gear g2 are too large a pair"), "{}", e.reason);
        assert!(built_nothing(&host));
    }

    /// Helical m0.3 z400 at 20 degrees, helix 45, addendum 1.5, dedendum 2, no shift, no backlash:
    /// with its 400-tooth partner the heaviest external pair found that is accepted (103.8 million
    /// of the check's 104; 89 million with one gear's root fillet off; gear-math's
    /// `worst_cost_inputs_of_the_three_checks`, plugin case `mate-helical-m03-400-hx45-backlash-0`).
    fn heavy() -> Value {
        json!({"module": 0.3, "teeth": 400, "pressure_angle": 20, "helix_angle": 45, "addendum": 1.5, "dedendum": 2,
            "profile_shift_mode": "none", "backlash": 0})
    }

    /// g1 with `partners` partners round it (g2, g3, ...), made as ordinary helical gears and
    /// then given the [`heavy`] values in the saved data by hand (specs are read unvalidated).
    fn heavy_gear_with(partners: usize) -> FakeHost {
        let mut host = pair(json!({"type": "helical", "hand": "right", "bore_type": "none"}), json!({}));
        for i in 1..partners {
            let angle = 360.0 * i as f64 / partners as f64;
            execute(&mut host, "mate", &json!({"gear_id": "g1", "size_by": "teeth", "teeth": 40, "angle": angle})).unwrap();
        }
        for i in 1..=partners + 1 {
            host.document["gears"][format!("g{i}")]["spec"].as_object_mut().unwrap().extend(heavy().as_object().unwrap().clone());
        }
        host.calls.clear();
        host
    }

    /// One work budget for a whole run (gear-math's `RunWork`): an edit re-checks every link of
    /// the edited gear, and three partners that each take most of a check's limit would together
    /// cost more fuel than a plugin run has. The second re-check runs out of the run's budget and
    /// the edit is refused on the edited field, for cost, with nothing changed, naming the two
    /// partners re-checked (g4's check never ran) and the way out; the same gear with one such
    /// partner is re-checked and rebuilt.
    #[test]
    fn a_gear_with_too_many_large_partners_is_refused_for_cost() {
        let g1 = with(&heavy(), json!({"type": "helical", "hand": "right", "bore_type": "none"}));
        let mut host = heavy_gear_with(3);
        let before = host.document.clone();
        let e = refused(edit(&mut host, "g1", with(&g1, json!({"root_fillet": false}))));
        assert_eq!(e.field, "root_fillet", "{}", e.reason);
        assert_eq!(
            e.reason,
            "this change cannot be checked: gear g1's partners g2 and g3 together take longer to re-check than one plugin run may, \
             so nothing was changed (each pair as it stands was accepted when it was mated): leave the root fillet as it was, or \
             delete the components of gears g2, g3 and g4 (every gear meshing with gear g1: its backlash cannot change while it \
             meshes), give gear g1 some backlash with Edit Gear (the default 0.1 mm makes the checks quick) and mate again"
        );
        assert!(built_nothing(&host));
        assert_eq!(host.document, before);
        // a change no check reads is free
        edit(&mut host, "g1", with(&g1, json!({"bore_type": "round", "bore_diameter": 5}))).unwrap();

        let mut host = heavy_gear_with(1);
        let reply = edit(&mut host, "g1", with(&g1, json!({"root_fillet": false}))).unwrap();
        assert_eq!(reply["gear"], "g1");
        assert!(!built_nothing(&host));
    }

    /// A rack re-checks each of its pinions in the same run, on the same budget: spur m0.3 z400
    /// at 25 degrees, addendum 1.5, dedendum 1.6, shift -0.6, no backlash is the costliest rack
    /// check found (27.4 million of the check's 52; plugin case `mate-rack-m03-400-pa25-backlash-0`).
    /// One such pinion is re-checked; with two the second runs out of the run's budget.
    #[test]
    fn a_rack_with_too_many_large_pinions_is_refused_for_cost() {
        let heavy = json!({"module": 0.3, "pressure_angle": 25, "addendum": 1.5, "dedendum": 1.6, "backlash": 0});
        let pinion = with(&heavy, json!({"teeth": 400, "profile_shift_mode": "manual", "profile_shift": -0.6}));
        for (pinions, accepted) in [(1, true), (2, false)] {
            // g1 the rack, its pinions g2.. along it
            let mut host = FakeHost::default();
            execute(&mut host, "create", &json!({"type": "rack", "form": "straight", "teeth": 40, "rack_height": 12})).unwrap();
            for i in 0..pinions {
                let mate = json!({"gear_id": "g1", "relation": "meshes", "size_by": "teeth", "teeth": 20, "rack_offset": -40.0 + 80.0 * i as f64});
                execute(&mut host, "mate", &mate).unwrap();
            }
            host.document["gears"]["g1"]["spec"].as_object_mut().unwrap().extend(heavy.as_object().unwrap().clone());
            for i in 0..pinions {
                host.document["gears"][format!("g{}", i + 2)]["spec"].as_object_mut().unwrap().extend(pinion.as_object().unwrap().clone());
            }
            host.calls.clear();
            let rack = with(&heavy, json!({"type": "rack", "form": "straight", "teeth": 40, "rack_height": 12, "face_width": 12}));
            let result = edit(&mut host, "g1", rack);
            if accepted {
                result.unwrap();
                continue;
            }
            let e = refused(result);
            assert_eq!(e.field, "face_width", "{}", e.reason);
            assert_eq!(
                e.reason,
                "this change cannot be checked: gear g1's partners g2 and g3 together take longer to re-check than one plugin run may, \
                 so nothing was changed (each pair as it stands was accepted when it was mated): leave the face width as it was, or \
                 delete the components of gears g2 and g3 (every gear meshing with gear g1: its backlash cannot change while it \
                 meshes), give gear g1 some backlash with Edit Gear (the default 0.1 mm makes the checks quick) and mate again"
            );
            assert!(built_nothing(&host));
        }
    }

    /// An external pair is re-checked in the order it was mated in, the picked gear (the link's
    /// `a`) first, whichever gear is edited: the check's work differs a little with the order.
    /// Spur m0.5 at 25 degrees, addendum 1.5, dedendum 1.6, no backlash, z302 with z400 (shift
    /// -0.6) needs 103.58 million with the z302 gear first, under the check's 104 million, and
    /// more than the limit with the z400 gear first. Saved by hand as g1 (picked) and g2: g2
    /// rebuilt wider is re-checked as the mate checked it and accepted; with the link saved the
    /// other way round, the same edit is refused for cost.
    #[test]
    fn an_external_pair_is_re_checked_in_the_order_it_was_mated_in() {
        let teeth = |z: u32, shift: Value| {
            with(&json!({"module": 0.5, "teeth": z, "pressure_angle": 25, "addendum": 1.5, "dedendum": 1.6, "backlash": 0}), shift)
        };
        let z302 = teeth(302, json!({"profile_shift_mode": "none"}));
        let z400 = teeth(400, json!({"profile_shift_mode": "manual", "profile_shift": -0.6}));
        let design = |picked: &str| {
            let mut host = pair(json!({"bore_type": "none"}), json!({"bore_type": "none"}));
            host.document["gears"]["g1"]["spec"].as_object_mut().unwrap().extend(z302.as_object().unwrap().clone());
            host.document["gears"]["g2"]["spec"].as_object_mut().unwrap().extend(z400.as_object().unwrap().clone());
            let other = if picked == "g1" { "g2" } else { "g1" };
            host.document["links"] = json!([{"a": picked, "b": other, "kind": "gear"}]);
            host
        };
        let wider = with(&z400, json!({"bore_type": "none", "face_width": 12}));
        let mut host = design("g1");
        let reply = edit(&mut host, "g2", wider.clone()).unwrap();
        assert_eq!(reply["gear"], "g2");
        let mut host = design("g2");
        let e = refused(edit(&mut host, "g2", wider));
        assert_eq!(e.field, "face_width", "{}", e.reason);
        assert!(e.reason.starts_with("this change cannot be checked: gear g2 and gear g1 are too large a pair"), "{}", e.reason);
    }

    /// Spur g1 and a rack g2 of 10 teeth beside it (along +y from (20, -31.415927), the pinion's
    /// foot 5 p = 31.415927 along it, its middle space under it). The rack may change its tooth
    /// count while its pinion stays over it, its contact on the teeth through one pitch of travel
    /// either way: with 12 teeth (75.40 mm) it does. With 5 (31.42 mm) the foot is the rack's end,
    /// and no place along it would do: an edit never moves the pinion, and the pair check refuses
    /// a rack of 5 teeth for this pinion wherever it stands (at the worst phase it needs 6), so the
    /// refusal names the least tooth count, as the pair check does. With 6 (37.70 mm) the pinion
    /// could stand over it, and the refusal says where (the foot is still past its end).
    #[test]
    fn a_rack_may_grow_but_not_leave_its_pinion() {
        let mut host = pair(json!({"root_fillet": false}), json!({"type": "rack", "teeth": 10, "rack_height": 12}));
        edit(&mut host, "g2", with(&rack_g2(), json!({"teeth": 12}))).unwrap();
        host.calls.clear();
        let e = refused(edit(&mut host, "g2", with(&rack_g2(), json!({"teeth": 5}))));
        assert_eq!(e.field, "teeth", "{}", e.reason);
        assert_eq!(
            e.reason,
            "a rack of 5 teeth (31.42 mm long) is too short to keep gear g1 in mesh through one tooth of travel wherever it stands: \
             use a rack of at least 6 teeth"
        );
        let e = refused(edit(&mut host, "g2", with(&rack_g2(), json!({"teeth": 6}))));
        assert_eq!(e.field, "teeth", "{}", e.reason);
        assert!(e.reason.starts_with("gear g1 would stand 31.42 mm along the rack, too near its end: on a rack of 6 teeth (37.70 mm long) it must stand "), "{}", e.reason);
        assert!(built_nothing(&host));
        edit(&mut host, "g2", with(&rack_g2(), json!({"rack_height": 15}))).unwrap();
        let e = refused(edit(&mut host, "g2", with(&rack_g2(), json!({"module": 2.5}))));
        assert_eq!(e.field, "module", "{}", e.reason);
        let e = refused(edit(&mut host, "g2", with(&rack_g2(), json!({"form": "helical", "helix_angle": 20, "hand": "left"}))));
        assert_eq!(e.field, "form", "{}", e.reason);
        // the pinion may change its teeth: the rack moves away from it, and the link takes
        // the pinion's new radius (crate::follow)
        edit(&mut host, "g1", json!({"teeth": 21, "root_fillet": false})).unwrap();
    }

    /// Where the pinion stands along the rack is read where both now stand: a rack slid 25 mm
    /// (+y, its frame's x) leaves the pinion 31.415927 - 25 = 6.415927 along it, too near the start
    /// for one pitch of travel (the contact reaches 2 / tan 20 = 5.49 either way of the pitch
    /// point, so a foot needs 5.49 + p = 11.78 from either end), whatever its length; slid 30 mm
    /// the other way (foot 61.415927), 11 teeth (69.12 mm) leave the end 7.70 mm ahead of the foot,
    /// 1.42 mm ahead of the pitch point after a pitch of travel, 4.08 mm short of the contact's
    /// reach; 12 hold it.
    #[test]
    fn a_rack_edit_reads_where_the_pinion_now_stands() {
        let slid = |dy: f64| {
            let mut host = pair(json!({"root_fillet": false}), json!({"type": "rack", "teeth": 10, "rack_height": 12}));
            // the slider's travel: the placement's translation moved along the rack's x (+y)
            host.parts[1].transform.as_mut().expect("a mated rack is placed by its transform")[3][1] += dy;
            host
        };
        let mut host = slid(25.0);
        let e = refused(edit(&mut host, "g2", with(&rack_g2(), json!({"teeth": 14}))));
        assert!(
            e.reason.starts_with("gear g1 would stand 6.42 mm along the rack, too near its start: on a rack of 14 teeth (87.96 mm long) it must stand 11.78 to 76.18 mm along it"),
            "{}",
            e.reason
        );
        let mut host = slid(-30.0);
        let e = refused(edit(&mut host, "g2", with(&rack_g2(), json!({"teeth": 11}))));
        assert!(e.reason.starts_with("gear g1 would stand 61.42 mm along the rack, too near its end: on a rack of 11 teeth (69.12 mm long)"), "{}", e.reason);
        edit(&mut host, "g2", with(&rack_g2(), json!({"teeth": 12}))).unwrap();
    }

    /// A pinion beside a rack and a pinion in a ring keep at least 1 mm of axial overlap with it,
    /// as with a wheel.
    #[test]
    fn a_ring_or_rack_pair_keeps_1mm_of_overlap() {
        for mate in [json!({"type": "ring", "teeth": 60, "ring_rim": 5, "own_face_width": true, "face_width": 4}), json!({"type": "rack", "teeth": 10, "rack_height": 12, "own_face_width": true, "face_width": 4})] {
            // g2 4 wide, mid-plane to mid-plane: z 3..7
            let mut host = pair(json!({"root_fillet": false}), mate.clone());
            let e = refused(edit(&mut host, "g1", json!({"face_width": 3.5, "root_fillet": false})));
            assert_eq!(e.field, "face_width", "{mate}");
            assert!(e.reason.contains("would overlap gear g2 by only 0.50 mm along the axis (at least 1 mm)"), "{}", e.reason);
            assert!(built_nothing(&host));
            edit(&mut host, "g1", json!({"face_width": 4.5, "root_fillet": false})).unwrap();
        }
        // the ring or rack edited: g1 4 wide (z 0..4), its mate 10 wide placed mid-plane to
        // mid-plane (z -3..7) and rebuilt 3.5 wide from its lower face (z -3..0.5)
        for (mate, params) in [(json!({"type": "ring", "teeth": 60, "ring_rim": 5}), ring_g2()), (json!({"type": "rack", "teeth": 10, "rack_height": 12}), rack_g2())] {
            let mut host = pair(json!({"root_fillet": false, "face_width": 4}), with(&mate, json!({"own_face_width": true, "face_width": 10})));
            let e = refused(edit(&mut host, "g2", with(&params, json!({"face_width": 3.5}))));
            assert_eq!(
                (e.field, e.reason.as_str()),
                ("face_width", "gear g2 would overlap gear g1 by only 0.50 mm along the axis (at least 1 mm)"),
                "{mate}"
            );
            assert!(built_nothing(&host));
            edit(&mut host, "g2", with(&params, json!({"face_width": 4.5}))).unwrap();
        }
    }

    /// A rack under a rack and pinion coupling Gears does not track (its link lost from the saved
    /// data, its pinion still there) keeps its teeth: no pinion is known to keep over it.
    #[test]
    fn a_rack_under_an_untracked_coupling_keeps_its_teeth() {
        let mut host = pair(json!({"root_fillet": false}), json!({"type": "rack", "teeth": 10, "rack_height": 12}));
        host.document["links"] = json!([]);
        let e = refused(edit(&mut host, "g2", with(&rack_g2(), json!({"teeth": 4}))));
        assert_eq!(e.field, "teeth", "{}", e.reason);
        assert!(
            e.reason.starts_with("gear g2's slider joint g2 Slide has a rack and pinion link to g1 Axis (gear g1) that Gearwright does not track, so its teeth cannot change"),
            "{}",
            e.reason
        );
        assert!(built_nothing(&host));
        // its height is free
        edit(&mut host, "g2", with(&rack_g2(), json!({"rack_height": 15}))).unwrap();
        // with the link stored the tooth count may change, and is checked
        let mut host = pair(json!({"root_fillet": false}), json!({"type": "rack", "teeth": 10, "rack_height": 12}));
        edit(&mut host, "g2", with(&rack_g2(), json!({"teeth": 12}))).unwrap();
        assert_eq!(refused(edit(&mut host, "g2", with(&rack_g2(), json!({"teeth": 4})))).field, "teeth");
    }

    /// A straight rack's width does not change where it holds its pinion: a rack driven off its
    /// pinion (foot 6.42, under the 11.78 it needs) may still be rebuilt wider; a helical one
    /// (its teeth slanting by w tan 20 over its width) is held to its pinion.
    #[test]
    fn only_a_slanting_rack_s_width_is_held_to_its_pinion() {
        let slid = |pinion: Value, mate: Value| {
            let mut host = pair(pinion, mate);
            host.parts[1].transform.as_mut().unwrap()[3][1] += 25.0;
            host
        };
        let mut host = slid(json!({"root_fillet": false}), json!({"type": "rack", "teeth": 10, "rack_height": 12}));
        edit(&mut host, "g2", with(&rack_g2(), json!({"face_width": 12}))).unwrap();
        let mut host = slid(json!({"type": "helical", "hand": "right"}), json!({"type": "rack", "teeth": 10, "rack_height": 12}));
        let helical = json!({"type": "rack", "form": "helical", "helix_angle": 20, "hand": "left", "teeth": 10, "rack_height": 12});
        let e = refused(edit(&mut host, "g2", with(&helical, json!({"face_width": 12}))));
        assert_eq!(e.field, "face_width", "{}", e.reason);
        assert!(e.reason.contains("too near its start"), "{}", e.reason);
    }

    /// A rack z20 (125.66 mm) with two pinions, g2 at rack_offset -40 (foot 22.83) and g3 at +20
    /// (foot 82.83): with 16 teeth (100.53 mm) both stand 11.78 mm or more from either end; with
    /// 14 (87.96 mm) g3 is 5.13 mm from the end and the edit is refused naming g3, not g2.
    #[test]
    fn a_rack_edit_that_would_lose_one_of_two_pinions_names_it() {
        let mut host = FakeHost::default();
        let rack = json!({"type": "rack", "form": "straight", "teeth": 20, "rack_height": 12});
        execute(&mut host, "create", &rack).unwrap();
        for offset in [-40, 20] {
            execute(&mut host, "mate", &json!({"gear_id": "g1", "relation": "meshes", "size_by": "teeth", "teeth": 20, "rack_offset": offset})).unwrap();
        }
        edit(&mut host, "g1", with(&rack, json!({"teeth": 16}))).unwrap();
        host.calls.clear();
        let e = refused(edit(&mut host, "g1", with(&rack, json!({"teeth": 14}))));
        assert_eq!(e.field, "teeth", "{}", e.reason);
        assert!(e.reason.starts_with("gear g3 would stand 82.83 mm along the rack, too near its end"), "{}", e.reason);
        assert!(built_nothing(&host));
    }

    /// A pinion g1 with a ring g2, an external mate g3 (4 wide) and g4 on its shaft below: a wider g1 is
    /// re-checked with every mesh (each mate's saved spec made unfit by hand in turn names that
    /// mate), and the shaft neighbour below is not in its way.
    #[test]
    fn an_edit_re_checks_every_link_of_a_gear() {
        let make = || {
            let mut host = pair(json!({"root_fillet": false}), json!({"type": "ring", "teeth": 60, "ring_rim": 5}));
            execute(&mut host, "mate", &json!({"gear_id": "g1", "relation": "meshes", "size_by": "teeth", "teeth": 30, "angle": 180, "own_face_width": true, "face_width": 4})).unwrap();
            execute(&mut host, "mate", &json!({"gear_id": "g1", "relation": "same_shaft", "side": "below", "gap": 0, "teeth": 18, "face_width": 10})).unwrap();
            host.calls.clear();
            host
        };
        let wider = json!({"root_fillet": false, "face_width": 12});
        let mut host = make();
        edit(&mut host, "g1", wider.clone()).unwrap();
        for (mate, addendum, dedendum) in [("g2", 1.5, 1.6), ("g3", 1.5, 2.0)] {
            let mut host = make();
            host.document["gears"][mate]["spec"]["addendum"] = json!(addendum);
            host.document["gears"][mate]["spec"]["dedendum"] = json!(dedendum);
            let e = refused(edit(&mut host, "g1", wider.clone()));
            assert_eq!(e.field, "face_width", "{mate}: {}", e.reason);
            assert!(e.reason.starts_with(&format!("with this change gear g1 no longer meshes with gear {mate}: ")), "{mate}: {}", e.reason);
            assert!(built_nothing(&host));
        }
        // a refused width names the mate it concerns: g3, 4 wide mid-plane to mid-plane (z 3..7),
        // is left with 0.5 mm of overlap, the ring (z 0..10) with 3.5
        let mut host = make();
        let e = refused(edit(&mut host, "g1", json!({"root_fillet": false, "face_width": 3.5})));
        assert_eq!(
            (e.field, e.reason.as_str()),
            ("face_width", "gear g1 would overlap gear g3 by only 0.50 mm along the axis (at least 1 mm)")
        );
    }

    /// A herringbone ring keeps its face width while it meshes, as a herringbone wheel does.
    #[test]
    fn a_herringbone_ring_keeps_its_width() {
        let mut host = pair(json!({"type": "herringbone"}), json!({"type": "ring", "teeth": 60, "ring_rim": 5}));
        let ring = json!({"type": "ring", "form": "herringbone", "teeth": 60, "ring_rim": 5});
        let e = refused(edit(&mut host, "g2", with(&ring, json!({"face_width": 12}))));
        assert_eq!(e.field, "face_width", "{}", e.reason);
        assert!(e.reason.contains("meshes with g1, so its face width cannot change"), "{}", e.reason);
        edit(&mut host, "g2", with(&ring, json!({"ring_rim": 8}))).unwrap();
    }

    /// A ring (g2, around g1 at the origin, its centre at (40, 0)) with a second planet g3 at 0
    /// degrees from its centre, (80, 0): g1 grown wider is not warned about its ring (a mate) and
    /// the other planet is clear (80 apart, tips 22 + 22).
    #[test]
    fn a_planet_edited_wider_does_not_warn_about_its_ring() {
        let mut host = pair(json!({"root_fillet": false}), json!({"type": "ring", "teeth": 60, "ring_rim": 5}));
        execute(&mut host, "mate", &json!({"gear_id": "g2", "relation": "meshes", "size_by": "teeth", "teeth": 20, "angle": 0})).unwrap();
        let reply = edit(&mut host, "g1", json!({"face_width": 12, "root_fillet": false})).unwrap();
        assert_eq!(reply["warnings"], json!([]));
    }

    /// The refusal of a re-check given up for cost (fix round 5's minors): when the run's budget
    /// ran out after earlier re-checks had spent a hundredth of it or more, the partners are too
    /// many together, and only those that cost that much are named (not a crossed or a small
    /// mate), with this one and the way out; a pair that had (nearly) all the budget, its own
    /// check's limit, is too large a pair by itself, even when a cheap re-check came first.
    #[test]
    fn a_cost_refusal_names_the_costly_partners_and_the_way_out() {
        use super::{cost_reason, RUN_WORK};
        let spent = |list: &[(&str, u64)]| list.iter().map(|(g, w)| (g.to_string(), *w)).collect::<Vec<_>>();
        let mates: Vec<String> = ["g2", "g3", "g4", "g5", "g6"].iter().map(|g| g.to_string()).collect();
        let reason = cost_reason("g1", "g5", "root_fillet", true, &spent(&[("g2", 0), ("g3", 150_000_000), ("g4", 1_000_000)]), &mates);
        assert_eq!(
            reason,
            "this change cannot be checked: gear g1's partners g3 and g5 together take longer to re-check than one plugin run may, \
             so nothing was changed (each pair as it stands was accepted when it was mated): leave the root fillet as it was, or \
             delete the components of gears g2, g3, g4, g5 and g6 (every gear meshing with gear g1: its backlash cannot change while it \
             meshes), give gear g1 some backlash with Edit Gear (the default 0.1 mm makes the checks quick) and mate again"
        );
        // earlier re-checks that each spent under a hundredth but together more: those that spent
        // any work are named, with this one
        let small = RUN_WORK * 3 / 1000;
        let reason = cost_reason("g1", "g7", "face_width", true, &spent(&[("g2", small), ("g3", 0), ("g4", small), ("g5", small), ("g6", small)]), &mates);
        assert!(reason.contains("gear g1's partners g2, g4, g5, g6 and g7 together take longer"), "{reason}");
        // one mate to delete is "gear", not "gears"
        let reason = cost_reason("g1", "g3", "face_width", true, &spent(&[("g2", RUN_WORK / 2)]), &["g3".to_string()]);
        assert!(reason.contains("delete the components of gear g3 (every gear"), "{reason}");
        // earlier re-checks that spent under a hundredth in all: this pair had nearly all of the budget
        let reason = cost_reason("g1", "g5", "teeth", true, &spent(&[("g2", RUN_WORK / 100 - 1)]), &mates);
        assert_eq!(
            reason,
            "this change cannot be checked: gear g1 and gear g5 are too large a pair to re-check within a plugin run, \
             so nothing was changed (the pair as it stands was accepted when it was mated); leave the teeth as they were"
        );
        // stopped at its own limit
        assert!(cost_reason("g1", "g2", "face_width", false, &[], &mates).ends_with("leave the face width as it was"));
    }

    /// Deletes gear `id`'s component as SolidCraft's component.delete does (commands.md, "A gear
    /// deleted by hand in a compound train"): the component, the joints of its placement and
    /// every link through them.
    fn delete_component(host: &mut FakeHost, id: &str) {
        let component = host.document["gears"][id]["component"].as_str().unwrap().to_string();
        let index = host.parts.iter().position(|p| p.name == component).unwrap();
        let occurrence = json!(host.parts[index].occurrence_id);
        host.parts.remove(index);
        let gone: Vec<u64> = host.joints.iter().filter(|j| j.a == occurrence || j.b == occurrence).map(|j| j.id).collect();
        assert!(!gone.is_empty(), "{id} has no joint");
        host.joints.retain(|j| !gone.contains(&j.id));
        host.motion_links.retain(|l| !gone.contains(&l.a) && !gone.contains(&l.b));
    }

    /// The way out the "too many large partners" refusal names, walked: g1 with three heavy
    /// partners ([`heavy_gear_with`]) is refused for cost; with only the partners' bodies deleted
    /// SolidCraft's links stay and still lock g1's backlash; with their components deleted g1 takes
    /// backlash 0.1 with Edit Gear, a new partner copies it (the mate checks quickly), and the edit
    /// first refused is accepted. A ring or a rack takes the same path: its pinion's component
    /// deleted, it takes another backlash, and a pinion mated to it again copies that.
    #[test]
    fn a_gear_refused_for_cost_takes_the_way_out_its_refusal_names() {
        let g1 = with(&heavy(), json!({"type": "helical", "hand": "right", "bore_type": "none"}));
        let mut host = heavy_gear_with(3);
        let e = refused(edit(&mut host, "g1", with(&g1, json!({"root_fillet": false}))));
        assert!(e.reason.contains("delete the components of gears g2, g3 and g4"), "{}", e.reason);
        // the bodies alone: the gear links stay and lock the backlash
        let mut bodies_only = heavy_gear_with(3);
        for i in 1..=3 {
            bodies_only.parts[i].bodies.clear();
        }
        let e = refused(edit(&mut bodies_only, "g1", with(&g1, json!({"backlash": 0.1}))));
        assert_eq!(e.field, "backlash", "{}", e.reason);
        assert!(e.reason.contains("that Gearwright does not track"), "{}", e.reason);
        // the components: the backlash is free
        for id in ["g2", "g3", "g4"] {
            delete_component(&mut host, id);
        }
        let with_backlash = with(&g1, json!({"backlash": 0.1}));
        edit(&mut host, "g1", with_backlash.clone()).unwrap();
        for angle in [0, 120, 240] {
            let reply = execute(&mut host, "mate", &json!({"gear_id": "g1", "relation": "meshes", "size_by": "teeth", "teeth": 400, "angle": angle, "bore_type": "none"})).unwrap();
            assert_eq!(reply["partner"]["backlash"], 0.1, "{reply}");
        }
        let reply = edit(&mut host, "g1", with(&with_backlash, json!({"root_fillet": false}))).unwrap();
        assert_eq!(reply["gear"], "g1");

        // a ring around a pinion, and a pinion on a rack: the same path
        for (g1, mate, partner) in [
            (json!({"root_fillet": false}), json!({"type": "ring", "teeth": 60, "ring_rim": 5}), json!({"type": "ring", "teeth": 60, "ring_rim": 5})),
            (json!({"type": "rack", "form": "straight", "teeth": 20, "rack_height": 12}), json!({"teeth": 20}), json!({"teeth": 20})),
        ] {
            let mut host = FakeHost::default();
            execute(&mut host, "create", &g1).unwrap();
            execute(&mut host, "mate", &with(&json!({"gear_id": "g1", "relation": "meshes", "size_by": "teeth"}), mate)).unwrap();
            assert_eq!(refused(edit(&mut host, "g1", with(&g1, json!({"backlash": 0.2})))).field, "backlash");
            delete_component(&mut host, "g2");
            edit(&mut host, "g1", with(&g1, json!({"backlash": 0.2}))).unwrap();
            let reply = execute(&mut host, "mate", &with(&json!({"gear_id": "g1", "relation": "meshes", "size_by": "teeth"}), partner)).unwrap();
            assert_eq!(reply["partner"]["backlash"], 0.2, "{g1}: {reply}");
        }
    }

    /// A helical pair narrowed until the overlap of its teeth no longer makes its contact ratio up
    /// to 1 is refused on face_width, saying so for the edit: helical z20 + z40 at 30 degrees, helix 45, addendum
    /// 0.5, dedendum 0.75, no shift: transverse ratio 0.451, overlap ratio 1.125 at width 10,
    /// 0.450 at width 4 (0.90 in all).
    #[test]
    fn a_narrowed_helical_pair_s_contact_ratio_is_refused_for_the_edit() {
        let short = json!({"type": "helical", "hand": "right", "pressure_angle": 30, "helix_angle": 45, "addendum": 0.5, "dedendum": 0.75,
            "profile_shift_mode": "none", "bore_type": "none"});
        let mut host = pair(short.clone(), json!({}));
        let e = refused(edit(&mut host, "g1", with(&short, json!({"face_width": 4}))));
        assert_eq!(e.field, "face_width", "{}", e.reason);
        assert_eq!(
            e.reason,
            "with this change gear g1 and gear g2 would mesh with a contact ratio of 0.90, under 1: the face is too narrow for the teeth \
             to overlap enough at this helix angle, so keep it wider"
        );
        assert!(built_nothing(&host));
        edit(&mut host, "g1", with(&short, json!({"face_width": 6}))).unwrap();
    }

    /// A change of teeth is held to the same rule over the length the two share: g1 (helical z20,
    /// addendum 0.5, 10 wide) with a partner of its own width 4 (z 3..7), rebuilt 6.6 wide (they
    /// share 3.6 mm: 0.8045 + 0.2177 x 3.6 / 4 = 1.0005 with 19 teeth), then given 17 teeth: 0.7999 +
    /// 0.1960 = 0.996, refused on teeth, though Mate's check of the pair (which counts the narrower
    /// face, 1.018) passes; 19 teeth are accepted.
    #[test]
    fn a_change_of_teeth_counts_the_length_the_pair_shares() {
        let pinion = json!({"type": "helical", "hand": "right", "helix_angle": 20, "addendum": 0.5, "bore_type": "none", "face_width": 6.6});
        let mut host = pair(with(&pinion, json!({"face_width": 10})), json!({"own_face_width": true, "face_width": 4}));
        edit(&mut host, "g1", pinion.clone()).unwrap();
        host.calls.clear();
        let e = refused(edit(&mut host, "g1", with(&pinion, json!({"teeth": 17}))));
        assert_eq!(e.field, "teeth", "{}", e.reason);
        assert_eq!(e.reason, "with this change gear g1 and gear g2 would mesh with a contact ratio of 1.00, under 1, over the length of the teeth they share");
        assert!(built_nothing(&host));
        edit(&mut host, "g1", with(&pinion, json!({"teeth": 19}))).unwrap();
    }

    /// The overlap ratio counts only the axial length the two gears share, not the narrower face
    /// width: an edit keeps a gear's lower face, so narrowing the wider gear of a pair whose
    /// narrower one stands mid-plane to mid-plane leaves less shared than the narrower face.
    /// Helical m2 z20 at 20 degrees, helix 20, addendum 0.5, 10 wide, with a partner of its own
    /// width 4 (z 3..7): rebuilt 4.5 wide (z 0..4.5) the two share 1.5 mm, more than the 1 mm
    /// rule, and the overlap ratio is 1.5 sin 20 / (2 pi) = 0.082, not the 0.218 of 4 mm. The
    /// same for a ring (z60) and a rack around and beside that pinion, and with the ring or rack
    /// the one rebuilt (the pinion 4 wide, z 0..4; its mate 10 wide, z -3..7, rebuilt 4.5 wide,
    /// z -3..1.5). Each pair as mated is accepted, and each rebuilt 7 wide (4 mm shared again) is too.
    #[test]
    fn a_narrowed_pair_s_overlap_ratio_counts_only_the_length_they_share() {
        let pinion = json!({"type": "helical", "hand": "right", "module": 2, "teeth": 20, "helix_angle": 20, "addendum": 0.5,
            "bore_type": "none"});
        let own = json!({"own_face_width": true, "face_width": 4});
        let cases = [
            (json!({"teeth": 40}), Value::Null, "0.89"),
            (json!({"type": "ring", "teeth": 60, "ring_rim": 5}), json!({"type": "ring", "form": "helical", "teeth": 60, "ring_rim": 5}), "0.94"),
            (json!({"type": "rack", "teeth": 10, "rack_height": 12}), json!({"type": "rack", "form": "helical", "teeth": 10, "rack_height": 12}), "0.92"),
        ];
        for (mate, _, total) in &cases {
            let mut host = pair(with(&pinion, json!({"face_width": 10})), with(mate, own.clone()));
            let e = refused(edit(&mut host, "g1", with(&pinion, json!({"face_width": 4.5}))));
            assert_eq!(e.field, "face_width", "{mate}: {}", e.reason);
            assert_eq!(
                e.reason,
                format!(
                    "with this change gear g1 and gear g2 would mesh with a contact ratio of {total}, under 1: the face is too narrow for the teeth \
                     to overlap enough at this helix angle, so keep it wider"
                ),
                "{mate}"
            );
            assert!(built_nothing(&host));
            edit(&mut host, "g1", with(&pinion, json!({"face_width": 7}))).unwrap();
        }
        for (mate, params, total) in cases.iter().skip(1) {
            let mut host = pair(with(&pinion, json!({"face_width": 4})), with(mate, json!({"own_face_width": true, "face_width": 10})));
            let hand = host.document["gears"]["g2"]["spec"]["hand"].clone();
            let params = with(params, json!({"helix_angle": 20, "hand": hand, "addendum": 0.5, "module": 2}));
            let e = refused(edit(&mut host, "g2", with(&params, json!({"face_width": 4.5}))));
            assert_eq!(e.field, "face_width", "{mate}: {}", e.reason);
            assert!(e.reason.starts_with(&format!("with this change gear g2 and gear g1 would mesh with a contact ratio of {total}, under 1")), "{mate}: {}", e.reason);
            assert!(built_nothing(&host));
            edit(&mut host, "g2", with(&params, json!({"face_width": 7}))).unwrap();
        }
    }

    /// A rack with a stored link to one pinion and a coupling Gears does not track to another
    /// (that pinion deleted by hand): its tooth count is locked by the untracked coupling, and
    /// the refusal says so (not that it meshes with the stored mate); what the stored mate allows
    /// otherwise, it may.
    #[test]
    fn a_rack_with_a_stored_link_and_an_untracked_coupling_keeps_its_teeth() {
        let mut host = FakeHost::default();
        let rack = json!({"type": "rack", "form": "straight", "teeth": 20, "rack_height": 12});
        execute(&mut host, "create", &rack).unwrap();
        for offset in [-40, 20] {
            execute(&mut host, "mate", &json!({"gear_id": "g1", "relation": "meshes", "size_by": "teeth", "teeth": 20, "rack_offset": offset})).unwrap();
        }
        // g3 deleted by hand: its coupling to g1 Slide stays
        host.parts[2].bodies.clear();
        host.calls.clear();
        let e = refused(edit(&mut host, "g1", with(&rack, json!({"teeth": 22}))));
        assert_eq!(e.field, "teeth", "{}", e.reason);
        assert_eq!(
            e.reason,
            "gear g1's slider joint g1 Slide has a rack and pinion link to g3 Axis (gear g3) that Gearwright does not track, so its teeth \
             cannot change: delete that link in SolidCraft (joint.delete with its link index from joint.list), or delete the other gear's component and mate again"
        );
        assert!(built_nothing(&host));
        // a field the stored mate locks still names the mate
        let e = refused(edit(&mut host, "g1", with(&rack, json!({"module": 2.5}))));
        assert!(e.reason.starts_with("gear g1 meshes with g2, so its module cannot change"), "{}", e.reason);
        edit(&mut host, "g1", with(&rack, json!({"rack_height": 15}))).unwrap();
    }

    #[test]
    fn a_lost_link_no_longer_locks() {
        let mut host = pair(json!({}), json!({}));
        host.motion_links.clear();
        edit(&mut host, "g1", json!({"teeth": 21})).unwrap();
    }
}
