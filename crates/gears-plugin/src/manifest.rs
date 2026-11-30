//! Checks of the manifest `gears/plugin.json` and the files it names.

use serde_json::Value;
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

#[test]
fn an_icon_without_its_own_fill_breaks_the_rules() {
    let svg = format!("{ROOT}\n  <path d=\"M1 1L2 2Z\" stroke=\"#34465b\" stroke-width=\"2\"/>\n</svg>\n");
    assert_eq!(icon_problems(&svg).len(), 1);
    let svg = format!("{ROOT}\n  <path d=\"M1 1l2 2z\" fill=\"red\"/>\n</svg>\n");
    assert_eq!(icon_problems(&svg).len(), 2);
}
