//! A manual page as plain data, its fixed layout and the room each item takes. Lengths in page mm,
//! x right and y up; every page has the same frame, so the camera of the first page suits all.

/// A point on the page.
pub type P = [f64; 2];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Align {
    Left,
    Centre,
    Right,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    /// A polyline; closed when the last point equals the first.
    Line { points: Vec<P>, construction: bool },
    /// Counter-clockwise from `from_deg` to `to_deg`.
    Arc { centre: P, radius: f64, from_deg: f64, to_deg: f64, construction: bool },
    Circle { centre: P, radius: f64, construction: bool },
    /// `at` is where the top of the first line's capitals meets the alignment edge (`vertical_align: "top"`).
    Text { text: String, at: P, height: f64, align: Align },
}

/// An axis-aligned rectangle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub min: P,
    pub max: P,
}

impl Rect {
    pub fn contains(&self, other: &Rect) -> bool {
        (0..2).all(|i| other.min[i] >= self.min[i] && other.max[i] <= self.max[i])
    }

    pub fn union(&self, other: &Rect) -> Rect {
        Rect {
            min: [self.min[0].min(other.min[0]), self.min[1].min(other.min[1])],
            max: [self.max[0].max(other.max[0]), self.max[1].max(other.max[1])],
        }
    }

    /// Whether the two share more than an edge.
    pub fn overlaps(&self, other: &Rect) -> bool {
        (0..2).all(|i| self.min[i] < other.max[i] && other.min[i] < self.max[i])
    }
}

/// What a topic shows: its picture, the explanation's lines and the ids of related topics.
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub picture: Vec<Item>,
    pub explanation: Vec<String>,
    pub see_also: Vec<&'static str>,
}

/// The page's edge, drawn as a construction frame: 360 x 225 mm (16:10) about the origin.
pub const PAGE: Rect = Rect { min: [-180.0, -112.5], max: [180.0, 112.5] };
/// Where the picture goes, between the title and the explanation.
pub const PICTURE: Rect = Rect { min: [-172.0, -46.0], max: [172.0, 84.0] };
pub const TITLE_HEIGHT: f64 = 12.0;
pub const TITLE_TOP: f64 = 104.0;
pub const TEXT_HEIGHT: f64 = 5.0;
pub const EXPLANATION_TOP: f64 = -54.0;
pub const LABEL_HEIGHT: f64 = 4.0;
pub const SEE_ALSO_HEIGHT: f64 = 4.0;
pub const SEE_ALSO_TOP: f64 = -100.0;
pub const MAX_EXPLANATION_LINES: usize = 4;
pub const MAX_LINE_CHARS: usize = 95;
/// Characters of all a page's text (title, labels, explanation, see also): about 3.5 ms each.
pub const TEXT_CHAR_BUDGET: usize = 520;
/// Estimated advance per character and line pitch, per unit of capital height (measured, Appendix V3).
pub const CHAR_WIDTH: f64 = 0.70;
pub const LINE_PITCH: f64 = 1.75;
/// The characters beyond printable ASCII that the built-in font draws and a page may use.
pub const DRAWABLE_SYMBOLS: &str = "°×·β";

/// The rectangle an item takes. A text's is estimated: CHAR_WIDTH x height per character of its
/// longest line wide, its first line's capitals plus LINE_PITCH x height per further line high.
pub fn item_extent(item: &Item) -> Rect {
    match item {
        Item::Line { points, .. } => points.iter().fold(
            Rect { min: [f64::INFINITY; 2], max: [f64::NEG_INFINITY; 2] },
            |r, p| r.union(&Rect { min: *p, max: *p }),
        ),
        Item::Circle { centre: c, radius: r, .. } => Rect { min: [c[0] - r, c[1] - r], max: [c[0] + r, c[1] + r] },
        Item::Arc { centre: c, radius: r, from_deg, to_deg, .. } => {
            let sweep = (to_deg - from_deg).rem_euclid(360.0);
            let at = |deg: f64| {
                let a = deg.to_radians();
                let p = [c[0] + r * a.cos(), c[1] + r * a.sin()];
                Rect { min: p, max: p }
            };
            let mut rect = at(*from_deg).union(&at(from_deg + sweep));
            // the quarter points the arc passes
            let first = (from_deg / 90.0).ceil() as i64;
            let mut k = first;
            while (k as f64) * 90.0 < from_deg + sweep {
                rect = rect.union(&at(k as f64 * 90.0));
                k += 1;
            }
            rect
        }
        Item::Text { text, at, height, align } => {
            let lines: Vec<&str> = text.split('\n').collect();
            let chars = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0);
            let width = CHAR_WIDTH * height * chars as f64;
            let tall = height + (lines.len() as f64 - 1.0) * LINE_PITCH * height;
            let left = match align {
                Align::Left => at[0],
                Align::Centre => at[0] - width / 2.0,
                Align::Right => at[0] - width,
            };
            Rect { min: [left, at[1] - tall], max: [left + width, at[1]] }
        }
    }
}

/// The whole page: the frame (construction rectangle on PAGE) first, then the picture, the title
/// (centred at [0, TITLE_TOP]), the explanation (one Text, lines joined by '\n', centred at
/// [0, EXPLANATION_TOP]) and "See also: <titles joined by ', '>" (centred at [0, SEE_ALSO_TOP]; left out when empty).
pub fn layout(title: &str, page: &Page, see_also_titles: &[&str]) -> Vec<Item> {
    let (min, max) = (PAGE.min, PAGE.max);
    let mut items = vec![Item::Line {
        points: vec![min, [max[0], min[1]], max, [min[0], max[1]], min],
        construction: true,
    }];
    items.extend(page.picture.iter().cloned());
    items.push(Item::Text { text: title.to_string(), at: [0.0, TITLE_TOP], height: TITLE_HEIGHT, align: Align::Centre });
    items.push(Item::Text {
        text: page.explanation.join("\n"),
        at: [0.0, EXPLANATION_TOP],
        height: TEXT_HEIGHT,
        align: Align::Centre,
    });
    if !see_also_titles.is_empty() {
        items.push(Item::Text {
            text: format!("See also: {}", see_also_titles.join(", ")),
            at: [0.0, SEE_ALSO_TOP],
            height: SEE_ALSO_HEIGHT,
            align: Align::Centre,
        });
    }
    items
}

/// A number as a page shows it: at most 2 decimals, trailing zeros cut ("0.3", "20", "14.5").
pub fn num(x: f64) -> String {
    let s = format!("{x:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" {
        "0".to_string()
    } else {
        s.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn num_formats_as_a_page_shows_it() {
        assert_eq!(num(0.3), "0.3");
        assert_eq!(num(20.0), "20");
        assert_eq!(num(14.5), "14.5");
        assert_eq!(num(-0.6), "-0.6");
        assert_eq!(num(62.83185), "62.83");
        assert_eq!(num(-0.001), "0");
    }

    #[test]
    fn text_extent_follows_alignment() {
        let text = |align| Item::Text { text: "ab\ncd".into(), at: [0.0, 10.0], height: 5.0, align };
        let r = item_extent(&text(Align::Centre));
        let expected = Rect { min: [-3.5, 10.0 - 5.0 - 8.75], max: [3.5, 10.0] };
        for i in 0..2 {
            assert!((r.min[i] - expected.min[i]).abs() < 1e-9 && (r.max[i] - expected.max[i]).abs() < 1e-9, "{r:?}");
        }
        assert!(item_extent(&text(Align::Left)).min[0].abs() < 1e-12);
        assert!(item_extent(&text(Align::Right)).max[0].abs() < 1e-12);
    }

    #[test]
    fn arc_extent_takes_the_quarter_points_it_passes() {
        let arc = Item::Arc { centre: [0.0, 0.0], radius: 10.0, from_deg: 45.0, to_deg: 135.0, construction: false };
        let r = item_extent(&arc);
        assert!((r.max[1] - 10.0).abs() < 1e-9 && (r.min[1] - 10.0 * 45f64.to_radians().sin()).abs() < 1e-9, "{r:?}");
    }

    #[test]
    fn layout_puts_the_frame_first_and_the_texts_last() {
        let line = Item::Line { points: vec![[0.0, 0.0], [1.0, 1.0]], construction: false };
        let circle = Item::Circle { centre: [0.0, 0.0], radius: 3.0, construction: true };
        let page = Page {
            picture: vec![line.clone(), circle.clone()],
            explanation: vec!["One.".into(), "Two.".into()],
            see_also: vec![],
        };
        let items = layout("Title", &page, &["Module", "Teeth"]);
        assert_eq!(
            items[0],
            Item::Line {
                points: vec![[-180.0, -112.5], [180.0, -112.5], [180.0, 112.5], [-180.0, 112.5], [-180.0, -112.5]],
                construction: true
            }
        );
        assert_eq!(items[1], line);
        assert_eq!(items[2], circle);
        assert_eq!(items[3], Item::Text { text: "Title".into(), at: [0.0, 104.0], height: 12.0, align: Align::Centre });
        assert_eq!(items[4], Item::Text { text: "One.\nTwo.".into(), at: [0.0, -54.0], height: 5.0, align: Align::Centre });
        assert_eq!(
            items[5],
            Item::Text { text: "See also: Module, Teeth".into(), at: [0.0, -100.0], height: 4.0, align: Align::Centre }
        );
        assert_eq!(items.len(), 6);
        assert_eq!(layout("Title", &page, &[]).len(), 5);
    }
}
