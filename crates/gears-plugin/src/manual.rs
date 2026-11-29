//! SPIKE: a "Manual" entry that draws one topic's page in the 3D view (its live preview shows the
//! page; Cancel leaves the design as it was). Only the topic "pressure_angle" is drawn.
//!
//! `style`:
//! - "sketch" (default): one sketch with the true tooth outlines, construction circles, the line
//!   of action and sketch text (built-in font, no file access).
//! - "solid": the same, and the three tooth rows and the text extruded 0.5 mm so the preview
//!   tints them as new material.
//! - "picture": `canvas.insert` of `grant:manual/pressure-angle.png` (needs the `file` group and
//!   a folder granted as `manual`; a test of idea A1 only).

use std::f64::consts::{FRAC_PI_2, TAU};

use gear_math::dims::cyl_dims;
use gear_math::outline::{tooth_segments, Seg};
use gear_math::spec::{GearSpec, ShiftMode};
use serde_json::{json, Value};

use crate::entries::EntryError;
use crate::host::Host;

type P = [f64; 2];

fn polar(r: f64, a: f64) -> P {
    [r * a.cos(), r * a.sin()]
}

fn rotate(p: P, a: f64) -> P {
    let (s, c) = a.sin_cos();
    [p[0] * c - p[1] * s, p[0] * s + p[1] * c]
}

/// Points of one outline piece (arcs every 2 degrees, splines thinned to every second point).
fn sample(seg: &Seg) -> Vec<P> {
    match seg {
        Seg::Line { from, to } => vec![*from, *to],
        Seg::Arc { centre, from, to } => {
            let r = ((from[0] - centre[0]).powi(2) + (from[1] - centre[1]).powi(2)).sqrt();
            let a0 = (from[1] - centre[1]).atan2(from[0] - centre[0]);
            let a1 = (to[1] - centre[1]).atan2(to[0] - centre[0]);
            let sweep = (a1 - a0).rem_euclid(TAU);
            let n = ((sweep / 2f64.to_radians()).ceil() as usize).max(1);
            (0..=n)
                .map(|i| {
                    let q = polar(r, a0 + sweep * i as f64 / n as f64);
                    [centre[0] + q[0], centre[1] + q[1]]
                })
                .collect()
        }
        Seg::Spline { points } => {
            let mut v: Vec<P> = points.iter().step_by(2).copied().collect();
            if points.len() % 2 == 0 {
                v.push(*points.last().unwrap());
            }
            v
        }
    }
}

fn r4(p: P) -> P {
    [(p[0] * 1e4).round() / 1e4, (p[1] * 1e4).round() / 1e4]
}

/// The outline of teeth -1, 0 and 1 around the top of a gear centred at `c`, as one chain.
fn tooth_row(spec: &GearSpec, c: P) -> (Vec<P>, f64, f64, f64, f64) {
    let d = cyl_dims(spec);
    let segs = tooth_segments(&d, spec.teeth, spec.print.root_fillet);
    let pitch = TAU / spec.teeth as f64;
    let mut pts: Vec<P> = Vec::new();
    for k in -1i32..=1 {
        let at = FRAC_PI_2 + k as f64 * pitch;
        // the last piece of a tooth is the root arc to the next tooth: keep it except after the last
        let n = if k == 1 { segs.len() - 1 } else { segs.len() };
        for seg in &segs[..n] {
            for p in sample(seg) {
                let q = rotate(p, at);
                let q = r4([c[0] + q[0], c[1] + q[1]]);
                if pts.last().map_or(true, |l| (l[0] - q[0]).abs() > 1e-3 || (l[1] - q[1]).abs() > 1e-3) {
                    pts.push(q);
                }
            }
        }
    }
    (pts, d.pitch_r, d.base_r, d.tip_r, d.root_r)
}

fn arc(host: &mut dyn Host, c: P, r: f64, a0: f64, a1: f64, construction: bool) -> Result<Value, EntryError> {
    let s = r4([c[0] + r * a0.to_radians().cos(), c[1] + r * a0.to_radians().sin()]);
    let e = r4([c[0] + r * a1.to_radians().cos(), c[1] + r * a1.to_radians().sin()]);
    Ok(host.run(
        "sketch.arc.center_point",
        json!({"center": r4(c), "start": s, "end": e, "construction": construction, "connect": false}),
    )?)
}

fn line(host: &mut dyn Host, pts: &[P], construction: bool) -> Result<Value, EntryError> {
    Ok(host.run("sketch.line", json!({"points": pts, "construction": construction, "connect": false}))?)
}

fn text(host: &mut dyn Host, s: &str, at: P, height: f64, align: &str) -> Result<Value, EntryError> {
    Ok(host.run("sketch.text", json!({"text": s, "at": r4(at), "height": height, "align": align}))?)
}

pub fn manual(host: &mut dyn Host, params: &Value) -> Result<Value, EntryError> {
    let style = params["style"].as_str().unwrap_or("sketch");
    let mut calls = 0u32;
    if style == "picture" {
        let r = host.run(
            "canvas.insert",
            json!({"path": "grant:manual/pressure-angle.png", "plane": "XY", "width": 240, "opacity": 1, "name": "Manual: Pressure angle"}),
        )?;
        host.run("view.fit", json!({}))?;
        return Ok(json!({"style": style, "canvas": r, "host_calls": 2}));
    }

    let preview = host.is_preview()?;
    calls += 1;
    host.run("sketch.create", json!({"plane": "XY", "name": "Manual: Pressure angle"}))?;
    calls += 1;

    let angles = [14.5, 20.0, 25.0];
    let spacing = 130.0;
    let mut rows: Vec<Vec<P>> = Vec::new();
    let mut top = 0.0f64;
    for (i, &pa) in angles.iter().enumerate() {
        let spec = GearSpec {
            module: 10.0,
            teeth: 18,
            pressure_angle_deg: pa,
            shift: ShiftMode::None,
            ..GearSpec::default()
        };
        let d = cyl_dims(&spec);
        let c = [(i as f64 - 1.0) * spacing, -d.pitch_r];
        let (pts, rp, rb, rt, _rr) = tooth_row(&spec, c);
        top = top.max(c[1] + rt);
        // the teeth
        line(host, &pts, false)?;
        calls += 1;
        rows.push(pts.clone());
        // pitch circle and base circle, construction
        arc(host, c, rp, 58.0, 122.0, true)?;
        arc(host, c, rb, 58.0, 122.0, true)?;
        calls += 2;
        // the pitch point on tooth 0's right flank, the tangent there and the line of action
        let phi = FRAC_PI_2 - d.tooth_thickness_t / (2.0 * rp);
        let u = [phi.cos(), phi.sin()];
        let t = [phi.sin(), -phi.cos()];
        let p = [c[0] + rp * u[0], c[1] + rp * u[1]];
        let a = pa.to_radians();
        let dir = [t[0] * a.cos() - u[0] * a.sin(), t[1] * a.cos() - u[1] * a.sin()];
        let l = 45.0;
        line(host, &[r4([p[0] - l * t[0], p[1] - l * t[1]]), r4([p[0] + l * t[0], p[1] + l * t[1]])], true)?;
        line(host, &[r4([p[0] - l * dir[0], p[1] - l * dir[1]]), r4([p[0] + l * dir[0], p[1] + l * dir[1]])], false)?;
        // the angle between them, and its value beside it
        let ta = t[1].atan2(t[0]).to_degrees();
        arc(host, p, 30.0, ta - pa, ta, false)?;
        calls += 3;
        text(host, &format!("{pa}°"), [p[0] + 33.0, p[1] - 9.0], 5.0, "left")?;
        text(host, &format!("{pa}°"), [c[0], 38.0], 12.0, "center")?;
        calls += 2;
    }
    let _ = top;
    text(host, "Pressure angle", [0.0, 70.0], 16.0, "center")?;
    text(
        host,
        "The angle between the line along which the teeth push (black) and the tangent to the pitch circle (orange).\n\
         A larger angle gives wider, stronger tooth roots, but pushes the shafts apart harder. 20° is the standard.",
        [0.0, -48.0],
        5.0,
        "center",
    )?;
    calls += 2;
    let fin = host.run("sketch.finish", json!({}))?;
    calls += 1;

    let mut bodies = Value::Null;
    if style == "solid" {
        // a thin plate under each row of teeth (closed through the gear centre), 0.5 mm
        host.run("sketch.create", json!({"plane": {"origin": [0, 0, -0.6], "x_dir": [1, 0, 0], "y_dir": [0, 1, 0]}, "name": "Manual: plates"}))?;
        calls += 1;
        for pts in rows.iter() {

            let cy = -36.0;
            let mut closed = pts.clone();
            let first = pts[0];
            let last = *pts.last().unwrap();
            closed.push(r4([last[0], cy]));
            closed.push(r4([first[0], cy]));
            closed.push(first);
            host.run("sketch.line", json!({"points": closed}))?;
            calls += 1;
        }
        host.run("sketch.finish", json!({}))?;
        let r = host.run("solid.extrude", json!({"sketch": "Manual: plates", "distance": 0.5, "operation": "new", "name": "Manual: plates"}))?;
        calls += 2;
        bodies = r["created_bodies"].clone();
    }
    host.run("view.fit", json!({}))?;
    calls += 1;
    Ok(json!({"style": style, "preview": preview, "profiles": fin["profiles"], "bodies": bodies, "host_calls": calls}))
}
