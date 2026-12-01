//! Start here: a whole gear with its parts named, and how to use the manual.

use gear_math::centre::bore_cut_diameter;
use gear_math::dims::cyl_dims;

use crate::manual::draw::{circle, dialog_default, dimension, gear, label, leader};
use crate::manual::page::{Align, Item, Page, P};

/// The Create dialog's default gear, drawn twice its size: front view centred here, side view beside it.
const SCALE: f64 = 2.0;
const FRONT: P = [-60.0, 18.0];
const SIDE: P = [100.0, 18.0];

fn on(centre: P, radius: f64, deg: f64) -> P {
    let a = deg.to_radians();
    [centre[0] + radius * a.cos(), centre[1] + radius * a.sin()]
}

pub fn start_here() -> Result<Page, String> {
    let spec = dialog_default()?;
    let d = cyl_dims(&spec);
    let (tip, pitch, root) = (d.tip_r * SCALE, d.pitch_r * SCALE, d.root_r * SCALE);
    let bore = bore_cut_diameter(&spec.centre.bore, spec.print.bore_oversize) / 2.0 * SCALE;

    let mut picture = vec![
        gear(&spec, FRONT, SCALE, 0.0),
        circle(FRONT, bore, false),
        circle(FRONT, tip, true),
        circle(FRONT, pitch, true),
        circle(FRONT, root, true),
    ];
    // names on the left, then on the right; the right ones run straight out through the middle
    // of a tooth space (tooth 0 points up, so the spaces lie at 9° + k 18°), clear of the teeth
    let space = 180.0 / spec.teeth as f64;
    let outside = tip + 26.0;
    picture.extend(leader([FRONT[0], FRONT[1] + tip - 1.0], [-118.0, 72.0], "Tooth", Align::Right));
    picture.extend(leader(on(FRONT, tip, 140.0), [-118.0, 54.0], "Tip circle", Align::Right));
    picture.extend(leader(on(FRONT, pitch, 165.0), [-118.0, 30.0], "Pitch circle", Align::Right));
    picture.extend(leader(on(FRONT, root, 3.0 * space), on(FRONT, outside, 3.0 * space), "Root circle", Align::Left));
    picture.extend(leader(on(FRONT, bore, -3.0 * space), on(FRONT, outside, -3.0 * space), "Bore", Align::Left));

    // the same gear seen from the side, its axis upright: tip diameter wide, face width high
    let (half_w, half_h) = (tip, spec.face_width * SCALE / 2.0);
    let (x0, x1, y0, y1) = (SIDE[0] - half_w, SIDE[0] + half_w, SIDE[1] - half_h, SIDE[1] + half_h);
    picture.push(Item::Line { points: vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]], construction: false });
    picture.push(Item::Line { points: vec![[SIDE[0], y0 - 8.0], [SIDE[0], y1 + 8.0]], construction: true });
    picture.push(label("Seen from the side", [SIDE[0], y0 - 13.0], Align::Centre));
    // its label kept well clear of the dimension line
    let face = dimension([x0, y0], [x0, y1], 6.0, &format!("Face width {} mm", crate::manual::page::num(spec.face_width)));
    picture.extend(face.into_iter().map(|item| match item {
        Item::Text { text, at, height, align } => Item::Text { text, at: [at[0] - 2.5, at[1]], height, align },
        other => other,
    }));

    Ok(Page {
        picture,
        explanation: vec![
            format!(
                "A gear is named by its type, module and teeth: this is Spur m{} z{}, drawn twice its size.",
                crate::manual::page::num(spec.module),
                spec.teeth
            ),
            "Pick a topic and press Run to see what a field means and what changing it does.".into(),
            "Every field in Create, Mate and Edit names its page after \"Manual:\".".into(),
            "\"Close the manual\" or building a gear removes this page, unless you built something on it.".into(),
        ],
        see_also: vec!["module", "teeth", "spur", "face_width", "bore", "worm"],
    })
}
