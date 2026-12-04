//! The plugin's entries, against any host.

use crate::build::assembly::{
    begin_component, component_frame_from, component_ref, find_component, finish_component, finish_rack, placement_id,
    remove_geometry, rename_component,
};
use crate::edit_rules::{check_edit, gear_frames};
use crate::follow;
use crate::build::centre::build_centre;
use crate::build::teeth::{build_teeth, ring_spline_tolerance};
use crate::frame::Frame;
use crate::host::{Host, HostError};
use crate::params::{read_create, read_target, to_params, Placement, Target};
use crate::store::{kinds, read_joints, GearRecord, Link, Store};
use gear_math::crossed::crossed_geometry;
use gear_math::dims::{cyl_dims, ring_outer_radius, CylDims};
use gear_math::internal::internal_geometry;
use gear_math::mesh::parallel_geometry;
use gear_math::rack::{rack_length, rack_pitch};
use gear_math::rack_pair::rack_geometry;
use gear_math::spec::{Form, GearSpec, GearType, SpecError, WheelKind};
use gear_math::wheel_sections::outer_radius;
use gear_math::worm::{plain_wheel, thread, worm_geometry};
use gear_math::warnings::warnings;
use serde_json::{json, Value};

/// Why an entry failed: its parameters (named by field), or a SolidCraft command.
#[derive(Debug, PartialEq)]
pub enum EntryError {
    Invalid(SpecError),
    Host(HostError),
}

impl From<HostError> for EntryError {
    fn from(e: HostError) -> Self {
        EntryError::Host(e)
    }
}

/// The message SolidCraft shows for a refused parameter, which shows only the reason: the reason
/// as it is when it already starts with the field as a whole word, by the title the dialog shows
/// or by its key (in any case, `_` and space alike), else that title, a colon and the reason. A
/// key no dialog shows (`gear_id`) is its own title.
pub fn refusal_message(e: &SpecError) -> String {
    let words = |s: &str| s.to_lowercase().replace('_', " ");
    let reason = words(&e.reason);
    let title = gear_math::ranges::title(e.field);
    let starts_with = |name: &str| {
        reason.strip_prefix(words(name).as_str()).is_some_and(|rest| !rest.starts_with(|c: char| c.is_alphanumeric()))
    };
    if starts_with(title) || starts_with(e.field) {
        e.reason.clone()
    } else {
        format!("{title}: {}", e.reason)
    }
}

/// Runs `entry` with its parameters and returns its reply.
pub fn execute(host: &mut dyn Host, entry: &str, params: &Value) -> Result<Value, EntryError> {
    match entry {
        "create" => create(host, params),
        "edit" => edit(host, params),
        "list" => list(host),
        "manual" => crate::manual::manual(host, params),
        "mate" => crate::mate::mate(host, params),
        other => Err(EntryError::Invalid(SpecError { field: "entry", reason: format!("unknown entry {other}") })),
    }
}

/// Create Gear: builds the gear in its own component on a revolute joint (a rack on a slider
/// along its length) and saves its specification in the design. With `gear_id` it rebuilds that
/// gear in place instead (a turned gear or a slid rack where it stands). The parameters are
/// checked before any host call.
fn create(host: &mut dyn Host, raw: &Value) -> Result<Value, EntryError> {
    // parse_create, with a lone worm wheel refused before its values are checked
    let mut params = read_create(raw).map_err(EntryError::Invalid)?;
    if params.spec.gear_type == GearType::WormWheel && params.gear_id.is_none() && !cfg!(feature = "wheel-check") {
        return Err(EntryError::Invalid(SpecError { field: "type", reason: LONE_WORM_WHEEL.into() }));
    }
    // A gear is a worm wheel only by being made as one (by Mate): an edit does not make one of
    // another gear. Refused before anything is changed, and before the wheel's own values are
    // judged (they would name another field first); any other invalid value before a host call.
    let early = match (&params.gear_id, &params.spec.gear_type) {
        (Some(id), GearType::WormWheel) => {
            let store = Store::load(host)?;
            if let Some(old) = store.gears.get(id) {
                crate::edit_rules::type_rules(id, &old.spec.gear_type, &GearType::WormWheel, false).map_err(EntryError::Invalid)?;
            }
            Some(store)
        }
        _ => None,
    };
    params.spec.validate().map_err(EntryError::Invalid)?;
    let preview = host.is_preview()?;
    let mut store = match early {
        Some(store) => store,
        None => Store::load(host)?,
    };
    if let Some(old) = params.gear_id.as_ref().and_then(|id| store.gears.get(id)) {
        keep_derived(&old.spec, &mut params.spec);
    }
    let spec = &params.spec;
    // Gears whose component or body is gone are dropped, and renamed bodies refreshed, before
    // any lookup, and links SolidCraft no longer holds dropped; the save below keeps that.
    store.reconcile(host)?;
    let joints = read_joints(host)?;
    store.check_links(&joints);
    // The manual's page goes as soon as the user builds (the save below drops its record).
    crate::manual::shown::remove_page(host, &mut store)?;
    let dims = cyl_dims(spec);
    let mut notes = Vec::new();
    let mut followed = None;
    let mut rebuilt_wheels: Vec<String> = Vec::new();

    let (id, record) = match &params.gear_id {
        None => {
            let id = store.new_id();
            let placement = params.placement.clone();
            let frame = Frame::new(placement.origin, placement.axis);
            let (component, occurrence, occurrence_id) = begin_component(host, &id, &unique_component_name(&store, spec, &id))?;
            let mut built = build_teeth(host, &id, spec, &frame, preview)?;
            build_centre(host, &id, spec, &dims, &frame, &mut built, preview)?;
            notes.append(&mut built.notes);
            let joint = if spec.gear_type == GearType::Rack {
                finish_rack(host, &id, &occurrence, &frame, &frame)?
            } else {
                finish_component(host, &id, &occurrence, &frame)?
            };
            let record = GearRecord {
                spec: spec.clone(),
                placement,
                component,
                occurrence,
                body: built.body,
                joint,
                features: built.features,
                sketches: built.sketches,
                occurrence_id,
                lock: None,
            };
            (id, record)
        }
        Some(id) => {
            if store.unreadable.contains_key(id) {
                return Err(unreadable_gear("gear_id", id));
            }
            let Some(old) = store.gears.get(id) else {
                return Err(unknown_gear_id(id));
            };
            // An edit may change only what keeps its meshes and shaft whole, and warns of a gear
            // it now runs into. A change of a meshing gear's teeth (or shift) moves its partners
            // to fit; the rules' refusals come first, then the follow's own.
            let list = host.run("component.list", json!({}))?;
            let ids: Vec<String> = store.gears.keys().cloned().collect();
            let frames = gear_frames(&list, &store, &ids);
            // the place asked for is compared with where the gear stands, as Edit's form shows it
            if moves_the_gear(raw, &params.placement, &shown_placement(old, frames.get(id))) {
                notes.push(json!({"code": "placement_ignored", "message": PLACEMENT_IGNORED}));
            }
            let planned = follow::plan(&store, id, spec, &frames);
            let after = planned.as_ref().ok().and_then(|p| p.as_ref()).map(|f| &f.after);
            notes.extend(check_edit(&store, id, spec, &frames, after).map_err(EntryError::Invalid)?);
            let mut rethreaded = Vec::new();
            let mut moved_gears: Vec<String> = Vec::new();
            if let Some(f) = planned.map_err(EntryError::Invalid)? {
                notes.extend(f.overlap_warnings(&store, id, &frames));
                moved_gears = f.moves.iter().flat_map(|m| m.gears.iter().cloned()).collect();
                // a strong wheel moved or turned to fit takes SolidCraft a while (one rebuilt is said below)
                for g in moved_gears.iter().filter(|g| *g != id && !f.rebuilt.iter().any(|(w, _)| w == *g)) {
                    if let Some(wheel) = store.gears.get(g).map(|r| &r.spec).filter(|s| is_strong_wheel(s)) {
                        let message = format!(
                            "strong wheel {g} is moved to fit, which takes SolidCraft about {} s",
                            gear_math::wheel_sections::strong_wheel_edit_seconds(wheel, false)
                        );
                        notes.push(json!({"code": "strong_wheel_moved", "message": message}));
                    }
                }
                let calls = f.prepare(host, &store, &joints, id, spec)?;
                follow::apply(host, calls)?;
                followed = Some((f.moved(&frames), f.after.clone(), f.links.clone()));
                rethreaded = f.rebuilt;
            }
            let (record, built_notes) = rebuild(host, &store, id, old, spec, &dims, preview)?;
            notes.extend(built_notes);
            // the edited gear a strong wheel: calculated again on Run, where it now stands (built
            // after its move, which then costs nothing more: measured 63 s for 50 teeth, 68 s 15 wide)
            if is_strong_wheel(spec) && !preview {
                let seconds = gear_math::wheel_sections::strong_wheel_seconds(spec);
                let what = if moved_gears.iter().any(|g| g == id) { "calculated again where it moves to" } else { "calculated again" };
                notes.push(json!({"code": "strong_wheel_rebuilt", "message": format!("the strong wheel is {what} (about {seconds} s)")}));
            }
            // the wheels of a worm whose thread changed, made for the new thread where they now stand
            for (wheel, wheel_spec) in rethreaded {
                let old_wheel = store.gears[&wheel].clone();
                let (rebuilt, built_notes) = rebuild(host, &store, &wheel, &old_wheel, &wheel_spec, &cyl_dims(&wheel_spec), preview)?;
                notes.extend(built_notes.into_iter().map(|mut n| {
                    if let Some(m) = n["message"].as_str() {
                        n["message"] = json!(format!("wheel {wheel}: {m}"));
                    }
                    n
                }));
                notes.push(json!({"code": "wheel_rebuilt", "message": wheel_rebuilt(&wheel, &old_wheel.spec, &wheel_spec, id, preview)}));
                // back to a thread the strong wheel is made for: a plain wheel stays plain
                if let Some(message) = stays_plain(&wheel, &old_wheel.spec, &wheel_spec) {
                    notes.push(json!({"code": "wheel_stays_plain", "message": message}));
                }
                rebuilt_wheels.push(wheel.clone());
                store.gears.insert(wheel, rebuilt);
            }
            (id.clone(), record)
        }
    };
    let mut reply = json!({
        "gear": id,
        "component": record.component,
        "body": record.body,
        "joint": record.joint,
        "dims": reply_dims(spec),
        "warnings": warnings_reply(spec, &dims, notes.into_iter().chain(store.page_warning.take()).collect()),
    });
    store.gears.insert(id, record);
    // An edit that moved the partners: where each moved gear stands now, and the gear's links
    // with their new distances and ratios.
    if let Some((moved, after, links)) = followed {
        reply["moved"] = moved.iter().map(|g| json!({"gear": g, "origin_now": after[g].origin})).collect();
        reply["links"] = links.iter().map(|l| link_reply(&store, l)).collect();
    }
    if !rebuilt_wheels.is_empty() {
        reply["rebuilt"] = json!(rebuilt_wheels);
    }
    store.save(host)?;
    // Also in a preview: the first preview drawn applies the run's last view command.
    host.run("view.fit", json!({}))?;
    Ok(reply)
}

/// A gear's dimensions as a reply gives them: [`dims_reply`] for spur to double helical gears; a
/// ring's diameters (`tip_diameter` the inner circle of its tooth tips, `root_diameter` the outer
/// circle of its roots) and `outside_diameter`; a rack's `pitch`, `length`, `height` (tips to
/// back) and `pitch_line_height` (from the back); a worm's `pitch_diameter`, `tip_diameter`,
/// `root_diameter`, `lead`, `lead_angle` (degrees) and `length`; a worm wheel's
/// `pitch_diameter`, `throat_diameter` (2 (r2 + ha m_n)), `outside_diameter` (a strong wheel's
/// outer radius r_e doubled, a plain wheel's tip diameter) and `lead_angle`.
pub(crate) fn reply_dims(spec: &GearSpec) -> Value {
    match spec.gear_type {
        GearType::Ring => {
            let mut reply = dims_reply(&cyl_dims(spec));
            reply["outside_diameter"] = json!(2.0 * ring_outer_radius(spec));
            reply
        }
        GearType::Rack => json!({
            "pitch": rack_pitch(spec),
            "length": rack_length(spec),
            "height": spec.rack_height,
            "pitch_line_height": spec.rack_height - spec.addendum * spec.module,
        }),
        GearType::Worm => {
            let t = thread(spec);
            json!({
                "pitch_diameter": 2.0 * t.r1,
                "tip_diameter": 2.0 * t.ra1,
                "root_diameter": 2.0 * t.rf1,
                "lead": t.lead,
                "lead_angle": t.lead_angle.to_degrees(),
                "length": spec.face_width,
            })
        }
        GearType::WormWheel => {
            let t = thread(spec);
            let plain = cyl_dims(&plain_wheel(spec));
            let outside = match spec.wheel_kind {
                WheelKind::Strong => outer_radius(spec),
                WheelKind::Plain => plain.tip_r,
            };
            json!({
                "pitch_diameter": 2.0 * plain.pitch_r,
                "throat_diameter": 2.0 * (plain.pitch_r + spec.addendum * t.m_n),
                "outside_diameter": 2.0 * outside,
                "lead_angle": t.lead_angle.to_degrees(),
            })
        }
        GearType::Spur | GearType::Helical | GearType::Herringbone | GearType::DoubleHelical => dims_reply(&cyl_dims(spec)),
    }
}

/// A gear's diameters and profile shift, as a reply gives them.
pub(crate) fn dims_reply(dims: &CylDims) -> Value {
    json!({
        "pitch_diameter": 2.0 * dims.pitch_r,
        "tip_diameter": 2.0 * dims.tip_r,
        "root_diameter": 2.0 * dims.root_r,
        "base_diameter": 2.0 * dims.base_r,
        "profile_shift": dims.x,
    })
}

/// The warnings `spec` raises, then for a ring whose backlash is below four times its flank fit
/// ([`ring_spline_tolerance`]) `ring_fit`, followed by `notes`, as a reply gives them.
pub(crate) fn warnings_reply(spec: &GearSpec, dims: &CylDims, notes: Vec<Value>) -> Vec<Value> {
    let mut reply: Vec<Value> = warnings(spec, dims).into_iter().map(|w| json!({"code": w.code, "message": w.message})).collect();
    let fit = ring_spline_tolerance(spec.module);
    if spec.gear_type == GearType::Ring && !gear_math::dims::ring_backlash_suffices(spec.module, spec.print.backlash) {
        let least = gear_math::dims::stated_least_ring_backlash(spec.module);
        // to 0.0001 mm, without trailing zeros
        let mm = |v: f64| format!("{v:.4}").trim_end_matches('0').trim_end_matches('.').to_string();
        let message = format!(
            "the ring's tooth flanks are built within {} mm of their exact shape, slightly fuller, so with a backlash of {} mm \
             a pinion may bind: use a backlash of at least {} mm",
            mm(fit),
            mm(spec.print.backlash),
            mm(least)
        );
        reply.push(json!({"code": "ring_fit", "message": message}));
    }
    reply.extend(notes);
    reply
}

/// How close an edit's value must come to the stored one to be the same: a worm made for a
/// picked helical gear stores the module and pitch diameter derived from the gear's (19.99999665679075
/// for 20), which a script or the form may give rounded.
const DERIVED_SAME: f64 = 1e-6;

/// An edit of a gear stored as `old` keeps its stored module, pitch diameter, helix angle and
/// thread share where `new` gives them within [`DERIVED_SAME`]: values derived from another gear
/// are then not taken as changed (the edit rules lock them on a worm pair), and the gear is
/// rebuilt with the stored values its partner was made for.
fn keep_derived(old: &GearSpec, new: &mut GearSpec) {
    for (stored, given) in [
        (old.module, &mut new.module),
        (old.worm_diameter, &mut new.worm_diameter),
        (old.helix_angle_deg, &mut new.helix_angle_deg),
        (old.thread_share, &mut new.thread_share),
    ] {
        if (stored - *given).abs() <= DERIVED_SAME {
            *given = stored;
        }
    }
}

/// Whether `spec` is a strong worm wheel.
fn is_strong_wheel(spec: &GearSpec) -> bool {
    spec.gear_type == GearType::WormWheel && spec.wheel_kind == WheelKind::Strong
}

/// What a reply says of wheel `wheel` (`old`) rebuilt (as `spec`) for worm `worm`'s new thread,
/// where it moves to: a strong wheel is calculated again and moved, which takes a while (a
/// preview's plain stand-in says so itself); a strong wheel made plain is moved
/// (`strong_wheel_edit_seconds`).
fn wheel_rebuilt(wheel: &str, old: &GearSpec, spec: &GearSpec, worm: &str, preview: bool) -> String {
    use gear_math::wheel_sections::strong_wheel_edit_seconds;
    let what = format!("wheel {wheel} is rebuilt for the new thread of worm {worm}");
    match (&spec.wheel_kind, preview) {
        (WheelKind::Strong, false) => {
            format!("{what}: the strong wheel is calculated again and moved (about {} s)", strong_wheel_edit_seconds(spec, true))
        }
        // a preview's own note says the Run calculates it
        (WheelKind::Strong, true) => what,
        (WheelKind::Plain, _) if is_strong_wheel(old) => format!("{what} (about {} s)", strong_wheel_edit_seconds(old, false)),
        (WheelKind::Plain, _) => what,
    }
}

/// What to say of plain wheel `wheel` (`old`, rebuilt as `spec`) when the new thread is one the
/// strong wheel is made for: it stays plain, and how to have it calculated.
pub(crate) fn stays_plain(wheel: &str, old: &GearSpec, spec: &GearSpec) -> Option<String> {
    let back = old.worm_starts != spec.worm_starts && spec.worm_starts <= gear_math::limits::STRONG_WHEEL_STARTS_MAX;
    (back && spec.wheel_kind == WheelKind::Plain)
        .then(|| format!("wheel {wheel} stays plain: choose Strong on wheel {wheel} with Edit Gear to have it calculated again"))
}

/// Why `create` refuses a worm wheel of its own.
const LONE_WORM_WHEEL: &str = "a worm wheel is made by Mate Gear from its worm (relation Worm drive), or from Create as a helical gear \
     that a worm is then mated to";

const PLACEMENT_IGNORED: &str =
    "a gear cannot be moved by editing it: the rebuild keeps its position and axis, so pos_x, pos_y, pos_z and axis were not applied";

/// Whether the create params `raw` ask for a placement other than `shown` (where the gear stands,
/// [`shown_placement`]): a key left out asks for nothing; a position within 1e-6 mm of it is the
/// same. A script's run of `create` gets every key it leaves out filled in by SolidCraft: with
/// where the gear stands, by the dialog hook (`crate::dialog`), or, in a design too large for the
/// hook, with the schema defaults; so all four at their defaults (0, 0, 0, axis Z) at once are
/// taken as not asked (commands.md, "The dialog hook").
fn moves_the_gear(raw: &Value, asked: &Placement, shown: &Placement) -> bool {
    let at_default = |key: &str| match raw.get(key) {
        Some(v) if key == "axis" => v == "Z",
        Some(v) => v.as_f64() == Some(0.0),
        None => false,
    };
    if ["pos_x", "pos_y", "pos_z", "axis"].iter().all(|k| at_default(k)) {
        return false;
    }
    let given = |key: &str| raw.get(key).is_some();
    (0..3).any(|i| given(["pos_x", "pos_y", "pos_z"][i]) && (asked.origin[i] - shown.origin[i]).abs() > 1e-6)
        || (given("axis") && asked.axis != shown.axis)
}

/// A position as a form shows it: rounded to 1e-9 mm, never -0. The dialog hook gives the same
/// numbers as Edit's form (`crate::dialog`).
pub(crate) fn form_number(v: f64) -> f64 {
    let r = (v * 1e9).round() / 1e9;
    if r == 0.0 {
        0.0
    } else {
        r
    }
}

/// The placement Edit shows for a gear and an edit compares with: the centre of its lower face
/// where it stands now (`now`, its frame; rounded to 1e-9 mm), and its saved axis. A gear an edit
/// moved to fit new teeth keeps its saved position, which is where its teeth sit in its component
/// (its joint moved it), so the saved one would be stale; without a frame, the saved one.
pub(crate) fn shown_placement(record: &GearRecord, now: Option<&Frame>) -> Placement {
    match now {
        Some(f) => Placement { origin: f.origin.map(form_number), axis: record.placement.axis },
        None => record.placement.clone(),
    }
}

/// Rebuilds gear `id` with `spec` inside its own component, where it stands: the component, its
/// placement and the joint are kept, so `pos_*` and `axis` of the new params do not apply. The
/// gear is built in its component's frame, so a gear its joint has turned rebuilds turned. When
/// the type, module, tooth count or helix angle change, the component takes the name a new gear
/// of `spec` would get, made unique in the design. A record saved without its placement's id
/// (stage 1) takes the id of the placement found. Returns the updated record and the build's
/// warnings (`Built::notes`).
fn rebuild(
    host: &mut dyn Host,
    store: &Store,
    id: &str,
    old: &GearRecord,
    spec: &GearSpec,
    dims: &CylDims,
    preview: bool,
) -> Result<(GearRecord, Vec<Value>), HostError> {
    let list = host.run("component.list", json!({}))?;
    let frame = component_frame_from(&list, id, old)?;
    let occurrence_id = placement_id(&list, id, old)?;
    // By name, as stage 1 did, unless another component shares it (then by id, V5).
    host.run("component.activate", json!({"component": component_ref(&list, find_component(&list, id, old)?)}))?;
    remove_geometry(host, id, old)?;
    let mut built = build_teeth(host, id, spec, &frame, preview)?;
    build_centre(host, id, spec, dims, &frame, &mut built, preview)?;
    host.run("component.activate.parent", json!({}))?;
    let (component, occurrence) = if component_name(spec, id) != component_name(&old.spec, id) {
        rename_component(host, id, old, occurrence_id, &unique_component_name(store, spec, id))?
    } else {
        (old.component.clone(), old.occurrence.clone())
    };
    let record = GearRecord {
        spec: spec.clone(),
        component,
        occurrence,
        body: built.body,
        features: built.features,
        sketches: built.sketches,
        occurrence_id,
        ..old.clone()
    };
    Ok((record, built.notes))
}

pub(crate) fn unreadable_gear(field: &'static str, id: &str) -> EntryError {
    EntryError::Invalid(SpecError { field, reason: format!("the saved data of gear {id} cannot be read") })
}

pub(crate) fn unknown_gear_id(id: &str) -> EntryError {
    EntryError::Invalid(SpecError { field: "gear_id", reason: format!("there is no gear {id} in this design") })
}

/// List Gears: every gear in the design with its parameters, after dropping the gears whose
/// component or body is gone and the links SolidCraft no longer holds. A read entry: the dropped
/// gears, lost links and current body names are reported, not saved, and SolidCraft's gear links
/// that no stored link explains (`untracked_links`) are reported, never deleted. `trains` gives
/// each train's root and, per end, its ratio (`crate::ratio`).
fn list(host: &mut dyn Host) -> Result<Value, EntryError> {
    let mut store = Store::load(host)?;
    let dropped = store.reconcile(host)?.dropped;
    let lost = store.check_links(&read_joints(host)?);
    let list = host.run("component.list", json!({}))?;
    let frames = gear_frames(&list, &store, &store.gears.keys().cloned().collect::<Vec<_>>());
    let gears: Vec<Value> = store
        .gears
        .iter()
        .map(|(id, r)| {
            let now = frames.get(id);
            let mut item = json!({
                "gear": id,
                "component": r.component,
                "body": r.body,
                "joint": r.joint,
                "spec": to_params(&r.spec, &r.placement, None),
                "axis_now": now.map(|f| f.z),
                "origin_now": now.map(|f| f.origin),
                // A gear whose lock is gone turns on no shaft.
                "shaft_of": if store.lost_locks.contains(id) { Some(id.clone()) } else { store.shaft_base(id) },
            });
            // A mated rack is turned by its placement: its stored axis does not say which way it
            // runs, its frame's x does.
            if r.spec.gear_type == GearType::Rack {
                item["along_now"] = json!(now.map(|f| f.x));
            }
            item
        })
        .collect();
    let links: Vec<Value> = store.links.iter().map(|l| link_reply(&store, l)).collect();
    let unreadable: Vec<Value> = store.unreadable.iter().map(|(id, u)| json!({"gear": id, "reason": u.reason})).collect();
    // A rack and pinion coupling's ratio is a travel per degree (or degrees per mm), not a turn
    // ratio: such a link names its coupling instead.
    let untracked: Vec<Value> = store
        .untracked
        .iter()
        .map(|u| match u.coupling.as_str() {
            "rack_pinion" => json!({"joints": u.joints, "gears": u.gears, "coupling": u.coupling}),
            _ => json!({"joints": u.joints, "gears": u.gears, "ratio": u.ratio}),
        })
        .collect();
    // every train (gears joined by a mesh), with the ratio of its root to each end
    let wheels = store.gears.iter().map(|(id, r)| (id.clone(), crate::ratio::Wheel::of(&r.spec))).collect();
    let trains: Vec<Value> = crate::ratio::trains(&wheels, &store.links).iter().map(crate::ratio::train_reply).collect();
    let mut reply = json!({"gears": gears, "links": links, "trains": trains, "dropped": dropped, "unreadable": unreadable, "untracked_links": untracked});
    if !store.unreadable_links.is_empty() {
        reply["unreadable_links"] = store.unreadable_links.iter().map(|u| json!({"link": u.raw, "reason": u.reason})).collect();
    }
    if !lost.is_empty() {
        reply["lost_links"] = lost.iter().map(|l| json!({"a": l.a, "b": l.b, "kind": l.kind})).collect();
    }
    Ok(reply)
}

/// A link as `list` gives it: `{a, b, kind}`, and, when both gears' specs are readable, a mesh's
/// `ratio` (teeth of b / teeth of a; a ring pair's is positive, both turning the same way) and
/// `centre_distance`, plus the unsigned `shaft_angle` (degrees) of a crossed pair; a rack pair's
/// `travel_per_turn` and `pitch_line_distance` (the pinion's, whichever of the two is a); a worm
/// pair's `ratio` (wheel teeth / worm starts, whichever of the two is a), `centre_distance`,
/// `shaft_angle` 90, `lead_angle` (degrees) and `wheel_kind` (`strong` or `plain`; a helical gear
/// made with Create is a plain wheel). A shaft link has nothing more.
fn link_reply(store: &Store, link: &Link) -> Value {
    let mut reply = json!({"a": link.a, "b": link.b, "kind": link.kind});
    let (Some(a), Some(b)) = (store.gears.get(&link.a), store.gears.get(&link.b)) else { return reply };
    match link.kind.as_str() {
        kinds::GEAR => {
            let pair = parallel_geometry(&a.spec, &b.spec);
            reply["ratio"] = json!(pair.ratio);
            reply["centre_distance"] = json!(pair.centre_distance);
        }
        kinds::CROSSED => {
            let pair = crossed_geometry(&a.spec, &b.spec);
            reply["ratio"] = json!(pair.ratio);
            reply["centre_distance"] = json!(pair.centre_distance);
            reply["shaft_angle"] = json!(pair.shaft_angle.to_degrees().abs());
        }
        kinds::INTERNAL => {
            let (pinion, ring) = if a.spec.gear_type == GearType::Ring { (&b.spec, &a.spec) } else { (&a.spec, &b.spec) };
            reply["ratio"] = json!(b.spec.teeth as f64 / a.spec.teeth as f64);
            reply["centre_distance"] = json!(internal_geometry(pinion, ring).centre_distance);
        }
        kinds::RACK => {
            let (pinion, rack) = if a.spec.gear_type == GearType::Rack { (&b.spec, &a.spec) } else { (&a.spec, &b.spec) };
            let pair = rack_geometry(pinion, rack);
            reply["travel_per_turn"] = json!(pair.travel_per_turn);
            reply["pitch_line_distance"] = json!(pair.pitch_line_distance);
        }
        kinds::WORM => {
            let (worm, wheel) = if a.spec.gear_type == GearType::Worm { (&a.spec, &b.spec) } else { (&b.spec, &a.spec) };
            let pair = worm_geometry(worm, wheel);
            reply["ratio"] = json!(pair.ratio);
            reply["centre_distance"] = json!(pair.centre_distance);
            reply["shaft_angle"] = json!(90.0);
            reply["lead_angle"] = json!(pair.lead_angle.to_degrees());
            // a helical gear made with Create is a plain wheel
            let plain = wheel.gear_type != GearType::WormWheel || wheel.wheel_kind == WheelKind::Plain;
            reply["wheel_kind"] = json!(if plain { "plain" } else { "strong" });
        }
        _ => {}
    }
    reply
}

const EDIT_NOTE: &str = "call gears.create with these params and gear_id to change the gear";

/// Edit Gear. A picked gear body (the dialog) opens the Create Gear form with the gear's saved
/// values and its id. `gear_id` (a script) replies with those params instead: SolidCraft fails a
/// whole scripted run that calls `forms.open` (commands.md), so it is not called there.
fn edit(host: &mut dyn Host, params: &Value) -> Result<Value, EntryError> {
    let target = read_target(params, "pick the gear to edit").map_err(EntryError::Invalid)?;
    let mut store = Store::load(host)?;
    let reconciled = store.reconcile(host)?;
    let lost = store.check_links(&read_joints(host)?);
    let page = crate::manual::shown::remove_page(host, &mut store)?;
    let id = match &target {
        Target::Body(body) => match (store.find_by_body(body), store.find_unreadable_by_body(body)) {
            (Some(id), _) => id,
            (None, Some(id)) => return Err(unreadable_gear("gear", id)),
            (None, None) => {
                return Err(EntryError::Invalid(SpecError { field: "gear", reason: format!("{body} was not made by Gearwright") }))
            }
        },
        Target::Id(id) if store.unreadable.contains_key(id.as_str()) => return Err(unreadable_gear("gear_id", id)),
        Target::Id(id) => store.gears.get_key_value(id.as_str()).map(|(k, _)| k.as_str()).ok_or_else(|| unknown_gear_id(id))?,
    };
    let record = &store.gears[id];
    // where the gear stands now: an edit that moved it to fit new teeth left its saved position
    // where its teeth sit in its component
    let list = host.run("component.list", json!({}))?;
    let now = component_frame_from(&list, id, record).ok();
    let form = to_params(&record.spec, &shown_placement(record, now.as_ref()), Some(id));
    let id = id.to_string();
    if reconciled.changed() || !lost.is_empty() || page.changed {
        store.save(host)?;
    }
    // the manual's page left in the design is said, only then
    let with_warning = |mut reply: Value| {
        if let Some(warning) = &page.warning {
            reply["warnings"] = json!([warning]);
        }
        reply
    };
    if matches!(target, Target::Id(_)) {
        return Ok(with_warning(json!({"gear": id, "params": form, "note": EDIT_NOTE})));
    }
    host.open_form("create", form)?;
    Ok(with_warning(json!({"gear": id})))
}

/// [`component_name`], or, when the design already has a component of that name (the user's),
/// the first free one of `<name> (<id>)` (also for g1), `<name> (<id> 2)`, `<name> (<id> 3)`, ...,
/// where `<name>` is the name without the id: so the component's placement is `<name>:1` (V5).
pub(crate) fn unique_component_name(store: &Store, spec: &GearSpec, id: &str) -> String {
    let plain = component_name(spec, "g1");
    std::iter::once(component_name(spec, id))
        .chain(std::iter::once(format!("{plain} ({id})")))
        .chain((2..).map(|n| format!("{plain} ({id} {n})")))
        .find(|name| !store.component_names.contains(name))
        .expect("an endless list of names has a free one")
}

/// "Spur m2 z20", "Helical m2 z20 β20", "Herringbone m2 z20 β20", "Double helical m2 z20 β20";
/// "Ring m2 z60", "Ring m2 z60 β20" (helical), "Herringbone ring m2 z60 β20", "Rack m2 z10", "Rack
/// m2 z10 β20" (helical); "Worm m2 1 start", "Worm m2 2 starts", "Worm wheel m2 z40", "Worm wheel
/// m2 z40 plain" (a worm's axial module to 4 decimals: a worm made for a helical gear has one
/// worked out from its normal module, 1.9999996 for 2). From the second gear on the id is appended, "Spur m2 z20 (g2)", so names stay
/// unique.
fn component_name(spec: &GearSpec, id: &str) -> String {
    let name = match spec.gear_type {
        GearType::Worm => {
            let n = spec.worm_starts;
            format!("Worm m{} {n} start{}", crate::ratio::number(spec.module, 4), if n == 1 { "" } else { "s" })
        }
        GearType::WormWheel => {
            let plain = if spec.wheel_kind == WheelKind::Plain { " plain" } else { "" };
            format!("Worm wheel m{} z{}{plain}", crate::ratio::number(spec.module, 4), spec.teeth)
        }
        _ => wheel_name(spec),
    };
    if id == "g1" {
        name
    } else {
        format!("{name} ({id})")
    }
}

/// [`component_name`] of a type before worms, without the id.
fn wheel_name(spec: &GearSpec) -> String {
    let helix = if spec.family() == GearType::Spur { String::new() } else { format!(" β{}", spec.helix_angle_deg) };
    let kind = match (&spec.gear_type, &spec.form) {
        (GearType::Spur, _) => "Spur",
        (GearType::Helical, _) => "Helical",
        (GearType::Herringbone, _) => "Herringbone",
        (GearType::DoubleHelical, _) => "Double helical",
        (GearType::Ring, Form::Herringbone) => "Herringbone ring",
        (GearType::Ring, _) => "Ring",
        (GearType::Rack, Form::Herringbone) => "Herringbone rack",
        (GearType::Rack, _) => "Rack",
        (GearType::Worm | GearType::WormWheel, _) => unreachable!("named by component_name"),
    };
    format!("{kind} m{} z{}{helix}", spec.module, spec.teeth)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::frame::Axis;
    use crate::host::HostErrorKind;
    use crate::host::{FakeComponent, FakeHost};
    use crate::params::{parse_create, Placement};
    use crate::store::Store;
    use serde_json::json;

    fn commands(host: &FakeHost) -> Vec<&str> {
        host.calls.iter().map(|(c, _)| c.as_str()).collect()
    }

    fn find<'a>(host: &'a FakeHost, command: &str) -> Vec<&'a Value> {
        host.calls.iter().filter(|(c, _)| c == command).map(|(_, p)| p).collect()
    }

    #[test]
    fn create_makes_component_and_joint_around_the_build() {
        let mut host = FakeHost::default();
        let reply = execute(&mut host, "create", &json!({"pos_x": 30, "axis": "Y"})).unwrap();
        let order = commands(&host);
        let create = order.iter().position(|c| *c == "component.create").unwrap();
        let first_sketch = order.iter().position(|c| *c == "sketch.create").unwrap();
        let parent = order.iter().position(|c| *c == "component.activate.parent").unwrap();
        let last_feature = order.iter().rposition(|c| c.starts_with("solid.")).unwrap();
        assert!(create < first_sketch && last_feature < parent);
        assert_eq!(
            find(&host, "component.create")[0],
            &json!({"name": "Spur m2 z20", "parent": "root", "activate": true})
        );
        assert_eq!(
            find(&host, "occurrence.ground")[0],
            &json!({"occurrence": "Spur m2 z20:1", "grounded": false})
        );
        assert_eq!(
            find(&host, "joint.as_built")[0],
            &json!({"type": "revolute", "a": 0, "b": "Spur m2 z20:1",
                    "at": {"point": [30.0, 0.0, 0.0], "z": [0.0, 1.0, 0.0]}, "name": "g1 Axis"})
        );
        assert_eq!(reply["gear"], "g1");
        assert_eq!(reply["component"], "Spur m2 z20");
        assert_eq!(reply["body"], "g1 Gear");
        assert_eq!(reply["joint"], "g1 Axis");
        assert_eq!(reply["dims"]["pitch_diameter"], 40.0);
        assert_eq!(reply["dims"]["tip_diameter"], 44.0);
        assert_eq!(reply["dims"]["root_diameter"], 35.0);
        assert_eq!(reply["dims"]["profile_shift"], 0.0);
        assert!((reply["dims"]["base_diameter"].as_f64().unwrap() - 40.0 * 20f64.to_radians().cos()).abs() < 1e-9);
        assert_eq!(reply["warnings"], json!([]));
        assert_eq!(*order.last().unwrap(), "view.fit");
    }

    #[test]
    fn second_gear_gets_g2_and_suffixed_name() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        host.calls.clear();
        let reply = execute(&mut host, "create", &json!({"type": "helical", "pos_x": 50})).unwrap();
        assert_eq!(reply["gear"], "g2");
        assert_eq!(reply["component"], "Helical m2 z20 β20 (g2)");
        assert_eq!(reply["body"], "g2 Gear");
        assert_eq!(reply["joint"], "g2 Axis");
        assert_eq!(find(&host, "component.create")[0]["name"], "Helical m2 z20 β20 (g2)");
        assert_eq!(find(&host, "joint.as_built")[0]["b"], "Helical m2 z20 β20 (g2):1");
        assert!(host.calls.iter().all(|(_, p)| p.get("name").and_then(Value::as_str).is_none_or(|n| !n.starts_with("g1 "))));
        let store = Store::load(&mut host).unwrap();
        assert_eq!(store.gears.keys().collect::<Vec<_>>(), ["g1", "g2"]);
        assert_eq!(store.next_id, 3);
    }

    #[test]
    fn component_names_follow_type_module_and_teeth() {
        let mut host = FakeHost::default();
        let name = |host: &mut FakeHost, params: Value| execute(host, "create", &params).unwrap()["component"].clone();
        assert_eq!(name(&mut host, json!({"type": "herringbone", "module": 1.5, "teeth": 31, "helix_angle": 30})), "Herringbone m1.5 z31 β30");
        assert_eq!(name(&mut host, json!({"module": 0.8, "teeth": 12})), "Spur m0.8 z12 (g2)");
        assert_eq!(name(&mut host, json!({"type": "double_helical"})), "Double helical m2 z20 β20 (g3)");
        let mut first = FakeHost::default();
        assert_eq!(name(&mut first, json!({"type": "double_helical", "module": 1.5, "teeth": 31, "helix_angle": 30})), "Double helical m1.5 z31 β30");
    }

    #[test]
    fn component_names_of_rings_and_racks() {
        let spec = |v: Value| parse_create(&v).unwrap().spec;
        assert_eq!(component_name(&spec(json!({"type": "ring", "teeth": 60})), "g1"), "Ring m2 z60");
        assert_eq!(component_name(&spec(json!({"type": "ring", "teeth": 60, "form": "helical"})), "g1"), "Ring m2 z60 β20");
        assert_eq!(component_name(&spec(json!({"type": "ring", "teeth": 60, "form": "herringbone"})), "g1"), "Herringbone ring m2 z60 β20");
        assert_eq!(component_name(&spec(json!({"type": "rack", "teeth": 10})), "g1"), "Rack m2 z10");
        assert_eq!(component_name(&spec(json!({"type": "rack", "teeth": 10, "form": "helical"})), "g1"), "Rack m2 z10 β20");
        assert_eq!(component_name(&spec(json!({"type": "rack", "teeth": 10})), "g3"), "Rack m2 z10 (g3)");
    }

    #[test]
    fn create_worm_rides_a_revolute_joint() {
        let mut host = FakeHost::default();
        let reply = execute(&mut host, "create", &json!({"type": "worm"})).unwrap();
        assert_eq!((&reply["gear"], &reply["component"], &reply["body"], &reply["joint"]), (&json!("g1"), &json!("Worm m2 1 start"), &json!("g1 Gear"), &json!("g1 Axis")));
        assert_eq!(
            find(&host, "joint.as_built")[0],
            &json!({"type": "revolute", "a": 0, "b": "Worm m2 1 start:1", "at": {"point": [0.0, 0.0, 0.0], "z": [0.0, 0.0, 1.0]}, "name": "g1 Axis"})
        );
        let close = |v: &Value, expected: f64| assert!((v.as_f64().unwrap() - expected).abs() < 1e-6, "{v} against {expected}");
        let dims = &reply["dims"];
        close(&dims["lead_angle"], 5.710593);
        close(&dims["lead"], std::f64::consts::TAU); // pi x 2
        close(&dims["pitch_diameter"], 20.0);
        close(&dims["tip_diameter"], 23.980149);
        close(&dims["root_diameter"], 15.024814);
        close(&dims["length"], 40.0);
        assert_eq!(reply["warnings"], json!([]));
        // the coil, its core and ends, then the dialog's round bore
        let order = commands(&host);
        let coil = order.iter().position(|c| *c == "solid.coil").unwrap();
        let bore = order.iter().rposition(|c| *c == "solid.extrude").unwrap();
        assert!(coil < bore && bore < order.iter().position(|c| *c == "component.activate.parent").unwrap());
        let store = Store::load(&mut host).unwrap();
        let record = &store.gears["g1"];
        assert_eq!(record.joint, "g1 Axis");
        assert_eq!(record.features, ["g1 Coil 1", "g1 Core", "g1 End 1", "g1 End 2", "g1 Bore"]);
        assert_eq!(record.sketches, ["g1 Thread 1", "g1 Bore"]);
        assert_eq!(record.spec, parse_create(&json!({"type": "worm"})).unwrap().spec);
    }

    /// The heaviest worm Create makes stays well inside the host call budget: 4 starts with a hub,
    /// set screw, nut trap and bore.
    #[test]
    fn a_four_start_worm_with_its_centre_features_takes_few_calls() {
        let mut host = FakeHost::default();
        let params = json!({"type": "worm", "starts": 4, "hub": true, "hub_diameter": 15, "hub_height": 8, "set_screw": "M3",
                            "nut_trap": true, "bore_type": "round", "bore_diameter": 5});
        let reply = execute(&mut host, "create", &params).unwrap();
        assert_eq!(reply["component"], "Worm m2 4 starts");
        assert_eq!(find(&host, "solid.coil").len(), 4);
        assert!(host.calls.len() <= 40, "{} host calls", host.calls.len());
        // and a second worm is named with its id
        assert_eq!(execute(&mut host, "create", &json!({"type": "worm", "starts": 2, "pos_x": 50})).unwrap()["component"], "Worm m2 2 starts (g2)");
    }

    #[test]
    fn a_lone_worm_wheel_is_refused() {
        let mut host = FakeHost::default();
        let e = execute(&mut host, "create", &json!({"type": "worm_wheel"})).unwrap_err();
        let EntryError::Invalid(e) = e else { panic!("{e:?}") };
        assert_eq!(e.field, "type");
        assert!(e.reason.contains("made by Mate Gear"), "{}", e.reason);
        assert!(host.calls.is_empty(), "{:?}", host.calls);
        // also with values that would be refused on their own fields
        let e = execute(&mut host, "create", &json!({"type": "worm_wheel", "teeth": 2})).unwrap_err();
        assert!(matches!(e, EntryError::Invalid(SpecError { field: "type", .. })), "{e:?}");
    }

    /// Edit does not make another gear a worm wheel (only Mate makes one): refused on `type`
    /// before anything is changed, whatever the other values.
    #[test]
    fn edit_does_not_make_a_worm_wheel() {
        for type_before in ["spur", "helical", "worm"] {
            let mut host = FakeHost::default();
            execute(&mut host, "create", &json!({"type": type_before})).unwrap();
            host.calls.clear();
            for params in [json!({"gear_id": "g1", "type": "worm_wheel", "teeth": 40, "face_width": 12, "pressure_angle": 25}),
                           json!({"gear_id": "g1", "type": "worm_wheel", "wheel_kind": "plain"}),
                           // a strong wheel for 2 starts, which validate refuses on wheel_kind
                           json!({"gear_id": "g1", "type": "worm_wheel", "starts": 2})] {
                let e = execute(&mut host, "create", &params).unwrap_err();
                let EntryError::Invalid(e) = e else { panic!("{e:?}") };
                assert_eq!(e.field, "type");
                assert!(e.reason.contains("made by Mate Gear"), "{}", e.reason);
            }
            let changing: Vec<&String> = host.calls.iter().map(|(c, _)| c).filter(|c| !matches!(c.as_str(), "plugin.preview" | "storage.get")).collect();
            assert!(changing.is_empty(), "{type_before}: {changing:?}");
        }
    }

    /// A host holding gear g1 made by `create` and then stored as the worm wheel `wheel` (as Mate
    /// will store one), for Edit's rebuild of it.
    fn stored_wheel(wheel: &Value) -> FakeHost {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        let mut store = Store::load(&mut host).unwrap();
        store.gears.get_mut("g1").unwrap().spec = read_create(wheel).unwrap().spec;
        store.save(&mut host).unwrap();
        host.calls.clear();
        host
    }

    /// The heaviest strong wheel run: Edit of a stored wheel of 5 planes with every centre
    /// feature a wheel takes (round bore with keyway, hub, set screw, nut trap), or with no bore
    /// (the core joined). Its host calls are pinned, far under the 200-call margin; z24 and z80
    /// take as many. A preview builds the plain wheel in fewer.
    #[test]
    fn the_heaviest_strong_wheel_run_takes_few_calls() {
        let heavy = json!({"gear_id": "g1", "type": "worm_wheel", "teeth": 80, "face_width": 16, "keyway": true, "hub": true,
                           "hub_diameter": 30, "hub_height": 8, "set_screw": "M3", "nut_trap": true});
        let bare = json!({"gear_id": "g1", "type": "worm_wheel", "teeth": 80, "face_width": 16, "bore_type": "none"});
        let count = |params: &Value, preview: bool| {
            let mut host = stored_wheel(params);
            host.preview = preview;
            let reply = execute(&mut host, "create", params).unwrap();
            assert_eq!(reply["body"], "g1 Gear");
            let lofts = find(&host, "solid.loft").len();
            assert_eq!(lofts, usize::from(!preview));
            host.calls.len()
        };
        assert_eq!(count(&heavy, false), 63);
        assert_eq!(count(&bare, false), 53);
        let mut z24 = heavy.clone();
        z24["teeth"] = json!(24);
        assert_eq!(count(&z24, false), 63);
        assert!(count(&heavy, true) < 63);
    }

    #[test]
    fn component_names_and_dims_of_worm_wheels() {
        let wheel = |kind: &str| {
            read_create(&json!({"type": "worm_wheel", "teeth": 40, "face_width": 12, "pressure_angle": 25, "wheel_kind": kind})).unwrap().spec
        };
        assert_eq!(component_name(&wheel("strong"), "g1"), "Worm wheel m2 z40");
        assert_eq!(component_name(&wheel("plain"), "g2"), "Worm wheel m2 z40 plain (g2)");
        let close = |v: &Value, expected: f64| assert!((v.as_f64().unwrap() - expected).abs() < 1e-6, "{v} against {expected}");
        let strong = reply_dims(&wheel("strong"));
        close(&strong["pitch_diameter"], 80.0);
        close(&strong["throat_diameter"], 83.980149);
        close(&strong["outside_diameter"], 85.970224);
        close(&strong["lead_angle"], 5.710593);
        close(&reply_dims(&wheel("plain"))["outside_diameter"], 83.980149);
    }

    #[test]
    fn reply_dims_of_a_ring_and_a_rack() {
        let close = |v: &Value, expected: f64| assert!((v.as_f64().unwrap() - expected).abs() < 1e-6, "{v} against {expected}");
        let ring = reply_dims(&parse_create(&json!({"type": "ring", "teeth": 60, "ring_rim": 5})).unwrap().spec);
        close(&ring["pitch_diameter"], 120.0);
        close(&ring["tip_diameter"], 116.0);
        close(&ring["root_diameter"], 125.0);
        close(&ring["outside_diameter"], 135.0);
        close(&ring["base_diameter"], 120.0 * 20f64.to_radians().cos());
        assert_eq!(ring["profile_shift"], 0.0);
        let rack = reply_dims(&parse_create(&json!({"type": "rack", "teeth": 10})).unwrap().spec);
        // pi m = 6.283185, ten pitches 62.831853
        close(&rack["pitch"], 2.0 * std::f64::consts::PI);
        close(&rack["length"], 20.0 * std::f64::consts::PI);
        close(&rack["height"], 12.0);
        close(&rack["pitch_line_height"], 10.0);
        assert_eq!(rack.as_object().unwrap().len(), 4, "{rack}");
        // a wheel's are dims_reply's, unchanged
        let spur = GearSpec::default();
        assert_eq!(reply_dims(&spur), dims_reply(&cyl_dims(&spur)));
    }

    /// A rack is its own component like any gear, but slides: a slider joint along its frame's x
    /// (its length) through its origin, named `<id> Slide`, and no revolute. It has no centre
    /// features and no circle.
    #[test]
    fn create_rack_rides_a_slider() {
        let mut host = FakeHost::default();
        let reply = execute(&mut host, "create", &json!({"type": "rack", "teeth": 10})).unwrap();
        assert_eq!(
            find(&host, "joint.as_built"),
            [&json!({"type": "slider", "a": 0, "b": "Rack m2 z10:1", "at": {"point": [0.0, 0.0, 0.0], "z": [1.0, 0.0, 0.0]}, "name": "g1 Slide"})]
        );
        assert_eq!((&reply["component"], &reply["body"], &reply["joint"]), (&json!("Rack m2 z10"), &json!("g1 Gear"), &json!("g1 Slide")));
        assert!((reply["dims"]["length"].as_f64().unwrap() - 62.831853).abs() < 1e-6, "{reply}");
        assert_eq!(reply["warnings"], json!([]));
        assert!(find(&host, "sketch.circle.center").is_empty());
        assert_eq!(find(&host, "sketch.create").len(), 1);
        assert_eq!(host.joints.iter().map(|j| j.kind.as_str()).collect::<Vec<_>>(), ["slider"]);
        let record = &Store::load(&mut host).unwrap().gears["g1"];
        assert_eq!(record.joint, "g1 Slide");
        assert_eq!((record.features.clone(), record.sketches.clone()), (vec!["g1 Teeth".to_string()], vec!["g1 Profile".to_string()]));
        assert_eq!(record.spec.gear_type, GearType::Rack);
        // far inside the 256 host calls of a run, for 200 teeth as for 10
        assert!(host.calls.len() <= 20, "{}", host.calls.len());
    }

    /// A rack its slider has moved 7 mm rebuilds where it now stands (its frame carried by the
    /// placement's transform), keeps its slider and takes the name of its new tooth count.
    #[test]
    fn a_slid_rack_rebuilds_where_it_stands() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({"type": "rack", "teeth": 10})).unwrap();
        host.parts[0].transform = Some([[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [7.0, 0.0, 0.0, 1.0]]);
        host.calls.clear();
        let reply = execute(&mut host, "create", &json!({"gear_id": "g1", "type": "rack", "teeth": 14})).unwrap();
        let profile = find(&host, "sketch.create")[0];
        assert_eq!(profile["plane"], json!({"origin": [7.0, 0.0, 0.0], "x_dir": [1.0, 0.0, 0.0], "y_dir": [0.0, 1.0, 0.0]}));
        assert!(find(&host, "joint.as_built").is_empty());
        assert_eq!(host.joints.iter().map(|j| (j.name.as_str(), j.kind.as_str())).collect::<Vec<_>>(), [("g1 Slide", "slider")]);
        assert_eq!((&reply["component"], &reply["joint"]), (&json!("Rack m2 z14"), &json!("g1 Slide")));
        let record = &Store::load(&mut host).unwrap().gears["g1"];
        assert_eq!((record.component.as_str(), record.occurrence.as_str(), record.joint.as_str()), ("Rack m2 z14", "Rack m2 z14:1", "g1 Slide"));
        assert_eq!(record.placement, Placement { origin: [0.0; 3], axis: Axis::Z });
    }

    fn refused_type(host: &mut FakeHost, params: Value) -> String {
        host.calls.clear();
        match execute(host, "create", &params) {
            Err(EntryError::Invalid(e)) => {
                assert_eq!(e.field, "type", "{params}: {e:?}");
                assert!(host.calls.iter().all(|(c, _)| c != "timeline.delete" && !c.starts_with("sketch.") && c != "storage.set"), "{params}");
                e.reason
            }
            other => panic!("{params}: {other:?}"),
        }
    }

    /// A rack slides on a slider, every other gear turns on a revolute joint: a rebuild may not
    /// cross between them (the joint would be of the wrong kind), linked or not, and is refused
    /// before anything is deleted or built.
    #[test]
    fn a_rebuild_keeps_the_joint_kind() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        let reason = refused_type(&mut host, json!({"gear_id": "g1", "type": "rack", "form": "straight", "teeth": 10}));
        // Gears' own refusal behind SolidCraft's in the case edit-spur-to-rack, nothing deleted or built
        assert_eq!(
            reason,
            "a rack slides on a slider joint and every other gear turns on a revolute joint, so gear g1 cannot change to or from a rack: create a new gear instead"
        );
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({"type": "rack", "form": "straight", "teeth": 10})).unwrap();
        for other in [json!({"gear_id": "g1", "type": "spur"}), json!({"gear_id": "g1", "type": "ring", "form": "straight", "teeth": 60, "ring_rim": 5})] {
            refused_type(&mut host, other);
        }
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({"type": "ring", "form": "straight", "teeth": 60, "ring_rim": 5})).unwrap();
        refused_type(&mut host, json!({"gear_id": "g1", "type": "rack", "form": "straight", "teeth": 10}));
        // within a kind a type may change: spur to ring and back, rack straight to helical
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        execute(&mut host, "create", &json!({"gear_id": "g1", "type": "ring", "form": "straight", "teeth": 60, "ring_rim": 5})).unwrap();
        execute(&mut host, "create", &json!({"gear_id": "g1", "type": "spur"})).unwrap();
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({"type": "rack", "form": "straight", "teeth": 10})).unwrap();
        execute(&mut host, "create", &json!({"gear_id": "g1", "type": "rack", "form": "helical", "teeth": 10})).unwrap();
    }

    /// A ring cannot be on a shaft: neither a gear stacked on another's shaft nor the base gear
    /// of a shaft may become a ring (nor stop being one, which a ring on a shaft never is).
    #[test]
    fn a_gear_on_a_shaft_does_not_become_a_ring() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        execute(&mut host, "mate", &json!({"gear_id": "g1", "relation": "same_shaft", "teeth": 18, "face_width": 10})).unwrap();
        let ring = |id: &str| json!({"gear_id": id, "type": "ring", "form": "straight", "teeth": 60, "ring_rim": 5});
        for id in ["g1", "g2"] {
            let reason = refused_type(&mut host, ring(id));
            assert!(reason.contains("cannot be on a shaft"), "{id}: {reason}");
        }
        // a wheel type change on the shaft is still free
        execute(&mut host, "create", &json!({"gear_id": "g2", "type": "helical", "teeth": 18})).unwrap();
    }

    /// A ring's flanks are fitted within 0.0015 module (0.001 to 0.0075 mm), slightly fatter than
    /// the outline the mesh mathematics uses: below four times that backlash, the reply warns.
    #[test]
    fn a_ring_warns_when_its_backlash_is_near_its_flank_fit() {
        let warnings = |params: Value| execute(&mut FakeHost::default(), "create", &params).unwrap()["warnings"].clone();
        let ring = |extra: Value| {
            let mut p = json!({"type": "ring", "form": "straight", "teeth": 60, "ring_rim": 5});
            p.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            p
        };
        let w = warnings(ring(json!({"module": 20, "teeth": 40, "ring_rim": 20, "backlash": 0.02})));
        let w = w.as_array().unwrap();
        assert_eq!(w.len(), 1, "{w:?}");
        assert_eq!(w[0]["code"], "ring_fit");
        let message = w[0]["message"].as_str().unwrap();
        assert!(message.contains("0.0075 mm") && message.contains("0.03 mm") && message.contains("bind"), "{message}");
        assert_eq!(warnings(ring(json!({}))), json!([]));
        // 4 x 0.003 = 0.012 at module 2: 0.011 warns, 0.012 does not
        assert_eq!(warnings(ring(json!({"backlash": 0.011})))[0]["code"], "ring_fit");
        assert_eq!(warnings(ring(json!({"backlash": 0.012}))), json!([]));
        // a wheel at the same backlash does not
        assert_eq!(warnings(json!({"module": 20, "teeth": 20, "backlash": 0.02, "bore_type": "none"})), json!([]));
        // a rebuild warns too
        let mut host = FakeHost::default();
        execute(&mut host, "create", &ring(json!({}))).unwrap();
        let reply = execute(&mut host, "create", &ring(json!({"gear_id": "g1", "backlash": 0.005}))).unwrap();
        assert_eq!(reply["warnings"][0]["code"], "ring_fit");
    }

    /// The least backlash the `ring_fit` warning names is enough: entering it raises no warning,
    /// at every module from 0.3 to 20, and the ring check accepts it as enough.
    #[test]
    fn the_least_backlash_a_ring_warning_names_does_not_warn() {
        for tenths in 3..=200 {
            let module = tenths as f64 / 10.0;
            let ring = |backlash: f64| {
                json!({"type": "ring", "form": "straight", "teeth": 60, "module": module, "ring_rim": module.max(5.0), "backlash": backlash})
            };
            let w = execute(&mut FakeHost::default(), "create", &ring(0.0)).unwrap()["warnings"].clone();
            let message = w.as_array().unwrap().iter().find(|w| w["code"] == "ring_fit").unwrap_or_else(|| panic!("module {module}: {w}"))["message"]
                .as_str()
                .unwrap()
                .to_string();
            let figure: f64 = message.rsplit("at least ").next().unwrap().trim_end_matches(" mm").parse().unwrap_or_else(|_| panic!("{message}"));
            let w = execute(&mut FakeHost::default(), "create", &ring(figure)).unwrap()["warnings"].clone();
            assert!(w.as_array().unwrap().iter().all(|w| w["code"] != "ring_fit"), "module {module}: {figure} warns: {w}");
        }
    }

    /// `list` gives a rack where it stands (its frame's z is its width direction, as a gear's
    /// axis) and on no other gear's shaft.
    #[test]
    fn a_rack_is_listed_where_it_stands() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({"type": "rack", "teeth": 10, "axis": "X", "pos_x": 5})).unwrap();
        host.parts[0].transform = Some([[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 3.0, 0.0, 1.0]]);
        let listed = execute(&mut host, "list", &json!({})).unwrap();
        let rack = &listed["gears"][0];
        assert_eq!((&rack["joint"], &rack["axis_now"], &rack["origin_now"], &rack["shaft_of"]), (&json!("g1 Slide"), &json!([1.0, 0.0, 0.0]), &json!([5.0, 3.0, 0.0]), &json!("g1")));
        assert_eq!((&listed["links"], &listed["untracked_links"]), (&json!([]), &json!([])));
    }

    /// A ring is created as any gear (component, revolute joint, record), with no centre
    /// feature; it can be rebuilt by `gear_id` and listed.
    #[test]
    fn a_ring_is_created_rebuilt_and_listed() {
        let mut host = FakeHost::default();
        let reply = execute(&mut host, "create", &json!({"type": "ring", "form": "straight", "teeth": 60, "ring_rim": 5})).unwrap();
        assert_eq!((&reply["component"], &reply["body"], &reply["joint"]), (&json!("Ring m2 z60"), &json!("g1 Gear"), &json!("g1 Axis")));
        assert_eq!(reply["dims"]["outside_diameter"], 135.0);
        assert_eq!(find(&host, "sketch.circle.center").len(), 1);
        let record = &Store::load(&mut host).unwrap().gears["g1"];
        assert_eq!(record.features, vec!["g1 Teeth"]);
        assert_eq!(record.sketches, vec!["g1 Profile"]);
        assert_eq!(record.spec.gear_type, GearType::Ring);

        host.calls.clear();
        let reply = execute(&mut host, "create", &json!({"gear_id": "g1", "type": "ring", "form": "helical", "teeth": 60, "ring_rim": 5})).unwrap();
        assert_eq!(reply["component"], "Ring m2 z60 β20");
        assert_eq!(find(&host, "timeline.delete").len(), 1);
        assert_eq!(find(&host, "solid.sweep")[0]["twist"], "3.266052 deg");

        let listed = execute(&mut host, "list", &json!({})).unwrap();
        assert_eq!(listed["gears"][0]["spec"]["type"], "ring", "{listed}");
    }

    #[test]
    fn create_saves_record_with_all_feature_names() {
        let mut host = FakeHost::default();
        let params = json!({"type": "spur", "teeth": 40, "tooth_chamfer": 0.5, "hub": true, "hub_diameter": 18, "hub_height": 8,
                            "set_screw": "M3", "nut_trap": true, "body_style": "holes", "pos_z": 5});
        execute(&mut host, "create", &params).unwrap();
        let features: Vec<String> = host
            .calls
            .iter()
            .filter(|(c, _)| c.starts_with("solid."))
            .map(|(_, p)| p["name"].as_str().unwrap().to_string())
            .collect();
        let sketches: Vec<String> =
            find(&host, "sketch.create").iter().map(|p| p["name"].as_str().unwrap().to_string()).collect();
        assert!(features.len() >= 6, "{features:?}");
        // saved once, just before the final view command
        let order = commands(&host);
        assert_eq!(order.iter().filter(|c| **c == "storage.set").count(), 1);
        assert_eq!(order[order.len() - 2..], ["storage.set", "view.fit"]);

        let store = Store::load(&mut host).unwrap();
        let record = &store.gears["g1"];
        let expected = parse_create(&params).unwrap();
        assert_eq!(record.spec, expected.spec);
        assert_eq!(record.placement, Placement { origin: [0.0, 0.0, 5.0], axis: Axis::Z });
        assert_eq!(record.component, "Spur m2 z40");
        assert_eq!(record.occurrence, "Spur m2 z40:1");
        assert_eq!(record.body, "g1 Gear");
        assert_eq!(record.joint, "g1 Axis");
        let sorted = |mut v: Vec<String>| {
            v.sort();
            v
        };
        assert_eq!(sorted(record.features.clone()), sorted(features));
        assert_eq!(sorted(record.sketches.clone()), sorted(sketches));
    }

    #[test]
    fn preview_run_also_fits_view() {
        // plugins.md "Preview": the first successful preview applies the run's last view command.
        let mut host = FakeHost::previewing();
        let reply = execute(&mut host, "create", &json!({"type": "herringbone"})).unwrap();
        assert_eq!(find(&host, "solid.mirror")[0]["combine"], false);
        assert_eq!(reply["body"], "g1 Gear");
        assert_eq!(find(&host, "joint.as_built").len(), 1);
        assert_eq!(*commands(&host).last().unwrap(), "view.fit");
    }

    #[test]
    fn invalid_params_make_no_host_calls() {
        for (params, field) in [
            (json!({"bore_diameter": 40}), "bore_diameter"),
            (json!({"teeth": "many"}), "teeth"),
            (json!({"type": "bevel"}), "type"),
        ] {
            let mut host = FakeHost::default();
            match execute(&mut host, "create", &params) {
                Err(EntryError::Invalid(e)) => assert_eq!(e.field, field),
                other => panic!("{params}: {other:?}"),
            }
            assert!(host.calls.is_empty(), "{params}: {:?}", host.calls);
        }
    }

    fn invalid_field(result: Result<Value, EntryError>) -> SpecError {
        match result {
            Err(EntryError::Invalid(e)) => e,
            other => panic!("expected invalid input, got {other:?}"),
        }
    }

    fn body_pick(name: &str) -> Value {
        json!({"gear": [{"type": "body", "name": name}]})
    }

    #[test]
    fn list_reports_dropped() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        execute(&mut host, "create", &json!({"type": "helical", "teeth": 31, "pos_x": 50})).unwrap();
        host.parts[0].bodies.clear();
        host.calls.clear();
        let mut reply = execute(&mut host, "list", &json!({})).unwrap();
        let record = Store::load(&mut host).unwrap().gears["g2"].clone();
        // the keys added after stage 1, then the stage 1 reply exactly
        let item = reply["gears"][0].as_object_mut().unwrap();
        assert_eq!(item.remove("axis_now"), Some(json!([0.0, 0.0, 1.0])));
        assert_eq!(item.remove("origin_now"), Some(json!([50.0, 0.0, 0.0])));
        assert_eq!(item.remove("shaft_of"), Some(json!("g2")));
        assert_eq!(reply.as_object_mut().unwrap().remove("untracked_links"), Some(json!([])));
        assert_eq!(reply.as_object_mut().unwrap().remove("trains"), Some(json!([])));
        assert_eq!(
            reply,
            json!({
                "gears": [{"gear": "g2", "component": "Helical m2 z31 β20 (g2)", "body": "g2 Gear", "joint": "g2 Axis",
                           "spec": to_params(&record.spec, &record.placement, None)}],
                "links": [],
                "dropped": ["g1"],
                "unreadable": [],
            })
        );
        assert_eq!(reply["gears"][0]["spec"]["teeth"], 31);
        // a read entry does not save
        assert!(!commands(&host).contains(&"storage.set"));
    }

    #[test]
    fn edit_unknown_body_is_refused() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        let e = invalid_field(execute(&mut host, "edit", &body_pick("Body1")));
        assert_eq!((e.field, e.reason.as_str()), ("gear", "Body1 was not made by Gearwright"));
        assert!(host.forms.is_empty());
    }

    #[test]
    fn edit_needs_exactly_one_gear() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        assert_eq!(invalid_field(execute(&mut host, "edit", &json!({}))).field, "gear");
        assert_eq!(invalid_field(execute(&mut host, "edit", &json!({"gear": []}))).field, "gear");
        let both = json!({"gear": [{"type": "body", "name": "g1 Gear"}], "gear_id": "g1"});
        assert_eq!(invalid_field(execute(&mut host, "edit", &both)).field, "gear");
        assert_eq!(invalid_field(execute(&mut host, "edit", &json!({"gear": [{"type": "face", "body": "g1 Gear", "index": 2}]}))).field, "gear");
        assert_eq!(invalid_field(execute(&mut host, "edit", &json!({"gear_id": "g9"}))).field, "gear_id");
        assert!(host.forms.is_empty());
    }

    #[test]
    fn edit_opens_create_form_with_saved_params_and_id() {
        let mut host = FakeHost::default();
        let params = json!({"teeth": 31, "hub": true, "pos_x": 30, "axis": "Y"});
        execute(&mut host, "create", &params).unwrap();
        let reply = execute(&mut host, "edit", &body_pick("g1 Gear")).unwrap();
        let saved = parse_create(&params).unwrap();
        assert_eq!(host.forms, [("create".to_string(), to_params(&saved.spec, &saved.placement, Some("g1")))]);
        let form = &host.forms[0].1;
        assert_eq!((form["gear_id"].as_str(), form["teeth"].as_u64(), form["pos_x"].as_f64()), (Some("g1"), Some(31), Some(30.0)));
        assert_eq!(reply["gear"], "g1");
        // the form's params read back as the saved gear
        let back = parse_create(form).unwrap();
        assert_eq!((back.spec, back.placement, back.gear_id.as_deref()), (saved.spec, saved.placement, Some("g1")));
    }

    #[test]
    fn edit_by_gear_id_returns_params_without_a_form() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({"teeth": 24})).unwrap();
        // forms.open would fail the whole scripted run, so it must not be called
        host.form_refusal = Some(HostError { kind: HostErrorKind::Other, message: "interactive_required".into() });
        let reply = execute(&mut host, "edit", &json!({"gear_id": "g1"})).unwrap();
        let record = Store::load(&mut host).unwrap().gears["g1"].clone();
        assert_eq!(
            reply,
            json!({"gear": "g1", "params": to_params(&record.spec, &record.placement, Some("g1")),
                   "note": "call gears.create with these params and gear_id to change the gear"})
        );
        assert_eq!(reply["params"]["teeth"], 24);
        assert!(host.forms.is_empty());
    }

    #[test]
    fn edit_pick_propagates_a_form_refusal() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        let refusal = HostError { kind: HostErrorKind::Other, message: "interactive_required".into() };
        host.form_refusal = Some(refusal.clone());
        assert_eq!(execute(&mut host, "edit", &body_pick("g1 Gear")), Err(EntryError::Host(refusal)));
    }

    #[test]
    fn rebuild_keeps_joint_and_placement_and_renames_component() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({"pos_x": 30})).unwrap();
        let before = Store::load(&mut host).unwrap().gears["g1"].clone();
        host.calls.clear();
        let reply = execute(&mut host, "create", &json!({"gear_id": "g1", "face_width": 20, "teeth": 30, "pos_x": 99, "axis": "X"})).unwrap();

        let order = commands(&host);
        for absent in ["component.create", "occurrence.ground", "joint.as_built"] {
            assert!(!order.contains(&absent), "{absent} in {order:?}");
        }
        assert_eq!(find(&host, "component.activate"), [&json!({"component": "Spur m2 z20"})]);
        assert_eq!(find(&host, "timeline.delete"), [&json!({"features": ["g1 Teeth", "g1 Bore", "g1 Profile", "g1 Bore"]})]);
        let at = |c: &str| order.iter().position(|o| *o == c).unwrap();
        assert!(at("component.activate") < at("timeline.delete"));
        assert!(at("timeline.delete") < at("sketch.create"));
        let last_feature = order.iter().rposition(|c| c.starts_with("solid.")).unwrap();
        assert!(last_feature < at("component.activate.parent"));
        assert!(at("component.activate.parent") < at("storage.set"));
        assert_eq!(*order.last().unwrap(), "view.fit");
        // built where the gear stands, not at the new pos_x and axis
        assert_eq!(find(&host, "sketch.create")[0]["plane"]["origin"], json!([30.0, 0.0, 0.0]));
        assert_eq!(find(&host, "solid.extrude")[0]["distance"], 20.0);
        // every feature and sketch is named "g1 <role>" (the component's name is not)
        assert!(host
            .calls
            .iter()
            .filter(|(c, _)| c != "component.rename")
            .all(|(_, p)| p.get("name").and_then(Value::as_str).is_none_or(|n| n.starts_with("g1 "))));

        // 30 teeth: the component takes the name a new gear of that spec gets
        assert_eq!(find(&host, "component.rename"), [&json!({"component": "Spur m2 z20", "name": "Spur m2 z30"})]);
        assert!(at("component.activate.parent") < at("component.rename") && at("component.rename") < at("storage.set"));
        assert_eq!((&reply["gear"], &reply["component"], &reply["body"], &reply["joint"]), (&json!("g1"), &json!("Spur m2 z30"), &json!("g1 Gear"), &json!("g1 Axis")));
        assert_eq!(reply["dims"]["pitch_diameter"], 60.0);
        // pos_x and axis were sent and differ from where the gear stands
        assert_eq!(reply["warnings"][0]["code"], "placement_ignored");
        let store = Store::load(&mut host).unwrap();
        assert_eq!(store.gears.len(), 1);
        assert_eq!(store.next_id, 2);
        let after = &store.gears["g1"];
        assert_eq!((after.spec.face_width, after.spec.teeth), (20.0, 30));
        assert_eq!(after.placement, before.placement);
        assert_eq!((&after.component, &after.occurrence), (&"Spur m2 z30".to_string(), &"Spur m2 z30:1".to_string()));
        assert_eq!((&after.joint, &after.body), (&before.joint, &before.body));
        assert!(after.features.contains(&"g1 Teeth".to_string()) && after.sketches.contains(&"g1 Profile".to_string()));
    }

    #[test]
    fn rebuild_renames_the_component_only_when_its_name_changes() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        execute(&mut host, "create", &json!({"pos_x": 50})).unwrap();
        // width and bore: no rename
        host.calls.clear();
        execute(&mut host, "create", &json!({"gear_id": "g2", "face_width": 20, "bore_type": "none"})).unwrap();
        assert!(find(&host, "component.rename").is_empty());
        // type, module, teeth and helix angle are in the name; g2 keeps its id suffix
        for (params, name) in [
            (json!({"gear_id": "g2", "type": "helical"}), "Helical m2 z20 β20 (g2)"),
            (json!({"gear_id": "g2", "type": "helical", "helix_angle": 25}), "Helical m2 z20 β25 (g2)"),
            (json!({"gear_id": "g2", "type": "helical", "helix_angle": 25, "module": 1.5}), "Helical m1.5 z20 β25 (g2)"),
            (json!({"gear_id": "g2", "type": "spur", "module": 1.5, "teeth": 21}), "Spur m1.5 z21 (g2)"),
        ] {
            let before = Store::load(&mut host).unwrap().gears["g2"].component.clone();
            host.calls.clear();
            let reply = execute(&mut host, "create", &params).unwrap();
            assert_eq!(find(&host, "component.rename"), [&json!({"component": before, "name": name})], "{params}");
            assert_eq!(reply["component"], name);
            let after = Store::load(&mut host).unwrap().gears["g2"].clone();
            assert_eq!((after.component.as_str(), after.occurrence), (name, format!("{name}:1")));
            // the next rebuild finds the renamed component and its placement
            assert!(host.parts.iter().any(|p| p.name == name));
        }
        execute(&mut host, "create", &json!({"gear_id": "g2", "module": 1.5, "teeth": 21, "face_width": 5})).unwrap();
    }

    #[test]
    fn rebuild_warns_only_when_the_params_move_the_gear() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({"pos_x": 30, "axis": "Y"})).unwrap();
        let codes = |host: &mut FakeHost, params: Value| -> Vec<Value> {
            let reply = execute(host, "create", &params).unwrap();
            reply["warnings"].as_array().unwrap().iter().map(|w| w["code"].clone()).collect()
        };
        // left out, or the same as stored: no warning
        assert!(codes(&mut host, json!({"gear_id": "g1"})).is_empty());
        assert!(codes(&mut host, json!({"gear_id": "g1", "pos_x": 30, "pos_y": 0, "pos_z": 0, "axis": "Y"})).is_empty());
        for moved in [json!({"pos_x": 31}), json!({"pos_y": 1}), json!({"pos_z": -1}), json!({"axis": "X"}), json!({"axis": "Z"}), json!({"pos_x": 0})] {
            let mut params = moved.clone();
            params["gear_id"] = json!("g1");
            assert_eq!(codes(&mut host, params), [json!("placement_ignored")], "{moved}");
        }
        // all four at the schema defaults: what SolidCraft fills in when the hook gave no position
        // (a design too large for it): taken as not asked
        assert!(codes(&mut host, json!({"gear_id": "g1", "pos_x": 0, "pos_y": 0, "pos_z": 0, "axis": "Z"})).is_empty());
        assert!(codes(&mut host, json!({"gear_id": "g1", "pos_x": 0.0, "pos_y": 0, "pos_z": 0, "axis": "Z"})).is_empty());
        let mut params = json!({"gear_id": "g1", "pos_x": 99});
        let reply = execute(&mut host, "create", &params).unwrap();
        assert!(reply["warnings"][0]["message"].as_str().unwrap().contains("cannot be moved by editing"));
        // a new gear is placed where its params say: no warning
        params = json!({"pos_x": 99});
        assert!(codes(&mut host, params).is_empty());
    }

    /// g1 readable, g2 whose stored spec cannot be read.
    fn one_unreadable() -> FakeHost {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        execute(&mut host, "create", &json!({"pos_x": 50})).unwrap();
        host.document["gears"]["g2"]["spec"]["teeth"] = json!("many");
        host.calls.clear();
        host
    }

    #[test]
    fn list_reports_an_unreadable_record_beside_the_good_gears() {
        let mut host = one_unreadable();
        let reply = execute(&mut host, "list", &json!({})).unwrap();
        assert_eq!(reply["gears"].as_array().unwrap().len(), 1);
        assert_eq!(reply["gears"][0]["gear"], "g1");
        assert_eq!(reply["dropped"], json!([]));
        assert_eq!(reply["unreadable"].as_array().unwrap().len(), 1);
        assert_eq!(reply["unreadable"][0]["gear"], "g2");
        assert!(reply["unreadable"][0]["reason"].as_str().unwrap().contains("teeth"), "{reply}");
    }

    #[test]
    fn list_reports_unreadable_links_only_when_there_are_some() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        let reply = execute(&mut host, "list", &json!({})).unwrap();
        assert!(reply.get("unreadable_links").is_none(), "{reply}");
        host.document["links"] = json!([{"a": 1}]);
        let reply = execute(&mut host, "list", &json!({})).unwrap();
        assert_eq!(reply["unreadable_links"].as_array().unwrap().len(), 1);
        assert_eq!(reply["unreadable_links"][0]["link"], json!({"a": 1}));
        assert!(!reply["unreadable_links"][0]["reason"].as_str().unwrap().is_empty());
    }

    #[test]
    fn create_keeps_an_unreadable_record_unchanged() {
        let mut host = one_unreadable();
        let raw = host.document["gears"]["g2"].clone();
        let reply = execute(&mut host, "create", &json!({"pos_x": 100})).unwrap();
        assert_eq!(reply["gear"], "g3");
        assert_eq!(host.document["gears"]["g2"], raw);
        assert_eq!(host.document["gears"].as_object().unwrap().len(), 3);
    }

    #[test]
    fn an_entry_addressing_an_unreadable_gear_is_refused() {
        let mut host = one_unreadable();
        let reason = "the saved data of gear g2 cannot be read";
        let e = invalid_field(execute(&mut host, "edit", &json!({"gear_id": "g2"})));
        assert_eq!((e.field, e.reason.as_str()), ("gear_id", reason));
        let e = invalid_field(execute(&mut host, "create", &json!({"gear_id": "g2"})));
        assert_eq!((e.field, e.reason.as_str()), ("gear_id", reason));
        let e = invalid_field(execute(&mut host, "edit", &body_pick("g2 Gear")));
        assert_eq!((e.field, e.reason.as_str()), ("gear", reason));
        assert!(host.forms.is_empty());
        // nothing was built or saved
        assert!(commands(&host).iter().all(|c| !c.starts_with("solid.") && *c != "storage.set"), "{:?}", host.calls);
        // the readable gear is still editable
        execute(&mut host, "edit", &json!({"gear_id": "g1"})).unwrap();
    }

    #[test]
    fn a_stored_spec_that_fails_validation_still_loads_and_rebuilds() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        host.document["gears"]["g1"]["spec"]["dedendum"] = json!(0.5);
        let reply = execute(&mut host, "list", &json!({})).unwrap();
        assert_eq!((&reply["gears"][0]["gear"], &reply["gears"][0]["spec"]["dedendum"]), (&json!("g1"), &json!(0.5)));
        let reply = execute(&mut host, "edit", &json!({"gear_id": "g1"})).unwrap();
        assert_eq!(reply["params"]["dedendum"], 0.5);
        // the edit applied with the stored params is refused; corrected, it rebuilds
        let bad = invalid_field(execute(&mut host, "create", &reply["params"]));
        assert_eq!(bad.field, "dedendum");
        let mut fixed = reply["params"].clone();
        fixed["dedendum"] = json!(1.25);
        assert_eq!(execute(&mut host, "create", &fixed).unwrap()["gear"], "g1");
        assert_eq!(Store::load(&mut host).unwrap().gears["g1"].spec.dedendum, 1.25);
    }

    /// Every field `parse_create` and `validate` report, each with params that make it refuse.
    fn refusals() -> Vec<(&'static str, Value)> {
        let mut out: Vec<(&'static str, Value)> = Vec::new();
        // a value of the wrong type, for every key parse_create reads
        for key in [
            "type", "module", "teeth", "pressure_angle", "face_width", "helix_angle", "hand", "profile_shift_mode",
            "profile_shift", "addendum", "dedendum", "bore_type", "bore_diameter", "d_flat_depth", "keyway", "keyway_width",
            "keyway_depth", "hub", "hub_diameter", "hub_height", "set_screw", "nut_trap", "body_style", "body_count",
            "rim_thickness", "web_thickness", "backlash", "bore_oversize", "tooth_chamfer", "root_fillet", "pos_x", "pos_y",
            "pos_z", "axis", "gear_id", "groove_width",
        ] {
            out.push((key, json!({key: [1]})));
        }
        // an unknown choice
        for key in ["type", "hand", "profile_shift_mode", "bore_type", "set_screw", "body_style", "axis"] {
            out.push((key, json!({key: "nonsense"})));
        }
        // every rule of validate
        let holes = |extra: Value| {
            let mut p = json!({"body_style": "holes"});
            p.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            p
        };
        out.extend([
            ("module", json!({"module": 0.1})),
            ("module", json!({"module": 20, "teeth": 400})),
            ("teeth", json!({"teeth": 2})),
            ("teeth", json!({"teeth": 4, "profile_shift_mode": "auto", "bore_type": "none"})),
            ("pressure_angle", json!({"pressure_angle": 40})),
            ("face_width", json!({"face_width": 0})),
            ("face_width", json!({"type": "helical", "module": 0.3, "teeth": 4, "helix_angle": 45, "face_width": 50, "bore_type": "none"})),
            ("helix_angle", json!({"type": "helical", "helix_angle": 50})),
            ("profile_shift", json!({"profile_shift_mode": "manual", "profile_shift": 2})),
            ("profile_shift", json!({"profile_shift_mode": "manual", "profile_shift": 0.8, "teeth": 6, "bore_type": "none"})),
            ("addendum", json!({"addendum": 2})),
            ("addendum", json!({"teeth": 4, "profile_shift_mode": "manual", "profile_shift": -0.6, "addendum": 0.1, "dedendum": 0.2, "bore_type": "none"})),
            ("dedendum", json!({"dedendum": 3})),
            ("dedendum", json!({"teeth": 4, "profile_shift_mode": "manual", "profile_shift": -0.6, "dedendum": 2, "bore_type": "none"})),
            ("backlash", json!({"backlash": 2})),
            ("bore_oversize", json!({"bore_oversize": 2})),
            ("bore_diameter", json!({"bore_diameter": 0})),
            ("bore_diameter", json!({"bore_diameter": 40})),
            ("d_flat_depth", json!({"bore_type": "d", "d_flat_depth": 0})),
            ("keyway_width", json!({"keyway": true, "keyway_width": 9})),
            ("keyway_depth", json!({"keyway": true, "keyway_depth": 0})),
            ("keyway_depth", json!({"keyway": true, "keyway_depth": 20})),
            ("hub_diameter", json!({"hub": true, "hub_diameter": 6})),
            ("hub_diameter", json!({"hub": true, "hub_diameter": 40})),
            ("hub_height", json!({"hub": true, "hub_height": 0})),
            ("set_screw", json!({"hub": true, "hub_height": 3, "set_screw": "M3"})),
            ("nut_trap", json!({"hub": true, "hub_height": 8, "set_screw": "M3", "nut_trap": true})),
            ("nut_trap", json!({"bore_type": "none", "hub": true, "hub_diameter": 10.4, "hub_height": 10, "set_screw": "M4", "nut_trap": true})),
            ("body_count", holes(json!({"body_count": 13}))),
            ("body_count", holes(json!({"body_count": 12, "rim_thickness": 4}))),
            ("body_count", json!({"module": 10, "bore_diameter": 8, "body_style": "spokes", "rim_thickness": 10})),
            ("rim_thickness", holes(json!({"rim_thickness": 1}))),
            ("rim_thickness", holes(json!({"rim_thickness": 12}))),
            ("rim_thickness", holes(json!({"rim_thickness": 10.1}))),
            ("web_thickness", holes(json!({"web_thickness": 10}))),
            ("tooth_chamfer", json!({"tooth_chamfer": 1})),
            ("tooth_chamfer", json!({"tooth_chamfer": 0.7, "face_width": 1})),
            ("groove_width", json!({"type": "double_helical", "groove_width": 0.4})),
            ("groove_width", json!({"type": "double_helical", "groove_width": 8.5})),
            ("face_width", json!({"type": "double_helical", "module": 0.3, "teeth": 4, "helix_angle": 45, "face_width": 100, "bore_type": "none"})),
        ]);
        out
    }

    #[test]
    fn every_refusal_names_its_field_once() {
        let words = |s: &str| s.to_lowercase().replace('_', " ");
        let mut fields = std::collections::BTreeSet::new();
        for (field, params) in refusals() {
            let e = parse_create(&params).unwrap_err();
            assert_eq!(e.field, field, "{params}: {}", e.reason);
            fields.insert(field);
            let m = refusal_message(&e);
            // by the title the dialog shows, first
            let title = gear_math::ranges::title(field);
            assert!(words(&m).starts_with(&words(title)), "{m}");
            let named_twice = m.strip_prefix(&format!("{title}: ")).is_some_and(|rest| words(rest).starts_with(&words(title)));
            assert!(!named_twice, "{field} named twice: {m}");
        }
        // the finiteness rule of validate, which JSON cannot reach
        let mut spec = GearSpec::default();
        spec.centre.bore = gear_math::spec::Bore::D { d: 6.0, flat_depth: f64::NAN };
        let e = spec.validate().unwrap_err();
        assert_eq!(refusal_message(&e), "D flat depth must be a finite number");
        assert!(fields.len() >= 35, "{fields:?}");
    }

    #[test]
    fn refusal_messages_name_the_field_once() {
        let msg = |field, reason: &str| refusal_message(&SpecError { field, reason: reason.into() });
        // a reason that starts with the field's title, or its key (its underscores read as
        // spaces), is shown as it is
        assert_eq!(msg("teeth", "Teeth 2 is too few: use 4 to 400."), "Teeth 2 is too few: use 4 to 400.");
        assert_eq!(msg("worm_diameter", "Pitch diameter 50 mm is too large"), "Pitch diameter 50 mm is too large");
        assert_eq!(msg("pressure_angle", "pressure angle must be between 14.5 and 30 degrees"), "pressure angle must be between 14.5 and 30 degrees");
        assert_eq!(msg("set_screw", "set_screw: unknown value \"m3\""), "set_screw: unknown value \"m3\"");
        // case and underscores do not matter
        assert_eq!(msg("d_flat_depth", "d flat depth must be above 0"), "d flat depth must be above 0");
        // any other reason is prefixed with the title the dialog shows (a key it does not show
        // is its own title)
        assert_eq!(msg("bore_diameter", "this gear has no room for a bore"), "Bore size: this gear has no room for a bore");
        assert_eq!(msg("worm_length", "a worm 30 mm long does not cover wheel g2"), "Length: a worm 30 mm long does not cover wheel g2");
        assert_eq!(msg("gear_id", "there is no gear g9 in this design"), "gear_id: there is no gear g9 in this design");
        // a word that only begins like the field is not the field
        assert_eq!(msg("hub", "hubs need a bore"), "Hub: hubs need a bore");
        // every refusal parse_create gives reads well under the rule
        for params in [json!({"teeth": 2}), json!({"pressure_angle": 40}), json!({"hub": "yes"}), json!({"type": "bevel"}), json!({"bore_diameter": 40})] {
            let e = parse_create(&params).unwrap_err();
            let m = refusal_message(&e);
            let title = gear_math::ranges::title(e.field);
            assert!(!m.to_lowercase().starts_with(&format!("{}: {}", title, title).to_lowercase()), "{m}");
            assert!(!m.starts_with(&format!("{}: {}", e.field, e.field)), "{m}");
        }
    }

    #[test]
    fn plugin_failures_are_command_failures_naming_the_gear_id() {
        // a stored placement that is not in the design
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        let mut store = Store::load(&mut host).unwrap();
        store.gears.get_mut("g1").unwrap().occurrence = "Elsewhere:1".into();
        store.save(&mut host).unwrap();
        match execute(&mut host, "create", &json!({"gear_id": "g1"})) {
            Err(EntryError::Host(e)) => {
                assert_eq!(e.kind, HostErrorKind::CommandFailed);
                assert!(e.message.contains("gear g1") && !e.message.contains("g1 Gear"), "{}", e.message);
            }
            other => panic!("{other:?}"),
        }
        // gears data that cannot be read as a whole (one bad record is kept aside instead)
        host.document["gears"] = json!(5);
        match execute(&mut host, "list", &json!({})) {
            Err(EntryError::Host(e)) => assert_eq!((e.kind, e.message.contains("cannot be read")), (HostErrorKind::CommandFailed, true), "{}", e.message),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn rebuild_of_a_turned_gear_builds_in_its_component_frame() {
        let mut host = FakeHost::default();
        let params = json!({"pos_x": 30, "hub": true, "hub_diameter": 20, "hub_height": 8, "set_screw": "M3", "bore_type": "d"});
        execute(&mut host, "create", &params).unwrap();
        // the joint has turned the gear 90 degrees about its axis, through (30, 0, 0)
        host.parts[0].transform =
            Some([[0.0, 1.0, 0.0, 0.0], [-1.0, 0.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [30.0, -30.0, 0.0, 1.0]]);
        host.calls.clear();
        let mut rebuild = params.clone();
        rebuild["gear_id"] = json!("g1");
        rebuild["face_width"] = json!(12);
        execute(&mut host, "create", &rebuild).unwrap();

        let sketches = find(&host, "sketch.create");
        let profile = sketches.iter().find(|p| p["name"] == "g1 Profile").unwrap();
        assert_eq!(profile["plane"], json!({"origin": [30.0, 0.0, 0.0], "x_dir": [0.0, 1.0, 0.0], "y_dir": [-1.0, 0.0, 0.0]}));
        let bore = sketches.iter().find(|p| p["name"] == "g1 Bore").unwrap();
        assert_eq!(bore["plane"]["x_dir"], json!([0.0, 1.0, 0.0]));
        let cylinders = find(&host, "solid.cylinder");
        let hub = cylinders.iter().find(|p| p["name"] == "g1 Hub").unwrap();
        assert_eq!((&hub["base"], &hub["axis"]), (&json!([30.0, 0.0, 12.0]), &json!([0.0, 0.0, 1.0])));
        let screw = cylinders.iter().find(|p| p["name"] == "g1 Set Screw").unwrap();
        assert_eq!((&screw["base"], &screw["axis"]), (&json!([30.0, 0.0, 16.0]), &json!([0.0, 1.0, 0.0])));
        // the stored placement is still the one the gear was created at
        assert_eq!(Store::load(&mut host).unwrap().gears["g1"].placement, Placement { origin: [30.0, 0.0, 0.0], axis: crate::frame::Axis::Z });
    }

    #[test]
    fn rebuild_after_a_feature_was_deleted_by_hand() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({"hub": true})).unwrap();
        host.parts[0].features.retain(|f| f != "g1 Hub");
        host.calls.clear();
        execute(&mut host, "create", &json!({"gear_id": "g1", "hub": true})).unwrap();
        let deleted = &find(&host, "timeline.delete")[0]["features"];
        assert!(!deleted.as_array().unwrap().contains(&json!("g1 Hub")), "{deleted}");
        assert!(deleted.as_array().unwrap().contains(&json!("g1 Teeth")));
        assert!(host.parts[0].features.contains(&"g1 Hub".to_string()));
    }

    #[test]
    fn rebuild_of_dropped_gear_is_refused() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        host.parts[0].bodies.clear(); // the body was deleted natively
        host.calls.clear();
        let e = invalid_field(execute(&mut host, "create", &json!({"gear_id": "g1"})));
        assert_eq!((e.field, e.reason.as_str()), ("gear_id", "there is no gear g1 in this design"));
        assert!(commands(&host).iter().all(|c| !c.starts_with("sketch.") && !c.starts_with("solid.") && *c != "timeline.delete"), "{:?}", host.calls);
    }

    #[test]
    fn edit_of_dropped_gear_is_refused() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        host.parts[0].bodies.clear();
        let e = invalid_field(execute(&mut host, "edit", &json!({"gear_id": "g1"})));
        assert_eq!((e.field, e.reason.as_str()), ("gear_id", "there is no gear g1 in this design"));
        let e = invalid_field(execute(&mut host, "edit", &body_pick("g1 Gear")));
        assert_eq!((e.field, e.reason.as_str()), ("gear", "g1 Gear was not made by Gearwright"));
        assert!(host.forms.is_empty());
    }

    #[test]
    fn edit_saves_the_dropped_gears() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        execute(&mut host, "create", &json!({"pos_x": 50})).unwrap();
        host.parts[0].bodies.clear();
        host.calls.clear();
        execute(&mut host, "edit", &json!({"gear_id": "g2"})).unwrap();
        assert_eq!(commands(&host).iter().filter(|c| **c == "storage.set").count(), 1);
        assert_eq!(Store::load(&mut host).unwrap().gears.keys().collect::<Vec<_>>(), ["g2"]);

        // nothing dropped: nothing saved
        host.calls.clear();
        execute(&mut host, "edit", &json!({"gear_id": "g2"})).unwrap();
        assert!(!commands(&host).contains(&"storage.set"));
    }

    #[test]
    fn create_drops_gone_gears_before_saving() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        host.parts[0].bodies.clear();
        let reply = execute(&mut host, "create", &json!({"pos_x": 50})).unwrap();
        assert_eq!(reply["gear"], "g2");
        assert_eq!(Store::load(&mut host).unwrap().gears.keys().collect::<Vec<_>>(), ["g2"]);
    }

    #[test]
    fn rebuild_of_a_renamed_component_is_refused() {
        // A renamed component is gone by name (its placement is renamed with it, commands.md),
        // so the gear is dropped and its id refused.
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        host.parts[0].name = "Renamed".into();
        host.calls.clear();
        let e = invalid_field(execute(&mut host, "create", &json!({"gear_id": "g1"})));
        assert_eq!((e.field, e.reason.as_str()), ("gear_id", "there is no gear g1 in this design"));
        let order = commands(&host);
        assert!(!order.contains(&"timeline.delete") && !order.contains(&"storage.set"), "{order:?}");
    }

    #[test]
    fn list_reports_a_renamed_body_without_saving() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        host.parts[0].bodies = vec!["Big gear".into()];
        host.calls.clear();
        let reply = execute(&mut host, "list", &json!({})).unwrap();
        assert_eq!((&reply["gears"][0]["gear"], &reply["gears"][0]["body"], &reply["dropped"]), (&json!("g1"), &json!("Big gear"), &json!([])));
        assert!(!commands(&host).contains(&"storage.set"));
        // the stored record still has the old name
        assert_eq!(Store::load(&mut host).unwrap().gears["g1"].body, "g1 Gear");
    }

    #[test]
    fn edit_saves_a_refreshed_body_name() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        host.parts[0].bodies = vec!["Big gear".into()];
        host.calls.clear();
        let reply = execute(&mut host, "edit", &json!({"gear_id": "g1"})).unwrap();
        assert_eq!(reply["gear"], "g1");
        assert_eq!(commands(&host).iter().filter(|c| **c == "storage.set").count(), 1);
        assert_eq!(Store::load(&mut host).unwrap().gears["g1"].body, "Big gear");
        // a pick of the renamed body finds the gear
        execute(&mut host, "edit", &body_pick("Big gear")).unwrap();
        assert_eq!(host.forms.len(), 1);
    }

    #[test]
    fn rebuild_of_a_gear_with_a_renamed_body_keeps_it() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        host.parts[0].bodies = vec!["Big gear".into()];
        let reply = execute(&mut host, "create", &json!({"gear_id": "g1", "face_width": 12})).unwrap();
        assert_eq!(reply["gear"], "g1");
        assert_eq!(Store::load(&mut host).unwrap().gears["g1"].spec.face_width, 12.0);
    }

    #[test]
    fn rebuild_unknown_id_is_refused() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        host.calls.clear();
        let e = invalid_field(execute(&mut host, "create", &json!({"gear_id": "g9"})));
        assert_eq!(e.field, "gear_id");
        // reconcile reads component.list; nothing is made, activated or saved
        assert!(commands(&host).iter().all(|c| !c.starts_with("sketch.") && !c.starts_with("solid.") && (!c.starts_with("component.") || *c == "component.list") && *c != "storage.set"), "{:?}", host.calls);
    }

    #[test]
    fn create_stores_the_occurrence_id() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        assert_eq!(host.document["gears"]["g1"]["occurrence_id"], 3);
        assert!(host.document["gears"]["g1"].get("lock").is_none());
        assert_eq!(Store::load(&mut host).unwrap().gears["g1"].occurrence_id, Some(3));
    }

    #[test]
    fn rebuild_activates_by_id_when_the_name_is_shared() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        let user = FakeComponent { name: "Spur m2 z20".into(), id: 100, occurrence_id: 101, features: vec!["Extrude1".into()], ..FakeComponent::default() };
        host.parts.insert(0, user);
        host.calls.clear();
        execute(&mut host, "create", &json!({"gear_id": "g1", "face_width": 12})).unwrap();
        assert_eq!(find(&host, "component.activate"), [&json!({"component": 2})]);
        let deleted = find(&host, "timeline.delete")[0]["features"].as_array().unwrap();
        assert!(!deleted.is_empty() && deleted.iter().all(|n| n.as_str().unwrap().starts_with("g1 ")), "{deleted:?}");
        assert_eq!(host.parts[0].features, ["Extrude1"]);
        assert!(host.parts[1].features.contains(&"g1 Teeth".to_string()));
    }

    #[test]
    fn create_names_the_component_uniquely() {
        let mut host = FakeHost::default();
        host.parts.push(FakeComponent { name: "Spur m2 z20".into(), ..FakeComponent::default() });
        let reply = execute(&mut host, "create", &json!({})).unwrap();
        assert_eq!(reply["component"], "Spur m2 z20 (g1)");
        assert_eq!(find(&host, "occurrence.ground")[0]["occurrence"], "Spur m2 z20 (g1):1");
        assert_eq!(find(&host, "joint.as_built")[0]["b"], "Spur m2 z20 (g1):1");
        let record = Store::load(&mut host).unwrap().gears["g1"].clone();
        assert_eq!((record.component.as_str(), record.occurrence.as_str()), ("Spur m2 z20 (g1)", "Spur m2 z20 (g1):1"));
    }

    #[test]
    fn a_stage_1_record_without_occurrence_id_still_rebuilds() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        host.document["gears"]["g1"].as_object_mut().unwrap().remove("occurrence_id");
        assert_eq!(Store::load(&mut host).unwrap().gears["g1"].occurrence_id, None);
        host.calls.clear();
        let reply = execute(&mut host, "create", &json!({"gear_id": "g1", "face_width": 12})).unwrap();
        assert_eq!(reply["gear"], "g1");
        // a design without a same-named component: activated by name, as stage 1 did
        assert_eq!(find(&host, "component.activate"), [&json!({"component": "Spur m2 z20"})]);
    }

    #[test]
    fn a_stage_1_record_gets_its_occurrence_id_at_its_first_rebuild() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        host.document["gears"]["g1"].as_object_mut().unwrap().remove("occurrence_id");
        execute(&mut host, "create", &json!({"gear_id": "g1", "face_width": 12})).unwrap();
        assert_eq!(host.document["gears"]["g1"]["occurrence_id"], 3);
        // and keeps it through a renaming rebuild (ids survive a rename)
        execute(&mut host, "create", &json!({"gear_id": "g1", "teeth": 30})).unwrap();
        assert_eq!(host.document["gears"]["g1"]["occurrence_id"], 3);
    }

    #[test]
    fn a_renaming_rebuild_takes_a_unique_name() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        // the user already has a component of the name 30 teeth would give
        host.parts.push(FakeComponent { name: "Spur m2 z30".into(), id: 100, occurrence_id: 101, ..FakeComponent::default() });
        host.calls.clear();
        let reply = execute(&mut host, "create", &json!({"gear_id": "g1", "teeth": 30})).unwrap();
        assert_eq!(find(&host, "component.rename"), [&json!({"component": "Spur m2 z20", "name": "Spur m2 z30 (g1)"})]);
        assert_eq!(reply["component"], "Spur m2 z30 (g1)");
        let record = Store::load(&mut host).unwrap().gears["g1"].clone();
        assert_eq!((record.component.as_str(), record.occurrence.as_str()), ("Spur m2 z30 (g1)", "Spur m2 z30 (g1):1"));
        // the next rebuild finds it
        execute(&mut host, "create", &json!({"gear_id": "g1", "teeth": 30, "face_width": 12})).unwrap();
    }

    #[test]
    fn unique_component_name_tries_until_the_name_is_free() {
        let mut store = Store::default();
        let spec = GearSpec::default();
        assert_eq!(unique_component_name(&store, &spec, "g1"), "Spur m2 z20");
        store.component_names.insert("Spur m2 z20".into());
        assert_eq!(unique_component_name(&store, &spec, "g1"), "Spur m2 z20 (g1)");
        store.component_names.insert("Spur m2 z20 (g1)".into());
        assert_eq!(unique_component_name(&store, &spec, "g1"), "Spur m2 z20 (g1 2)");
        store.component_names.insert("Spur m2 z20 (g1 2)".into());
        assert_eq!(unique_component_name(&store, &spec, "g1"), "Spur m2 z20 (g1 3)");
        // from g2 on, the id is in the name already
        store.component_names.insert("Spur m2 z20 (g2)".into());
        assert_eq!(unique_component_name(&store, &spec, "g2"), "Spur m2 z20 (g2 2)");
    }

    fn near3(v: &Value, expected: [f64; 3]) -> bool {
        v.as_array().is_some_and(|a| a.len() == 3 && a.iter().zip(expected).all(|(x, e)| (x.as_f64().unwrap() - e).abs() < 1e-6))
    }

    #[test]
    fn list_gives_where_each_gear_now_stands() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({"type": "helical", "bore_type": "none"})).unwrap();
        let crossed = json!({"gear_id": "g1", "relation": "crossed", "helix_angle": 25, "hand": "right", "teeth": 15});
        execute(&mut host, "mate", &crossed).unwrap();
        execute(&mut host, "create", &json!({"axis": "X", "pos_x": 50, "pos_y": 100, "pos_z": 7})).unwrap();
        // g1 turned 30 degrees on its joint: axis and origin unchanged
        let (sn, c) = 30f64.to_radians().sin_cos();
        host.parts[0].transform = Some([[c, sn, 0.0, 0.0], [-sn, c, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]);
        let reply = execute(&mut host, "list", &json!({})).unwrap();
        let gear = |id: &str| reply["gears"].as_array().unwrap().iter().find(|g| g["gear"] == id).unwrap().clone();
        assert!(near3(&gear("g1")["axis_now"], [0.0, 0.0, 1.0]) && near3(&gear("g1")["origin_now"], [0.0, 0.0, 0.0]), "{}", gear("g1"));
        // the crossed partner: stored axis Z, real axis tilted 45 degrees about +x
        let h = std::f64::consts::FRAC_1_SQRT_2;
        assert_eq!(gear("g2")["spec"]["axis"], "Z");
        assert!(near3(&gear("g2")["axis_now"], [0.0, h, h]), "{}", gear("g2"));
        assert!(near3(&gear("g2")["origin_now"], [37.834224, -5.0 * h, 5.0 - 5.0 * h]), "{}", gear("g2"));
        assert!(near3(&gear("g3")["axis_now"], [1.0, 0.0, 0.0]) && near3(&gear("g3")["origin_now"], [50.0, 100.0, 7.0]), "{}", gear("g3"));
        assert_eq!((&gear("g1")["shaft_of"], &gear("g2")["shaft_of"], &gear("g3")["shaft_of"]), (&json!("g1"), &json!("g2"), &json!("g3")));
        // a gear whose placement cannot be found: null, and list still answers
        host.document["gears"]["g3"]["occurrence"] = json!("Elsewhere:1");
        let reply = execute(&mut host, "list", &json!({})).unwrap();
        let g3 = reply["gears"].as_array().unwrap().iter().find(|g| g["gear"] == "g3").unwrap().clone();
        assert_eq!((&g3["axis_now"], &g3["origin_now"]), (&Value::Null, &Value::Null));
    }

    #[test]
    fn a_rebuild_reads_the_renamed_placement_from_the_design() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        // the gear's placement is the second of its name (as when another component shared it)
        host.parts[0].number = Some(2);
        host.document["gears"]["g1"]["occurrence"] = json!("Spur m2 z20:2");
        execute(&mut host, "create", &json!({"gear_id": "g1", "teeth": 30})).unwrap();
        // SolidCraft names a renamed component's placement <name>:1 (commands.md)
        assert_eq!(host.document["gears"]["g1"]["occurrence"], "Spur m2 z30:1");
        execute(&mut host, "create", &json!({"gear_id": "g1", "teeth": 30, "face_width": 12})).unwrap();
    }

    /// g1; g2 on its shaft (m1.5 z18); g3 meshing g2 (z40), linked by SolidCraft between g1 Axis
    /// and g3 Axis (commands.md, compound trains).
    pub(crate) fn compound_train() -> FakeHost {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        let stacked = json!({"gear_id": "g1", "relation": "same_shaft", "side": "above", "gap": 0, "type": "spur", "module": 1.5, "teeth": 18});
        execute(&mut host, "mate", &stacked).unwrap();
        execute(&mut host, "mate", &json!({"gear_id": "g2", "relation": "meshes", "size_by": "teeth", "teeth": 40})).unwrap();
        host.calls.clear();
        host
    }

    /// When a gear is deleted by hand its records go, but SolidCraft's gear links can stay and
    /// keep driving: list reports those no stored link explains.
    #[test]
    fn list_reports_links_solidcraft_has_and_gears_does_not_track() {
        let mut host = compound_train();
        let reply = execute(&mut host, "list", &json!({})).unwrap();
        assert_eq!(reply["untracked_links"], json!([]));
        // a native delete of g2's body (its component, lock and the g1-g3 link stay)
        host.parts[1].bodies.clear();
        let reply = execute(&mut host, "list", &json!({})).unwrap();
        assert_eq!((&reply["dropped"], &reply["links"]), (&json!(["g2"]), &json!([])));
        assert_eq!(reply["untracked_links"], json!([{"joints": ["g1 Axis", "g3 Axis"], "gears": ["g1", "g3"], "ratio": -0.45}]));
        // the component deleted too, with its lock: the link still drives g3
        host.parts.remove(1);
        host.joints.retain(|j| j.name != "g2 Shaft");
        let reply = execute(&mut host, "list", &json!({})).unwrap();
        assert_eq!(reply["untracked_links"].as_array().unwrap().len(), 1);
        // the base gear's body gone instead: its joint is still named for it
        let mut host = compound_train();
        host.parts[0].bodies.clear();
        let reply = execute(&mut host, "list", &json!({})).unwrap();
        assert_eq!((&reply["dropped"], &reply["untracked_links"]), (&json!(["g1"]), &json!([])));
        // a link only to a joint no Gears gear owns is not reported, nor one to a later id
        let mut host = compound_train();
        host.run("component.create", json!({"name": "Mine", "parent": "root", "activate": false})).unwrap();
        let at = json!({"point": [0.0, 90.0, 0.0], "z": [0.0, 0.0, 1.0]});
        host.run("joint.as_built", json!({"type": "revolute", "a": 0, "b": "Mine:1", "at": at, "name": "My Axis"})).unwrap();
        host.run("joint.as_built", json!({"type": "revolute", "a": 0, "b": "Mine:1", "at": at, "name": "g9 Axis"})).unwrap();
        crate::build::assembly::link_gears(&mut host, "g3 Axis", "My Axis", 40, 10, false).unwrap();
        crate::build::assembly::link_gears(&mut host, "g3 Axis", "g9 Axis", 40, 10, false).unwrap();
        host.calls.clear();
        let reply = execute(&mut host, "list", &json!({})).unwrap();
        assert_eq!(reply["untracked_links"], json!([]));
        assert!(!commands(&host).contains(&"storage.set") && !commands(&host).contains(&"joint.delete"));
    }

    /// A ring link gives the ring pair's ratio (teeth of b / teeth of a: both turn the same way)
    /// and centre distance, a rack link the pair's travel per pinion turn and pitch line distance
    /// (the pinion first, whichever is a); a rack gear gives the way it runs now (`along_now`,
    /// its frame's x: a rack mated beside a pinion at angle 0 runs along +y).
    #[test]
    fn list_reports_ring_and_rack_links() {
        let listed = |mate: Value| {
            let mut host = FakeHost::default();
            execute(&mut host, "create", &json!({"bore_type": "none", "root_fillet": false})).unwrap();
            let mut params = json!({"gear_id": "g1", "relation": "meshes", "size_by": "teeth"});
            params.as_object_mut().unwrap().extend(mate.as_object().unwrap().clone());
            execute(&mut host, "mate", &params).unwrap();
            execute(&mut host, "list", &json!({})).unwrap()
        };
        let reply = listed(json!({"type": "ring", "teeth": 60, "ring_rim": 5}));
        let link = &reply["links"][0];
        assert_eq!((&link["a"], &link["b"], &link["kind"], &link["ratio"]), (&json!("g1"), &json!("g2"), &json!("internal"), &json!(3.0)));
        assert!((link["centre_distance"].as_f64().unwrap() - 40.0).abs() < 1e-9, "{link}");
        assert_eq!(link.as_object().unwrap().len(), 5, "{link}");
        assert!(reply["gears"].as_array().unwrap().iter().all(|g| g.get("along_now").is_none()), "{reply}");
        let reply = listed(json!({"type": "rack", "teeth": 10, "rack_height": 12}));
        let link = &reply["links"][0];
        assert_eq!((&link["a"], &link["b"], &link["kind"]), (&json!("g1"), &json!("g2"), &json!("rack")));
        assert!((link["travel_per_turn"].as_f64().unwrap() - 125.663706).abs() < 1e-6, "{link}");
        assert!((link["pitch_line_distance"].as_f64().unwrap() - 20.0).abs() < 1e-9, "{link}");
        assert_eq!(link.as_object().unwrap().len(), 5, "{link}");
        let rack = &reply["gears"][1];
        assert!(near3(&rack["along_now"], [0.0, 1.0, 0.0]), "{rack}");
        // a pinion mated on a picked rack: the link's a is the rack, the numbers the same
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({"type": "rack", "form": "straight", "teeth": 10, "rack_height": 12})).unwrap();
        execute(&mut host, "mate", &json!({"gear_id": "g1", "relation": "meshes", "size_by": "teeth", "teeth": 20, "bore_type": "none"})).unwrap();
        let reply = execute(&mut host, "list", &json!({})).unwrap();
        let link = &reply["links"][0];
        assert_eq!((&link["a"], &link["kind"]), (&json!("g1"), &json!("rack")));
        assert!((link["pitch_line_distance"].as_f64().unwrap() - 20.0).abs() < 1e-9, "{link}");
        assert!(near3(&reply["gears"][0]["along_now"], [1.0, 0.0, 0.0]), "{reply}");
    }

    /// A worm link in `list`: the ratio (wheel teeth / starts), centre distance, shaft angle and
    /// lead angle, whichever of the two was picked.
    #[test]
    fn list_reports_a_worm_link() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({"type": "worm"})).unwrap();
        execute(&mut host, "mate", &json!({"gear_id": "g1", "relation": "worm_drive", "size_by": "teeth", "teeth": 40, "wheel_kind": "plain"})).unwrap();
        let reply = execute(&mut host, "list", &json!({})).unwrap();
        let link = &reply["links"][0];
        assert_eq!((&link["a"], &link["b"], &link["kind"], &link["ratio"], &link["shaft_angle"]), (&json!("g1"), &json!("g2"), &json!("worm"), &json!(40.0), &json!(90.0)));
        assert!((link["centre_distance"].as_f64().unwrap() - 50.0).abs() < 1e-9, "{link}");
        assert!((link["lead_angle"].as_f64().unwrap() - 5.710593).abs() < 1e-6, "{link}");
        assert_eq!(reply["trains"][0]["ends"][0]["ratio"], 40.0, "{reply}");
        assert_eq!(link["wheel_kind"], "plain");
        assert!(reply.get("lost_links").is_none(), "{reply}");
    }

    /// List of the turntable pair (the strong wheel): the worm link's numbers and its train, read
    /// from the worm.
    #[test]
    fn list_gives_a_worm_link() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({"type": "worm"})).unwrap();
        execute(&mut host, "mate", &json!({"gear_id": "g1", "relation": "worm_drive", "size_by": "teeth", "teeth": 40})).unwrap();
        let reply = execute(&mut host, "list", &json!({})).unwrap();
        let link = &reply["links"][0];
        assert_eq!((&link["ratio"], &link["centre_distance"], &link["shaft_angle"], &link["wheel_kind"]), (&json!(40.0), &json!(50.0), &json!(90.0), &json!("strong")), "{link}");
        assert!((link["lead_angle"].as_f64().unwrap() - 5.710593).abs() < 1e-6, "{link}");
        let train = &reply["trains"][0];
        assert_eq!((&train["root"], &train["ends"][0]["gear"], &train["ends"][0]["ratio"]), (&json!("g1"), &json!("g2"), &json!(40.0)), "{reply}");
    }

    /// An untracked rack and pinion coupling's ratio is a travel per degree (mm), not a turn
    /// ratio: `list` names the coupling and leaves the ratio out.
    #[test]
    fn list_gives_no_gear_ratio_for_an_untracked_rack_coupling() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        execute(&mut host, "mate", &json!({"gear_id": "g1", "relation": "meshes", "size_by": "teeth", "type": "rack", "teeth": 10})).unwrap();
        host.parts[1].bodies.clear();
        let reply = execute(&mut host, "list", &json!({})).unwrap();
        assert_eq!(
            reply["untracked_links"],
            json!([{"joints": ["g1 Axis", "g2 Slide"], "gears": ["g1", "g2"], "coupling": "rack_pinion"}])
        );
    }

    /// A gear whose `<id> Shaft` lock is gone turns on no shaft: `shaft_of` is its own id.
    #[test]
    fn list_gives_a_gear_without_its_lock_its_own_shaft() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        execute(&mut host, "mate", &json!({"gear_id": "g1", "relation": "same_shaft", "teeth": 30})).unwrap();
        let shaft_of = |host: &mut FakeHost, id: &str| {
            let reply = execute(host, "list", &json!({})).unwrap();
            reply["gears"].as_array().unwrap().iter().find(|g| g["gear"] == id).unwrap()["shaft_of"].clone()
        };
        assert_eq!(shaft_of(&mut host, "g2"), "g1");
        host.joints.retain(|j| j.name != "g2 Shaft");
        assert_eq!(shaft_of(&mut host, "g2"), "g2");
        assert_eq!(shaft_of(&mut host, "g1"), "g1");
    }

    #[test]
    fn list_reports_lost_links_only_when_some() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        execute(&mut host, "create", &json!({"pos_x": 40})).unwrap();
        crate::build::assembly::link_gears(&mut host, "g1 Axis", "g2 Axis", 20, 20, false).unwrap();
        host.document["links"] = json!([{"a": "g1", "b": "g2", "kind": "gear"}]);
        // SolidCraft holds the link: it is listed, nothing lost
        let reply = execute(&mut host, "list", &json!({})).unwrap();
        // (since 0.2.0 a link of two readable gears also gives its ratio and centre distance)
        let link = &reply["links"][0];
        assert_eq!(reply["links"].as_array().unwrap().len(), 1);
        assert_eq!((&link["a"], &link["b"], &link["kind"], &link["ratio"]), (&json!("g1"), &json!("g2"), &json!("gear"), &json!(1.0)));
        assert!((link["centre_distance"].as_f64().unwrap() - 40.0).abs() < 1e-9, "{link}");
        assert!(reply.get("lost_links").is_none(), "{reply}");

        // the link was deleted in SolidCraft
        host.motion_links.clear();
        host.calls.clear();
        let reply = execute(&mut host, "list", &json!({})).unwrap();
        assert_eq!(reply["links"], json!([]));
        assert_eq!(reply["lost_links"], json!([{"a": "g1", "b": "g2", "kind": "gear"}]));
        assert!(!commands(&host).contains(&"storage.set"));
        let order = commands(&host);
        let at = |c: &str| order.iter().position(|o| *o == c).unwrap();
        assert!(at("component.list") < at("joint.list"));
        assert_eq!(host.document["links"].as_array().unwrap().len(), 1);

        // the next create saves without it
        execute(&mut host, "create", &json!({"pos_x": 100})).unwrap();
        assert_eq!(host.document["links"], json!([]));
        assert_eq!(host.document["gears"].as_object().unwrap().len(), 3);
    }

    /// g1 made by `create` with `g1`, then g2 by `mate` with `mate`.
    fn mated(g1: Value, mate: Value) -> FakeHost {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &g1).unwrap();
        execute(&mut host, "mate", &mate).unwrap();
        host.calls.clear();
        host
    }

    #[test]
    fn list_reports_links_with_their_geometry() {
        let mut host = mated(json!({}), json!({"gear_id": "g1", "relation": "meshes", "size_by": "teeth", "teeth": 40}));
        let reply = execute(&mut host, "list", &json!({})).unwrap();
        assert_eq!(reply["links"], json!([{"a": "g1", "b": "g2", "kind": "gear", "ratio": 2.0, "centre_distance": 60.0}]));

        let crossed = json!({"gear_id": "g1", "relation": "crossed", "size_by": "teeth", "teeth": 15, "helix_angle": 25, "hand": "right"});
        let mut host = mated(json!({"type": "helical", "bore_type": "none"}), crossed);
        let reply = execute(&mut host, "list", &json!({})).unwrap();
        let link = reply["links"][0].as_object().unwrap();
        let mut keys: Vec<&str> = link.keys().map(String::as_str).collect();
        keys.sort();
        assert_eq!(keys, ["a", "b", "centre_distance", "kind", "ratio", "shaft_angle"]);
        assert_eq!((&link["a"], &link["b"], &link["kind"]), (&json!("g1"), &json!("g2"), &json!("crossed")));
        let approx = |key: &str, expected: f64| (link[key].as_f64().unwrap() - expected).abs() < 1e-6;
        assert!(approx("shaft_angle", 45.0) && approx("centre_distance", 37.834224) && approx("ratio", 0.75), "{link:?}");

        let mut host = mated(json!({}), json!({"gear_id": "g1", "relation": "same_shaft", "side": "above", "teeth": 30}));
        let reply = execute(&mut host, "list", &json!({})).unwrap();
        assert_eq!(reply["links"], json!([{"a": "g1", "b": "g2", "kind": "shaft"}]));
        // a read entry: nothing saved
        assert!(!commands(&host).contains(&"storage.set"));
    }

    #[test]
    fn list_gives_a_link_without_geometry_when_a_spec_cannot_be_read() {
        let mut host = mated(json!({}), json!({"gear_id": "g1", "relation": "meshes", "size_by": "teeth", "teeth": 40}));
        host.document["gears"]["g2"]["spec"]["teeth"] = json!("many");
        let reply = execute(&mut host, "list", &json!({})).unwrap();
        assert_eq!(reply["links"], json!([{"a": "g1", "b": "g2", "kind": "gear"}]));
    }

    #[test]
    fn list_keeps_stage_1_gear_items() {
        let mut host = mated(json!({}), json!({"gear_id": "g1", "relation": "same_shaft", "side": "above", "teeth": 30}));
        let reply = execute(&mut host, "list", &json!({})).unwrap();
        let gears = reply["gears"].as_array().unwrap();
        assert_eq!(gears.len(), 2);
        for gear in gears {
            let mut keys: Vec<&str> = gear.as_object().unwrap().keys().map(String::as_str).collect();
            keys.sort();
            // the stage 1 keys, and the three added in stage 2a
            assert_eq!(keys, ["axis_now", "body", "component", "gear", "joint", "origin_now", "shaft_of", "spec"], "{gear}");
        }
        // the shaft gear lists the shared axis joint, as stage 1 lists a gear's joint
        assert_eq!(gears[1]["joint"], "g1 Axis");
        assert_eq!((&gears[0]["shaft_of"], &gears[1]["shaft_of"]), (&json!("g1"), &json!("g1")));
    }

    #[test]
    fn edit_saves_when_a_link_was_lost() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        execute(&mut host, "create", &json!({"pos_x": 40})).unwrap();
        host.document["links"] = json!([{"a": "g1", "b": "g2", "kind": "gear"}]);
        host.calls.clear();
        execute(&mut host, "edit", &json!({"gear_id": "g1"})).unwrap();
        assert_eq!(commands(&host).iter().filter(|c| **c == "storage.set").count(), 1);
        assert_eq!(host.document["links"], json!([]));
        // a rebuild also checks the links
        host.document["links"] = json!([{"a": "g1", "b": "g2", "kind": "gear"}]);
        execute(&mut host, "create", &json!({"gear_id": "g2", "face_width": 12})).unwrap();
        assert_eq!(host.document["links"], json!([]));
    }

    #[test]
    fn unknown_entry_is_invalid() {
        let mut host = FakeHost::default();
        match execute(&mut host, "explode", &json!({})) {
            Err(EntryError::Invalid(e)) => assert_eq!(e.field, "entry"),
            other => panic!("{other:?}"),
        }
        assert!(host.calls.is_empty());
    }

    #[test]
    fn preview_failure_is_an_error() {
        struct NoPreview(FakeHost);
        impl Host for NoPreview {
            fn run(&mut self, command: &str, params: Value) -> Result<Value, HostError> {
                if command == "plugin.preview" {
                    return Err(HostError { kind: crate::host::HostErrorKind::CommandFailed, message: "plugin.preview: refused".into() });
                }
                self.0.run(command, params)
            }
            fn open_form(&mut self, _: &str, _: Value) -> Result<(), HostError> {
                Ok(())
            }
        }
        let mut host = NoPreview(FakeHost::default());
        assert!(matches!(execute(&mut host, "create", &json!({})), Err(EntryError::Host(_))));
        assert!(host.0.calls.is_empty());
    }

    /// The design after `steps` (entry, params), each run kept.
    fn after(steps: &[(&str, Value)]) -> FakeHost {
        let mut host = FakeHost::default();
        for (entry, params) in steps {
            execute(&mut host, entry, params).unwrap_or_else(|e| panic!("{entry}: {e:?}"));
        }
        host
    }

    /// Create, Mate and Edit after a manual page (and before it, a user's own sketch named like
    /// one of the page's) leave no page and build what they build without it: the same gears
    /// data, components, bodies, joints and links, and the user's sketch.
    #[test]
    fn create_mate_and_edit_remove_the_manual_page_and_build_as_without_it() {
        let cases: Vec<Vec<(&str, Value)>> = vec![
            vec![("create", json!({"teeth": 24}))],
            vec![("create", json!({})), ("mate", json!({"gear_id": "g1", "teeth": 40}))],
            vec![("create", json!({})), ("edit", json!({"gear_id": "g1"}))],
            vec![("create", json!({})), ("create", json!({"gear_id": "g1", "face_width": 12}))],
        ];
        for steps in cases {
            let (last, before) = steps.split_last().unwrap();
            let run = |page: bool| {
                let mut host = after(before);
                host.run("sketch.create", json!({"name": "Manual Text"})).unwrap();
                if page {
                    execute(&mut host, "manual", &json!({"topic": "teeth"})).unwrap();
                }
                let before = host.calls.len();
                let reply = execute(&mut host, last.0, &last.1).unwrap();
                let calls = host.calls.len() - before;
                (host, reply, calls)
            };
            let (with, with_reply, with_calls) = run(true);
            let (without, without_reply, without_calls) = run(false);
            // the page costs document.inspect and one timeline.delete; Edit, which saves only
            // when something changed, also its save
            let extra = if last.0 == "edit" { 3 } else { 2 };
            assert_eq!(with_calls, without_calls + extra, "{}", last.0);
            assert_eq!(with_reply, without_reply, "{}", last.0);
            assert_eq!(with.document, without.document, "{}", last.0);
            assert_eq!((&with.parts, &with.joints, &with.motion_links), (&without.parts, &without.joints, &without.motion_links));
            let names = |h: &FakeHost| h.root_sketches.iter().map(|(_, n)| n.clone()).collect::<Vec<_>>();
            assert_eq!(names(&with), ["Manual Text"], "{}", last.0);
            assert_eq!(names(&without), ["Manual Text"]);
            // without a page, removal asks SolidCraft nothing
            assert!(!commands(&without).contains(&"document.inspect"), "{}", last.0);
        }
    }

    /// A preview of Create removes the page as a kept run does (it runs on a scratch copy).
    #[test]
    fn a_create_preview_removes_the_page_too() {
        let mut host = after(&[("manual", json!({"topic": "teeth"}))]);
        host.preview = true;
        execute(&mut host, "create", &json!({})).unwrap();
        assert!(host.root_sketches.is_empty());
        assert!(host.document.get(crate::manual::shown::RECORD_KEY).is_none());
    }

    /// List reads only: it leaves the page and its record.
    #[test]
    fn list_leaves_the_page() {
        let mut host = after(&[("create", json!({})), ("manual", json!({"topic": "teeth"}))]);
        let before = (host.root_sketches.clone(), host.document.clone());
        execute(&mut host, "list", &json!({})).unwrap();
        assert_eq!((host.root_sketches.clone(), host.document.clone()), before);
    }

    /// The user built on the page: Create, Mate and Edit leave it (and its record) where it is,
    /// build as usual and say so in a warning; the user's feature stays.
    #[test]
    fn create_mate_and_edit_leave_a_page_the_user_built_on_and_warn() {
        let cases: Vec<Vec<(&str, Value)>> = vec![
            vec![("create", json!({"teeth": 24}))],
            vec![("create", json!({})), ("mate", json!({"gear_id": "g1", "teeth": 40}))],
            vec![("create", json!({})), ("edit", json!({"gear_id": "g1"}))],
        ];
        for steps in cases {
            let (last, before) = steps.split_last().unwrap();
            let mut host = after(before);
            execute(&mut host, "manual", &json!({"topic": "teeth"})).unwrap();
            host.build_on("Manual Picture", "My Plate");
            let page = (host.root_sketches.clone(), host.document[crate::manual::shown::RECORD_KEY].clone());
            let reply = execute(&mut host, last.0, &last.1).unwrap();
            let warnings = reply["warnings"].as_array().unwrap_or_else(|| panic!("{}: {reply}", last.0));
            let kept = warnings.iter().find(|w| w["code"] == crate::manual::shown::PAGE_KEPT).unwrap_or_else(|| panic!("{reply}"));
            assert!(kept["message"].as_str().unwrap().contains("\"My Plate\" is built on its sketch \"Manual Picture\""), "{kept}");
            assert_eq!((host.root_sketches.clone(), host.document[crate::manual::shown::RECORD_KEY].clone()), page, "{}", last.0);
            assert_eq!(host.built_on.len(), 1);
            if last.0 != "edit" {
                assert!(!host.document["gears"].as_object().unwrap().is_empty());
            }
        }
    }

    /// A design saved with a page holds its record: Create after reopening it removes the page
    /// (here the stored document is all a reopened design gives the plugin).
    #[test]
    fn create_removes_the_page_of_a_reopened_design() {
        let mut first = after(&[("create", json!({})), ("manual", json!({"topic": "teeth"}))]);
        let mut reopened = FakeHost::default();
        reopened.document = first.document.clone();
        reopened.root_sketches = std::mem::take(&mut first.root_sketches);
        reopened.parts = first.parts.clone();
        reopened.joints = first.joints.clone();
        execute(&mut reopened, "create", &json!({"pos_x": 60})).unwrap();
        assert!(reopened.root_sketches.is_empty());
        assert!(reopened.document.get(crate::manual::shown::RECORD_KEY).is_none());
    }

    /// Two sketches of the user's named exactly as a page's, and no record: nothing is the
    /// manual's, so Create, Mate, Edit and Close leave both, at no extra host call.
    #[test]
    fn without_a_record_sketches_named_like_a_page_are_the_users() {
        let mine = |host: &mut FakeHost| {
            for name in ["Manual Picture", "Manual Text"] {
                host.run("sketch.create", json!({"name": name})).unwrap();
            }
        };
        for steps in [
            vec![("create", json!({"teeth": 24}))],
            vec![("create", json!({})), ("mate", json!({"gear_id": "g1", "teeth": 40}))],
            vec![("create", json!({})), ("edit", json!({"gear_id": "g1"}))],
            vec![("manual", json!({"topic": "close"}))],
        ] {
            let mut host = FakeHost::default();
            mine(&mut host);
            for (entry, params) in &steps {
                let reply = execute(&mut host, entry, params).unwrap();
                if *entry != "manual" {
                    assert!(reply["warnings"].as_array().is_none_or(|w| w.is_empty()), "{reply}");
                }
            }
            let names: Vec<&str> = host.root_sketches.iter().map(|(_, n)| n.as_str()).collect();
            assert_eq!(names, ["Manual Picture", "Manual Text"], "{:?}", steps.last());
            assert!(!commands(&host).contains(&"timeline.delete"), "{:?}", steps.last());
            // Close looks (it must find free names for a page too); the others ask nothing
            assert!(!commands(&host).contains(&"document.inspect") || steps[0].0 == "manual");
        }
    }
}

