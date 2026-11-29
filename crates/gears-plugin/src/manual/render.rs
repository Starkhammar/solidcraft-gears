//! Draws a laid-out page with host calls: one sketch for its geometry, one for its text, then one
//! view command that turns the camera square onto the page.

use serde_json::{json, Value};

use super::page::{Align, Item, LINE_PITCH, P};
use crate::host::{Host, HostError};

/// How the page faces the reader.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PageView {
    /// The page lies on the world XY plane and the camera looks straight down at it
    /// (`view.apply`): square on and filling the view, if the dialog applies a camera on its first
    /// preview (plan Appendix V2).
    TopCamera,
    /// The page stands square to the default Home direction and the preview asks for Home
    /// (`view.home`, which the dialog applies on its first preview): square on unless the design
    /// has its own Home.
    IsoHome,
}

/// The one switch between the two ways of facing the page.
pub const PAGE_VIEW: PageView = PageView::TopCamera;
/// The pitch of the top view, as `view.top` answers (Appendix V2).
pub const TOP_PITCH: f64 = 1.5707953267948966;
/// The visible height of an orthographic view per mm of camera distance (measured, Appendix V5).
pub const ORTHO_HEIGHT_PER_DISTANCE: f64 = 0.80;
/// The page (360 x 225) with 8 % to spare in a view of 3:2 or wider: max(225, 360 / 1.5) · 1.08 / 0.80.
pub const PAGE_CAMERA_DISTANCE: f64 = 324.0;

/// The plane the page is drawn on, in world coordinates (never a named plane, which is the active
/// component's). The IsoHome directions are the ones checked in SolidCraft (Appendix V6), to 8 places.
#[allow(clippy::approx_constant)]
pub fn page_plane(view: PageView) -> Value {
    match view {
        PageView::TopCamera => json!({"origin": [0, 0, 0], "x_dir": [1, 0, 0], "y_dir": [0, 1, 0]}),
        PageView::IsoHome => json!({
            "origin": [0, 0, 0],
            "x_dir": [0.70710678, 0.70710678, 0],
            "y_dir": [-0.40824829, 0.40824829, 0.81649658]
        }),
    }
}

/// The view command that faces the page.
pub fn view_call(view: PageView) -> (&'static str, Value) {
    match view {
        PageView::TopCamera => (
            "view.apply",
            json!({"camera": {"target": [0, 0, 0], "yaw": 0, "pitch": TOP_PITCH, "distance": PAGE_CAMERA_DISTANCE, "fov": 0}}),
        ),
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
/// LINE_PITCH × height below the one before; then view_call(PAGE_VIEW).
/// Text costs SolidCraft more the more text its sketch already holds: a four-line explanation took
/// 1.9 to 2.5 s in one sketch and 0.14 to 0.3 s a line in sketches of their own (2026-11-29, 0.52.0).
/// Coordinates rounded to 1e-4 mm. Returns the number of host calls made.
pub fn render(host: &mut dyn Host, items: &[Item]) -> Result<u32, HostError> {
    render_as(host, items, PAGE_VIEW)
}

/// [`render`] for either way of facing the page.
pub fn render_as(host: &mut dyn Host, items: &[Item], view: PageView) -> Result<u32, HostError> {
    let mut calls = 0;
    let mut call = |host: &mut dyn Host, command: &str, params: Value| -> Result<(), HostError> {
        calls += 1;
        host.run(command, params).map(|_| ())
    };
    call(host, "sketch.create", json!({"plane": page_plane(view), "name": "Manual Picture"}))?;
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
    call(host, "sketch.create", json!({"plane": page_plane(view), "name": "Manual Text"}))?;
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
            call(host, "sketch.create", json!({"plane": page_plane(view), "name": format!("Manual Text {sketch}")}))?;
            call(host, "sketch.text", text(line, at, *height, *align))?;
            call(host, "sketch.finish", json!({}))?;
        }
    }
    let (command, params) = view_call(view);
    call(host, command, params)?;
    Ok(calls)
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
            let n = render_as(&mut host, &sample(), view).unwrap();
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
                    view_call(view).0,
                ]
            );
            assert_eq!(n, 19);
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
            assert_eq!(c[18].1, view_call(view).1);
        }
        let mut host = FakeHost::previewing();
        assert_eq!(render(&mut host, &sample()).unwrap(), 19);
        assert_eq!(host.calls[0].1["plane"], page_plane(PAGE_VIEW));
    }

    #[test]
    fn coordinates_are_rounded_to_a_tenth_of_a_micrometre() {
        let mut host = FakeHost::previewing();
        render(&mut host, &[Item::Line { points: vec![[1.000049, 2.00005], [1.0 / 3.0, 0.0]], construction: false }]).unwrap();
        assert_eq!(host.calls[1].1["points"], json!([[1.0, 2.0001], [0.3333, 0.0]]));
    }

    #[test]
    #[allow(clippy::approx_constant)]
    fn view_calls_of_both_page_views() {
        assert_eq!(
            view_call(PageView::TopCamera),
            (
                "view.apply",
                json!({"camera": {"target": [0, 0, 0], "yaw": 0, "pitch": 1.5707953267948966, "distance": 324.0, "fov": 0}})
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

    #[test]
    fn camera_frames_the_page() {
        let visible = ORTHO_HEIGHT_PER_DISTANCE * PAGE_CAMERA_DISTANCE;
        assert!(visible >= 1.05 * 225.0);
        assert!(visible >= 1.05 * 360.0 / 1.5);
        assert!(visible <= 1.15 * 240.0);
    }
}
