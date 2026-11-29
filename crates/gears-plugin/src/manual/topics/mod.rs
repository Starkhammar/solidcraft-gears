//! The manual's topics: the one list the dialog's Topic choice is made from (a test compares it
//! with the manifest), in dropdown order.

mod start;
mod teeth;

use super::page::Page;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Start,
    GearTypes,
    Teeth,
    SizeAndShape,
    Centre,
    WorkingTogether,
}

impl Group {
    pub fn title(self) -> &'static str {
        match self {
            Group::Start => "Start",
            Group::GearTypes => "Gear types",
            Group::Teeth => "Teeth",
            Group::SizeAndShape => "Size and shape",
            Group::Centre => "Centre",
            Group::WorkingTogether => "Working together",
        }
    }
}

pub struct Topic {
    pub id: &'static str,
    pub title: &'static str,
    pub group: Group,
    pub page: fn() -> Page,
}

/// Every topic, in the dropdown's order: by group, then as the design lists them.
pub const TOPICS: &[Topic] = &[
    Topic { id: "start_here", title: "Start here", group: Group::Start, page: start::start_here },
    Topic { id: "pressure_angle", title: "Pressure angle", group: Group::Teeth, page: teeth::pressure_angle },
];

pub fn find(id: &str) -> Option<&'static Topic> {
    TOPICS.iter().find(|t| t.id == id)
}

#[cfg(test)]
mod tests {
    use super::super::page::{item_extent, layout, Item, Rect, DRAWABLE_SYMBOLS, PAGE, PICTURE};
    use super::super::page::{num, MAX_EXPLANATION_LINES, MAX_LINE_CHARS, TEXT_CHAR_BUDGET};
    use super::super::DEFAULT_TOPIC;
    use super::*;
    use gear_math::limits::{PRESSURE_ANGLE_MAX, PRESSURE_ANGLE_MIN};
    use serde_json::{json, Value};

    fn manifest() -> Value {
        serde_json::from_str(include_str!("../../../../../gears/plugin.json")).unwrap()
    }

    fn entry(name: &str) -> Value {
        manifest()["runtime"]["entries"].as_array().unwrap().iter().find(|e| e["name"] == name).unwrap().clone()
    }

    fn laid_out(topic: &Topic) -> (Page, Vec<Item>) {
        let page = (topic.page)();
        let titles: Vec<&str> = page.see_also.iter().map(|id| find(id).unwrap().title).collect();
        let items = layout(topic.title, &page, &titles);
        (page, items)
    }

    #[test]
    fn every_page_lies_in_the_same_frame() {
        for topic in TOPICS {
            let (page, items) = laid_out(topic);
            let all = items.iter().skip(1).fold(item_extent(&items[0]), |r, i| r.union(&item_extent(i)));
            for i in 0..2 {
                assert!((all.min[i] - PAGE.min[i]).abs() < 1e-9 && (all.max[i] - PAGE.max[i]).abs() < 1e-9, "{}: {all:?}", topic.id);
            }
            for item in &page.picture {
                assert!(PICTURE.contains(&item_extent(item)), "{}: {item:?} lies outside the picture", topic.id);
            }
            // title, explanation and see also: after the frame and the picture
            let texts: Vec<Rect> = items[1 + page.picture.len()..].iter().map(item_extent).collect();
            assert_eq!(texts.len(), if page.see_also.is_empty() { 2 } else { 3 });
            for (k, a) in texts.iter().enumerate() {
                assert!(!a.overlaps(&PICTURE), "{}: text {k} overlaps the picture: {a:?}", topic.id);
                assert!(texts[k + 1..].iter().all(|b| !a.overlaps(b)), "{}: text {k} overlaps another", topic.id);
            }
        }
    }

    #[test]
    fn page_text_is_drawable_and_within_budget() {
        for topic in TOPICS {
            let (page, items) = laid_out(topic);
            assert!((1..=MAX_EXPLANATION_LINES).contains(&page.explanation.len()), "{}", topic.id);
            for line in &page.explanation {
                assert!(line.chars().count() <= MAX_LINE_CHARS, "{}: {} characters: {line}", topic.id, line.chars().count());
                assert!(!line.contains('\n'));
            }
            let mut total = 0;
            for item in &items {
                if let Item::Text { text, .. } = item {
                    total += text.chars().filter(|c| *c != '\n').count();
                    for c in text.chars() {
                        assert!(c == '\n' || c == ' ' || c.is_ascii_graphic() || DRAWABLE_SYMBOLS.contains(c), "{}: {c:?}", topic.id);
                    }
                }
            }
            assert!(total <= TEXT_CHAR_BUDGET, "{}: {total} characters", topic.id);
            for id in &page.see_also {
                assert!(find(id).is_some() && *id != topic.id, "{}: see also {id}", topic.id);
            }
        }
    }

    #[test]
    fn manifest_topics_match_the_registry() {
        let topic = &entry("manual")["input_schema"]["properties"]["topic"];
        let expected: Vec<Value> =
            TOPICS.iter().map(|t| json!({"const": t.id, "title": t.title, "description": t.group.title()})).collect();
        assert_eq!(topic["oneOf"], Value::Array(expected));
        assert_eq!(topic["default"], DEFAULT_TOPIC);
        for (i, t) in TOPICS.iter().enumerate() {
            assert!(TOPICS[i + 1..].iter().all(|u| u.id != t.id), "{} twice", t.id);
        }
        assert!(TOPICS.windows(2).all(|w| w[0].group as u8 <= w[1].group as u8), "TOPICS is not in group order");
    }

    #[test]
    // later topics add their pairs
    #[allow(clippy::single_element_loop)]
    fn topic_titles_match_their_fields() {
        let create = &entry("create")["input_schema"]["properties"];
        for (id, field) in [("pressure_angle", "pressure_angle")] {
            assert_eq!(find(id).unwrap().title, create[field]["title"], "{id}");
        }
    }

    #[test]
    fn quoted_limits_appear_on_their_pages() {
        let quoted: Vec<(&str, String)> =
            vec![("pressure_angle", format!("{}° to {}°", num(PRESSURE_ANGLE_MIN), num(PRESSURE_ANGLE_MAX)))];
        for (id, words) in quoted {
            let text = (find(id).unwrap().page)().explanation.join(" ");
            assert!(text.contains(&words), "{id}: {text:?} does not say {words:?}");
        }
    }
}
