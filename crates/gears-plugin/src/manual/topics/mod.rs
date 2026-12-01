//! The manual's topics: the one list the dialog's Topic choice is made from (a test compares it
//! with the manifest), in dropdown order.

mod centre;
mod mate;
mod size;
mod start;
mod teeth;
mod types;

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
    /// The page; an error is a reason it cannot be drawn (a centre page whose builder calls it
    /// cannot read), which the entry gives as its refusal.
    pub page: fn() -> Result<Page, String>,
}

/// Every topic, in the dropdown's order: by group, then as the design lists them.
pub const TOPICS: &[Topic] = &[
    Topic { id: "start_here", title: "Start here", group: Group::Start, page: start::start_here },
    Topic { id: "spur", title: "Spur gear", group: Group::GearTypes, page: types::spur },
    Topic { id: "helical", title: "Helical gear", group: Group::GearTypes, page: types::helical },
    Topic { id: "herringbone", title: "Herringbone gear", group: Group::GearTypes, page: types::herringbone },
    Topic { id: "double_helical", title: "Double helical gear", group: Group::GearTypes, page: types::double_helical },
    Topic { id: "ring", title: "Ring gear", group: Group::GearTypes, page: types::ring_gear },
    Topic { id: "rack", title: "Rack", group: Group::GearTypes, page: types::rack_gear },
    Topic { id: "worm", title: "Worm", group: Group::GearTypes, page: types::worm },
    Topic { id: "module", title: "Module", group: Group::Teeth, page: teeth::module },
    Topic { id: "teeth", title: "Teeth", group: Group::Teeth, page: teeth::teeth },
    Topic { id: "pressure_angle", title: "Pressure angle", group: Group::Teeth, page: teeth::pressure_angle },
    Topic { id: "addendum_dedendum", title: "Addendum and dedendum", group: Group::Teeth, page: teeth::addendum_dedendum },
    Topic { id: "profile_shift", title: "Profile shift", group: Group::Teeth, page: teeth::profile_shift },
    Topic { id: "backlash", title: "Backlash", group: Group::Teeth, page: teeth::backlash },
    Topic { id: "root_fillet", title: "Root fillet", group: Group::Teeth, page: teeth::root_fillet },
    Topic { id: "tooth_chamfer", title: "Tooth chamfer", group: Group::Teeth, page: teeth::tooth_chamfer },
    Topic { id: "face_width", title: "Face width", group: Group::SizeAndShape, page: size::face_width },
    Topic { id: "helix", title: "Helix angle and hand", group: Group::SizeAndShape, page: size::helix },
    Topic { id: "groove_width", title: "Groove width", group: Group::SizeAndShape, page: size::groove_width },
    Topic { id: "ring_rim", title: "Ring rim", group: Group::SizeAndShape, page: size::ring_rim },
    Topic { id: "rack_size", title: "Rack height and length", group: Group::SizeAndShape, page: size::rack_size },
    Topic { id: "position", title: "Position and axis", group: Group::SizeAndShape, page: size::position },
    Topic { id: "bore", title: "Bore", group: Group::Centre, page: centre::bore },
    Topic { id: "keyway", title: "Keyway", group: Group::Centre, page: centre::keyway },
    Topic { id: "hub", title: "Hub, set screw and nut trap", group: Group::Centre, page: centre::hub },
    Topic { id: "body", title: "Body: solid, spokes, holes", group: Group::Centre, page: centre::body },
    Topic { id: "meshing", title: "Meshing side by side", group: Group::WorkingTogether, page: mate::meshing },
    Topic { id: "same_shaft", title: "Same shaft", group: Group::WorkingTogether, page: mate::same_shaft },
    Topic { id: "crossed", title: "Crossed helical gears", group: Group::WorkingTogether, page: mate::crossed },
    Topic { id: "pinion_in_ring", title: "Pinion in a ring gear", group: Group::WorkingTogether, page: mate::pinion_in_ring },
    Topic { id: "pinion_on_rack", title: "Pinion on a rack", group: Group::WorkingTogether, page: mate::pinion_on_rack },
    Topic { id: "worm_drive", title: "Worm drive", group: Group::WorkingTogether, page: mate::worm_drive },
    Topic { id: "editing_linked", title: "Editing linked gears", group: Group::WorkingTogether, page: mate::editing_linked },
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
    use gear_math::limits::{RING_TEETH_MAX, RING_TEETH_MIN, SMALL_MODULE, TEETH_MAX, TEETH_MIN};
    use gear_math::limits::{FACE_WIDTH_MAX, GROOVE_WIDTH_MIN, HELIX_ANGLE_MAX, ROW_WIDTH_MIN, THIN_FACE};
    use gear_math::limits::{RACK_OVER_TEETH, RACK_TEETH_MAX, RACK_TEETH_MIN};
    use gear_math::limits::{BODY_COUNT_MAX, BODY_COUNT_MIN, BORE_OVERSIZE_MAX, HUB_OVER_BORE, KEYWAY_HUB_MARGIN};
    use gear_math::limits::{NUT_WALL_EXTRA, SET_SCREW_HUB_EXTRA};
    use gear_math::limits::{SELF_HOLDING_LEAD_ANGLE, STRONG_WHEEL_STARTS_MAX, THIN_THREAD_TIP, THREAD_SHARE_MAX, THREAD_SHARE_MIN};
    use gear_math::limits::{WORM_DIAMETER_MODULES_MAX, WORM_DIAMETER_MODULES_MIN, WORM_STARTS_MAX, WORM_STARTS_MIN, WORM_TURNS_MAX};
    use gear_math::pockets::{hole_diameter, pocket_radii, MIN_HOLE_DIAMETER};
    use gear_math::spec::{BodyStyle, GearSpec, GearType, ShiftMode, MAX_TIP_DIAMETER, MAX_TWIST_TURNS};
    use gear_math::warnings::warnings;
    use serde_json::{json, Value};

    fn manifest() -> Value {
        serde_json::from_str(include_str!("../../../../../gears/plugin.json")).unwrap()
    }

    fn entry(name: &str) -> Value {
        manifest()["runtime"]["entries"].as_array().unwrap().iter().find(|e| e["name"] == name).unwrap().clone()
    }

    fn laid_out(topic: &Topic) -> (Page, Vec<Item>) {
        let page = (topic.page)().unwrap();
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
            assert!(!page.see_also.is_empty(), "{}: every page has a See also line", topic.id);
            assert_eq!(texts.len(), 3);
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
                    // British spelling, as the dialogs' descriptions (manifest.rs)
                    for american in ["center", "color", "counter-clockwise", "counterclockwise"] {
                        assert!(!text.to_lowercase().contains(american), "{}: {text:?} says {american}", topic.id);
                    }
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
        // Close the manual first, which is not a page (the owner: "should be at the top of the
        // drop-down"), then every page by group; the default stays a page
        let expected: Vec<Value> = std::iter::once(json!({"const": super::super::CLOSE, "title": super::super::CLOSE_TITLE}))
            .chain(TOPICS.iter().map(|t| json!({"const": t.id, "title": t.title, "description": t.group.title()})))
            .collect();
        assert_eq!(topic["oneOf"], Value::Array(expected));
        assert!(find(super::super::CLOSE).is_none());
        let schema = &entry("manual")["input_schema"];
        assert_eq!((&schema["title"], &schema["description"]), (&json!("Manual"), &json!("Choose a topic and press Run; Close the manual removes the page.")));
        assert_eq!(topic["default"], DEFAULT_TOPIC);
        assert_ne!(DEFAULT_TOPIC, super::super::CLOSE);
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
            ("face_width", "face_width"),
            ("groove_width", "groove_width"),
            ("bore", "bore_type"),
            ("keyway", "keyway"),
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
            ("teeth", least_undercut_free_teeth().unwrap().to_string()),
            ("addendum_dedendum", num(ADDENDUM_MAX)),
            ("addendum_dedendum", format!("addendum + {}", num(DEDENDUM_OVER_ADDENDUM))),
            ("addendum_dedendum", num(DEDENDUM_MAX)),
            ("profile_shift", format!("{} to {}", num(SHIFT_MIN), num(SHIFT_MAX))),
            ("profile_shift", least_undercut_free_teeth().unwrap().to_string()),
            ("backlash", format!("{:.3} mm", stated_least_ring_backlash(2.0))),
            ("backlash", format!("0 to {} mm", num(BACKLASH_MAX))),
            ("tooth_chamfer", format!("{} module", num(CHAMFER_PER_MODULE))),
            ("face_width", format!("{} mm", num(FACE_WIDTH_MAX))),
            ("face_width", format!("{} times", num(MAX_TWIST_TURNS))),
            ("face_width", format!("{} mm", num(THIN_FACE))),
            ("helix", format!("0 to {}°", num(HELIX_ANGLE_MAX))),
            ("groove_width", format!("{} mm", num(GROOVE_WIDTH_MIN))),
            ("groove_width", format!("{} mm", num(ROW_WIDTH_MIN))),
            ("ring_rim", format!("{} mm", num(MAX_TIP_DIAMETER))),
            ("rack_size", format!("{} to {} teeth", RACK_TEETH_MIN, RACK_TEETH_MAX)),
            ("rack_size", format!("{} mm more", num(RACK_OVER_TEETH))),
            ("bore", format!("0 to {} mm", num(BORE_OVERSIZE_MAX))),
            ("keyway", format!("{} mm inside the hub", num(KEYWAY_HUB_MARGIN))),
            ("hub", format!("{} mm wider", num(HUB_OVER_BORE))),
            ("hub", format!("{} mm taller", num(SET_SCREW_HUB_EXTRA))),
            ("hub", format!("{} mm thicker", num(NUT_WALL_EXTRA))),
            ("body", format!("{} to {}", BODY_COUNT_MIN, BODY_COUNT_MAX)),
            ("body", format!("{} mm across", num(MIN_HOLE_DIAMETER))),
            ("helical", format!("0 to {}°", num(HELIX_ANGLE_MAX))),
            ("double_helical", format!("{} mm", num(ROW_WIDTH_MIN))),
            ("double_helical", format!("{} mm", num(GROOVE_WIDTH_MIN))),
            ("ring", format!("{} to {} teeth", RING_TEETH_MIN, RING_TEETH_MAX)),
            ("rack", format!("{} to {} teeth", RACK_TEETH_MIN, RACK_TEETH_MAX)),
            ("rack", format!("{} mm", num(MAX_TIP_DIAMETER))),
            ("pinion_in_ring", format!("{:.3} mm", stated_least_ring_backlash(2.0))),
            ("worm", format!("{} to {} threads", WORM_STARTS_MIN, WORM_STARTS_MAX)),
            ("worm", format!("({} to {} modules)", num(WORM_DIAMETER_MODULES_MIN), num(WORM_DIAMETER_MODULES_MAX))),
            ("worm", format!("Thread share ({} to {})", num(THREAD_SHARE_MIN), num(THREAD_SHARE_MAX))),
            ("worm", format!("Up to {} leads long", num(WORM_TURNS_MAX))),
            // the thin tip warning's limit, two passes of the nozzle it is judged against
            ("worm", format!("For a {} mm nozzle keep the tip {} mm or more (two passes)", num(types::NOZZLE), num(THIN_THREAD_TIP))),
            ("worm_drive", format!("({}-start worms)", STRONG_WHEEL_STARTS_MAX)),
            ("worm_drive", format!("up to {} min", num(mate::strong_wheel_minutes()))),
            ("worm_drive", format!("Under {}° lead angle", num(SELF_HOLDING_LEAD_ANGLE))),
        ];
        for (id, words) in quoted {
            let text = (find(id).unwrap().page)().unwrap().explanation.join(" ");
            assert!(text.contains(&words), "{id}: {text:?} does not say {words:?}");
        }
    }

    use super::teeth::least_undercut_free_teeth;

    /// Every gear a page draws, by topic.
    fn drawn_gears() -> Vec<(&'static str, GearSpec)> {
        let mut all = teeth::drawn_gears();
        all.extend(size::drawn_gears());
        all.extend(centre::drawn_gears());
        all.extend(types::drawn_gears());
        all.extend(mate::drawn_gears());
        all
    }

    /// The Body page says a rim is at least one module: `validate_root_circle`'s rule, which has
    /// no constant of its own.
    #[test]
    fn body_rim_rule_is_one_module() {
        let spoked = |rim_thickness| {
            let mut s = GearSpec { teeth: 40, ..dialog_default().unwrap() };
            s.centre.body = BodyStyle::Spokes { count: 5 };
            s.centre.rim_thickness = rim_thickness;
            s
        };
        assert_eq!(spoked(2.0).validate(), Ok(()));
        assert_eq!(spoked(1.99).validate().unwrap_err().field, "rim_thickness");
        assert!(page_of("body").explanation.join(" ").contains("at least one module"));
    }

    #[test]
    fn centre_pages_draw_the_built_sizes() {
        let circles = |id: &str| -> Vec<f64> {
            page_of(id)
                .picture
                .iter()
                .filter_map(|i| match i {
                    Item::Circle { radius, construction: false, .. } => Some(*radius),
                    _ => None,
                })
                .collect()
        };
        // Bore: the round bore of 5 mm cut 0.2 mm larger, drawn twice its size
        assert!(circles("bore").iter().any(|r| (r - 2.0 * 5.2 / 2.0).abs() < 1e-9), "{:?}", circles("bore"));
        // Body: five holes in m2 z40, rim 3, drawn 1.2 times their size, sized as the builder
        // sizes them (from the bore as the size rules count it: a round bore without its oversize)
        let spec = GearSpec { teeth: 40, ..dialog_default().unwrap() };
        let bore = gear_math::centre::bore_size(&spec.centre.bore, spec.print.bore_oversize);
        let (r_in, r_out) = pocket_radii(bore, 0.0, cyl_dims(&spec).root_r, 3.0);
        let hole = 1.2 * hole_diameter(r_in, r_out, 5) / 2.0;
        assert_eq!(circles("body").iter().filter(|r| (*r - hole).abs() < 1e-9).count(), 5, "{:?}", circles("body"));
    }

    /// The Ring rim page says a rim is at least one module: `validate_ring`'s rule, which has no
    /// constant of its own.
    #[test]
    fn ring_rim_rule_is_one_module() {
        let ring = |ring_rim| GearSpec { gear_type: GearType::Ring, teeth: 60, module: 2.0, ring_rim, ..GearSpec::default() };
        assert_eq!(ring(2.0).validate(), Ok(()));
        assert_eq!(ring(1.99).validate().unwrap_err().field, "ring_rim");
        assert!(page_of("ring_rim").explanation.join(" ").contains("at least one module"));
    }

    #[test]
    fn least_undercut_free_teeth_follows_the_auto_rule() {
        // The brief said 17; the rule (x = 1 - z sin²20° / 2) still shifts z17 by 0.0057.
        assert_eq!(least_undercut_free_teeth(), Ok(18));
        assert!(undercut_free_shift(1.0, 17, 20f64.to_radians(), 0.0) > 0.0);
        let auto = |teeth| cyl_dims(&GearSpec { teeth, ..dialog_default().unwrap() }).x;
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
        (find(id).unwrap().page)().unwrap()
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
    fn size_pages_compare_what_they_say() {
        // Face width: outlines 5, 10 and 20 mm high, drawn twice their size
        let mut heights: Vec<f64> = lines(&page_of("face_width"))
            .into_iter()
            .filter(|p| p.len() == 5 && p.first() == p.last())
            .map(|p| p.iter().map(|q| q[1]).fold(f64::NEG_INFINITY, f64::max) - p.iter().map(|q| q[1]).fold(f64::INFINITY, f64::min))
            .collect();
        heights.sort_by(f64::total_cmp);
        assert_eq!(heights, [10.0, 20.0, 40.0]);
        // Ring rim: rims of 2 and 8 mm round m2 z40 rings, drawn their size
        let ring = |ring_rim| GearSpec { gear_type: GearType::Ring, teeth: 40, ring_rim, ..dialog_default().unwrap() };
        for rim in [2.0, 8.0] {
            let r = gear_math::dims::ring_outer_radius(&ring(rim));
            assert!(page_of("ring_rim").picture.iter().any(|i| matches!(i, Item::Circle { radius, .. } if (radius - r).abs() < 1e-9)), "{rim}");
        }
        // Rack: one rack of 8 teeth (4 points each, 5 more to close it)
        assert_eq!(lines(&page_of("rack_size")).into_iter().filter(|p| p.len() == 4 * 8 + 5).count(), 1);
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
            let tip = 1.5 * cyl_dims(&GearSpec { teeth: 12, module: m, ..dialog_default().unwrap() }).tip_r;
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

    /// The Ring gear page says 10 to 400 teeth: `validate_ring`'s range, `RING_TEETH_MIN` to
    /// `RING_TEETH_MAX` (limits.rs ties both ends; this holds the page's quoted end to the rule).
    #[test]
    fn ring_teeth_end_at_ring_teeth_max() {
        let ring = |teeth| GearSpec { gear_type: GearType::Ring, teeth, module: 1.0, ring_rim: 5.0, ..GearSpec::default() };
        assert_eq!(ring(RING_TEETH_MAX).validate(), Ok(()));
        assert_eq!(ring(RING_TEETH_MAX + 1).validate().unwrap_err().field, "teeth");
    }

    /// The closed outlines of a page with more than `fewest` points.
    fn outlines(page: &Page, fewest: usize) -> Vec<Vec<super::super::page::P>> {
        lines(page).into_iter().filter(|p| p.len() > fewest && p.first() == p.last()).cloned().collect()
    }

    fn inside(p: [f64; 2], polygon: &[[f64; 2]]) -> bool {
        let mut odd = false;
        for e in polygon.windows(2) {
            let (a, b) = (e[0], e[1]);
            if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) {
                odd = !odd;
            }
        }
        odd
    }

    /// The Ring gear and Rack pages draw a pair: the pinion's outline and its partner's never cross
    /// or touch, as the built solids would not.
    #[test]
    fn type_pictures_mesh_as_built() {
        let all = |_: [f64; 2]| true;
        // Ring gear: the ring's hole and the pinion, every pinion point inside the hole
        let ring_page = page_of("ring");
        let mut shapes = outlines(&ring_page, 50);
        assert_eq!(shapes.len(), 2, "the ring's hole and the pinion");
        let size = |p: &Vec<[f64; 2]>| p.iter().map(|q| q[1]).fold(f64::NEG_INFINITY, f64::max) - p.iter().map(|q| q[1]).fold(f64::INFINITY, f64::min);
        shapes.sort_by(|a, b| size(a).total_cmp(&size(b)));
        let (pinion, hole) = (&shapes[0], &shapes[1]);
        let (gap, crossed) = gear_math::mesh_check::polyline_gap(pinion, true, hole, true, &all, &all);
        assert!(!crossed && gap > 0.0, "ring: gap {gap}, crossed {crossed}");
        assert!(pinion.iter().all(|p| inside(*p, hole)));
        // Rack: the rack's outline (found as `rack_points` draws it) and the pinion above it, apart
        let rack_page = page_of("rack");
        let r = types::rack_pair().unwrap();
        let (rack, _, _) = placed_rack(&rack_page, &r.rack).expect("the rack's outline");
        let (pinion, _, _, _) = placed_gear(&rack_page, &r.pinion).expect("the pinion's outline");
        let (gap, crossed) = gear_math::mesh_check::polyline_gap(&pinion, true, &rack, true, &all, &all);
        assert!(!crossed && gap > 0.0, "rack: gap {gap}, crossed {crossed}");
        assert!(pinion.iter().all(|p| !inside(*p, &rack)));
    }

    type Pts = Vec<[f64; 2]>;

    /// The closed line of `page` that is `spec`'s outline as `draw::gear` draws it (a ring: its
    /// hole), with where it stands: its points, its centre, its scale and its frame's turn
    /// (radians: tooth 0, a ring's space 0, on the page's +x at 0), every point matched.
    fn placed_gear(page: &Page, spec: &GearSpec) -> Option<(Pts, [f64; 2], f64, f64)> {
        let Item::Line { points: raw, .. } = super::super::draw::gear(spec, [0.0, 0.0], 1.0, -std::f64::consts::FRAC_PI_2) else {
            return None;
        };
        let k = raw.len() / 3;
        lines(page).into_iter().filter(|p| p.len() == raw.len() && p.first() == p.last()).find_map(|p| {
            let (u, v) = ([raw[k][0] - raw[0][0], raw[k][1] - raw[0][1]], [p[k][0] - p[0][0], p[k][1] - p[0][1]]);
            let scale = v[0].hypot(v[1]) / u[0].hypot(u[1]);
            let turn = v[1].atan2(v[0]) - u[1].atan2(u[0]);
            let (s, c) = turn.sin_cos();
            let at = |q: [f64; 2]| [scale * (q[0] * c - q[1] * s), scale * (q[0] * s + q[1] * c)];
            let o = at(raw[0]);
            let centre = [p[0][0] - o[0], p[0][1] - o[1]];
            let all = raw.iter().zip(p.iter()).all(|(q, r)| {
                let w = at(*q);
                (w[0] + centre[0] - r[0]).abs() < 1e-6 && (w[1] + centre[1] - r[1]).abs() < 1e-6
            });
            all.then(|| (p.clone(), centre, scale, turn))
        })
    }

    /// The closed line of `page` that is the rack's outline as `rack_points` gives it (unturned),
    /// with its origin (where its reference line starts) and its scale.
    fn placed_rack(page: &Page, spec: &GearSpec) -> Option<(Pts, [f64; 2], f64)> {
        let raw = gear_math::rack::rack_points(spec);
        let k = raw.len() / 2;
        lines(page).into_iter().filter(|p| p.len() == raw.len()).find_map(|p| {
            let scale = (p[k][0] - p[0][0]) / (raw[k][0] - raw[0][0]);
            let origin = [p[0][0] - scale * raw[0][0], p[0][1] - scale * raw[0][1]];
            let all = raw.iter().zip(p.iter()).all(|(q, r)| {
                (origin[0] + scale * q[0] - r[0]).abs() < 1e-6 && (origin[1] + scale * q[1] - r[1]).abs() < 1e-6
            });
            all.then(|| (p.clone(), origin, scale))
        })
    }

    /// Whether two angles are the same within `period` (a gear's pitch).
    fn same_phase(a: f64, b: f64, period: f64) -> bool {
        let d = (a - b).rem_euclid(period);
        d < 1e-6 || period - d < 1e-6
    }

    /// What Mate itself makes: `create` with `picked`, then `mate` g1 with `mate`, on a fresh
    /// design; the two gears as saved and the reply.
    fn mated(picked: Value, mate: Value) -> (GearSpec, GearSpec, Value) {
        let mut host = crate::host::FakeHost::default();
        crate::entries::execute(&mut host, "create", &picked).unwrap();
        let mut params = json!({"gear_id": "g1"});
        params.as_object_mut().unwrap().extend(mate.as_object().unwrap().clone());
        let reply = crate::entries::execute(&mut host, "mate", &params).unwrap();
        let store = crate::store::Store::load(&mut host).unwrap();
        (store.gears["g1"].spec.clone(), store.gears["g2"].spec.clone(), reply)
    }

    fn degrees(reply: &Value, key: &str) -> f64 {
        reply[key].as_f64().unwrap().to_radians()
    }

    /// The working together pages draw what Mate makes, where it puts it: each gear found on the
    /// page by its outline, its placement read from the page, the pair the one Mate builds from
    /// the same picked gear (its saved specs and its reply's numbers), the outlines apart, and the
    /// pair's 2D mesh check clear through one pitch at the placement read. A gear turned half a
    /// pitch fails here.
    #[test]
    fn mate_pictures_mesh_as_built() {
        use gear_math::mesh_check::{external_mesh_gap, internal_mesh_gap, polyline_gap, rack_mesh_gap, MESH_SAMPLES};
        use gear_math::rack::{rack_length, rack_space_x};
        use gear_math::rack_pair::rack_holds_pinion_both_ways;
        use std::f64::consts::{FRAC_PI_2, TAU};
        let all = |_: [f64; 2]| true;
        let pitch = |s: &GearSpec| TAU / s.teeth as f64;

        // Meshing side by side, and the same pair on Editing linked gears
        let m = mate::mesh_pair().unwrap();
        let (picked, partner, reply) = mated(json!({"module": 3, "teeth": 18}), json!({"size_by": "teeth", "teeth": 24, "angle": 30}));
        assert_eq!((&picked, &partner), (&m.picked, &m.partner));
        for id in ["meshing", "editing_linked"] {
            let page = page_of(id);
            let (o1, c1, s1, t1) = placed_gear(&page, &m.picked).expect(id);
            let (o2, c2, s2, t2) = placed_gear(&page, &m.partner).expect(id);
            assert!((s1 - s2).abs() < 1e-9 && same_phase(t1, 0.0, pitch(&m.picked)), "{id}: {s1} {s2} {t1}");
            let d = [c2[0] - c1[0], c2[1] - c1[1]];
            let (distance, theta) = (d[0].hypot(d[1]) / s1, d[1].atan2(d[0]));
            assert!((distance - reply["centre_distance"].as_f64().unwrap()).abs() < 1e-6, "{id}: {distance}");
            assert!((theta - 30f64.to_radians()).abs() < 1e-9, "{id}: {theta}");
            assert!(same_phase(t2, degrees(&reply, "phase"), pitch(&m.partner)), "{id}: {t2} {}", reply["phase"]);
            gear_math::mesh::check_external(&m.picked, &m.partner).unwrap();
            let gap = external_mesh_gap(&m.picked, &m.partner, distance, t1, t2, theta, MESH_SAMPLES);
            assert!(!gap.overlap && gap.min_gap > 0.0, "{id}: {gap:?}");
            let (gap, crossed) = polyline_gap(&o1, true, &o2, true, &all, &all);
            assert!(!crossed && gap > 0.0, "{id}: gap {gap}, crossed {crossed}");
        }
        assert!(page_text("meshing").contains(&format!("angle {}°", num(30.0))));

        // Pinion in a ring gear: the pinion picked, the ring Mate makes around it
        let r = mate::ring_mate().unwrap();
        let (pinion, ring, reply) = mated(json!({"module": 2, "teeth": 18}), json!({"type": "ring", "size_by": "teeth", "teeth": 48, "angle": 4}));
        assert_eq!((&pinion, &ring), (&r.pinion, &r.ring));
        let page = page_of("pinion_in_ring");
        let (op, cp, sp, tp) = placed_gear(&page, &r.pinion).expect("the pinion");
        let (or, cr, sr, tr) = placed_gear(&page, &r.ring).expect("the ring's hole");
        assert!((sp - sr).abs() < 1e-9 && same_phase(tp, 0.0, pitch(&r.pinion)));
        let d = [cr[0] - cp[0], cr[1] - cp[1]];
        let (distance, theta) = (d[0].hypot(d[1]) / sp, d[1].atan2(d[0]));
        assert!((distance - reply["centre_distance"].as_f64().unwrap()).abs() < 1e-6, "{distance}");
        assert!(same_phase(tr, degrees(&reply, "phase"), pitch(&r.ring)), "{tr} {}", reply["phase"]);
        gear_math::internal::check_internal(&r.pinion, &r.ring).unwrap();
        let gap = internal_mesh_gap(&r.pinion, &r.ring, distance, tp, tr, theta, MESH_SAMPLES);
        assert!(!gap.overlap && gap.min_gap > 0.0, "ring: {gap:?}");
        let (gap, crossed) = polyline_gap(&op, true, &or, true, &all, &all);
        assert!(!crossed && gap > 0.0 && op.iter().all(|p| inside(*p, &or)), "ring: gap {gap}, crossed {crossed}");

        // Pinion on a rack: the rack picked, the pinion Mate makes at offset 10
        let k = mate::rack_mate().unwrap();
        let rack_params = json!({"type": "rack", "module": 2, "teeth": 12, "rack_height": 12});
        let (rack, pinion, reply) = mated(rack_params, json!({"size_by": "teeth", "teeth": 16, "rack_offset": 10}));
        assert_eq!((&rack, &pinion), (&k.rack, &k.pinion));
        let page = page_of("pinion_on_rack");
        let (outline, origin, scale) = placed_rack(&page, &k.rack).expect("the rack");
        let (op, cp, sp, tp) = placed_gear(&page, &k.pinion).expect("the pinion");
        assert!((sp - scale).abs() < 1e-9);
        let (foot, height) = ((cp[0] - origin[0]) / scale, (cp[1] - origin[1]) / scale);
        assert!((foot - rack_length(&k.rack) / 2.0 - reply["rack_offset"].as_f64().unwrap()).abs() < 1e-9, "{foot}");
        assert!((height - reply["pitch_line_distance"].as_f64().unwrap()).abs() < 1e-9, "{height}");
        assert!(same_phase(tp, degrees(&reply, "phase"), pitch(&k.pinion)), "{tp} {}", reply["phase"]);
        let shift = rack_space_x(&k.rack, k.rack.teeth / 2) - foot;
        assert!(rack_holds_pinion_both_ways(&k.pinion, &k.rack, shift));
        let gap = rack_mesh_gap(&k.pinion, &k.rack, tp, -FRAC_PI_2, shift, MESH_SAMPLES);
        assert!(!gap.overlap && gap.min_gap > 0.0, "rack: {gap:?}");
        let (gap, crossed) = polyline_gap(&op, true, &outline, true, &all, &all);
        assert!(!crossed && gap > 0.0, "rack: gap {gap}, crossed {crossed}");
        assert!(page_text("pinion_on_rack").contains(&format!("one turn moves the rack {} mm", num(reply["travel_per_turn"].as_f64().unwrap()))));

        // Same shaft: the stacked gear where Mate puts it, Side above with a gap of 2 above the
        // picked gear's hub (Mate's offset: its width, its hub and the gap)
        let (picked, _, reply) = mated(json!({"hub": true}), json!({"relation": "same_shaft", "module": 1.5, "teeth": 30, "gap": 2}));
        let hub = crate::mate::hub_height(&picked);
        assert!(hub > 0.0);
        assert!((reply["offset"].as_f64().unwrap() - (picked.face_width + hub + 2.0)).abs() < 1e-9, "{}", reply["offset"]);
        let page = page_of("same_shaft");
        // the hub's top: the open line of four points above the lower gear
        let hub_top: Vec<f64> = lines(&page)
            .into_iter()
            .filter(|p| p.len() == 4 && p.first() != p.last() && (p[1][1] - p[2][1]).abs() < 1e-9)
            .map(|p| p[1][1])
            .collect();
        assert_eq!(hub_top.len(), 1);
        let mut faces: Vec<f64> = lines(&page)
            .into_iter()
            .filter(|p| p.len() == 5 && p.first() == p.last())
            .map(|p| p.iter().map(|q| q[1]).fold(f64::INFINITY, f64::min))
            .collect();
        faces.sort_by(f64::total_cmp);
        assert_eq!(faces.len(), 2);
        assert!((faces[1] - faces[0] - 2.5 * reply["offset"].as_f64().unwrap()).abs() < 1e-9, "{faces:?} {}", reply["offset"]);
        assert!((faces[1] - hub_top[0] - 2.5 * 2.0).abs() < 1e-9, "the gap runs from the hub: {faces:?} {hub_top:?}");
    }

    /// Crossed helical gears: the partner Mate makes, seen along the line of centres. The axes
    /// (the two construction lines) cross at the shaft angle Mate gives; each gear's tooth
    /// traces, read from the page, put its tooth 0 where Mate turns it (the picked gear unturned,
    /// the partner at Mate's phase): a trace at height h of a gear turned by φ lies at
    /// x = pitch radius · sin(φ + k pitch + twist · h / width).
    #[test]
    fn crossed_picture_is_the_pair_mate_makes() {
        use std::f64::consts::TAU;
        let c = mate::crossed_pair().unwrap();
        let picked_params = json!({"type": "helical", "module": 2, "teeth": 20, "helix_angle": 20, "hand": "right", "face_width": 12});
        let mate_params = json!({"relation": "crossed", "size_by": "teeth", "teeth": 20, "helix_angle": 20, "hand": "right"});
        let (picked, partner, reply) = mated(picked_params, mate_params);
        assert_eq!((&picked, &partner), (&c.picked, &c.partner));
        gear_math::crossed::check_crossed(&c.picked, &c.partner).unwrap();
        let sigma = reply["shaft_angle"].as_f64().unwrap();
        assert!((c.shaft_angle.to_degrees().abs() - sigma).abs() < 1e-9);
        let page = page_of("crossed");
        assert!(page_text("crossed").contains(&format!("{}°", num(c.shaft_angle.to_degrees().abs()))));
        // the axes, and where they cross
        let axes: Vec<&Vec<[f64; 2]>> = page
            .picture
            .iter()
            .filter_map(|i| match i {
                Item::Line { points, construction: true } if points.len() == 2 => Some(points),
                _ => None,
            })
            .collect();
        assert_eq!(axes.len(), 2);
        let dir = |p: &Vec<[f64; 2]>| [p[1][0] - p[0][0], p[1][1] - p[0][1]];
        let (u, v) = (dir(axes[0]), dir(axes[1]));
        let between = (u[0] * v[1] - u[1] * v[0]).atan2(u[0] * v[0] + u[1] * v[1]).abs().to_degrees();
        assert!((between.min(180.0 - between) - sigma).abs() < 1e-6, "{between}");
        let det = u[0] * -v[1] + v[0] * u[1];
        let w = [axes[1][0][0] - axes[0][0][0], axes[1][0][1] - axes[0][0][1]];
        let t = (w[0] * -v[1] + v[0] * w[1]) / det;
        let centre = [axes[0][0][0] + t * u[0], axes[0][0][1] + t * u[1]];
        // a gear's turn read from every point of every trace that fits it, turned back by `tilt`
        let scale = 2.0;
        let turns = |spec: &GearSpec, tilt: f64| -> Vec<f64> {
            let d = cyl_dims(spec);
            let (s, co) = (-tilt).sin_cos();
            let mut found = Vec::new();
            for points in lines(&page).into_iter().filter(|p| p.len() > 2 && p.first() != p.last()) {
                let each: Vec<Option<f64>> = points
                    .iter()
                    .map(|q| {
                        let (x, y) = (q[0] - centre[0], q[1] - centre[1]);
                        let (x, y) = (x * co - y * s, x * s + y * co);
                        let h = y / scale + spec.face_width / 2.0;
                        let sin = x / (scale * d.pitch_r);
                        ((-1e-9..=spec.face_width + 1e-9).contains(&h) && sin.abs() <= 1.0)
                            .then(|| (sin.asin() - d.twist_rad * h / spec.face_width).rem_euclid(TAU / spec.teeth as f64))
                    })
                    .collect();
                if let Some(Some(first)) = each.first() {
                    if each.iter().all(|e| e.is_some_and(|e| same_phase(e, *first, TAU / spec.teeth as f64))) {
                        found.push(*first);
                    }
                }
            }
            found
        };
        let picked_turns = turns(&c.picked, 0.0);
        let partner_turns = turns(&c.partner, c.shaft_angle);
        assert!(picked_turns.len() >= 5 && partner_turns.len() >= 5, "{picked_turns:?} {partner_turns:?}");
        assert!(picked_turns.iter().all(|t| same_phase(*t, 0.0, TAU / 20.0)), "{picked_turns:?}");
        assert!(partner_turns.iter().all(|t| same_phase(*t, degrees(&reply, "phase"), TAU / 20.0)), "{partner_turns:?} {}", reply["phase"]);
    }

    /// The page names the fewest ring teeth Mate's refusal names for its pinion.
    #[test]
    fn pinion_in_ring_names_the_fewest_mate_names() {
        let r = mate::ring_mate().unwrap();
        let least = gear_math::internal::smallest_ring(&r.pinion, &GearSpec { teeth: r.pinion.teeth, ..r.ring.clone() }).unwrap();
        assert!(page_text("pinion_in_ring").contains(&format!("(here z{least})")));
        let request = |teeth: u32| crate::mate_params::parse_mate(&json!({"gear_id": "g1", "type": "ring", "teeth": teeth})).unwrap().request(&r.pinion, teeth);
        let e = gear_math::internal::ring_partner(&r.pinion, &request(least - 1), 5.0).unwrap_err();
        assert!(e.reason.contains(&format!("at least {least} teeth")), "{}", e.reason);
        gear_math::internal::ring_partner(&r.pinion, &request(least), 5.0).unwrap();
    }

    /// The fields `edit_rules::locked_change` refuses on a meshing gear: the list the rule itself
    /// applies, so that a field the rule gains fails here until the page names it.
    fn rule_locked_fields() -> Vec<String> {
        crate::edit_rules::LOCKED_FIELDS.iter().map(|(key, _)| key.to_string()).collect()
    }

    /// Editing linked gears lists what Edit locks on a gear that meshes and what it leaves free,
    /// both ways against the rule: every field the rule locks is on the page in the dialog's
    /// words, and each, tried on a pair made by Mate, is refused on that field, naming it and
    /// the mate; every free word is accepted. What the explanation adds is tried too.
    #[test]
    fn editing_lists_are_the_edit_rules() {
        use crate::entries::{execute, EntryError};
        use crate::host::FakeHost;
        let with = |a: &Value, b: Value| {
            let mut p = a.clone();
            p.as_object_mut().unwrap().extend(b.as_object().unwrap().clone());
            p
        };
        let pair = |g1: &Value, mate: Value| {
            let mut host = FakeHost::default();
            execute(&mut host, "create", g1).unwrap();
            execute(&mut host, "mate", &with(&json!({"gear_id": "g1", "size_by": "teeth", "teeth": 40}), mate)).unwrap();
            host
        };
        let edit = |g1: &Value, mate: Value, id: &str, change: Value| -> Result<Value, EntryError> {
            let mut host = pair(g1, mate);
            execute(&mut host, "create", &with(&with(g1, change), json!({"gear_id": id})))
        };
        let (spur, helical) = (json!({}), json!({"type": "helical"}));
        // the rule's fields and the page's: the same set, each word in the page's text
        let text = page_text("editing_linked");
        let mut page_fields: Vec<String> = mate::LOCKED.iter().map(|(_, f)| f.to_string()).collect();
        let mut rule_fields = rule_locked_fields();
        page_fields.sort();
        rule_fields.sort();
        assert_eq!(page_fields, rule_fields);
        // and what moves the partners
        let moving: Vec<&str> = mate::MOVING.iter().map(|(_, f)| *f).collect();
        let rule_moving: Vec<&str> = crate::edit_rules::MOVING_FIELDS.iter().map(|(key, _)| *key).collect();
        assert_eq!(moving, rule_moving);
        // each field: a pair made by Mate, the gear edited and its whole new params
        let ring = json!({"type": "ring", "form": "straight", "teeth": 60, "ring_rim": 5});
        let tried = |field: &str| -> Vec<(Value, Value, &str, Value)> {
            let on_g1 = |g1: &Value, change: Value| (g1.clone(), json!({}), "g1", with(g1, change));
            match field {
                "type" => vec![on_g1(&spur, json!({"type": "helical"}))],
                "form" => vec![(
                    json!({"root_fillet": false}),
                    json!({"type": "ring", "teeth": 60, "ring_rim": 5}),
                    "g2",
                    with(&ring, json!({"form": "helical", "helix_angle": 20, "hand": "right"})),
                )],
                "module" => vec![on_g1(&spur, json!({"module": 2.5}))],
                "pressure_angle" => vec![on_g1(&spur, json!({"pressure_angle": 25}))],
                "helix_angle" => vec![on_g1(&helical, json!({"helix_angle": 25}))],
                "hand" => vec![on_g1(&helical, json!({"hand": "left"}))],
                "addendum" => vec![on_g1(&spur, json!({"addendum": 0.9}))],
                "dedendum" => vec![on_g1(&spur, json!({"dedendum": 1.3}))],
                "backlash" => vec![on_g1(&spur, json!({"backlash": 0.2}))],
                "groove_width" => vec![on_g1(&json!({"type": "double_helical"}), json!({"groove_width": 4}))],
                other => panic!("no edit tried for {other}"),
            }
        };
        for (word, field) in mate::LOCKED {
            assert!(text.contains(word), "{word}");
            for (g1, mate, id, params) in tried(field) {
                let mut host = pair(&g1, mate);
                match execute(&mut host, "create", &with(&params, json!({"gear_id": id}))) {
                    Err(EntryError::Invalid(e)) => {
                        assert_eq!(e.field, field, "{word}: {}", e.reason);
                        let other = if id == "g1" { "g2" } else { "g1" };
                        let named = format!("meshes with {other}, so its {} cannot change", field.replace('_', " "));
                        assert!(e.reason.contains(&named), "{word}: {}", e.reason);
                    }
                    other => panic!("{word} {params}: {other:?}"),
                }
            }
        }
        let tried = |word: &str| -> Vec<(Value, Value)> {
            match word {
                "face width" => vec![(spur.clone(), json!({"face_width": 12}))],
                "bore" => vec![(spur.clone(), json!({"bore_type": "d"}))],
                "hub" => vec![(spur.clone(), json!({"hub": true}))],
                "body" => vec![(json!({"teeth": 40}), json!({"body_style": "holes"}))],
                "root fillet" => vec![(spur.clone(), json!({"root_fillet": false}))],
                "tooth chamfer" => vec![(spur.clone(), json!({"tooth_chamfer": 0.2}))],
                other => panic!("no edit tried for {other}"),
            }
        };
        for word in mate::FREE {
            assert!(text.contains(word), "{word}");
            for (g1, change) in tried(word) {
                edit(&g1, json!({}), "g1", change.clone()).unwrap_or_else(|e| panic!("{word} {change}: {e:?}"));
            }
        }
        // a change of teeth or shift is accepted and moves the partner, on either gear of the pair
        let shifted = json!({"profile_shift_mode": "manual", "profile_shift": 0.3});
        for ((word, _), change, partner) in [(json!({"teeth": 21}), json!({"teeth": 41})), (shifted.clone(), with(&shifted, json!({"teeth": 40})))]
            .into_iter()
            .zip(mate::MOVING)
            .map(|((g1, g2), word)| (word, g1, g2))
        {
            assert!(text.contains(word), "{word}");
            let reply = edit(&spur, json!({}), "g1", change.clone()).unwrap_or_else(|e| panic!("{word} {change}: {e:?}"));
            assert_eq!(reply["moved"][0]["gear"], "g2", "{word}: {reply}");
            let reply = edit(&spur, json!({}), "g2", partner).unwrap_or_else(|e| panic!("{word} on g2: {e:?}"));
            assert_eq!(reply["moved"][0]["gear"], "g2", "{word}: {reply}");
        }
        // a herringbone or double helical gear keeps its face width too
        for kind in ["herringbone", "double_helical"] {
            let g1 = json!({"type": kind});
            assert!(matches!(edit(&g1, json!({}), "g1", json!({"face_width": 12})), Err(EntryError::Invalid(e)) if e.field == "face_width"), "{kind}");
        }
        // a helical pair narrowed until the length its teeth share is too short to overlap enough
        // (m2 z20 20°, addendum 0.5, 10 wide, with a partner 4 wide on its mid-plane): 4.5 wide
        // shares 1.5 mm and is refused, 7 wide shares 4 mm and is accepted
        let short = json!({"type": "helical", "addendum": 0.5});
        let narrow = json!({"own_face_width": true, "face_width": 4});
        let narrowed = edit(&short, narrow.clone(), "g1", json!({"face_width": 4.5}));
        assert!(matches!(&narrowed, Err(EntryError::Invalid(e)) if e.field == "face_width" && e.reason.contains("contact ratio")), "{narrowed:?}");
        edit(&short, narrow, "g1", json!({"face_width": 7})).unwrap();
        // the re-checks of large gears without backlash may cost more than a run: tested with real
        // 400-tooth partners in edit_rules (a_gear_with_too_many_large_partners_is_refused_for_cost)
        // a rack may still change its length (its tooth count) under its pinion
        let rack = json!({"type": "rack", "teeth": 10, "rack_height": 12});
        let mut host = pair(&json!({}), rack.clone());
        execute(&mut host, "create", &with(&rack, json!({"gear_id": "g2", "teeth": 12}))).unwrap();
        let mut host = pair(&json!({}), rack.clone());
        let e = execute(&mut host, "create", &with(&rack, json!({"gear_id": "g2", "module": 2.5})));
        assert!(matches!(e, Err(EntryError::Invalid(e)) if e.field == "module"));
        // no gear may grow into the next one on its shaft: wider, or with a hub towards it
        let touching = json!({"relation": "same_shaft", "module": 1.5, "teeth": 30, "gap": 0});
        for (change, field) in [(json!({"face_width": 12}), "face_width"), (json!({"hub": true, "hub_height": 2}), "hub_height")] {
            assert!(matches!(edit(&spur, touching.clone(), "g1", change), Err(EntryError::Invalid(e)) if e.field == field), "{field}");
        }
        // a gear that only shares a shaft may change its teeth
        let shaft = json!({"relation": "same_shaft", "module": 1.5, "teeth": 30, "gap": 2});
        edit(&json!({}), shaft.clone(), "g1", json!({"teeth": 21})).unwrap();
        let mut host = pair(&json!({}), shaft);
        execute(&mut host, "create", &json!({"gear_id": "g2", "module": 1.5, "teeth": 31})).unwrap();
    }

    /// All the text of a page: its explanation and its picture's labels.
    fn page_text(id: &str) -> String {
        let page = page_of(id);
        let labels = page.picture.iter().filter_map(|i| match i {
            Item::Text { text, .. } => Some(text.as_str()),
            _ => None,
        });
        labels.chain(page.explanation.iter().map(String::as_str)).collect::<Vec<_>>().join("\n")
    }

    /// The pairs the Ring gear and Rack pages draw are pairs Mate makes and accepts: the same
    /// partner functions and checks, and the 2D mesh check clear through one pitch at the drawn
    /// placement.
    #[test]
    fn type_pictures_are_pairs_mate_accepts() {
        use gear_math::internal::{check_internal, ring_partner};
        use gear_math::mesh::PartnerRequest;
        use gear_math::mesh_check::{internal_mesh_gap, rack_mesh_gap, MESH_SAMPLES};
        use gear_math::rack::rack_space_x;
        use gear_math::rack_pair::{check_rack, pinion_for_rack, rack_holds_pinion_both_ways};
        let request = |teeth, centre| PartnerRequest {
            gear_type: None,
            teeth,
            face_width: None,
            centre,
            bore_oversize: 0.2,
            tooth_chamfer: 0.0,
            root_fillet: true,
        };

        let p = types::ring_pair().unwrap();
        // Mate with the pinion picked makes this very ring, and accepts the pair
        assert_eq!(ring_partner(&p.pinion, &request(p.ring.teeth, p.pinion.centre.clone()), p.ring.ring_rim), Ok(p.ring.clone()));
        let pair = check_internal(&p.pinion, &p.ring).unwrap();
        assert!((pair.centre_distance - p.centre_distance).abs() < 1e-12);
        let gap = internal_mesh_gap(&p.pinion, &p.ring, p.centre_distance, 0.0, p.ring_phase, p.position_angle, MESH_SAMPLES);
        assert!(!gap.overlap && gap.min_gap > 0.0, "{gap:?}");

        let r = types::rack_pair().unwrap();
        // Mate with the rack picked makes a pinion of these teeth, and accepts its placement
        let made = pinion_for_rack(&r.rack, &request(r.pinion.teeth, GearSpec::default().centre)).unwrap();
        assert!((cyl_dims(&made).x - cyl_dims(&r.pinion).x).abs() < 1e-12);
        check_rack(&r.pinion, &r.rack).unwrap();
        let shift = rack_space_x(&r.rack, r.rack.teeth / 2) - r.foot;
        assert!(rack_holds_pinion_both_ways(&r.pinion, &r.rack, shift));
        let gap = rack_mesh_gap(&r.pinion, &r.rack, r.pinion_phase, -std::f64::consts::FRAC_PI_2, shift, MESH_SAMPLES);
        assert!(!gap.overlap && gap.min_gap > 0.0, "{gap:?}");
    }

    /// Worm: the section is `thread_section`'s, three threads whose tips are the thread's tip
    /// land (the turntable worm's 0.912203 mm) drawn WORM_SECTION_SCALE times its size; the
    /// numbers the page quotes are the thread's.
    #[test]
    fn worm_page_draws_the_thread_of_gear_math() {
        let spec = types::worm_gear().unwrap();
        let t = gear_math::worm::thread(&spec);
        assert!((t.tip_land - 0.912203).abs() < 1e-6, "{}", t.tip_land);
        // the tip of `thread_section` is the thread's tip land
        let section = gear_math::worm::thread_section(&spec, 0);
        assert!((section[2][1] - section[1][1] - t.tip_land).abs() < 1e-12);
        let page = page_of("worm");
        let tips: Vec<f64> = lines(&page)
            .into_iter()
            .filter(|p| p.len() > 10)
            .flat_map(|p| p.windows(2).map(|w| (w[0], w[1])).collect::<Vec<_>>())
            .filter(|(a, b)| (a[1] - b[1]).abs() < 1e-9 && b[0] > a[0])
            .map(|(a, b)| (b[0] - a[0]) / types::WORM_SECTION_SCALE)
            .filter(|w| (w - 0.912203).abs() < 1e-6)
            .collect();
        assert_eq!(tips.len(), 3, "three thread tips in the section: {tips:?}");
        let text = page_text("worm");
        for words in [
            format!("tip {} mm", num(t.tip_land)),
            format!("gives {} mm", num(t.tip_land)),
            format!("lead {} mm", num(t.lead)),
            format!("lead angle {}°", num(t.lead_angle.to_degrees())),
            format!("pitch diameter {} mm", num(spec.worm_diameter)),
        ] {
            assert!(text.contains(&words), "{text:?} does not say {words:?}");
        }
        // the dialog's worm: module 2 at 25°, as the page says
        assert_eq!((spec.module, spec.pressure_angle_deg), (2.0, 25.0));
        assert!(text.contains(&format!("the m{} worm here", num(spec.module))));
        assert!(text.contains(&format!("Section, {} times", num(types::WORM_SECTION_SCALE))));
        assert!(text.contains(&format!("Side view, {} times", num(types::WORM_SIDE_SCALE))));
        assert!(t.tip_land >= THIN_THREAD_TIP);
    }

    /// Worm drive: the worm and wheel are the ones Mate makes from the dialog's defaults (the
    /// strong wheel), the worm's axis stands at Mate's centre distance from the wheel's centre,
    /// the wheel's mid-plane outline and the worm's section facing it are apart, and the numbers
    /// quoted are the pair's.
    #[test]
    fn worm_drive_picture_is_the_pair_mate_makes() {
        use gear_math::mesh_check::polyline_gap;
        use gear_math::wheel_sections::{strong_wheel_seconds, wheel_tip_radius};
        let w = mate::worm_mate().unwrap();
        let (worm, wheel, reply) = mated(json!({"type": "worm"}), json!({"relation": "worm_drive"}));
        assert_eq!((&worm, &wheel), (&w.worm, &w.wheel));
        assert_eq!(reply["built"], "strong");
        assert!((reply["centre_distance"].as_f64().unwrap() - w.pair.centre_distance).abs() < 1e-9);
        let page = page_of("worm_drive");
        let s = mate::WORM_DRIVE_SCALE;
        let mut closed = outlines(&page, 10);
        closed.sort_by_key(|p| std::cmp::Reverse(p.len()));
        let outline = closed[0].clone();
        let (lo, hi) = outline.iter().fold(([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]), |(lo, hi), p| {
            ([lo[0].min(p[0]), lo[1].min(p[1])], [hi[0].max(p[0]), hi[1].max(p[1])])
        });
        let centre = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
        let far = outline.iter().map(|p| (p[0] - centre[0]).hypot(p[1] - centre[1])).fold(0.0, f64::max);
        assert!((far - wheel_tip_radius(&wheel, 0.0) * s).abs() < 1e-6, "{far}");
        // the worm's axis: the upright construction line right of the wheel
        let axis = page
            .picture
            .iter()
            .find_map(|i| match i {
                Item::Line { points, construction: true } if points.len() == 2 && (points[0][0] - points[1][0]).abs() < 1e-9 && points[0][0] > centre[0] => Some(points[0][0]),
                _ => None,
            })
            .expect("the worm's axis");
        let distance = (axis - centre[0]) / s;
        assert!((distance - reply["centre_distance"].as_f64().unwrap()).abs() < 1e-6, "{distance}");
        assert!(page_text("worm_drive").contains(&format!("centre distance {} mm", num(distance))));
        // the worm's side that faces the wheel: the other closed outline nearest it
        let near = closed[1..3].iter().min_by(|a, b| {
            let left = |p: &Vec<[f64; 2]>| p.iter().map(|q| q[0]).fold(f64::INFINITY, f64::min);
            left(a).total_cmp(&left(b))
        });
        let all = |_: [f64; 2]| true;
        let (gap, crossed) = polyline_gap(&outline, true, near.unwrap(), true, &all, &all);
        assert!(!crossed && gap > 0.0, "gap {gap}, crossed {crossed}");
        let text = page_text("worm_drive");
        for words in [
            format!("here {} : {}", wheel.teeth, worm.worm_starts),
            format!("{} rpm motor gives the wheel {} turns a minute", num(mate::EXAMPLE_MOTOR_RPM), num(mate::EXAMPLE_MOTOR_RPM / reply["ratio"].as_f64().unwrap())),
            format!("about {} s here", strong_wheel_seconds(&wheel)),
            format!("mid-plane, {} times", num(s)),
            format!("worm end on, {} times", num(mate::RIM_SCALE)),
            format!("(here {}°)", num(reply["lead_angle"].as_f64().unwrap())),
        ] {
            assert!(text.contains(&words), "{text:?} does not say {words:?}");
        }
        assert_eq!(reply["ratio"], json!(40.0));
        // the longest strong wheel: the most teeth, built on 5 planes
        let largest = GearSpec { teeth: gear_math::limits::WORM_WHEEL_TEETH_MAX, face_width: 16.0, ..wheel.clone() };
        assert_eq!(gear_math::worm::plane_count(largest.face_width), 5);
        assert_eq!((strong_wheel_seconds(&largest) as f64 / 60.0).round(), mate::strong_wheel_minutes());
        // the turntable is likely to hold, as the page says of it
        assert!(w.pair.lead_angle.to_degrees() < SELF_HOLDING_LEAD_ANGLE);
    }

    /// Editing linked gears says a worm's new diameter or starts rebuild its wheel: Edit of the
    /// worm's pitch diameter or starts on a pair Mate made recalculates the wheel in the same run.
    #[test]
    fn editing_a_worm_thread_rebuilds_its_wheel() {
        use crate::entries::execute;
        assert!(page_text("editing_linked").contains("a worm's new diameter or\nstarts rebuilds its wheel"));
        for change in [json!({"worm_diameter": 24}), json!({"starts": 2})] {
            let mut host = crate::host::FakeHost::default();
            execute(&mut host, "create", &json!({"type": "worm"})).unwrap();
            execute(&mut host, "mate", &json!({"gear_id": "g1", "relation": "worm_drive"})).unwrap();
            let mut params = json!({"gear_id": "g1", "type": "worm"});
            params.as_object_mut().unwrap().extend(change.as_object().unwrap().clone());
            let reply = execute(&mut host, "create", &params).unwrap();
            assert_eq!(reply["rebuilt"], json!(["g2"]), "{change}: {reply}");
        }
    }
}
