//! The manual's topics: the one list the dialog's Topic choice is made from (a test compares it
//! with the manifest), in dropdown order.

mod centre;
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
    Topic { id: "start_here", title: "Start here", group: Group::Start, page: || Ok(start::start_here()) },
    Topic { id: "spur", title: "Spur gear", group: Group::GearTypes, page: types::spur },
    Topic { id: "helical", title: "Helical gear", group: Group::GearTypes, page: types::helical },
    Topic { id: "herringbone", title: "Herringbone gear", group: Group::GearTypes, page: types::herringbone },
    Topic { id: "double_helical", title: "Double helical gear", group: Group::GearTypes, page: types::double_helical },
    Topic { id: "ring", title: "Ring gear", group: Group::GearTypes, page: types::ring_gear },
    Topic { id: "rack", title: "Rack", group: Group::GearTypes, page: types::rack_gear },
    Topic { id: "module", title: "Module", group: Group::Teeth, page: || Ok(teeth::module()) },
    Topic { id: "teeth", title: "Teeth", group: Group::Teeth, page: || Ok(teeth::teeth()) },
    Topic { id: "pressure_angle", title: "Pressure angle", group: Group::Teeth, page: || Ok(teeth::pressure_angle()) },
    Topic { id: "addendum_dedendum", title: "Addendum and dedendum", group: Group::Teeth, page: || Ok(teeth::addendum_dedendum()) },
    Topic { id: "profile_shift", title: "Profile shift", group: Group::Teeth, page: || Ok(teeth::profile_shift()) },
    Topic { id: "backlash", title: "Backlash", group: Group::Teeth, page: || Ok(teeth::backlash()) },
    Topic { id: "root_fillet", title: "Root fillet", group: Group::Teeth, page: || Ok(teeth::root_fillet()) },
    Topic { id: "tooth_chamfer", title: "Tooth chamfer", group: Group::Teeth, page: || Ok(teeth::tooth_chamfer()) },
    Topic { id: "face_width", title: "Face width", group: Group::SizeAndShape, page: || Ok(size::face_width()) },
    Topic { id: "helix", title: "Helix angle and hand", group: Group::SizeAndShape, page: || Ok(size::helix()) },
    Topic { id: "groove_width", title: "Groove width", group: Group::SizeAndShape, page: || Ok(size::groove_width()) },
    Topic { id: "ring_rim", title: "Ring rim", group: Group::SizeAndShape, page: || Ok(size::ring_rim()) },
    Topic { id: "rack_size", title: "Rack height and length", group: Group::SizeAndShape, page: || Ok(size::rack_size()) },
    Topic { id: "position", title: "Position and axis", group: Group::SizeAndShape, page: || Ok(size::position()) },
    Topic { id: "bore", title: "Bore", group: Group::Centre, page: centre::bore },
    Topic { id: "keyway", title: "Keyway", group: Group::Centre, page: centre::keyway },
    Topic { id: "hub", title: "Hub, set screw and nut trap", group: Group::Centre, page: centre::hub },
    Topic { id: "body", title: "Body: solid, spokes, holes", group: Group::Centre, page: centre::body },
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
    use gear_math::limits::{RING_TEETH_MIN, SMALL_MODULE, TEETH_MAX, TEETH_MIN};
    use gear_math::limits::{FACE_WIDTH_MAX, GROOVE_WIDTH_MIN, HELIX_ANGLE_MAX, ROW_WIDTH_MIN, THIN_FACE};
    use gear_math::limits::{RACK_OVER_TEETH, RACK_TEETH_MAX, RACK_TEETH_MIN};
    use gear_math::limits::{BODY_COUNT_MAX, BODY_COUNT_MIN, BORE_OVERSIZE_MAX, HUB_OVER_BORE, KEYWAY_HUB_MARGIN};
    use gear_math::limits::{NUT_WALL_EXTRA, SET_SCREW_HUB_EXTRA};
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
            ("teeth", least_undercut_free_teeth().to_string()),
            ("addendum_dedendum", num(ADDENDUM_MAX)),
            ("addendum_dedendum", format!("addendum + {}", num(DEDENDUM_OVER_ADDENDUM))),
            ("addendum_dedendum", num(DEDENDUM_MAX)),
            ("profile_shift", format!("{} to {}", num(SHIFT_MIN), num(SHIFT_MAX))),
            ("profile_shift", least_undercut_free_teeth().to_string()),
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
            ("ring", format!("{} to {} teeth", RING_TEETH_MIN, TEETH_MAX)),
            ("rack", format!("{} to {} teeth", RACK_TEETH_MIN, RACK_TEETH_MAX)),
            ("rack", format!("{} mm", num(MAX_TIP_DIAMETER))),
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
        all
    }

    /// The Body page says a rim is at least one module: `validate_root_circle`'s rule, which has
    /// no constant of its own.
    #[test]
    fn body_rim_rule_is_one_module() {
        let spoked = |rim_thickness| {
            let mut s = GearSpec { teeth: 40, ..dialog_default() };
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
        let spec = GearSpec { teeth: 40, ..dialog_default() };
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
        let ring = |ring_rim| GearSpec { gear_type: GearType::Ring, teeth: 40, ring_rim, ..dialog_default() };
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

    /// The Ring gear page says 10 to 400 teeth: `validate_ring`'s range, whose upper end is the
    /// wheels' TEETH_MAX (limits.rs ties only the lower end).
    #[test]
    fn ring_teeth_end_at_teeth_max() {
        let ring = |teeth| GearSpec { gear_type: GearType::Ring, teeth, module: 1.0, ring_rim: 5.0, ..GearSpec::default() };
        assert_eq!(ring(TEETH_MAX).validate(), Ok(()));
        assert_eq!(ring(TEETH_MAX + 1).validate().unwrap_err().field, "teeth");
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
        // Rack: the rack (4 points a tooth and 5 more) and the pinion above it, apart
        let rack_page = page_of("rack");
        let shapes = outlines(&rack_page, 20);
        let rack: Vec<&Vec<[f64; 2]>> = shapes.iter().filter(|p| p.len() == 4 * 12 + 5).collect();
        let pinion: Vec<&Vec<[f64; 2]>> = shapes.iter().filter(|p| p.len() > 100).collect();
        assert_eq!((rack.len(), pinion.len()), (1, 1));
        let (gap, crossed) = gear_math::mesh_check::polyline_gap(pinion[0], true, rack[0], true, &all, &all);
        assert!(!crossed && gap > 0.0, "rack: gap {gap}, crossed {crossed}");
        assert!(pinion[0].iter().all(|p| !inside(*p, rack[0])));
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
}
