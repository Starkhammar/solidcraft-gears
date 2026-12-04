//! The ranges of the dialogs' number fields: each field's description shows its range before
//! anything is typed, and a value outside it is refused by the plugin (not by SolidCraft: the
//! schema has no bounds) with a message that names the field by its title, what was entered and
//! the whole range (gear-math `ranges`).

use crate::entries::{execute, refusal_message, EntryError};
use crate::host::FakeHost;
use gear_math::limits::*;
use gear_math::ranges::{self, End, Range, Unit};
use serde_json::{json, Value};

const DIALOGS: [&str; 2] = ["create", "mate"];

fn manifest() -> Value {
    serde_json::from_str(include_str!("../../../gears/plugin.json")).unwrap()
}

fn props(manifest: &Value, entry: &str) -> serde_json::Map<String, Value> {
    let entry = manifest["runtime"]["entries"].as_array().unwrap().iter().find(|e| e["name"] == entry).unwrap();
    entry["input_schema"]["properties"].as_object().unwrap().clone()
}

/// The number fields of a dialog's schema.
fn number_fields(manifest: &Value, entry: &str) -> Vec<String> {
    props(manifest, entry).into_iter().filter(|(_, p)| p["type"] == "number" || p["type"] == "integer").map(|(k, _)| k).collect()
}

/// The range each number field's description shows, from the limits: `<sentence> (<range>).
/// Manual: <topic>`. A range that depends on other values says on which.
pub(crate) fn described(entry: &str, field: &str) -> Option<String> {
    let any = Range::new(End::Open, End::Open, Unit::Mm).text();
    Some(match field {
        "module" if entry == "create" => format!("{}; a worm {}", ranges::MODULE.text(), ranges::WORM_MODULE.text()),
        "module" => ranges::MODULE.text(),
        "teeth" => format!(
            "{}; a ring gear {}, a rack {}, a worm wheel {WORM_WHEEL_TEETH_FLOOR} to {WORM_WHEEL_TEETH_MAX} at {}°",
            ranges::TEETH.text(),
            ranges::RING_TEETH.text(),
            ranges::RACK_TEETH.text(),
            crate::params::WORM_PRESSURE_ANGLE
        ),
        "starts" => ranges::STARTS.text(),
        "worm_diameter" => format!("{WORM_DIAMETER_MODULES_MIN} to {WORM_DIAMETER_MODULES_MAX} modules"),
        "pressure_angle" => ranges::PRESSURE_ANGLE.text(),
        "thread_share" => ranges::THREAD_SHARE.text(),
        "profile_shift" => ranges::PROFILE_SHIFT.text(),
        "addendum" => ranges::ADDENDUM.text(),
        "dedendum" => format!("at least the addendum + {DEDENDUM_OVER_ADDENDUM}, at most {DEDENDUM_MAX} modules"),
        "face_width" => format!("up to {FACE_WIDTH_MAX} mm; a worm wheel at most {WHEEL_WIDTH_PER_TIP_DIAMETER} of its worm's tip diameter"),
        "worm_length" => format!("1 to {WORM_TURNS_MAX} leads, at most {FACE_WIDTH_MAX} mm"),
        "helix_angle" => ranges::HELIX_ANGLE.text(),
        "groove_width" => format!("{GROOVE_WIDTH_MIN} mm to the face width less {} mm", 2.0 * ROW_WIDTH_MIN),
        "ring_rim" | "rim_thickness" => "at least one module".into(),
        "rack_height" => format!("at least its tooth depth + {RACK_OVER_TEETH} mm"),
        "bore_diameter" => format!("{}, leaving 1 module under the roots, or under a worm's thread {WORM_CORE_WALL_MIN} mm", ranges::ABOVE_ZERO.text()),
        "d_flat_depth" => "more than 0 and less than half the bore size".into(),
        "keyway_width" => "more than 0 and less than the bore size".into(),
        "keyway_depth" => format!(
            "{}, ending {KEYWAY_HUB_MARGIN} mm inside the hub, 1 module under the roots, or {WORM_CORE_WALL_MIN} mm under a worm's thread",
            ranges::ABOVE_ZERO.text()
        ),
        "hub_diameter" => format!("more than the bore + {HUB_OVER_BORE} mm, at most the root diameter"),
        "hub_height" => ranges::ABOVE_ZERO.text(),
        "body_count" => ranges::BODY_COUNT.text(),
        "web_thickness" => "at least 0 and less than the face width".into(),
        "backlash" => ranges::BACKLASH.text(),
        "bore_oversize" => ranges::BORE_OVERSIZE.text(),
        "tooth_chamfer" => format!("at least 0, under {CHAMFER_PER_MODULE} module and half the face width"),
        "pos_x" | "pos_y" | "pos_z" | "angle" => any,
        "gap" => ranges::GAP.text(),
        "ratio" => format!("more than 0, for {TEETH_MIN} to {TEETH_MAX} teeth"),
        "rack_offset" => "while the rack holds it a tooth either way".into(),
        _ => return None,
    })
}

/// Every number field of Create (and Edit) and Mate shows its range at the end of its
/// description, the one way for all: `<sentence> (<range>). Manual: <topic>`, the range from the
/// limits. A field added without its range fails here.
#[test]
fn every_number_field_shows_its_range() {
    let manifest = manifest();
    for entry in DIALOGS {
        for field in number_fields(&manifest, entry) {
            let range = described(entry, &field).unwrap_or_else(|| panic!("{entry} {field}: no range described"));
            let description = props(&manifest, entry)[&field]["description"].as_str().unwrap().to_string();
            let (sentence, _) = description.split_once(" Manual: ").unwrap();
            assert!(sentence.ends_with(&format!(" ({range}).")), "{entry} {field}: {description:?} does not end with ({range}).");
        }
    }
}

/// SolidCraft refuses a number outside a field's `minimum`, `maximum` or `exclusiveMinimum`
/// before the plugin runs, with its own terse message (and a non-whole number in an `integer`
/// field): the dialogs declare none, and every number field is a `number`, so every number typed
/// reaches the plugin and its message.
#[test]
fn the_schema_leaves_every_number_to_the_plugin() {
    let manifest = manifest();
    for entry in DIALOGS {
        for field in number_fields(&manifest, entry) {
            let schema = &props(&manifest, entry)[&field];
            assert_eq!(schema["type"], "number", "{entry} {field}");
            for bound in ["minimum", "maximum", "exclusiveMinimum", "exclusiveMaximum", "multipleOf"] {
                assert!(schema.get(bound).is_none(), "{entry} {field} has {bound}");
            }
        }
    }
}

/// The fields whose range has a bound that depends on nothing else, with that bound: the bound
/// itself is accepted (refused when it is not part of the range) and a value just past it
/// refused, naming the field. `context` turns on the field's controller and keeps other rules
/// out of the way.
#[test]
fn the_fixed_bounds_are_the_rules_validate_applies() {
    let context = |field: &str| match field {
        "module" => json!({"bore_type": "none"}),
        "teeth" => json!({"profile_shift_mode": "none", "bore_type": "none"}),
        "helix_angle" => json!({"type": "helical"}),
        "groove_width" => json!({"type": "double_helical"}),
        "profile_shift" => json!({"profile_shift_mode": "manual"}),
        "addendum" => json!({"dedendum": 1.6, "profile_shift_mode": "none"}),
        "body_count" | "web_thickness" => json!({"body_style": "holes"}),
        "starts" | "thread_share" => json!({"type": "worm"}),
        "face_width" => json!({"bore_type": "none"}),
        _ => json!({}),
    };
    let fixed = [
        ("module", ranges::MODULE),
        ("teeth", ranges::TEETH),
        ("pressure_angle", ranges::PRESSURE_ANGLE),
        ("helix_angle", ranges::HELIX_ANGLE),
        ("face_width", ranges::FACE_WIDTH),
        ("profile_shift", ranges::PROFILE_SHIFT),
        ("addendum", ranges::ADDENDUM),
        ("dedendum", Range::new(End::Open, End::Incl(DEDENDUM_MAX), Unit::Modules)),
        ("groove_width", Range::new(End::Incl(GROOVE_WIDTH_MIN), End::Open, Unit::Mm)),
        ("backlash", ranges::BACKLASH),
        ("bore_oversize", ranges::BORE_OVERSIZE),
        ("tooth_chamfer", Range::new(End::Incl(0.0), End::Open, Unit::Mm)),
        ("web_thickness", Range::new(End::Incl(0.0), End::Open, Unit::Mm)),
        ("body_count", ranges::BODY_COUNT),
        ("starts", ranges::STARTS),
        ("thread_share", ranges::THREAD_SHARE),
    ];
    for (field, range) in fixed {
        let step = if range.unit == Unit::Count { 1.0 } else { 1e-6 };
        let with = |value: f64| {
            let mut p = context(field);
            p[field] = json!(value);
            crate::params::parse_create(&p)
        };
        let accepted = |value: f64| assert!(with(value).is_ok(), "{field} = {value}: {:?}", with(value));
        let refused = |value: f64| match with(value) {
            Err(e) => assert_eq!(e.field, field, "{field} = {value}: {}", e.reason),
            Ok(_) => panic!("{field} = {value} accepted"),
        };
        match range.low {
            End::Incl(a) => {
                accepted(a);
                refused(a - step);
            }
            End::Excl(a) => {
                refused(a);
                accepted(a + step);
            }
            End::Open => {}
        }
        match range.high {
            End::Incl(b) => {
                accepted(b);
                refused(b + step);
            }
            End::Excl(b) => {
                refused(b);
                accepted(b - step);
            }
            End::Open => {}
        }
    }
}

/// The cases of `gears/tests/ranges/sweep.json`, which `just range-check` also runs through
/// SolidCraft.
fn sweep() -> Vec<Value> {
    let file: Value = serde_json::from_str(include_str!("../../../gears/tests/ranges/sweep.json")).unwrap();
    file["cases"].as_array().unwrap().clone()
}

/// What a case's run gives: the refusal's message, or what went otherwise.
fn run(case: &Value) -> Result<String, String> {
    let mut host = FakeHost::default();
    for setup in case["setup"].as_array().into_iter().flatten() {
        execute(&mut host, "create", setup).map_err(|e| format!("setup {setup}: {e:?}"))?;
    }
    match execute(&mut host, case["entry"].as_str().unwrap(), &case["params"]) {
        Err(EntryError::Invalid(e)) => Ok(refusal_message(&e)),
        other => Err(format!("{other:?}")),
    }
}

/// Every number field of both dialogs given a value below its range and one above (where the
/// range has that end), as a person might type it: refused by the plugin with the message the
/// case pins, which names the field by its title, says what was entered and states the range
/// (for a field with a fixed range, the range its description shows). A field added to either
/// dialog without its cases fails here.
#[test]
fn the_sweep() {
    let manifest = manifest();
    let cases = sweep();
    let mut wrong = Vec::new();
    for case in &cases {
        match run(case) {
            Ok(message) if case["message"] == json!(message) => {}
            got => wrong.push(format!("{} {}: {got:?}", case["entry"], case["params"])),
        }
    }
    assert!(wrong.is_empty(), "{} of {} cases:\n{}", wrong.len(), cases.len(), wrong.join("\n"));
    // one below and one above for every field with that end; a whole number for every count
    let ends = |field: &str| match field {
        "pos_x" | "pos_y" | "pos_z" | "angle" => (false, false),
        "rack_height" | "hub_height" | "gap" => (true, false),
        _ => (true, true),
    };
    for entry in DIALOGS {
        for field in number_fields(&manifest, entry) {
            let title = ranges::title(&field);
            let own: Vec<&str> = cases
                .iter()
                .filter(|c| c["entry"] == entry && c["params"].get(&field).is_some())
                .filter_map(|c| c["message"].as_str())
                .filter(|m| m.starts_with(&format!("{title} ")) && !m.contains("whole number"))
                .collect();
            let (low, high) = ends(&field);
            let small = own.iter().any(|m| m.contains(" is too small") || m.contains(" is too few"));
            let large = own.iter().any(|m| m.contains(" is too large") || m.contains(" is too many"));
            assert!(small || !low, "{entry} {field}: no case below its range");
            assert!(large || !high, "{entry} {field}: no case above its range");
            for m in &own {
                assert!(m.contains(": use ") && m.ends_with('.'), "{entry} {field}: {m}");
            }
        }
    }
    for case in &cases {
        let message = case["message"].as_str().unwrap();
        let entry = case["entry"].as_str().unwrap();
        // the number field the message names (Keyway width, not Keyway)
        let named = case["params"].as_object().unwrap().iter().filter(|(k, v)| v.is_number() && message.starts_with(&format!("{} ", ranges::title(k))));
        let Some((field, value)) = named.max_by_key(|(k, _)| ranges::title(k).len()) else {
            panic!("{case}: names no field it was given");
        };
        // what was entered, then for a fixed range exactly the range the description shows
        let x = value.as_f64().unwrap();
        if x.fract() != 0.0 && ["teeth", "starts", "body_count"].contains(&field.as_str()) {
            assert_eq!(message, format!("{} must be a whole number, not {x}.", ranges::title(field)));
            continue;
        }
        assert!(message.starts_with(&format!("{} {}", ranges::title(field), ranges::number(x))), "{message}");
        let fixed = ["pressure_angle", "profile_shift", "addendum", "backlash", "bore_oversize", "thread_share", "starts", "helix_angle", "body_count"];
        if fixed.contains(&field.as_str()) {
            let range = described(entry, field).unwrap();
            assert!(message.contains(&format!(": use {range}")), "{message} does not state {range}");
        }
    }
}
