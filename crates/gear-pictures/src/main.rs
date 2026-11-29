//! Draws the labelled pictures of the gear types shown in the Create dialog's type choice
//! (`x-solidcraft-image`, docs/superpowers/specs/2026-11-29-gears-dialog-pictures-design.md).
//!
//! The tooth outlines come from the plugin's own mathematics (`gear_math::outline`), so the
//! teeth drawn are the teeth the plugin builds. Each picture is written as SVG (for reading) and
//! rendered to PNG with resvg, using the system's sans-serif font.
//!
//! Usage: `gear-pictures <picture dir> <scratch dir>`: writes `<picture dir>/spur.png` (the
//! package's picture, 1024 x 1024) and, in `<scratch dir>`, `spur.svg` and `spur-400.png` (the
//! same picture at 400 pixels, to judge how it reads when the dialog draws it small).

use gear_math::dims::{cyl_dims, CylDims};
use gear_math::outline::{tooth_segments, Seg};
use gear_math::spec::{Bore, GearSpec, ShiftMode};
use std::f64::consts::{FRAC_PI_2, TAU};
use std::fmt::Write as _;
use std::path::Path;

type P = [f64; 2];

const SIZE: f64 = 1024.0;
const CARD: &str = "#fbfaf7";
const BORDER: &str = "#8b939c";
const INK: &str = "#1d232b";
const MUTED: &str = "#5c6773";
const GEAR_FILL: &str = "#dde4ec";
const PARTNER_FILL: &str = "#efe3cc";
const ACCENT: &str = "#0a5fc4";
const FONT: &str = "Helvetica Neue, Helvetica, Arial, sans-serif";
/// Main labels: 40 px gives a cap height of about 29 px at 1024 (about 11 px at 400).
const LABEL: f64 = 40.0;
const SMALL: f64 = 27.0;

fn add(a: P, b: P) -> P {
    [a[0] + b[0], a[1] + b[1]]
}
fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}
fn scale(a: P, k: f64) -> P {
    [a[0] * k, a[1] * k]
}
fn len(a: P) -> f64 {
    a[0].hypot(a[1])
}
fn unit(a: P) -> P {
    scale(a, 1.0 / len(a))
}
fn polar(r: f64, a: f64) -> P {
    [r * a.cos(), r * a.sin()]
}
fn rotate(p: P, a: f64) -> P {
    let (s, c) = a.sin_cos();
    [p[0] * c - p[1] * s, p[0] * s + p[1] * c]
}

/// The points of one outline piece, in order (arcs every half degree).
fn sample(seg: &Seg) -> Vec<P> {
    match seg {
        Seg::Line { from, to } => vec![*from, *to],
        Seg::Arc { centre, from, to } => {
            let r = len(sub(*from, *centre));
            let a0 = (from[1] - centre[1]).atan2(from[0] - centre[0]);
            let a1 = (to[1] - centre[1]).atan2(to[0] - centre[0]);
            let sweep = (a1 - a0).rem_euclid(TAU);
            let n = ((sweep / 0.5f64.to_radians()).ceil() as usize).max(1);
            (0..=n).map(|i| add(*centre, polar(r, a0 + sweep * i as f64 / n as f64))).collect()
        }
        Seg::Spline { points } => points.clone(),
    }
}

/// One tooth's outline points, centred on angle `at` around `centre`.
fn tooth_points(segs: &[Seg], at: f64, centre: P) -> Vec<P> {
    segs.iter().flat_map(sample).map(|p| add(centre, rotate(p, at))).collect()
}

/// The whole outline of a gear with tooth 0 at angle `rot`.
fn gear_points(d: &CylDims, teeth: u32, fillet: bool, rot: f64) -> Vec<P> {
    let segs = tooth_segments(d, teeth, fillet);
    (0..teeth).flat_map(|k| tooth_points(&segs, rot + k as f64 * TAU / teeth as f64, [0.0, 0.0])).collect()
}

/// A mapping from gear millimetres (y up) to picture pixels (y down).
#[derive(Clone, Copy)]
struct View {
    origin: P,
    px_per_mm: f64,
}

impl View {
    fn at(&self, p: P) -> P {
        [self.origin[0] + self.px_per_mm * p[0], self.origin[1] - self.px_per_mm * p[1]]
    }
    fn path(&self, pts: &[P], close: bool) -> String {
        let mut d = String::new();
        for (i, p) in pts.iter().enumerate() {
            let q = self.at(*p);
            let _ = write!(d, "{}{:.2} {:.2} ", if i == 0 { "M" } else { "L" }, q[0], q[1]);
        }
        if close {
            d.push('Z');
        }
        d
    }
    fn circle(&self, r: f64) -> Vec<P> {
        (0..=720).map(|i| polar(r, i as f64 * TAU / 720.0)).collect()
    }
}

struct Svg {
    body: String,
}

impl Svg {
    fn raw(&mut self, s: &str) {
        self.body.push_str(s);
        self.body.push('\n');
    }
    fn path(&mut self, d: &str, attrs: &str) {
        self.raw(&format!(r#"<path d="{d}" {attrs}/>"#));
    }
    fn line(&mut self, a: P, b: P, attrs: &str) {
        self.raw(&format!(r#"<line x1="{:.2}" y1="{:.2}" x2="{:.2}" y2="{:.2}" {attrs}/>"#, a[0], a[1], b[0], b[1]));
    }
    /// A filled arrowhead with its tip at `tip`, pointing along `dir`.
    fn arrow(&mut self, tip: P, dir: P) {
        let u = unit(dir);
        let n = [-u[1], u[0]];
        let back = sub(tip, scale(u, 20.0));
        let (l, r) = (add(back, scale(n, 7.5)), sub(back, scale(n, 7.5)));
        self.raw(&format!(
            r#"<path d="M{:.2} {:.2} L{:.2} {:.2} L{:.2} {:.2} Z" fill="{ACCENT}"/>"#,
            tip[0], tip[1], l[0], l[1], r[0], r[1]
        ));
    }
    /// A dimension line from `a` to `b` with an arrowhead at each end, pointing outwards.
    fn dim(&mut self, a: P, b: P) {
        self.line(a, b, &format!(r#"stroke="{ACCENT}" stroke-width="3""#));
        self.arrow(a, sub(a, b));
        self.arrow(b, sub(b, a));
    }
    /// A dimension too short for arrows inside: arrows outside, pointing in at `a` and `b`.
    fn dim_outside(&mut self, a: P, b: P, tail: f64) {
        let u = unit(sub(b, a));
        self.line(sub(a, scale(u, tail)), add(b, scale(u, tail)), &format!(r#"stroke="{ACCENT}" stroke-width="3""#));
        self.arrow(a, u);
        self.arrow(b, scale(u, -1.0));
    }
    fn extension(&mut self, a: P, b: P) {
        self.line(a, b, &format!(r#"stroke="{ACCENT}" stroke-width="2""#));
    }
    /// A leader from a label to the point it names, ending in a dot.
    fn leader(&mut self, from: P, to: P) {
        self.line(from, to, &format!(r#"stroke="{INK}" stroke-width="2.5""#));
        self.raw(&format!(r#"<circle cx="{:.2}" cy="{:.2}" r="5" fill="{INK}"/>"#, to[0], to[1]));
    }
    /// Text at baseline point `at`; `anchor` is start, middle or end. A halo of the card colour
    /// keeps it readable where it crosses a line.
    fn text(&mut self, at: P, size: f64, bold: bool, anchor: &str, colour: &str, s: &str) {
        self.raw(&format!(
            r#"<text x="{:.2}" y="{:.2}" font-family="{FONT}" font-size="{size}" font-weight="{}" text-anchor="{anchor}" fill="{colour}" stroke="{CARD}" stroke-width="{}" stroke-linejoin="round" paint-order="stroke">{s}</text>"#,
            at[0],
            at[1],
            if bold { "bold" } else { "normal" },
            if bold { 9 } else { 6 },
        ));
    }
    fn label(&mut self, at: P, anchor: &str, s: &str) {
        self.text(at, LABEL, true, anchor, INK, s);
    }
    fn small(&mut self, at: P, anchor: &str, s: &str) {
        self.text(at, SMALL, false, anchor, MUTED, s);
    }
}

/// The spur gear of the dialog's defaults: module 2, 20 teeth, pressure angle 20°, face width
/// 10, automatic profile shift (none for 20 teeth), round bore of 5, backlash 0.1, root fillet.
fn dialog_spur() -> GearSpec {
    let mut spec = GearSpec { shift: ShiftMode::Auto, ..GearSpec::default() };
    spec.centre.bore = Bore::Round { d: 5.0 };
    spec
}

fn spur() -> String {
    let spec = dialog_spur();
    spec.validate().expect("the dialog's default spur gear is valid");
    let d = cyl_dims(&spec);
    let z = spec.teeth;
    let fillet = spec.print.root_fillet;
    let bore_r = 2.5;
    let mut svg = Svg { body: String::new() };

    // The card: its own light background and a thin border, so it reads on a light or dark dialog.
    svg.raw(&format!(r#"<rect x="3" y="3" width="1018" height="1018" rx="18" fill="{CARD}" stroke="{BORDER}" stroke-width="3"/>"#));

    // Front view.
    let front = View { origin: [262.0, 262.0], px_per_mm: 9.0 };
    let outline = gear_points(&d, z, fillet, FRAC_PI_2);
    let body = format!("{} {}", front.path(&outline, true), front.path(&front.circle(bore_r), true));
    svg.path(&body, &format!(r#"fill="{GEAR_FILL}" fill-rule="evenodd" stroke="{INK}" stroke-width="3" stroke-linejoin="round""#));
    svg.path(&front.path(&front.circle(d.pitch_r), false), &format!(r#"fill="none" stroke="{INK}" stroke-width="2" stroke-dasharray="14 8""#));
    // Tooth numbers, clockwise from the top.
    for k in 0..z {
        let a = FRAC_PI_2 - k as f64 * TAU / z as f64;
        let p = front.at(polar(d.root_r - 2.6, a));
        svg.text([p[0], p[1] + 8.0], 22.0, false, "middle", MUTED, &format!("{}", k + 1));
    }
    // Teeth.
    let tooth_tip = front.at(polar(d.tip_r, 40f64.to_radians()));
    svg.leader([500.0, 108.0], tooth_tip);
    svg.label([506.0, 118.0], "start", &format!("Teeth: {z}"));
    // Bore size: arrows outside the small hole, pointing in.
    let c = front.at([0.0, 0.0]);
    svg.dim_outside([c[0] - bore_r * front.px_per_mm, c[1]], [c[0] + bore_r * front.px_per_mm, c[1]], 34.0);
    svg.label([c[0], c[1] + 68.0], "middle", "Bore size");
    // Module, as the pitch diameter it gives.
    let (pl, pr) = (front.at([-d.pitch_r, 0.0]), front.at([d.pitch_r, 0.0]));
    let dim_y = 494.0;
    svg.extension([pl[0], pl[1] + 6.0], [pl[0], dim_y + 14.0]);
    svg.extension([pr[0], pr[1] + 6.0], [pr[0], dim_y + 14.0]);
    svg.dim([pl[0], dim_y], [pr[0], dim_y]);
    svg.label([c[0], dim_y + 48.0], "middle", &format!("Module: {}", spec.module));
    svg.small([c[0], dim_y + 82.0], "middle", &format!("pitch diameter {} = Module {} × Teeth {z}", 2.0 * d.pitch_r, spec.module));

    // Side view, level with the front view.
    let side_x = 760.0;
    let fw = spec.face_width * front.px_per_mm;
    let (top, bottom) = (c[1] - d.tip_r * front.px_per_mm, c[1] + d.tip_r * front.px_per_mm);
    svg.raw(&format!(
        r#"<rect x="{side_x}" y="{top:.2}" width="{fw}" height="{:.2}" fill="{GEAR_FILL}" stroke="{INK}" stroke-width="3"/>"#,
        bottom - top
    ));
    for y in [c[1] - bore_r * front.px_per_mm, c[1] + bore_r * front.px_per_mm] {
        svg.line([side_x, y], [side_x + fw, y], &format!(r#"stroke="{INK}" stroke-width="2" stroke-dasharray="10 7""#));
    }
    svg.line([side_x - 18.0, c[1]], [side_x + fw + 18.0, c[1]], &format!(r#"stroke="{MUTED}" stroke-width="2" stroke-dasharray="26 6 4 6""#));
    // Below the side view, level with the module's dimension.
    let fw_y = dim_y;
    svg.extension([side_x, bottom + 6.0], [side_x, fw_y + 14.0]);
    svg.extension([side_x + fw, bottom + 6.0], [side_x + fw, fw_y + 14.0]);
    svg.dim([side_x, fw_y], [side_x + fw, fw_y]);
    svg.label([side_x + fw / 2.0, fw_y + 48.0], "middle", "Face width");

    // Inset: a few teeth enlarged, with a tooth of the mating gear to show the backlash. The
    // backlash of 0.1 mm would be a hair's breadth; it is drawn 6 times larger, in both gears.
    let mut big = spec.clone();
    big.print.backlash = 0.6;
    let bd = cyl_dims(&big);
    let (ix0, iy0, ix1, iy1) = (262.0, 604.0, 1000.0, 1000.0);
    let s = 36.0;
    let (wx0, wy1) = (-10.7, 24.6); // window: left and top edges in mm
    let inset = View { origin: [ix0 - s * wx0, iy0 + s * wy1], px_per_mm: s };
    svg.raw(&format!(r#"<clipPath id="inset"><rect x="{ix0}" y="{iy0}" width="{}" height="{}"/></clipPath>"#, ix1 - ix0, iy1 - iy0));
    svg.raw(r#"<g clip-path="url(#inset)">"#);
    let big_outline = gear_points(&bd, z, fillet, FRAC_PI_2);
    svg.path(&inset.path(&big_outline, true), &format!(r#"fill="{GEAR_FILL}" stroke="{INK}" stroke-width="3" stroke-linejoin="round""#));
    // The mating gear: the same gear, centre one pitch diameter above, one tooth drawn, turned
    // until its left flank touches, so the whole gap is on its right.
    let pitch = TAU / z as f64;
    let partner_c = [0.0, 2.0 * bd.pitch_r];
    let turn = -(big.print.backlash / 2.0) / bd.pitch_r;
    let segs = tooth_segments(&bd, z, fillet);
    let one: Vec<Seg> = segs[..segs.len() - 1].to_vec(); // without the root arc to the next tooth
    let partner = tooth_points(&one, 3.0 * FRAC_PI_2 + pitch / 2.0 + turn, partner_c);
    let mut wedge = partner.clone();
    wedge.push(partner_c);
    svg.path(&inset.path(&wedge, true), &format!(r#"fill="{PARTNER_FILL}""#));
    svg.path(&inset.path(&partner, false), &format!(r#"fill="none" stroke="{MUTED}" stroke-width="3" stroke-linejoin="round""#));
    // Pitch circle and tip circle.
    svg.path(&inset.path(&inset.circle(bd.pitch_r), false), &format!(r#"fill="none" stroke="{INK}" stroke-width="2" stroke-dasharray="14 8""#));
    svg.path(&inset.path(&inset.circle(bd.tip_r), false), &format!(r#"fill="none" stroke="{MUTED}" stroke-width="1.5" stroke-dasharray="6 6""#));
    svg.raw("</g>");
    svg.raw(&format!(r#"<rect x="{ix0}" y="{iy0}" width="{}" height="{}" rx="10" fill="none" stroke="{BORDER}" stroke-width="2.5"/>"#, ix1 - ix0, iy1 - iy0));

    // Addendum and dedendum, along the middle of the tooth space left of the second tooth.
    let space = FRAC_PI_2 + 1.5 * pitch;
    let r_at = |r: f64| inset.at(polar(r, space));
    svg.dim(r_at(bd.pitch_r), r_at(bd.tip_r));
    svg.dim(r_at(bd.root_r), r_at(bd.pitch_r));
    let (add_mid, ded_mid) = (r_at((bd.pitch_r + bd.tip_r) / 2.0), r_at((bd.root_r + bd.pitch_r) / 2.0));
    svg.leader([246.0, add_mid[1]], add_mid);
    svg.label([240.0, add_mid[1] + 14.0], "end", "Addendum");
    svg.leader([246.0, ded_mid[1] + 6.0], ded_mid);
    svg.label([240.0, ded_mid[1] + 20.0], "end", "Dedendum");
    // What the dashed circle is (it is also the circle the front view's pitch diameter spans).
    svg.line([40.0, 690.0], [96.0, 690.0], &format!(r#"stroke="{INK}" stroke-width="2.5" stroke-dasharray="14 8""#));
    svg.small([106.0, 699.0], "start", "pitch circle");

    // Pressure angle: at the pitch point of the middle tooth's left flank, between the radius
    // and the flank's tangent.
    let half = bd.tooth_thickness_t / (2.0 * bd.pitch_r);
    let pp = polar(bd.pitch_r, FRAC_PI_2 + half);
    let radial = unit(pp);
    let tangent = rotate(radial, -spec.pressure_angle_deg.to_radians());
    let reach = 4.0;
    let b = inset.at(add(pp, scale(radial, reach)));
    svg.line(inset.at(sub(pp, scale(radial, 0.6))), b, &format!(r#"stroke="{ACCENT}" stroke-width="2.5" stroke-dasharray="10 6""#));
    svg.line(inset.at(sub(pp, scale(tangent, 1.2))), inset.at(add(pp, scale(tangent, reach))), &format!(r#"stroke="{ACCENT}" stroke-width="3""#));
    let arc_r = 3.3;
    let arc: Vec<P> = (0..=24).map(|i| add(pp, scale(rotate(radial, -spec.pressure_angle_deg.to_radians() * i as f64 / 24.0), arc_r))).collect();
    svg.path(&inset.path(&arc, false), &format!(r#"fill="none" stroke="{ACCENT}" stroke-width="3""#));
    let mid = inset.at(add(pp, scale(rotate(radial, -spec.pressure_angle_deg.to_radians() / 2.0), arc_r)));
    svg.text([b[0] - 8.0, b[1] + 26.0], 34.0, true, "end", ACCENT, &format!("{}°", spec.pressure_angle_deg));
    svg.leader([574.0, 696.0], mid);
    svg.label([570.0, 712.0], "end", "Pressure angle");

    // Backlash: the gap between the mating tooth's right flank and the next tooth, on the pitch
    // circle.
    let right_flank = polar(bd.pitch_r, FRAC_PI_2 - pitch + half);
    let gap_mid = polar(bd.pitch_r, FRAC_PI_2 - pitch + half + big.print.backlash / (2.0 * bd.pitch_r));
    let other = polar(bd.pitch_r, FRAC_PI_2 - pitch + half + big.print.backlash / bd.pitch_r);
    svg.dim_outside(inset.at(right_flank), inset.at(other), 30.0);
    svg.leader([828.0, 698.0], inset.at(add(gap_mid, [0.0, 0.45])));
    svg.label([800.0, 656.0], "start", "Backlash");
    svg.small([800.0, 688.0], "start", "gap, drawn larger");

    // Root fillet: the rounding at the root of the tooth left of the middle one, on its right
    // (the first piece of a tooth's outline is the fillet on its clockwise side).
    let fillet_pts: Vec<P> = sample(&segs[0]);
    let f_mid = rotate(fillet_pts[fillet_pts.len() / 2], FRAC_PI_2 + pitch);
    svg.leader([532.0, 944.0], inset.at(f_mid));
    svg.label([540.0, 978.0], "start", "Root fillet");

    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{SIZE}" height="{SIZE}" viewBox="0 0 {SIZE} {SIZE}">
{}</svg>
"#,
        svg.body
    )
}

fn render(svg: &str, size: u32, out: &Path) {
    let mut opt = resvg::usvg::Options::default();
    opt.fontdb_mut().load_system_fonts();
    let tree = resvg::usvg::Tree::from_str(svg, &opt).expect("the drawing is valid SVG");
    let mut pixmap = resvg::tiny_skia::Pixmap::new(size, size).unwrap();
    let k = size as f32 / SIZE as f32;
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(k, k), &mut pixmap.as_mut());
    pixmap.save_png(out).unwrap_or_else(|e| panic!("cannot write {}: {e}", out.display()));
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (pictures, scratch) = match args.as_slice() {
        [_, p, s] => (Path::new(p), Path::new(s)),
        _ => {
            eprintln!("usage: gear-pictures <picture dir> <scratch dir>");
            std::process::exit(2);
        }
    };
    std::fs::create_dir_all(pictures).unwrap();
    std::fs::create_dir_all(scratch).unwrap();
    let svg = spur();
    std::fs::write(scratch.join("spur.svg"), &svg).unwrap();
    render(&svg, 1024, &pictures.join("spur.png"));
    render(&svg, 400, &scratch.join("spur-400.png"));
    println!("wrote {}", pictures.join("spur.png").display());
}
