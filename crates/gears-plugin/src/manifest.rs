//! Checks of the manifest `gears/plugin.json` and the files it names.

use serde_json::{json, Value};
use std::path::Path;

const PALETTE: [&str; 8] = ["#34465b", "#b8c3cf", "#8e9faf", "#e2e8ef", "#b9ddf8", "#328bd3", "#236ead", "#ffffff"];
const ROOT: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">"#;

fn manifest() -> Value {
    serde_json::from_str(include_str!("../../../gears/plugin.json")).unwrap()
}

/// Every icon path the manifest names: ribbon group icons and every `x-solidcraft-icon`.
fn icon_paths(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            for (key, v) in map {
                match (key.as_str(), v) {
                    ("x-solidcraft-icon", Value::String(s)) => out.push(s.clone()),
                    ("icon", Value::String(s)) if s.ends_with(".svg") => out.push(s.clone()),
                    _ => icon_paths(v, out),
                }
            }
        }
        Value::Array(items) => items.iter().for_each(|v| icon_paths(v, out)),
        _ => {}
    }
}

/// The attributes of one tag, `name="value"` pairs in order.
fn attributes(tag: &str) -> Vec<(&str, &str)> {
    let mut out = Vec::new();
    let mut rest = tag;
    while let Some(eq) = rest.find("=\"") {
        let name = rest[..eq].rsplit(char::is_whitespace).next().unwrap();
        let after = &rest[eq + 2..];
        let end = after.find('"').unwrap();
        out.push((name, &after[..end]));
        rest = &after[end + 1..];
    }
    out
}

/// What is wrong with one icon file under the app's rules, empty when nothing is.
fn icon_problems(svg: &str) -> Vec<String> {
    let mut problems = Vec::new();
    if svg.len() > 64 * 1024 {
        problems.push(format!("{} bytes, above the 64 KiB an icon may have", svg.len()));
    }
    if !svg.starts_with(ROOT) {
        problems.push(format!("the root is not {ROOT}"));
    }
    for tag in svg.split('<').skip(1).map(|t| t.split('>').next().unwrap()) {
        let name = tag.split(|c: char| c.is_whitespace() || c == '/').next().unwrap();
        if name.is_empty() || matches!(name, "svg" | "title") {
            continue;
        }
        if !matches!(name, "path" | "circle") {
            problems.push(format!("element <{name}>"));
            continue;
        }
        let attrs = attributes(tag);
        let get = |n: &str| attrs.iter().find(|(k, _)| *k == n).map(|(_, v)| *v);
        // The app draws no paint inherited from the root: each element names its own fill, and
        // its own stroke and stroke-width when it has an outline (no stroke means no outline,
        // as on the approved gear.svg's bore).
        if get("fill").is_none() {
            problems.push(format!("<{name}> without fill: {tag}"));
        }
        if get("stroke").is_some() != get("stroke-width").is_some() {
            problems.push(format!("<{name}> needs both stroke and stroke-width: {tag}"));
        }
        for colour in [get("fill"), get("stroke")].into_iter().flatten() {
            if colour != "none" && !PALETTE.contains(&colour) {
                problems.push(format!("colour {colour} in <{name}>"));
            }
        }
        if let Some(d) = get("d") {
            if let Some(c) = d.chars().find(|c| c.is_ascii_alphabetic() && !"MLCQAZ".contains(*c)) {
                problems.push(format!("path command {c}"));
            }
            let numbers = d.split(|c: char| c.is_ascii_alphabetic() || c.is_whitespace() || c == ',');
            if let Some(v) = numbers.filter_map(|n| n.parse::<f64>().ok()).find(|v| !(0.0..=64.0).contains(v)) {
                problems.push(format!("coordinate {v} outside 0..64"));
            }
        }
        if name == "circle" {
            let n = |k: &str| get(k).and_then(|v| v.parse::<f64>().ok());
            match (n("cx"), n("cy"), n("r")) {
                (Some(cx), Some(cy), Some(r)) => {
                    let reach = [cx - r, cx + r, cy - r, cy + r];
                    if let Some(v) = reach.into_iter().find(|v| !(0.0..=64.0).contains(v)) {
                        problems.push(format!("circle reaching {v}, outside 0..64: {tag}"));
                    }
                }
                _ => problems.push(format!("<circle> without a numeric cx, cy and r: {tag}")),
            }
        }
    }
    problems
}

#[test]
fn icons_follow_the_app_rules() {
    let manifest = manifest();
    let mut paths = Vec::new();
    icon_paths(&manifest, &mut paths);
    paths.push("icons/manual.svg".into());
    paths.sort();
    paths.dedup();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../gears");
    for path in &paths {
        let svg = std::fs::read_to_string(dir.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"));
        let problems = icon_problems(&svg);
        assert!(problems.is_empty(), "{path}: {problems:#?}");
    }
    let manual = manifest["runtime"]["entries"].as_array().unwrap().iter().find(|e| e["name"] == "manual").unwrap();
    assert_eq!(manual["input_schema"]["x-solidcraft-icon"], "icons/manual.svg");
}

/// The manifest states the crates' version (gear-math and gears-plugin share it), and its
/// description fits the 240 characters it is given.
#[test]
fn the_manifest_states_the_crates_version() {
    let manifest = manifest();
    assert_eq!(manifest["version"], env!("CARGO_PKG_VERSION"));
    let math = include_str!("../../gear-math/Cargo.toml");
    assert!(math.contains(&format!("\nversion = \"{}\"\n", env!("CARGO_PKG_VERSION"))), "gear-math's version");
    let description = manifest["description"].as_str().unwrap();
    assert!(description.chars().count() <= 240, "{} characters", description.chars().count());
    assert!(description.contains("worm"), "{description}");
}

/// The plugin shows as Gearwright from 0.4.0 (it was called Gears up to 0.3.0): SolidCraft shows
/// the manifest's `name` in its plugin list, the install confirmation, the group of the Model tab
/// and before every message of a failed run, and the ribbon group's `label` on its button. What
/// SolidCraft and the designs know the plugin by stays as Gears made it, so a design made with
/// Gears opens unchanged: the id `gears` (the entry ids `gears.create` and so on, the folder a
/// design keeps the plugin's data in), the entry names, the module and the data format.
#[test]
fn the_plugin_shows_as_gearwright_and_keeps_the_id_gears() {
    let manifest = manifest();
    assert_eq!(manifest["id"], "gears");
    assert_eq!(manifest["name"], "Gearwright");
    assert_eq!(manifest["runtime"]["module"], "gears.wasm");
    assert_eq!(manifest["runtime"]["data_format"], 1);
    let entries: Vec<&str> =
        manifest["runtime"]["entries"].as_array().unwrap().iter().map(|e| e["name"].as_str().unwrap()).collect();
    assert_eq!(entries, ["create", "edit", "mate", "list", "manual"]);
    let groups = manifest["runtime"]["ribbon_groups"].as_array().unwrap();
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0]["label"], "Gearwright");
    assert_eq!(groups[0]["entries"], json!(["create", "mate", "edit", "list", "manual"]));
    assert!(!manifest["description"].as_str().unwrap().contains("Gears "), "{}", manifest["description"]);
}

/// No message of the plugin names it Gears: outside comments, the word appears only as a common
/// noun ("Gears that mesh") or for the versions that were called so ("Gears 0.1.0").
#[test]
fn the_plugins_messages_name_it_gearwright() {
    fn files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                files(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }
    let mut paths = Vec::new();
    files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut paths);
    // this file holds only checks, these among them
    paths.retain(|p| !p.ends_with("manifest.rs"));
    assert!(paths.len() > 20, "{} source files", paths.len());
    let ident = |c: char| c.is_alphanumeric() || c == '_';
    let mut found = Vec::new();
    for path in &paths {
        let text = std::fs::read_to_string(path).unwrap();
        for (n, line) in text.lines().enumerate() {
            let code = line.trim_start();
            if code.starts_with("//") {
                continue;
            }
            for (at, _) in line.match_indices("Gears") {
                let after = &line[at + "Gears".len()..];
                let word = !after.starts_with(ident) && !line[..at].ends_with(ident);
                let allowed = after.starts_with(" that mesh") || after.starts_with(" 0.");
                if word && !allowed {
                    found.push(format!("{}:{}: {}", path.display(), n + 1, code));
                }
            }
        }
    }
    assert!(found.is_empty(), "{found:#?}");
}

/// The worm, the worm wheel and the worm drive have icons of their own, drawn from the plugin's
/// own solids, not copies of the helical or crossed icon that stood in for them.
#[test]
fn worm_icons_are_their_own() {
    let manifest = manifest();
    let option_icon = |name: &str, key: &str, constant: &str| -> String {
        let options = props(&manifest, name)[key]["oneOf"].as_array().unwrap().clone();
        let option = options.iter().find(|o| o["const"] == constant).unwrap_or_else(|| panic!("{name} {key}={constant}"));
        option["x-solidcraft-icon"].as_str().unwrap().to_string()
    };
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../gears");
    let read = |path: &str| std::fs::read_to_string(dir.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"));
    let worm = [option_icon("create", "type", "worm"), option_icon("create", "type", "worm_wheel"), option_icon("mate", "relation", "worm_drive")];
    let stand_ins = [read("icons/helical.svg"), read("icons/crossed.svg")];
    for (k, path) in worm.iter().enumerate() {
        let svg = read(path);
        assert!(!stand_ins.contains(&svg), "{path} is a copy of a stand-in icon");
        assert!(worm[..k].iter().all(|other| read(other) != svg), "{path} is a copy of another worm icon");
    }
}

/// The app draws an option's picture in a dropdown in one flat colour at about 22 px (seen in the
/// app, SolidCraft 0.53.0), so a shaded icon reads there as a blob. Every option picture is one
/// colour, without outlines (tools/icons/options.py), and none is an entry icon (the ribbon's, or
/// an entry's own), which keep their colours.
#[test]
fn option_pictures_are_one_colour() {
    let manifest = manifest();
    let mut entry_icons = vec![manifest["runtime"]["ribbon_groups"][0]["icon"].as_str().unwrap().to_string()];
    let mut options = Vec::new();
    for entry in manifest["runtime"]["entries"].as_array().unwrap() {
        let schema = &entry["input_schema"];
        if let Some(icon) = schema["x-solidcraft-icon"].as_str() {
            entry_icons.push(icon.to_string());
        }
        for field in schema["properties"].as_object().unwrap().values() {
            for option in field["oneOf"].as_array().into_iter().flatten() {
                if let Some(icon) = option["x-solidcraft-icon"].as_str() {
                    options.push(icon.to_string());
                }
            }
        }
    }
    assert!(options.len() >= 13, "{options:?}");
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../gears");
    for path in &options {
        assert!(!entry_icons.contains(path), "{path} is an entry icon and an option picture");
        let svg = std::fs::read_to_string(dir.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"));
        let mut fills = std::collections::BTreeSet::new();
        for tag in svg.split('<').skip(1).map(|t| t.split('>').next().unwrap()) {
            let attrs = attributes(tag);
            assert!(attrs.iter().all(|(k, _)| !k.starts_with("stroke")), "{path} has an outline: {tag}");
            fills.extend(attrs.iter().filter(|(k, _)| *k == "fill").map(|(_, v)| v.to_string()));
        }
        assert_eq!(fills.len(), 1, "{path} has the fills {fills:?}");
    }
}

#[test]
fn an_icon_without_its_own_fill_breaks_the_rules() {
    let svg = format!("{ROOT}\n  <path d=\"M1 1L2 2Z\" stroke=\"#34465b\" stroke-width=\"2\"/>\n</svg>\n");
    assert_eq!(icon_problems(&svg).len(), 1);
    let svg = format!("{ROOT}\n  <path d=\"M1 1l2 2z\" fill=\"red\"/>\n</svg>\n");
    assert_eq!(icon_problems(&svg).len(), 2);
    // a circle must lie inside the 64 x 64 box, centre ± radius
    let svg = format!("{ROOT}\n  <circle cx=\"60\" cy=\"32\" r=\"6\" fill=\"none\"/>\n</svg>\n");
    assert_eq!(icon_problems(&svg).len(), 1);
    let svg = format!("{ROOT}\n  <circle cx=\"32\" cy=\"32\" r=\"6\" fill=\"none\"/>\n</svg>\n");
    assert!(icon_problems(&svg).is_empty());
}

/// A JSON value whose objects keep their keys in the order the text writes them (a
/// `serde_json::Map` sorts them), read with a `serde_json::Deserializer` to learn the order the
/// dialogs declare their fields in.
enum Ordered {
    Object(Vec<(String, Ordered)>),
    Array(Vec<Ordered>),
    Text(String),
    Other,
}

impl Ordered {
    fn get(&self, key: &str) -> Option<&Ordered> {
        match self {
            Ordered::Object(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
}

impl<'de> serde::Deserialize<'de> for Ordered {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visit;
        impl<'de> serde::de::Visitor<'de> for Visit {
            type Value = Ordered;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("JSON")
            }
            fn visit_bool<E>(self, _: bool) -> Result<Ordered, E> {
                Ok(Ordered::Other)
            }
            fn visit_i64<E>(self, _: i64) -> Result<Ordered, E> {
                Ok(Ordered::Other)
            }
            fn visit_u64<E>(self, _: u64) -> Result<Ordered, E> {
                Ok(Ordered::Other)
            }
            fn visit_f64<E>(self, _: f64) -> Result<Ordered, E> {
                Ok(Ordered::Other)
            }
            fn visit_unit<E>(self) -> Result<Ordered, E> {
                Ok(Ordered::Other)
            }
            fn visit_str<E>(self, s: &str) -> Result<Ordered, E> {
                Ok(Ordered::Text(s.into()))
            }
            fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<Ordered, A::Error> {
                let mut items = Vec::new();
                while let Some(item) = seq.next_element()? {
                    items.push(item);
                }
                Ok(Ordered::Array(items))
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<Ordered, A::Error> {
                let mut entries = Vec::new();
                while let Some(entry) = map.next_entry()? {
                    entries.push(entry);
                }
                Ok(Ordered::Object(entries))
            }
        }
        deserializer.deserialize_any(Visit)
    }
}

/// The fields of entry `name`'s dialog in the order the manifest declares them.
fn declared_order(name: &str) -> Vec<String> {
    let mut reader = serde_json::Deserializer::from_str(include_str!("../../../gears/plugin.json"));
    let root: Ordered = serde::Deserialize::deserialize(&mut reader).unwrap();
    let Some(Ordered::Array(entries)) = root.get("runtime").and_then(|r| r.get("entries")) else { panic!("no entries") };
    let entry = entries.iter().find(|e| matches!(e.get("name"), Some(Ordered::Text(n)) if n == name)).unwrap();
    let Some(Ordered::Object(props)) = entry.get("input_schema").and_then(|s| s.get("properties")) else { panic!("{name}: no properties") };
    props.iter().map(|(k, _)| k.clone()).collect()
}

/// The dialogs whose every field explains itself.
const DIALOGS: [&str; 3] = ["create", "mate", "edit"];

fn schema(manifest: &Value, name: &str) -> Value {
    manifest["runtime"]["entries"].as_array().unwrap().iter().find(|e| e["name"] == name).unwrap()["input_schema"].clone()
}

fn props(manifest: &Value, name: &str) -> serde_json::Map<String, Value> {
    schema(manifest, name)["properties"].as_object().unwrap().clone()
}

/// The topic title an option's description names: it is exactly `Manual: <title>`.
fn option_topic(description: &str) -> &str {
    description.strip_prefix("Manual: ").unwrap_or_else(|| panic!("option description {description:?}"))
}

fn topic_titles() -> std::collections::BTreeSet<&'static str> {
    crate::manual::topics::TOPICS.iter().map(|t| t.title).collect()
}

/// Every field of Create, Mate and Edit says in one plain sentence what it is, then names its
/// page of the manual: `<sentence>. Manual: <topic title>`, at most 160 characters, British
/// spelling. Every option description in them is `Manual: <topic title>`, and the options of
/// create's Type and mate's Relation all have one.
#[test]
fn every_field_names_its_topic() {
    let manifest = manifest();
    let titles = topic_titles();
    for name in DIALOGS {
        for (key, field) in props(&manifest, name) {
            let description = field["description"].as_str().unwrap_or_else(|| panic!("{name} {key}: no description"));
            let (sentence, title) =
                description.split_once(" Manual: ").unwrap_or_else(|| panic!("{name} {key}: {description:?} names no page"));
            assert!(titles.contains(title), "{name} {key}: {title:?} is not a topic");
            let body = sentence.strip_suffix('.').unwrap_or_else(|| panic!("{name} {key}: {sentence:?} does not end with a full stop"));
            assert!(!body.is_empty() && !body.contains(". "), "{name} {key}: {sentence:?} is not one sentence");
            assert!(description.chars().count() <= 160, "{name} {key}: {} characters", description.chars().count());
            let lower = description.to_lowercase();
            for american in ["center", "color", "counter-clockwise", "counterclockwise"] {
                assert!(!lower.contains(american), "{name} {key}: {description:?} says {american}");
            }
            for option in field["oneOf"].as_array().into_iter().flatten() {
                if let Some(d) = option["description"].as_str() {
                    assert!(titles.contains(option_topic(d)), "{name} {key} {}: {d:?}", option["const"]);
                }
            }
        }
    }
    for (name, key) in [("create", "type"), ("mate", "relation")] {
        for option in props(&manifest, name)[key]["oneOf"].as_array().unwrap() {
            assert!(option["description"].is_string(), "{name} {key} {} has no description", option["const"]);
        }
    }
}

/// Every number a field's description quotes is that field's own default or a number of the
/// range it shows (`crate::ranges::described`, from the limits), so a description cannot drift
/// from the rule.
#[test]
fn quoted_numbers_are_the_fields_own() {
    let manifest = manifest();
    let numbers = |text: &str| -> Vec<f64> {
        text.split(|c: char| !(c.is_ascii_digit() || c == '.')).filter_map(|w| w.trim_matches('.').parse().ok()).collect()
    };
    for name in DIALOGS {
        for (key, field) in props(&manifest, name) {
            let description = field["description"].as_str().unwrap_or_default();
            let mut own: Vec<f64> = field["default"].as_f64().into_iter().collect();
            own.extend(crate::ranges::described(name, &key).map(|r| numbers(&r)).unwrap_or_default());
            for word in description.split(|c: char| !(c.is_ascii_digit() || c == '.')) {
                let word = word.trim_matches('.');
                if word.is_empty() {
                    continue;
                }
                let n: f64 = word.parse().unwrap_or_else(|_| panic!("{name} {key}: {word:?}"));
                assert!(own.contains(&n), "{name} {key}: {n} is not its default or a limit ({own:?})");
            }
        }
    }
}

/// Every field and option of Create, Mate and Edit with the manual page its description names
/// (`key=const` for an option): pinned, so that pointing a field at another page is a deliberate
/// change here too. A field points at a page that explains it.
const FIELD_TOPICS: &[(&str, &str, &str)] = &[
    ("create", "type", "Start here"),
    ("create", "type=spur", "Spur gear"),
    ("create", "type=helical", "Helical gear"),
    ("create", "type=herringbone", "Herringbone gear"),
    ("create", "type=double_helical", "Double helical gear"),
    ("create", "type=ring", "Ring gear"),
    ("create", "type=rack", "Rack"),
    ("create", "type=worm", "Worm"),
    ("create", "type=worm_wheel", "Worm drive"),
    ("create", "wheel_kind", "Worm drive"),
    ("create", "starts", "Worm"),
    ("create", "worm_diameter", "Worm"),
    ("create", "thread_share", "Worm"),
    ("create", "worm_length", "Worm"),
    ("create", "form", "Ring gear"),
    ("create", "module", "Module"),
    ("create", "teeth", "Teeth"),
    ("create", "pressure_angle", "Pressure angle"),
    ("create", "profile_shift_mode", "Profile shift"),
    ("create", "profile_shift", "Profile shift"),
    ("create", "addendum", "Addendum and dedendum"),
    ("create", "dedendum", "Addendum and dedendum"),
    ("create", "face_width", "Face width"),
    ("create", "helix_angle", "Helix angle and hand"),
    ("create", "hand", "Helix angle and hand"),
    ("create", "groove_width", "Groove width"),
    ("create", "ring_rim", "Ring rim"),
    ("create", "rack_height", "Rack height and length"),
    ("create", "bore_type", "Bore"),
    ("create", "bore_diameter", "Bore"),
    ("create", "d_flat_depth", "Bore"),
    ("create", "keyway", "Keyway"),
    ("create", "keyway_width", "Keyway"),
    ("create", "keyway_depth", "Keyway"),
    ("create", "hub", "Hub, set screw and nut trap"),
    ("create", "hub_diameter", "Hub, set screw and nut trap"),
    ("create", "hub_height", "Hub, set screw and nut trap"),
    ("create", "set_screw", "Hub, set screw and nut trap"),
    ("create", "nut_trap", "Hub, set screw and nut trap"),
    ("create", "body_style", "Body: solid, spokes, holes"),
    ("create", "body_count", "Body: solid, spokes, holes"),
    ("create", "rim_thickness", "Body: solid, spokes, holes"),
    ("create", "web_thickness", "Body: solid, spokes, holes"),
    ("create", "backlash", "Backlash"),
    ("create", "bore_oversize", "Bore"),
    ("create", "tooth_chamfer", "Tooth chamfer"),
    ("create", "root_fillet", "Root fillet"),
    ("create", "pos_x", "Position and axis"),
    ("create", "pos_y", "Position and axis"),
    ("create", "pos_z", "Position and axis"),
    ("create", "axis", "Position and axis"),
    ("edit", "gear", "Editing linked gears"),
    ("mate", "gear", "Meshing side by side"),
    ("mate", "relation", "Meshing side by side"),
    ("mate", "relation=meshes", "Meshing side by side"),
    ("mate", "relation=crossed", "Crossed helical gears"),
    ("mate", "relation=same_shaft", "Same shaft"),
    ("mate", "relation=worm_drive", "Worm drive"),
    ("mate", "wheel_kind", "Worm drive"),
    ("mate", "starts", "Worm"),
    ("mate", "worm_length", "Worm"),
    ("mate", "type", "Start here"),
    ("mate", "type=spur", "Spur gear"),
    ("mate", "type=helical", "Helical gear"),
    ("mate", "type=herringbone", "Herringbone gear"),
    ("mate", "type=double_helical", "Double helical gear"),
    // a ring partner is a ring round the picked pinion, which that page shows
    ("mate", "type=ring", "Pinion in a ring gear"),
    ("mate", "type=rack", "Rack"),
    ("mate", "size_by", "Meshing side by side"),
    ("mate", "module", "Module"),
    ("mate", "teeth", "Teeth"),
    ("mate", "ratio", "Meshing side by side"),
    ("mate", "pressure_angle", "Pressure angle"),
    ("mate", "profile_shift_mode", "Profile shift"),
    ("mate", "profile_shift", "Profile shift"),
    ("mate", "addendum", "Addendum and dedendum"),
    ("mate", "dedendum", "Addendum and dedendum"),
    ("mate", "backlash", "Backlash"),
    ("mate", "own_face_width", "Face width"),
    ("mate", "face_width", "Face width"),
    ("mate", "helix_angle", "Helix angle and hand"),
    ("mate", "hand", "Helix angle and hand"),
    ("mate", "groove_width", "Groove width"),
    ("mate", "ring_rim", "Ring rim"),
    ("mate", "rack_height", "Rack height and length"),
    ("mate", "angle", "Meshing side by side"),
    ("mate", "side", "Same shaft"),
    ("mate", "gap", "Same shaft"),
    ("mate", "rack_offset", "Pinion on a rack"),
    ("mate", "bore_type", "Bore"),
    ("mate", "bore_diameter", "Bore"),
    ("mate", "d_flat_depth", "Bore"),
    ("mate", "keyway", "Keyway"),
    ("mate", "keyway_width", "Keyway"),
    ("mate", "keyway_depth", "Keyway"),
    ("mate", "hub", "Hub, set screw and nut trap"),
    ("mate", "hub_diameter", "Hub, set screw and nut trap"),
    ("mate", "hub_height", "Hub, set screw and nut trap"),
    ("mate", "set_screw", "Hub, set screw and nut trap"),
    ("mate", "nut_trap", "Hub, set screw and nut trap"),
    ("mate", "body_style", "Body: solid, spokes, holes"),
    ("mate", "body_count", "Body: solid, spokes, holes"),
    ("mate", "rim_thickness", "Body: solid, spokes, holes"),
    ("mate", "web_thickness", "Body: solid, spokes, holes"),
    ("mate", "bore_oversize", "Bore"),
    ("mate", "tooth_chamfer", "Tooth chamfer"),
    ("mate", "root_fillet", "Root fillet"),
];

#[test]
fn each_field_names_its_pinned_topic() {
    let manifest = manifest();
    let mut named = Vec::new();
    for name in DIALOGS {
        for (key, field) in props(&manifest, name) {
            if let Some((_, title)) = field["description"].as_str().and_then(|d| d.split_once(" Manual: ")) {
                named.push((name.to_string(), key.clone(), title.to_string()));
            }
            for option in field["oneOf"].as_array().into_iter().flatten() {
                if let Some(d) = option["description"].as_str() {
                    let constant = option["const"].as_str().unwrap_or_default();
                    named.push((name.to_string(), format!("{key}={constant}"), option_topic(d).to_string()));
                }
            }
        }
    }
    let mut pinned: Vec<(String, String, String)> =
        FIELD_TOPICS.iter().map(|(n, k, t)| (n.to_string(), k.to_string(), t.to_string())).collect();
    named.sort();
    pinned.sort();
    assert_eq!(named, pinned);
}

/// Pages no field points to yet (none: every page is named by a field or an option, which the
/// test below demands of a released version).
const AWAITING_FIELDS: &[&str] = &[];

/// The manual has no page that no field or option of Create, Mate or Edit points to.
#[test]
fn every_topic_is_named_by_a_field_or_an_option() {
    let manifest = manifest();
    let mut named = std::collections::BTreeSet::new();
    for name in DIALOGS {
        for (_, field) in props(&manifest, name) {
            if let Some((_, title)) = field["description"].as_str().and_then(|d| d.split_once(" Manual: ")) {
                named.insert(title.to_string());
            }
            for option in field["oneOf"].as_array().into_iter().flatten() {
                if let Some(d) = option["description"].as_str() {
                    named.insert(option_topic(d).to_string());
                }
            }
        }
    }
    // the allowance must not ship: 0.4.0 is released with every page named by its fields
    assert!(AWAITING_FIELDS.is_empty() || env!("CARGO_PKG_VERSION") != "0.4.0", "{AWAITING_FIELDS:?}");
    let all: std::collections::BTreeSet<String> =
        topic_titles().into_iter().filter(|t| !AWAITING_FIELDS.contains(t)).map(String::from).collect();
    assert_eq!(named, all);
}

/// The headings of Create and Mate in declared order (Mate's doubled ones sit on two fields of
/// which the dialog shows one: `size_by` / `module`, `angle` / `side`).
#[test]
fn headings_are_the_designed_ones() {
    let manifest = manifest();
    let headings = |name: &str| -> Vec<String> {
        let props = props(&manifest, name);
        declared_order(name).iter().filter_map(|k| props[k]["x-solidcraft-section"].as_str().map(String::from)).collect()
    };
    // a worm's Length is the twin of Face width under Size
    assert_eq!(headings("create"), ["Type", "Teeth", "Size", "Size", "Centre", "Fit for printing", "Placement"]);
    assert_eq!(headings("mate"), ["Partner", "Size", "Size", "Placement", "Placement", "Centre", "Fit"]);
    for name in ["create", "mate"] {
        let schema = schema(&manifest, name);
        assert_eq!(schema["x-solidcraft-field-order"], "declared", "{name}");
        assert_eq!(schema["x-solidcraft-sections"], "collapsible", "{name}");
        let mut declared = declared_order(name);
        declared.sort();
        assert_eq!(declared, props(&manifest, name).keys().cloned().collect::<Vec<_>>(), "{name}");
    }
}

/// What the dialog draws for `given` (every field not in it at its default): the shown fields
/// in declared order, each with the heading drawn on it.
fn drawn(manifest: &Value, name: &str, given: &Value) -> Vec<(String, Option<String>)> {
    let props = props(manifest, name);
    let mut values: serde_json::Map<String, Value> =
        props.iter().filter_map(|(k, p)| Some((k.clone(), p.get("default")?.clone()))).collect();
    values.extend(given.as_object().unwrap().clone());
    let conditional = crate::params::tests::shown(&props, &values);
    declared_order(name)
        .into_iter()
        .filter(|k| props[k].get("x-solidcraft-visible-when").is_none() || conditional.contains(k))
        .map(|k| {
            let heading = props[&k]["x-solidcraft-section"].as_str().map(String::from);
            (k, heading)
        })
        .collect()
}

/// For every type of Create and every relation and partner type of Mate, with the optional
/// fields off and on: the first field shown carries a heading, no heading is shown twice, and
/// every shown field sits under the heading of its own section (the last heading declared
/// before it, which may be the shown twin of a hidden one).
#[test]
fn every_shown_field_sits_under_a_heading() {
    let manifest = manifest();
    let check = |name: &str, given: Value| {
        let props = props(&manifest, name);
        let order = declared_order(name);
        let section = |key: &str| {
            let at = order.iter().position(|k| k == key).unwrap();
            order[..=at].iter().rev().find_map(|k| props[k]["x-solidcraft-section"].as_str()).map(String::from)
        };
        let drawn = drawn(&manifest, name, &given);
        assert!(drawn.first().is_some_and(|(_, h)| h.is_some()), "{name} {given}: {drawn:?}");
        let mut seen: Vec<String> = Vec::new();
        for (key, heading) in &drawn {
            if let Some(h) = heading {
                assert!(!seen.contains(h), "{name} {given}: {h} shown twice: {drawn:?}");
                seen.push(h.clone());
            }
            assert_eq!(seen.last(), section(key).as_ref(), "{name} {given}: {key} sits under the wrong heading: {drawn:?}");
        }
    };
    let on = |extra: Value, given: Value| {
        let mut all = given;
        all.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        all
    };
    let create_on = json!({"profile_shift_mode": "manual", "keyway": true, "hub": true, "set_screw": "M3", "nut_trap": true, "body_style": "spokes"});
    for t in ["spur", "helical", "herringbone", "double_helical", "ring", "rack", "worm", "worm_wheel"] {
        let forms: &[&str] = match t {
            "ring" => &["straight", "helical", "herringbone"],
            "rack" => &["straight", "helical"],
            _ => &["straight"],
        };
        for form in forms {
            let given = json!({"type": t, "form": form});
            check("create", given.clone());
            check("create", on(create_on.clone(), given.clone()));
            check("create", on(json!({"bore_type": "d"}), given));
        }
    }
    check("create", json!({"type": "worm_wheel", "wheel_kind": "plain"}));
    let mate_on = json!({"own_face_width": true, "profile_shift_mode": "manual", "bore_type": "round", "keyway": true, "hub": true,
                         "set_screw": "M3", "nut_trap": true, "body_style": "holes"});
    for relation in ["meshes", "crossed", "same_shaft", "worm_drive"] {
        for t in ["same", "spur", "helical", "herringbone", "double_helical", "ring", "rack"] {
            for size_by in ["teeth", "ratio"] {
                let given = json!({"relation": relation, "type": t, "size_by": size_by});
                check("mate", given.clone());
                check("mate", on(mate_on.clone(), given.clone()));
                check("mate", on(json!({"bore_type": "none"}), given));
            }
        }
    }
}

/// The choices the dialogs make unavailable by `x-solidcraft-when` are exactly those Mate's own
/// field rules refuse (`mate_params::field_rules`): for every relation, partner type and way of
/// sizing the dialog shows, the type and the sizing are both offered exactly when the rules take
/// them. A script that asks for one gets SolidCraft's `invalid_input`, and the rules stay behind it.
#[test]
fn mate_offers_what_its_field_rules_take() {
    use crate::mate_params::{field_rules, Relation};
    use gear_math::spec::GearType;
    let manifest = manifest();
    let props = props(&manifest, "mate");
    let relations = [("meshes", Relation::Meshes), ("crossed", Relation::Crossed), ("same_shaft", Relation::SameShaft), ("worm_drive", Relation::WormDrive)];
    let types = [
        ("same", None),
        ("spur", Some(GearType::Spur)),
        ("helical", Some(GearType::Helical)),
        ("herringbone", Some(GearType::Herringbone)),
        ("double_helical", Some(GearType::DoubleHelical)),
        ("ring", Some(GearType::Ring)),
        ("rack", Some(GearType::Rack)),
    ];
    let mut refused = 0;
    for (relation, r) in relations {
        for (t, gear_type) in &types {
            for size_by in ["teeth", "ratio"] {
                let given = json!({"relation": relation, "type": t, "size_by": size_by});
                let held = crate::params::tests::held(&props, given.as_object().unwrap());
                // a hidden field's value is not sent: the type in a worm drive, the size on a shaft
                let shown_type = held.get("type").map(|v| v.as_str().unwrap());
                let shown_size = held.get("size_by").map(|v| v.as_str().unwrap());
                let offered = shown_type.is_none_or(|t| crate::params::tests::available(&props, &held, "type").iter().any(|o| o == t))
                    && shown_size.is_none_or(|s| crate::params::tests::available(&props, &held, "size_by").iter().any(|o| o == s));
                let partner = if shown_type.is_some() { gear_type.as_ref() } else { None };
                let takes = field_rules(r, partner, shown_size == Some("ratio")).is_ok();
                assert_eq!(offered, takes, "{given}");
                refused += usize::from(!takes);
            }
        }
    }
    // meshes: a rack by ratio; crossed: five types by either size; same shaft: a ring or rack (either size given)
    assert_eq!(refused, 15);
}

/// Create's strong wheel (an edited worm wheel's) is offered by its starts exactly as gear-math
/// makes it (`strong_wheel_for`, at the least backlash it takes), and where it is not, Plain is the
/// conditional default, so a script that leaves Wheel out gets an available choice.
#[test]
fn create_offers_the_strong_wheel_by_its_starts() {
    use gear_math::limits::{STRONG_WHEEL_BACKLASH_MIN, WORM_STARTS_MAX, WORM_STARTS_MIN};
    let manifest = manifest();
    let props = props(&manifest, "create");
    for starts in WORM_STARTS_MIN..=WORM_STARTS_MAX {
        let given = json!({"type": "worm_wheel", "starts": starts});
        let held = crate::params::tests::held(&props, given.as_object().unwrap());
        let offered = crate::params::tests::available(&props, &held, "wheel_kind");
        let strong = gear_math::spec::strong_wheel_for(starts, STRONG_WHEEL_BACKLASH_MIN).is_ok();
        assert_eq!(offered.contains(&"strong".to_string()), strong, "{starts} starts");
        let conditional = props["wheel_kind"]["x-solidcraft-defaults"]
            .as_array()
            .unwrap()
            .iter()
            .find(|d| crate::params::tests::condition_holds(&d["when"], &held))
            .map(|d| d["value"].clone());
        let default = conditional.unwrap_or_else(|| props["wheel_kind"]["default"].clone());
        assert!(offered.iter().any(|o| default == *o), "{starts} starts: {default} of {offered:?}");
    }
}

/// SolidCraft refuses every script run whose choice field takes a default its own conditions do
/// not offer, even when the script sends nothing for it (seen with solidcraft-cli 0.53.0:
/// commands.md, "Choices and greyed fields"): with every field at its default, each choice field's
/// default is offered.
#[test]
fn every_default_choice_is_offered() {
    let manifest = manifest();
    for name in ["create", "mate", "manual"] {
        let props = props(&manifest, name);
        let held = crate::params::tests::held(&props, &serde_json::Map::new());
        for (key, field) in &props {
            if field.get("oneOf").is_none() || !held.contains_key(key) {
                continue;
            }
            let offered = crate::params::tests::available(&props, &held, key);
            assert!(offered.iter().any(|o| field["default"] == *o), "{name} {key}: {} of {offered:?}", field["default"]);
        }
    }
}

/// SolidCraft 0.53.0's `plugin check` refuses a `plugin.json` over 64 KiB ("manifest size exceeds
/// 64 KiB"; commands.md, "Icons and the package"): the manifest stays under 60 KiB, as written and
/// compact (the copies the checks write).
#[test]
fn the_manifest_stays_under_the_size_limit() {
    let written = include_str!("../../../gears/plugin.json").len();
    let compact = manifest().to_string().len();
    for (what, bytes) in [("as written", written), ("compact", compact)] {
        assert!(bytes < 60 * 1024, "the manifest is {bytes} bytes {what}: SolidCraft 0.53.0 refuses a plugin.json over 64 KiB");
    }
}

/// The title each refusal names a field by (gear-math `ranges::title`) is the title the dialogs
/// show for it, in Create (which Edit opens), Mate, Edit and the manual alike.
#[test]
fn refusals_name_fields_by_the_titles_the_dialogs_show() {
    let manifest = manifest();
    for entry in manifest["runtime"]["entries"].as_array().unwrap() {
        for (key, field) in entry["input_schema"]["properties"].as_object().into_iter().flatten() {
            let title = field["title"].as_str().unwrap_or_else(|| panic!("{} {key}: no title", entry["name"]));
            assert_eq!(gear_math::ranges::title(key), title, "{} {key}", entry["name"]);
        }
    }
}
