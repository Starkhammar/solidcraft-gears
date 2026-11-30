//! Draws a laid-out page with host calls: one sketch for its geometry, one for its short texts and
//! one per explanation line; and gives the view command that turns the camera square onto the page.

use serde_json::{json, Value};

use super::page::{Align, Item, LINE_PITCH, P, PAGE};
use super::shown::{DrawnSketch, PageNames};
use crate::host::{Host, HostError, HostErrorKind};

/// How the page faces the reader.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PageView {
    /// The page lies on the world XY plane and the camera looks straight down at it
    /// (`view.apply`, [`page_camera`]): square on, clear of the app's panels. A kept plugin run's
    /// `view.apply` moves the app's camera (0.52.0, commands.md).
    TopCamera,
    /// The fallback: the page stands square to the default Home direction and the run asks for
    /// Home (`view.home`): square on unless the design has its own Home.
    IsoHome,
}

/// The one switch between the two ways of facing the page.
pub const PAGE_VIEW: PageView = PageView::TopCamera;
/// The pitch of the top view, as `view.top` answers (Appendix V2).
pub const TOP_PITCH: f64 = 1.5707953267948966;
/// The visible height of an orthographic view per mm of camera distance (measured, Appendix V5).
pub const ORTHO_HEIGHT_PER_DISTANCE: f64 = 0.80;

/// Where the page must fall in the app's 3D view: the one set of constants the camera is made
/// from. Measured on the owner's window (SolidCraft 0.52.0, 2692 x 1626 pixels, 2026-11-30): the
/// ribbon covers about the top 20 % of the view, the Browser panel the left 19 % (down to about
/// 85 % of the height when expanded), the History bar the bottom 7 % and the view cube the top
/// right corner (from about x 91 %), and a floating view toolbar sits at the bottom centre (about
/// y 89 % to 93 %). The page frame is placed inside x 22 % to 90 % and y 23 % to 87 % (fractions
/// of the view's width and height, y from the top), with [`FRAMING_SPARE`] to spare.
pub mod framing {
    /// The view's width over its height (2692 / 1626).
    pub const VIEW_ASPECT: f64 = 2692.0 / 1626.0;
    /// The free part of the view, as fractions of its width (x, from the left) and height (y,
    /// from the top).
    pub const FREE_X: [f64; 2] = [0.22, 0.90];
    pub const FREE_Y: [f64; 2] = [0.23, 0.87];
    /// How much larger than the page the camera's free part is: 4 %.
    pub const FRAMING_SPARE: f64 = 1.04;
}

/// The top camera that puts the page frame, centred in the free part of the view, as large as
/// it fits there with [`framing::FRAMING_SPARE`] to spare: the visible height H is the larger of
/// what the page's height and its width need, the distance H / 0.80, and the target is moved off
/// the page's centre by the free part's centre's offset from the view's centre (the target is
/// what the view's centre shows; x right and y up on the page, as the top view shows it).
pub fn page_camera() -> (f64, [f64; 2]) {
    use framing::*;
    let (w, h) = (PAGE.max[0] - PAGE.min[0], PAGE.max[1] - PAGE.min[1]);
    let (fw, fh) = (FREE_X[1] - FREE_X[0], FREE_Y[1] - FREE_Y[0]);
    let visible_h = (h / fh).max(w / (fw * VIEW_ASPECT)) * FRAMING_SPARE;
    let visible_w = visible_h * VIEW_ASPECT;
    let centre = [(PAGE.min[0] + PAGE.max[0]) / 2.0, (PAGE.min[1] + PAGE.max[1]) / 2.0];
    let free_centre = [(FREE_X[0] + FREE_X[1]) / 2.0 - 0.5, (FREE_Y[0] + FREE_Y[1]) / 2.0 - 0.5];
    let target = [centre[0] - free_centre[0] * visible_w, centre[1] + free_centre[1] * visible_h];
    (r4(visible_h / ORTHO_HEIGHT_PER_DISTANCE), [r4(target[0]), r4(target[1])])
}

/// The plane the page is drawn on, in world coordinates (never a named plane, which is the active
/// component's). The IsoHome directions are the ones checked in SolidCraft (Appendix V6), to 8 places.
pub fn page_plane(view: PageView) -> Value {
    page_plane_at(view, [0.0, 0.0])
}

/// [`page_plane`] moved by `by` in world x and y (beside the design's bodies, [`super::place`]).
#[allow(clippy::approx_constant)]
pub fn page_plane_at(view: PageView, by: [f64; 2]) -> Value {
    let mut plane = match view {
        PageView::TopCamera => json!({"origin": [0, 0, 0], "x_dir": [1, 0, 0], "y_dir": [0, 1, 0]}),
        PageView::IsoHome => json!({
            "origin": [0, 0, 0],
            "x_dir": [0.70710678, 0.70710678, 0],
            "y_dir": [-0.40824829, 0.40824829, 0.81649658]
        }),
    };
    if by != [0.0, 0.0] {
        plane["origin"] = json!([r4(by[0]), r4(by[1]), 0.0]);
    }
    plane
}

/// The view command that faces the page.
pub fn view_call(view: PageView) -> (&'static str, Value) {
    view_call_at(view, [0.0, 0.0])
}

/// [`view_call`] for the page moved by `by`: the camera's target moves with it, so the page is
/// framed exactly as at the origin. Home frames whatever the design holds.
pub fn view_call_at(view: PageView, by: [f64; 2]) -> (&'static str, Value) {
    match view {
        PageView::TopCamera => {
            let (distance, [x, y]) = page_camera();
            let target = [r4(x + by[0]), r4(y + by[1])];
            ("view.apply", json!({"camera": {"target": [target[0], target[1], 0.0], "yaw": 0, "pitch": TOP_PITCH, "distance": distance, "fov": 0}}))
        }
        PageView::IsoHome => ("view.home", json!({})),
    }
}

fn r4(x: f64) -> f64 {
    (x * 1e4).round() / 1e4
}

fn pt(p: P) -> [f64; 2] {
    [r4(p[0]), r4(p[1])]
}

fn on_circle(centre: P, radius: f64, deg: f64) -> [f64; 2] {
    let a = deg.to_radians();
    pt([centre[0] + radius * a.cos(), centre[1] + radius * a.sin()])
}

/// Sketch "Manual Picture" on page_plane(PAGE_VIEW) with every Line/Arc/Circle (one call each:
/// sketch.line {points, construction, connect: false}, sketch.arc.center_point {center, start, end,
/// construction, connect: false}, sketch.circle.center {center, radius, construction}), finish;
/// sketch "Manual Text" on the same plane with every one-line Text (sketch.text {text, at, height,
/// align: "left"|"center"|"right", vertical_align: "top"}), finish; then each line of a text of
/// several lines (the explanation) in a sketch of its own, "Manual Text 2", "Manual Text 3", …, set
/// LINE_PITCH × height below the one before.
/// Text costs SolidCraft more the more text its sketch already holds: a four-line explanation took
/// 1.9 to 2.5 s in one sketch and 0.14 to 0.3 s a line in sketches of their own (2026-11-29, 0.52.0).
/// Coordinates rounded to 1e-4 mm. Returns the sketches made, with the timeline ids
/// `sketch.create` gave them, in order (the view command is not called: [`view_call`]).
pub fn render(host: &mut dyn Host, items: &[Item], names: PageNames, by: [f64; 2]) -> Result<Vec<DrawnSketch>, HostError> {
    render_as(host, items, PAGE_VIEW, names, by)
}

/// How many sketches [`render`] makes of `items`: the picture, the short texts, and one per line
/// of each text of several lines.
pub fn sketch_count(items: &[Item]) -> usize {
    2 + items
        .iter()
        .filter_map(|i| match i {
            Item::Text { text, .. } if text.contains('\n') => Some(text.split('\n').count()),
            _ => None,
        })
        .sum::<usize>()
}

fn create(host: &mut dyn Host, plane: &Value, name: String, made: &mut Vec<DrawnSketch>) -> Result<(), HostError> {
    let reply = host.run("sketch.create", json!({"plane": plane, "name": name}))?;
    let id = reply["sketch"].as_u64().ok_or_else(|| HostError {
        kind: HostErrorKind::Other,
        message: format!("sketch.create replied without the sketch's id: {reply}"),
    })?;
    made.push(DrawnSketch { id, name });
    Ok(())
}

/// [`render`] for either way of facing the page.
pub fn render_as(host: &mut dyn Host, items: &[Item], view: PageView, names: PageNames, by: [f64; 2]) -> Result<Vec<DrawnSketch>, HostError> {
    let plane = page_plane_at(view, by);
    let mut made = Vec::new();
    let call = |host: &mut dyn Host, command: &str, params: Value| -> Result<(), HostError> { host.run(command, params).map(|_| ()) };
    create(host, &plane, names.picture(), &mut made)?;
    for item in items {
        match item {
            Item::Line { points, construction } => {
                let points: Vec<[f64; 2]> = points.iter().map(|p| pt(*p)).collect();
                call(host, "sketch.line", json!({"points": points, "construction": construction, "connect": false}))?
            }
            Item::Arc { centre, radius, from_deg, to_deg, construction } => call(
                host,
                "sketch.arc.center_point",
                json!({
                    "center": pt(*centre),
                    "start": on_circle(*centre, *radius, *from_deg),
                    "end": on_circle(*centre, *radius, *to_deg),
                    "construction": construction,
                    "connect": false
                }),
            )?,
            Item::Circle { centre, radius, construction } => call(
                host,
                "sketch.circle.center",
                json!({"center": pt(*centre), "radius": r4(*radius), "construction": construction}),
            )?,
            Item::Text { .. } => {}
        }
    }
    call(host, "sketch.finish", json!({}))?;
    let text = |text: &str, at: P, height: f64, align: Align| {
        let align = match align {
            Align::Left => "left",
            Align::Centre => "center",
            Align::Right => "right",
        };
        json!({"text": text, "at": pt(at), "height": height, "align": align, "vertical_align": "top"})
    };
    create(host, &plane, names.text(1), &mut made)?;
    for item in items {
        if let Item::Text { text: t, at, height, align } = item {
            if !t.contains('\n') {
                call(host, "sketch.text", text(t, *at, *height, *align))?;
            }
        }
    }
    call(host, "sketch.finish", json!({}))?;
    let mut sketch = 1;
    for item in items {
        let Item::Text { text: t, at, height, align } = item else { continue };
        if !t.contains('\n') {
            continue;
        }
        for (k, line) in t.split('\n').enumerate() {
            sketch += 1;
            let at = [at[0], at[1] - k as f64 * LINE_PITCH * height];
            create(host, &plane, names.text(sketch), &mut made)?;
            call(host, "sketch.text", text(line, at, *height, *align))?;
            call(host, "sketch.finish", json!({}))?;
        }
    }
    Ok(made)
}

#[cfg(test)]
mod tests {
    use super::super::page::{layout, Page};
    use super::*;
    use crate::host::FakeHost;

    fn sample() -> Vec<Item> {
        let page = Page {
            picture: vec![
                Item::Line { points: vec![[0.0, 0.0], [10.0, 0.0]], construction: false },
                Item::Line { points: vec![[0.0, 0.0], [0.0, 10.0]], construction: true },
                Item::Arc { centre: [0.0, 0.0], radius: 5.0, from_deg: 0.0, to_deg: 90.0, construction: true },
                Item::Circle { centre: [1.0, 2.0], radius: 3.0, construction: false },
                super::super::draw::label("Pitch circle", [20.0, 20.0], Align::Left),
            ],
            explanation: vec!["One.".into(), "Two.".into()],
            see_also: vec!["pressure_angle"],
        };
        layout("Title", &page, &["Pressure angle"])
    }

    fn names(host: &FakeHost) -> Vec<&str> {
        host.calls.iter().map(|(c, _)| c.as_str()).collect()
    }

    #[test]
    fn render_issues_one_call_per_item_and_a_sketch_per_explanation_line() {
        for view in [PageView::TopCamera, PageView::IsoHome] {
            let mut host = FakeHost::previewing();
            let n = render_as(&mut host, &sample(), view, PageNames { series: 1 }, [0.0, 0.0]).unwrap();
            assert_eq!(
                names(&host),
                [
                    "sketch.create",
                    "sketch.line",
                    "sketch.line",
                    "sketch.line",
                    "sketch.arc.center_point",
                    "sketch.circle.center",
                    "sketch.finish",
                    "sketch.create",
                    "sketch.text",
                    "sketch.text",
                    "sketch.text",
                    "sketch.finish",
                    "sketch.create",
                    "sketch.text",
                    "sketch.finish",
                    "sketch.create",
                    "sketch.text",
                    "sketch.finish",
                ]
            );
            let names: Vec<(u64, &str)> = n.iter().map(|s| (s.id, s.name.as_str())).collect();
            assert_eq!(names, [(1, "Manual Picture"), (2, "Manual Text"), (3, "Manual Text 2"), (4, "Manual Text 3")]);
            let c = &host.calls;
            assert_eq!(c[0].1, json!({"plane": page_plane(view), "name": "Manual Picture"}));
            assert_eq!(c[7].1, json!({"plane": page_plane(view), "name": "Manual Text"}));
            assert_eq!(c[2].1, json!({"points": [[0.0, 0.0], [10.0, 0.0]], "construction": false, "connect": false}));
            assert_eq!(
                c[4].1,
                json!({"center": [0.0, 0.0], "start": [5.0, 0.0], "end": [0.0, 5.0], "construction": true, "connect": false})
            );
            assert_eq!(c[5].1, json!({"center": [1.0, 2.0], "radius": 3.0, "construction": false}));
            assert_eq!(
                c[8].1,
                json!({"text": "Pitch circle", "at": [20.0, 20.0], "height": 4.0, "align": "left", "vertical_align": "top"})
            );
            assert_eq!(c[9].1["text"], "Title");
            assert_eq!(c[10].1["text"], "See also: Pressure angle");
            // the explanation, a line per sketch, each LINE_PITCH × 5 mm below the one before
            assert_eq!(c[12].1, json!({"plane": page_plane(view), "name": "Manual Text 2"}));
            assert_eq!(
                c[13].1,
                json!({"text": "One.", "at": [0.0, -54.0], "height": 5.0, "align": "center", "vertical_align": "top"})
            );
            assert_eq!(c[15].1["name"], "Manual Text 3");
            assert_eq!(
                c[16].1,
                json!({"text": "Two.", "at": [0.0, -62.75], "height": 5.0, "align": "center", "vertical_align": "top"})
            );
            assert!(host.calls.iter().filter(|(c, _)| c == "sketch.text").all(|(_, p)| p["vertical_align"] == "top"));
        }
        let mut host = FakeHost::previewing();
        assert_eq!(render(&mut host, &sample(), PageNames { series: 1 }, [0.0, 0.0]).unwrap().len(), 4);
        assert_eq!(host.calls[0].1["plane"], page_plane(PAGE_VIEW));
    }

    #[test]
    fn coordinates_are_rounded_to_a_tenth_of_a_micrometre() {
        let mut host = FakeHost::previewing();
        render(&mut host, &[Item::Line { points: vec![[1.000049, 2.00005], [1.0 / 3.0, 0.0]], construction: false }], PageNames { series: 1 }, [0.0, 0.0]).unwrap();
        assert_eq!(host.calls[1].1["points"], json!([[1.0, 2.0001], [0.3333, 0.0]]));
    }

    #[test]
    #[allow(clippy::approx_constant)]
    fn view_calls_of_both_page_views() {
        assert_eq!(
            view_call(PageView::TopCamera),
            (
                "view.apply",
                json!({"camera": {"target": [-36.3196, 18.2813, 0.0], "yaw": 0, "pitch": 1.5707953267948966, "distance": 457.0313, "fov": 0}})
            )
        );
        assert_eq!(view_call(PageView::IsoHome), ("view.home", json!({})));
        assert_eq!(page_plane(PageView::TopCamera), json!({"origin": [0, 0, 0], "x_dir": [1, 0, 0], "y_dir": [0, 1, 0]}));
        assert_eq!(
            page_plane(PageView::IsoHome),
            json!({"origin": [0, 0, 0], "x_dir": [0.70710678, 0.70710678, 0], "y_dir": [-0.40824829, 0.40824829, 0.81649658]})
        );
    }

    #[test]
    fn the_iso_page_plane_is_square_to_home() {
        // x_dir and y_dir are unit and square, and x_dir × y_dir points at the eye of view.isometric
        // (yaw -45°, pitch 35.26°: from +x, -y and +z alike), so the page faces the default Home.
        let p = page_plane(PageView::IsoHome);
        let v = |k: &str| -> [f64; 3] { [0, 1, 2].map(|i| p[k][i].as_f64().unwrap()) };
        let (x, y) = (v("x_dir"), v("y_dir"));
        let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        assert!((dot(x, x) - 1.0).abs() < 1e-7 && (dot(y, y) - 1.0).abs() < 1e-7 && dot(x, y).abs() < 1e-7);
        let n = [x[1] * y[2] - x[2] * y[1], x[2] * y[0] - x[0] * y[2], x[0] * y[1] - x[1] * y[0]];
        let s = 1.0 / 3f64.sqrt();
        assert!((dot(n, [s, -s, s]) - 1.0).abs() < 1e-7, "{n:?}");
    }

    /// Where the page frame lands in a view of the window's aspect, as fractions of the view's
    /// width (from the left) and height (from the top), for a top camera of this distance and
    /// target: the visible height is 0.80 × the distance and the target shows at the centre.
    fn frame_in_view(distance: f64, target: [f64; 2]) -> ([f64; 2], [f64; 2]) {
        let h = ORTHO_HEIGHT_PER_DISTANCE * distance;
        let w = h * framing::VIEW_ASPECT;
        let x = |px: f64| 0.5 + (px - target[0]) / w;
        let y = |py: f64| 0.5 - (py - target[1]) / h;
        ([x(PAGE.min[0]), x(PAGE.max[0])], [y(PAGE.max[1]), y(PAGE.min[1])])
    }

    #[test]
    fn the_page_frame_lies_clear_of_the_apps_panels() {
        let (distance, target) = page_camera();
        let (x, y) = frame_in_view(distance, target);
        // inside x 22 % to 90 %, y 23 % to 87 %: clear of the Browser, ribbon, History bar, view
        // toolbar and cube
        assert!(x[0] >= framing::FREE_X[0] && x[1] <= framing::FREE_X[1], "{x:?}");
        assert!(y[0] >= framing::FREE_Y[0] && y[1] <= framing::FREE_Y[1], "{y:?}");
        // centred there, and as large as fits with the 4 % spare: the height fills its band
        assert!(((x[0] + x[1]) / 2.0 - 0.56).abs() < 1e-4 && ((y[0] + y[1]) / 2.0 - 0.55).abs() < 1e-4, "{x:?} {y:?}");
        assert!(((y[1] - y[0]) * framing::FRAMING_SPARE - 0.64).abs() < 1e-4, "{y:?}");
        // the old camera (distance 324 at the origin) put the frame under the ribbon and Browser
        let (x, y) = frame_in_view(324.0, [0.0, 0.0]);
        assert!(x[0] < framing::FREE_X[0] && y[0] < framing::FREE_Y[0]);
    }
}
