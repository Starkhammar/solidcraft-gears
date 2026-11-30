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
    Topic { id: "module", title: "Module", group: Group::Teeth, page: teeth::module },
    Topic { id: "teeth", title: "Teeth", group: Group::Teeth, page: teeth::teeth },
    Topic { id: "pressure_angle", title: "Pressure angle", group: Group::Teeth, page: teeth::pressure_angle },
    Topic { id: "addendum_dedendum", title: "Addendum and dedendum", group: Group::Teeth, page: teeth::addendum_dedendum },
    Topic { id: "profile_shift", title: "Profile shift", group: Group::Teeth, page: teeth::profile_shift },
    Topic { id: "backlash", title: "Backlash", group: Group::Teeth, page: teeth::backlash },
    Topic { id: "root_fillet", title: "Root fillet", group: Group::Teeth, page: teeth::root_fillet },
    Topic { id: "tooth_chamfer", title: "Tooth chamfer", group: Group::Teeth, page: teeth::tooth_chamfer },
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
    use super::super::draw::dialog_default;
    use gear_math::dims::{cyl_dims, stated_least_ring_backlash, undercut_free_shift};
    use gear_math::limits::{ADDENDUM_MAX, BACKLASH_MAX, CHAMFER_PER_MODULE, DEDENDUM_MAX, DEDENDUM_OVER_ADDENDUM};
    use gear_math::limits::{MODULE_MAX, MODULE_MIN, PRESSURE_ANGLE_MAX, PRESSURE_ANGLE_MIN, SHIFT_MAX, SHIFT_MIN};
    use gear_math::limits::{SMALL_MODULE, TEETH_MAX, TEETH_MIN};
    use gear_math::spec::{GearSpec, ShiftMode};
    use gear_math::warnings::warnings;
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
    fn topic_titles_match_their_fields() {
        let create = &entry("create")["input_schema"]["properties"];
        for (id, field) in [
            ("module", "module"),
            ("teeth", "teeth"),
            ("pressure_angle", "pressure_angle"),
            ("profile_shift", "profile_shift_mode"),
            ("backlash", "backlash"),
            ("root_fillet", "root_fillet"),
            ("tooth_chamfer", "tooth_chamfer"),
        ] {
            assert_eq!(find(id).unwrap().title, create[field]["title"], "{id}");
        }
    }

    #[test]
    fn quoted_limits_appear_on_their_pages() {
        let quoted: Vec<(&str, String)> = vec![
            ("pressure_angle", format!("{}° to {}°", num(PRESSURE_ANGLE_MIN), num(PRESSURE_ANGLE_MAX))),
            ("module", format!("{} to {} mm", num(MODULE_MIN), num(MODULE_MAX))),
            ("module", num(SMALL_MODULE)),
            ("teeth", format!("{} to {}", TEETH_MIN, TEETH_MAX)),
            ("teeth", least_undercut_free_teeth().to_string()),
            ("addendum_dedendum", num(ADDENDUM_MAX)),
            ("addendum_dedendum", format!("addendum + {}", num(DEDENDUM_OVER_ADDENDUM))),
            ("addendum_dedendum", num(DEDENDUM_MAX)),
            ("profile_shift", format!("{} to {}", num(SHIFT_MIN), num(SHIFT_MAX))),
            ("profile_shift", least_undercut_free_teeth().to_string()),
            ("backlash", format!("{:.3} mm", stated_least_ring_backlash(2.0))),
            ("backlash", format!("0 to {} mm", num(BACKLASH_MAX))),
            ("tooth_chamfer", format!("{} module", num(CHAMFER_PER_MODULE))),
        ];
        for (id, words) in quoted {
            let text = (find(id).unwrap().page)().explanation.join(" ");
            assert!(text.contains(&words), "{id}: {text:?} does not say {words:?}");
        }
    }

    use super::teeth::{drawn_gears, least_undercut_free_teeth};

    #[test]
    fn least_undercut_free_teeth_follows_the_auto_rule() {
        // The brief said 17; the rule (x = 1 - z sin²20° / 2) still shifts z17 by 0.0057.
        assert_eq!(least_undercut_free_teeth(), 18);
        assert!(undercut_free_shift(1.0, 17, 20f64.to_radians(), 0.0) > 0.0);
        let auto = |teeth| cyl_dims(&GearSpec { teeth, ..dialog_default() }).x;
        assert!(auto(17) > 0.0 && auto(18) == 0.0);
    }

    /// Every gear a page draws is one the plugin builds without a warning, except two that are
    /// undercut on purpose: Profile shift's unshifted row shows what undercut is, and Pressure
    /// angle's 14.5° row keeps the teeth of the other rows (z18, no shift) so that only the angle
    /// differs (an open question for the page's owner, Task 1).
    #[test]
    fn drawn_gears_are_accepted_without_warnings() {
        for (id, spec) in drawn_gears() {
            assert_eq!(spec.validate(), Ok(()), "{id}: {spec:?}");
            let codes: Vec<&str> = warnings(&spec, &cyl_dims(&spec)).iter().map(|w| w.code).collect();
            let shown = (id == "profile_shift" && spec.shift == ShiftMode::None)
                || (id == "pressure_angle" && spec.pressure_angle_deg == 14.5);
            let expected: Vec<&str> = if shown { vec!["undercut"] } else { vec![] };
            assert_eq!(codes, expected, "{id}: {spec:?}");
        }
    }

    fn page_of(id: &str) -> Page {
        (find(id).unwrap().page)()
    }

    fn lines(page: &Page) -> Vec<&Vec<super::super::page::P>> {
        page.picture
            .iter()
            .filter_map(|i| match i {
                Item::Line { points, construction: false } => Some(points),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn teeth_pages_compare_what_they_say() {
        // Module: three whole gears z12, module 2, 3, 4, Auto shift, drawn 1.5 times their size
        let module = page_of("module");
        let mut gears: Vec<&Vec<super::super::page::P>> =
            lines(&module).into_iter().filter(|p| p.len() > 50 && p.first() == p.last()).collect();
        assert_eq!(gears.len(), 3);
        gears.sort_by(|a, b| a[0][0].total_cmp(&b[0][0]));
        for (points, m) in gears.iter().zip([2.0, 3.0, 4.0]) {
            let tip = 1.5 * cyl_dims(&GearSpec { teeth: 12, module: m, ..dialog_default() }).tip_r;
            // z12 is symmetric about both axes through its centre
            let (lo, hi) = points.iter().fold(([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]), |(lo, hi), p| {
                ([lo[0].min(p[0]), lo[1].min(p[1])], [hi[0].max(p[0]), hi[1].max(p[1])])
            });
            let c = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
            let far = points.iter().map(|p| (p[0] - c[0]).hypot(p[1] - c[1])).fold(0.0, f64::max);
            assert!((far - tip).abs() < 1e-6, "module {m}: {far} != {tip}");
        }
        // Backlash: three pairs of tooth rows
        let rows = lines(&page_of("backlash")).into_iter().filter(|p| p.len() > 20 && p.first() != p.last()).count();
        assert_eq!(rows, 6);
    }
}
