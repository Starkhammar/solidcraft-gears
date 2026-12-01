//! The parameters of the Create Gear command: reading the dialog's JSON into a validated spec,
//! and writing a spec back.
//!
//! SolidCraft leaves out the keys of hidden fields, so each optional feature is derived from the
//! field that controls it (`hub`, `bore_type`, `keyway`, ...), never from the presence of the
//! fields that depend on it. A key that is present with the wrong JSON type, or an unknown choice,
//! is an error naming the key; an absent key takes the dialog's default.

use crate::frame::Axis;
use gear_math::spec::{BodyStyle, Bore, Centre, Form, GearSpec, GearType, Hand, Print, SetScrew, ShiftMode, SpecError, WheelKind};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Where the gear sits: the centre of its face and the direction of its axis.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Placement {
    pub origin: [f64; 3],
    pub axis: Axis,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CreateParams {
    pub spec: GearSpec,
    pub placement: Placement,
    pub gear_id: Option<String>,
}

/// A reader over the parameter object. Every getter returns the default for an absent key and a
/// `SpecError` naming the key for a value of the wrong type.
pub(crate) struct Reader<'a>(pub(crate) &'a serde_json::Map<String, Value>);

impl Reader<'_> {
    pub(crate) fn wrong(key: &'static str, expected: &str) -> SpecError {
        SpecError { field: key, reason: format!("{key} must be {expected}") }
    }

    pub(crate) fn number(&self, key: &'static str, default: f64) -> Result<f64, SpecError> {
        match self.0.get(key) {
            None => Ok(default),
            Some(v) => v.as_f64().ok_or_else(|| Self::wrong(key, "a number")),
        }
    }

    pub(crate) fn integer(&self, key: &'static str, default: u32) -> Result<u32, SpecError> {
        let Some(v) = self.0.get(key) else { return Ok(default) };
        let whole = v.as_f64().filter(|n| n.fract() == 0.0).ok_or_else(|| Self::wrong(key, "a whole number"))?;
        if !(0.0..=f64::from(u32::MAX)).contains(&whole) {
            return Err(SpecError { field: key, reason: format!("{key} is out of range") });
        }
        Ok(whole as u32)
    }

    pub(crate) fn boolean(&self, key: &'static str, default: bool) -> Result<bool, SpecError> {
        match self.0.get(key) {
            None => Ok(default),
            Some(v) => v.as_bool().ok_or_else(|| Self::wrong(key, "true or false")),
        }
    }

    /// The value of a choice, which must be one of `options`.
    pub(crate) fn choice(&self, key: &'static str, default: &'static str, options: &[&'static str]) -> Result<&'static str, SpecError> {
        let Some(v) = self.0.get(key) else { return Ok(default) };
        let text = v.as_str().ok_or_else(|| Self::wrong(key, "text"))?;
        options
            .iter()
            .find(|o| **o == text)
            .copied()
            .ok_or_else(|| SpecError { field: key, reason: format!("{key}: unknown value {text:?}") })
    }
}

/// The Centre fields as create reads them. With `allow_same`, `bore_type` may also be "same" (the
/// default then), returned as `true` with `Bore::None` and no keyway: the caller takes the picked
/// gear's.
pub(crate) fn read_centre(r: &Reader, allow_same: bool) -> Result<(Centre, bool), SpecError> {
    let options: &[&'static str] =
        if allow_same { &["same", "none", "round", "d", "hex"] } else { &["none", "round", "d", "hex"] };
    let bore_type = r.choice("bore_type", if allow_same { "same" } else { "round" }, options)?;
    let bore_diameter = r.number("bore_diameter", 5.0)?;
    let d_flat_depth = r.number("d_flat_depth", 0.5)?;
    let keyway = r.boolean("keyway", false)?;
    let keyway_width = r.number("keyway_width", 2.0)?;
    let keyway_depth = r.number("keyway_depth", 1.0)?;
    let hub = r.boolean("hub", false)?;
    let hub_diameter = r.number("hub_diameter", 12.0)?;
    let hub_height = r.number("hub_height", 6.0)?;
    let set_screw = r.choice("set_screw", "none", &["none", "M3", "M4"])?;
    let nut_trap = r.boolean("nut_trap", false)?;
    let body_style = r.choice("body_style", "solid", &["solid", "spokes", "holes"])?;
    let body_count = r.integer("body_count", 5)?;
    let rim_thickness = r.number("rim_thickness", 3.0)?;
    let web_thickness = r.number("web_thickness", 0.0)?;
    let centre = Centre {
        bore: match bore_type {
            "round" => Bore::Round { d: bore_diameter },
            "d" => Bore::D { d: bore_diameter, flat_depth: d_flat_depth },
            "hex" => Bore::Hex { across_flats: bore_diameter },
            _ => Bore::None,
        },
        keyway: (bore_type == "round" && keyway).then_some((keyway_width, keyway_depth)),
        hub: hub.then_some((hub_diameter, hub_height)),
        set_screw: match (hub, set_screw) {
            (true, "M3") => SetScrew::M3,
            (true, "M4") => SetScrew::M4,
            _ => SetScrew::None,
        },
        nut_trap: hub && set_screw != "none" && nut_trap,
        body: match body_style {
            "spokes" => BodyStyle::Spokes { count: body_count },
            "holes" => BodyStyle::Holes { count: body_count },
            _ => BodyStyle::Solid,
        },
        rim_thickness: if body_style == "solid" { 0.0 } else { rim_thickness },
        web_thickness: if body_style == "solid" { 0.0 } else { web_thickness },
    };
    Ok((centre, bore_type == "same"))
}

/// The gear a command acts on: a picked body (by name) or a gear id.
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Body(String),
    Id(String),
}

/// Exactly one of a `gear` pick (one body) and `gear_id`; `missing` is the reason when neither is
/// given.
pub fn read_target(params: &Value, missing: &str) -> Result<Target, SpecError> {
    let invalid = |field, reason: &str| SpecError { field, reason: reason.into() };
    let picks = params.get("gear").and_then(Value::as_array).filter(|p| !p.is_empty());
    let gear_id = match params.get("gear_id") {
        None => None,
        Some(v) => Some(v.as_str().ok_or_else(|| invalid("gear_id", "gear_id must be text"))?),
    };
    match (picks, gear_id) {
        (Some(_), Some(_)) => Err(invalid("gear", "pick a gear or give gear_id, not both")),
        (None, None) => Err(invalid("gear", missing)),
        (None, Some(id)) => Ok(Target::Id(id.to_string())),
        (Some(picks), None) => match picks.as_slice() {
            [pick] if pick["type"] == "body" => pick["name"].as_str().map(|n| Target::Body(n.to_string())),
            _ => None,
        }
        .ok_or_else(|| invalid("gear", "pick one gear body")),
    }
}

/// Reads the Create Gear parameters, applies the dialog's defaults and validates the result.
pub fn parse_create(params: &Value) -> Result<CreateParams, SpecError> {
    let p = read_create(params)?;
    p.spec.validate()?;
    Ok(p)
}

/// The dialog's bore oversize, also what a ring or rack (which has no bore field) keeps.
const BORE_OVERSIZE_DEFAULT: f64 = 0.2;

/// Reads the Create Gear parameters and applies the dialog's defaults, without validating the
/// spec: a key of the wrong type or an unknown choice is still an error. Stored gears are read
/// with this, so a gear saved before a rule was tightened still loads.
pub fn read_create(params: &Value) -> Result<CreateParams, SpecError> {
    let Some(map) = params.as_object() else {
        return Err(SpecError { field: "params", reason: "the parameters must be an object".into() });
    };
    let r = Reader(map);

    // Read every key first, so a wrongly typed one is an error even when its controller hides it.
    let gear_type =
        r.choice("type", "spur", &["spur", "helical", "herringbone", "double_helical", "ring", "rack", "worm", "worm_wheel"])?;
    let form = r.choice("form", "straight", &["straight", "helical", "herringbone"])?;
    let module = r.number("module", 2.0)?;
    // A worm wheel has the turntable's 40 teeth by default.
    let teeth = r.integer("teeth", if gear_type == "worm_wheel" { WORM_WHEEL_TEETH } else { 20 })?;
    // A worm's or worm wheel's pressure angle defaults to 25 (the dialog's conditional default).
    let wormish = matches!(gear_type, "worm" | "worm_wheel");
    let pressure_angle = r.number("pressure_angle", if wormish { WORM_PRESSURE_ANGLE } else { 20.0 })?;
    let face_width = r.number("face_width", 10.0)?;
    let width_given = map.contains_key("face_width");
    let helix_angle = r.number("helix_angle", 20.0)?;
    let hand = r.choice("hand", "right", &["right", "left"])?;
    let groove_width = r.number("groove_width", 3.0)?;
    let shift_mode = r.choice("profile_shift_mode", "auto", &["none", "auto", "manual"])?;
    let profile_shift = r.number("profile_shift", 0.0)?;
    let addendum = r.number("addendum", 1.0)?;
    let dedendum = r.number("dedendum", 1.25)?;
    let ring_rim = r.number("ring_rim", 5.0)?;
    let rack_height = r.number("rack_height", 12.0)?;
    let starts = r.integer("starts", 1)?;
    let worm_diameter = r.number("worm_diameter", 20.0)?;
    let worm_length = r.number("worm_length", 40.0)?;
    let thread_share = r.number("thread_share", 0.45)?;
    let wheel_kind = r.choice("wheel_kind", "strong", &["strong", "plain"])?;

    // The centre keys are read here, where stage 1 read them, so the first bad key reported stays the same.
    let (centre, _) = read_centre(&r, false)?;

    let backlash = r.number("backlash", 0.1)?;
    let bore_oversize = r.number("bore_oversize", BORE_OVERSIZE_DEFAULT)?;
    let tooth_chamfer = r.number("tooth_chamfer", 0.0)?;
    let root_fillet = r.boolean("root_fillet", true)?;

    let origin = [r.number("pos_x", 0.0)?, r.number("pos_y", 0.0)?, r.number("pos_z", 0.0)?];
    let axis = match r.choice("axis", "Z", &["X", "Y", "Z"])? {
        "X" => Axis::X,
        "Y" => Axis::Y,
        _ => Axis::Z,
    };
    let gear_id = match map.get("gear_id") {
        None => None,
        Some(v) => Some(v.as_str().ok_or_else(|| Reader::wrong("gear_id", "text"))?.to_string()),
    };
    let placement = Placement { origin, axis };

    // A worm or worm wheel: no shift, chamfer or body style; its helix is its thread's lead angle.
    if matches!(gear_type, "worm" | "worm_wheel") {
        let worm = gear_type == "worm";
        let lead = gear_math::worm::lead_angle(module, starts, worm_diameter).to_degrees();
        let spec = GearSpec {
            gear_type: if worm { GearType::Worm } else { GearType::WormWheel },
            module,
            // a worm's teeth are its starts, its face width its length
            teeth: if worm { starts } else { teeth },
            pressure_angle_deg: pressure_angle,
            face_width: if worm { worm_length } else { face_width },
            // 0 for a pitch diameter and starts that give no angle (refused by validate on their fields)
            helix_angle_deg: if lead.is_finite() { lead } else { 0.0 },
            hand: if hand == "left" { Hand::Left } else { Hand::Right },
            groove_width: 0.0,
            shift: ShiftMode::None,
            addendum,
            dedendum,
            centre: Centre { body: BodyStyle::Solid, rim_thickness: 0.0, web_thickness: 0.0, ..centre },
            print: Print {
                backlash,
                bore_oversize,
                tooth_chamfer: 0.0,
                // shown only for a plain wheel
                root_fillet: !worm && wheel_kind == "plain" && root_fillet,
            },
            form: Form::Straight,
            ring_rim: 0.0,
            rack_height: 0.0,
            worm_diameter,
            thread_share,
            worm_starts: starts,
            wheel_kind: if wheel_kind == "plain" { WheelKind::Plain } else { WheelKind::Strong },
        };
        // A wheel is as wide as half its worm's tip diameter unless the width is given.
        let spec = if worm || width_given { spec } else { GearSpec { face_width: gear_math::worm::default_wheel_width(&spec), ..spec } };
        return Ok(CreateParams { spec, placement, gear_id });
    }

    // Then derive each feature from its controlling field. A ring or rack shows its tooth form
    // instead of the wheel's centre, shift, chamfer and fillet fields: those take empty values.
    let (ring, rack) = (gear_type == "ring", gear_type == "rack");
    let plain = ring || rack;
    let form = if plain {
        match form {
            "helical" => Form::Helical,
            "herringbone" => Form::Herringbone,
            _ => Form::Straight,
        }
    } else {
        Form::Straight
    };
    // No helix: a spur gear, a straight ring or rack.
    let straight = gear_type == "spur" || (plain && form == Form::Straight);
    let spec = GearSpec {
        gear_type: match gear_type {
            "helical" => GearType::Helical,
            "herringbone" => GearType::Herringbone,
            "double_helical" => GearType::DoubleHelical,
            "ring" => GearType::Ring,
            "rack" => GearType::Rack,
            _ => GearType::Spur,
        },
        module,
        teeth,
        pressure_angle_deg: pressure_angle,
        face_width,
        helix_angle_deg: if straight { 20.0 } else { helix_angle },
        hand: if !straight && hand == "left" { Hand::Left } else { Hand::Right },
        groove_width: if gear_type == "double_helical" { groove_width } else { 0.0 },
        shift: match shift_mode {
            _ if plain => ShiftMode::None,
            "none" => ShiftMode::None,
            "manual" => ShiftMode::Manual(profile_shift),
            _ => ShiftMode::Auto,
        },
        addendum,
        dedendum,
        centre: if plain { GearSpec::default().centre } else { centre },
        print: Print {
            backlash,
            bore_oversize: if plain { BORE_OVERSIZE_DEFAULT } else { bore_oversize },
            tooth_chamfer: if gear_type == "spur" { tooth_chamfer } else { 0.0 },
            root_fillet: root_fillet && !plain,
        },
        form,
        ring_rim: if ring { ring_rim } else { 0.0 },
        rack_height: if rack { rack_height } else { 0.0 },
        worm_diameter: 0.0,
        thread_share: 0.0,
        worm_starts: 0,
        wheel_kind: WheelKind::Strong,
    };
    Ok(CreateParams { spec, placement, gear_id })
}

/// A worm's pressure angle when its key is left out: the create schema's conditional default.
pub(crate) const WORM_PRESSURE_ANGLE: f64 = 25.0;
/// A worm wheel's teeth when none are given: the turntable's ratio 40 : 1.
pub(crate) const WORM_WHEEL_TEETH: u32 = 40;

/// The inverse of [`parse_create`]: the parameters that give `spec` and `placement` back. Like
/// SolidCraft, it leaves out the keys of hidden fields.
pub fn to_params(spec: &GearSpec, placement: &Placement, gear_id: Option<&str>) -> Value {
    let mut p = serde_json::Map::new();
    let mut put = |key: &str, value: Value| {
        p.insert(key.to_string(), value);
    };
    if matches!(spec.gear_type, GearType::Worm | GearType::WormWheel) {
        return worm_params(spec, placement, gear_id);
    }
    let plain = matches!(spec.gear_type, GearType::Ring | GearType::Rack);
    put(
        "type",
        match spec.gear_type {
            GearType::Spur => "spur",
            GearType::Helical => "helical",
            GearType::Herringbone => "herringbone",
            GearType::DoubleHelical => "double_helical",
            GearType::Ring => "ring",
            GearType::Rack => "rack",
            GearType::Worm => "worm",
            GearType::WormWheel => "worm_wheel",
        }
        .into(),
    );
    if plain {
        let form = match spec.form {
            Form::Straight => "straight",
            Form::Helical => "helical",
            Form::Herringbone => "herringbone",
        };
        put("form", form.into());
    }
    put("module", spec.module.into());
    put("teeth", spec.teeth.into());
    put("pressure_angle", spec.pressure_angle_deg.into());
    put("face_width", spec.face_width.into());
    if spec.family() != GearType::Spur {
        put("helix_angle", spec.helix_angle_deg.into());
        put("hand", if spec.hand == Hand::Left { "left" } else { "right" }.into());
    }
    if spec.gear_type == GearType::DoubleHelical {
        put("groove_width", spec.groove_width.into());
    }
    if !plain {
        match spec.shift {
            ShiftMode::None => put("profile_shift_mode", "none".into()),
            ShiftMode::Auto => put("profile_shift_mode", "auto".into()),
            ShiftMode::Manual(x) => {
                put("profile_shift_mode", "manual".into());
                put("profile_shift", x.into());
            }
        }
    }
    put("addendum", spec.addendum.into());
    put("dedendum", spec.dedendum.into());
    match spec.gear_type {
        GearType::Ring => put("ring_rim", spec.ring_rim.into()),
        GearType::Rack => put("rack_height", spec.rack_height.into()),
        _ => {}
    }

    if plain {
        // A ring or rack shows no centre, shift, chamfer or fillet field.
        put("backlash", spec.print.backlash.into());
    } else {
        let c = &spec.centre;
        put_centre(&mut put, c);
        let (style, count) = match c.body {
            BodyStyle::Solid => ("solid", None),
            BodyStyle::Spokes { count } => ("spokes", Some(count)),
            BodyStyle::Holes { count } => ("holes", Some(count)),
        };
        put("body_style", style.into());
        if let Some(count) = count {
            put("body_count", count.into());
            put("rim_thickness", c.rim_thickness.into());
            put("web_thickness", c.web_thickness.into());
        }

        put("backlash", spec.print.backlash.into());
        put("bore_oversize", spec.print.bore_oversize.into());
        if spec.gear_type == GearType::Spur {
            put("tooth_chamfer", spec.print.tooth_chamfer.into());
        }
        put("root_fillet", spec.print.root_fillet.into());
    }

    let [x, y, z] = placement.origin;
    put("pos_x", x.into());
    put("pos_y", y.into());
    put("pos_z", z.into());
    put("axis", format!("{:?}", placement.axis).into());
    if let Some(id) = gear_id {
        put("gear_id", id.into());
    }
    Value::Object(p)
}

/// The bore, keyway and hub keys of `c` (not its body style), as the dialog shows them.
fn put_centre(put: &mut impl FnMut(&str, Value), c: &Centre) {
    match c.bore {
        Bore::None => put("bore_type", "none".into()),
        Bore::Round { d } => {
            put("bore_type", "round".into());
            put("bore_diameter", d.into());
            put("keyway", c.keyway.is_some().into());
        }
        Bore::D { d, flat_depth } => {
            put("bore_type", "d".into());
            put("bore_diameter", d.into());
            put("d_flat_depth", flat_depth.into());
        }
        Bore::Hex { across_flats } => {
            put("bore_type", "hex".into());
            put("bore_diameter", across_flats.into());
        }
    }
    if let Some((width, depth)) = c.keyway {
        put("keyway_width", width.into());
        put("keyway_depth", depth.into());
    }
    put("hub", c.hub.is_some().into());
    if let Some((d, h)) = c.hub {
        put("hub_diameter", d.into());
        put("hub_height", h.into());
        let screw = match c.set_screw {
            SetScrew::None => "none",
            SetScrew::M3 => "M3",
            SetScrew::M4 => "M4",
        };
        put("set_screw", screw.into());
        if c.set_screw != SetScrew::None {
            put("nut_trap", c.nut_trap.into());
        }
    }
}

/// [`to_params`] of a worm or worm wheel: the keys its dialog shows. A worm: `type`, `module`,
/// `starts`, `worm_diameter`, `worm_length`, `pressure_angle`, `hand`, `thread_share`,
/// `addendum`, `dedendum`, `backlash`, the centre keys and `bore_oversize`; a wheel: `type`,
/// `module`, `teeth`, `starts`, `worm_diameter`, `thread_share`, `wheel_kind`, `face_width`,
/// `pressure_angle`, `hand`, `addendum`, `dedendum`, `backlash`, `root_fillet` (a plain wheel),
/// the centre keys and `bore_oversize`; then the placement.
fn worm_params(spec: &GearSpec, placement: &Placement, gear_id: Option<&str>) -> Value {
    let mut p = serde_json::Map::new();
    let mut put = |key: &str, value: Value| {
        p.insert(key.to_string(), value);
    };
    let worm = spec.gear_type == GearType::Worm;
    put("type", if worm { "worm" } else { "worm_wheel" }.into());
    put("module", spec.module.into());
    put("starts", spec.worm_starts.into());
    put("worm_diameter", spec.worm_diameter.into());
    put("thread_share", spec.thread_share.into());
    if worm {
        put("worm_length", spec.face_width.into());
    } else {
        put("teeth", spec.teeth.into());
        put("face_width", spec.face_width.into());
        put("wheel_kind", if spec.wheel_kind == WheelKind::Plain { "plain" } else { "strong" }.into());
        if spec.wheel_kind == WheelKind::Plain {
            put("root_fillet", spec.print.root_fillet.into());
        }
    }
    put("pressure_angle", spec.pressure_angle_deg.into());
    put("hand", if spec.hand == Hand::Left { "left" } else { "right" }.into());
    put("addendum", spec.addendum.into());
    put("dedendum", spec.dedendum.into());
    put("backlash", spec.print.backlash.into());
    put_centre(&mut put, &spec.centre);
    put("bore_oversize", spec.print.bore_oversize.into());
    let [x, y, z] = placement.origin;
    put("pos_x", x.into());
    put("pos_y", y.into());
    put("pos_z", z.into());
    put("axis", format!("{:?}", placement.axis).into());
    if let Some(id) = gear_id {
        put("gear_id", id.into());
    }
    Value::Object(p)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::json;

    fn parse(v: Value) -> Result<CreateParams, SpecError> {
        parse_create(&v)
    }

    fn bad(v: Value, field: &str) {
        let e = parse(v.clone()).unwrap_err();
        assert_eq!(e.field, field, "{v}: {}", e.reason);
    }

    /// The dialog's defaults: GearSpec::default() plus a round 5 mm bore and Auto shift.
    fn dialog_default() -> GearSpec {
        let base = GearSpec::default();
        GearSpec {
            shift: ShiftMode::Auto,
            centre: Centre { bore: Bore::Round { d: 5.0 }, ..base.centre.clone() },
            ..base
        }
    }

    #[test]
    fn empty_params_give_the_dialog_defaults() {
        let p = parse(json!({})).unwrap();
        assert_eq!(p.spec, dialog_default());
        assert_eq!(p.placement, Placement { origin: [0.0; 3], axis: Axis::Z });
        assert_eq!(p.gear_id, None);
    }

    #[test]
    fn dialog_defaults_in_detail() {
        let s = parse(json!({})).unwrap().spec;
        assert_eq!(s.print, Print { backlash: 0.1, bore_oversize: 0.2, tooth_chamfer: 0.0, root_fillet: true });
        assert_eq!((s.module, s.teeth, s.pressure_angle_deg, s.face_width), (2.0, 20, 20.0, 10.0));
        assert_eq!((s.addendum, s.dedendum), (1.0, 1.25));
    }

    #[test]
    fn explicit_values_are_read() {
        let p = parse(json!({
            "type": "helical", "module": 1.5, "teeth": 30, "pressure_angle": 25, "face_width": 12,
            "helix_angle": 15, "hand": "left", "profile_shift_mode": "manual", "profile_shift": 0.3,
            "addendum": 1.1, "dedendum": 1.3, "backlash": 0.2, "bore_oversize": 0.1, "root_fillet": false,
            "pos_x": 1, "pos_y": 2.5, "pos_z": -3, "axis": "Y", "gear_id": "g7",
        })).unwrap();
        let s = p.spec;
        assert_eq!(s.gear_type, GearType::Helical);
        assert_eq!((s.module, s.teeth, s.pressure_angle_deg, s.face_width), (1.5, 30, 25.0, 12.0));
        assert_eq!((s.helix_angle_deg, s.hand), (15.0, Hand::Left));
        assert_eq!(s.shift, ShiftMode::Manual(0.3));
        assert_eq!((s.addendum, s.dedendum), (1.1, 1.3));
        assert!(!s.print.root_fillet && s.print.backlash == 0.2 && s.print.bore_oversize == 0.1);
        assert_eq!(p.placement, Placement { origin: [1.0, 2.5, -3.0], axis: Axis::Y });
        assert_eq!(p.gear_id.as_deref(), Some("g7"));
    }

    #[test]
    fn round_trip_with_every_centre_feature() {
        let spec = GearSpec {
            teeth: 40,
            shift: ShiftMode::Manual(0.2),
            centre: Centre {
            bore: Bore::Round { d: 6.0 },
            keyway: Some((2.0, 1.0)),
            hub: Some((16.0, 8.0)),
            set_screw: SetScrew::M3,
            nut_trap: true,
            body: BodyStyle::Holes { count: 6 },
            rim_thickness: 3.0,
            web_thickness: 2.0,
            },
            ..GearSpec::default()
        };
        assert_eq!(spec.validate(), Ok(()));
        let placement = Placement { origin: [1.0, 2.0, 3.0], axis: Axis::X };
        let back = parse(to_params(&spec, &placement, Some("g2"))).unwrap();
        assert_eq!(back, CreateParams { spec, placement, gear_id: Some("g2".into()) });
    }

    #[test]
    fn round_trip_of_other_variants() {
        let placement = Placement { origin: [0.0; 3], axis: Axis::Z };
        for mutate in [
            (|s: &mut GearSpec| s.centre.bore = Bore::D { d: 6.0, flat_depth: 1.0 }) as fn(&mut GearSpec),
            |s| s.centre.bore = Bore::Hex { across_flats: 8.0 },
            |s| s.centre.bore = Bore::None,
            |s| s.centre.set_screw = SetScrew::None,
            |s| {
                s.gear_type = GearType::Herringbone;
                s.helix_angle_deg = 30.0;
            },
            |s| {
                s.gear_type = GearType::Helical;
                s.hand = Hand::Left;
            },
            |s| {
                s.gear_type = GearType::Herringbone;
                s.hand = Hand::Left;
            },
            |s| {
                s.gear_type = GearType::DoubleHelical;
                s.groove_width = 2.5;
                s.hand = Hand::Left;
                s.helix_angle_deg = 30.0;
            },
            |s| s.shift = ShiftMode::None,
            |s| s.print.tooth_chamfer = 0.3,
            |s| {
                s.centre.body = BodyStyle::Spokes { count: 4 };
                s.centre.rim_thickness = 3.0;
            },
        ] {
            let mut spec = dialog_default();
            mutate(&mut spec);
            assert_eq!(spec.validate(), Ok(()));
            let back = parse(to_params(&spec, &placement, None)).unwrap();
            assert_eq!(back.spec, spec);
        }
    }

    #[test]
    fn double_helical_reads_its_groove() {
        let s = parse(json!({"type": "double_helical", "groove_width": 2.5, "hand": "left", "helix_angle": 25})).unwrap().spec;
        assert_eq!(s.gear_type, GearType::DoubleHelical);
        assert_eq!((s.groove_width, s.hand.clone(), s.helix_angle_deg), (2.5, Hand::Left, 25.0));
        // absent: the dialog's default of 3
        assert_eq!(parse(json!({"type": "double_helical"})).unwrap().spec.groove_width, 3.0);
        let p = to_params(&s, &Placement { origin: [0.0; 3], axis: Axis::Z }, None);
        assert_eq!((&p["type"], &p["groove_width"], &p["hand"]), (&json!("double_helical"), &json!(2.5), &json!("left")));
        // the tooth chamfer is spur-only, as for helical
        assert_eq!(parse(json!({"type": "double_helical", "tooth_chamfer": 0.3})).unwrap().spec.print.tooth_chamfer, 0.0);
    }

    #[test]
    fn groove_width_is_ignored_for_other_types() {
        for gear_type in ["spur", "helical", "herringbone"] {
            let s = parse(json!({"type": gear_type, "groove_width": 0.1})).unwrap().spec;
            assert_eq!(s.groove_width, 0.0, "{gear_type}");
            assert!(to_params(&s, &Placement { origin: [0.0; 3], axis: Axis::Z }, None).get("groove_width").is_none());
        }
        // still read first, so a wrongly typed value is an error
        bad(json!({"type": "spur", "groove_width": "wide"}), "groove_width");
    }

    /// A gear saved by the version before double helical gears has no groove_width key: it reads
    /// as before (the key would only count for a double helical gear, which it could not make).
    #[test]
    fn a_spec_saved_without_groove_width_still_reads() {
        let saved = json!({
            "type": "herringbone", "module": 2.0, "teeth": 20, "pressure_angle": 20.0, "face_width": 10.0,
            "helix_angle": 20.0, "hand": "right", "profile_shift_mode": "auto", "addendum": 1.0, "dedendum": 1.25,
            "bore_type": "round", "bore_diameter": 5.0, "keyway": false, "hub": false, "body_style": "solid",
            "backlash": 0.1, "bore_oversize": 0.2, "root_fillet": true, "pos_x": 0.0, "pos_y": 0.0, "pos_z": 0.0, "axis": "Z",
        });
        let s = read_create(&saved).unwrap().spec;
        assert_eq!(s, GearSpec { gear_type: GearType::Herringbone, ..dialog_default() });
        assert_eq!(read_create(&json!({"type": "double_helical"})).unwrap().spec.groove_width, 3.0);
    }

    #[test]
    fn hidden_defaults_do_not_trip_validation() {
        // bore_diameter and the rest are omitted by SolidCraft when their controller hides them
        let s = parse(json!({"bore_type": "none"})).unwrap().spec;
        assert_eq!(s.centre.bore, Bore::None);
        let s = parse(json!({"bore_type": "none", "bore_diameter": 500, "hub": false, "hub_diameter": 1})).unwrap().spec;
        assert_eq!((s.centre.bore, s.centre.hub), (Bore::None, None));
    }

    #[test]
    fn controlling_field_decides_the_feature() {
        let c = |v: Value| parse(v).unwrap().spec.centre;
        assert_eq!(c(json!({"hub": false, "hub_diameter": 14, "hub_height": 7})).hub, None);
        assert_eq!(c(json!({"hub": true})).hub, Some((12.0, 6.0)));
        assert_eq!(c(json!({"hub": true, "hub_diameter": 14, "hub_height": 7})).hub, Some((14.0, 7.0)));
        assert_eq!(c(json!({"keyway": false, "keyway_width": 2, "keyway_depth": 1})).keyway, None);
        assert_eq!(c(json!({"keyway": true})).keyway, Some((2.0, 1.0)));
        // keyway is hidden unless the bore is round
        assert_eq!(c(json!({"bore_type": "hex", "keyway": true})).keyway, None);
        // set screw and nut trap need their controllers
        assert_eq!(c(json!({"set_screw": "M4"})).set_screw, SetScrew::None);
        assert_eq!(c(json!({"hub": true, "hub_height": 8, "set_screw": "M4"})).set_screw, SetScrew::M4);
        assert!(!c(json!({"hub": true, "nut_trap": true})).nut_trap);
        assert!(c(json!({"hub": true, "hub_diameter": 20, "set_screw": "M3", "nut_trap": true})).nut_trap);
        // body count and rim only matter for spokes and holes
        let solid = c(json!({"body_style": "solid", "body_count": 7, "rim_thickness": 5, "web_thickness": 1}));
        assert_eq!((solid.body, solid.rim_thickness, solid.web_thickness), (BodyStyle::Solid, 0.0, 0.0));
        let holes = c(json!({"body_style": "holes"}));
        assert_eq!((holes.body, holes.rim_thickness), (BodyStyle::Holes { count: 5 }, 3.0));
        // d flat depth only for D bores
        assert_eq!(c(json!({"bore_type": "round", "d_flat_depth": 9})).bore, Bore::Round { d: 5.0 });
        assert_eq!(c(json!({"bore_type": "d"})).bore, Bore::D { d: 5.0, flat_depth: 0.5 });
    }

    #[test]
    fn type_and_shift_controllers() {
        let s = parse(json!({"type": "spur", "helix_angle": 99, "hand": "left"})).unwrap().spec;
        assert_eq!((s.helix_angle_deg, s.hand), (20.0, Hand::Right));
        // hand applies to helical and herringbone gears
        let s = parse(json!({"type": "herringbone", "hand": "left"})).unwrap().spec;
        assert_eq!(s.hand, Hand::Left);
        let p = to_params(&s, &Placement { origin: [0.0; 3], axis: Axis::Z }, None);
        assert_eq!(p["hand"], "left");
        let spur = parse(json!({"type": "spur"})).unwrap().spec;
        assert!(to_params(&spur, &Placement { origin: [0.0; 3], axis: Axis::Z }, None).get("hand").is_none());
        let s = parse(json!({"type": "helical"})).unwrap().spec;
        assert_eq!((s.helix_angle_deg, s.hand), (20.0, Hand::Right));
        let s = parse(json!({"profile_shift_mode": "auto", "profile_shift": 5})).unwrap().spec;
        assert_eq!(s.shift, ShiftMode::Auto);
        let s = parse(json!({"profile_shift_mode": "none", "profile_shift": 5})).unwrap().spec;
        assert_eq!(s.shift, ShiftMode::None);
        let s = parse(json!({"profile_shift_mode": "manual"})).unwrap().spec;
        assert_eq!(s.shift, ShiftMode::Manual(0.0));
        // chamfer is hidden for helical and herringbone, so a stray value is dropped
        let s = parse(json!({"type": "helical", "tooth_chamfer": 0.3})).unwrap().spec;
        assert_eq!(s.print.tooth_chamfer, 0.0);
    }

    #[test]
    fn wrong_types_are_errors_naming_the_key() {
        bad(json!({"backlash": "x"}), "backlash");
        bad(json!({"teeth": 2.5}), "teeth");
        bad(json!({"teeth": "20"}), "teeth");
        bad(json!({"hub": "yes"}), "hub");
        bad(json!({"root_fillet": 1}), "root_fillet");
        bad(json!({"module": null}), "module");
        bad(json!({"gear_id": 5}), "gear_id");
        bad(json!({"pos_y": "0"}), "pos_y");
        bad(json!({"body_count": 4.5}), "body_count");
        // a wrongly typed key is an error even when its controller hides it
        bad(json!({"hub": false, "hub_diameter": "wide"}), "hub_diameter");
        bad(json!({"type": "spur", "helix_angle": "steep"}), "helix_angle");
        assert_eq!(parse_create(&json!([1])).unwrap_err().field, "params");
    }

    /// With several bad keys the first in stage 1's reading order is reported: the centre keys
    /// come after `dedendum` and before `backlash`, the placement and `gear_id`.
    #[test]
    fn the_first_bad_key_in_stage_1_order_is_reported() {
        bad(json!({"hub_diameter": "wide", "backlash": "x"}), "hub_diameter");
        bad(json!({"bore_type": "star", "pos_x": "0"}), "bore_type");
        bad(json!({"web_thickness": [1], "gear_id": 5}), "web_thickness");
        bad(json!({"dedendum": "deep", "bore_diameter": "big"}), "dedendum");
    }

    #[test]
    fn unknown_choices_are_errors_naming_the_key() {
        bad(json!({"type": "bevel"}), "type");
        bad(json!({"hand": "up"}), "hand");
        bad(json!({"profile_shift_mode": "x"}), "profile_shift_mode");
        bad(json!({"bore_type": "star"}), "bore_type");
        bad(json!({"set_screw": "M5"}), "set_screw");
        bad(json!({"set_screw": "m3"}), "set_screw");
        bad(json!({"body_style": "web"}), "body_style");
        bad(json!({"axis": "W"}), "axis");
        bad(json!({"axis": "z"}), "axis");
    }

    #[test]
    fn validation_errors_name_the_field() {
        bad(json!({"teeth": 2}), "teeth");
        bad(json!({"teeth": -3}), "teeth");
        bad(json!({"module": 0.1}), "module");
        bad(json!({"type": "spur", "tooth_chamfer": 0.3, "face_width": 0}), "face_width");
        bad(json!({"hub": true, "hub_diameter": 6}), "hub_diameter");
    }

    /// Every `minimum`, `maximum` and `exclusiveMinimum` in the create schema is the limit
    /// `parse_create` enforces: the bound itself is accepted (refused when exclusive) and a value
    /// just past it is refused, naming the field. `context` turns on the field's controller and
    /// keeps other rules out of the way.
    #[test]
    fn schema_limits_agree_with_validation() {
        let manifest: Value = serde_json::from_str(include_str!("../../../gears/plugin.json")).unwrap();
        let props = manifest["runtime"]["entries"][0]["input_schema"]["properties"].as_object().unwrap();
        let context = |field: &str| match field {
            "module" => json!({"bore_type": "none"}),
            "teeth" => json!({"profile_shift_mode": "none", "bore_type": "none"}),
            "helix_angle" => json!({"type": "helical"}),
            "groove_width" => json!({"type": "double_helical"}),
            "profile_shift" => json!({"profile_shift_mode": "manual"}),
            "addendum" => json!({"dedendum": 1.6, "profile_shift_mode": "none"}),
            "body_count" | "web_thickness" => json!({"body_style": "holes"}),
            "starts" | "thread_share" => json!({"type": "worm"}),
            _ => json!({}),
        };
        let with = |field: &str, value: f64| {
            let mut p = context(field);
            p[field] = if props[field]["type"] == "integer" { json!(value as i64) } else { json!(value) };
            parse(p)
        };
        let mut limited = Vec::new();
        for (field, schema) in props {
            let step = if schema["type"] == "integer" { 1.0 } else { 1e-6 };
            let refused = |value: f64| match with(field, value) {
                Err(e) => assert_eq!(e.field, field, "{field} = {value}: {}", e.reason),
                Ok(_) => panic!("{field} = {value} accepted"),
            };
            let accepted = |value: f64| assert!(with(field, value).is_ok(), "{field} = {value}: {:?}", with(field, value));
            if let Some(min) = schema["minimum"].as_f64() {
                accepted(min);
                refused(min - step);
            }
            if let Some(min) = schema["exclusiveMinimum"].as_f64() {
                refused(min);
                accepted(min + step);
            }
            if let Some(max) = schema["maximum"].as_f64() {
                accepted(max);
                refused(max + step);
            }
            if ["minimum", "exclusiveMinimum", "maximum"].iter().any(|k| schema.get(*k).is_some()) {
                limited.push(field.as_str());
            }
        }
        limited.sort();
        assert_eq!(
            limited,
            [
                "addendum", "backlash", "body_count", "bore_oversize", "dedendum", "groove_width", "helix_angle", "module",
                "pressure_angle", "profile_shift", "starts", "teeth", "thread_share", "tooth_chamfer", "web_thickness",
            ]
        );
    }

    /// A visibility condition as SolidCraft evaluates it (plugins.md, "Conditional fields"): a
    /// controller that is missing, or itself hidden, matches neither `eq` nor `in`.
    fn visible(condition: &Value, values: &serde_json::Map<String, Value>) -> bool {
        if let Some(all) = condition.get("all") {
            return all.as_array().unwrap().iter().all(|c| visible(c, values));
        }
        if let Some(any) = condition.get("any") {
            return any.as_array().unwrap().iter().any(|c| visible(c, values));
        }
        if let Some(not) = condition.get("not") {
            return !visible(not, values);
        }
        let value = values.get(condition["field"].as_str().unwrap());
        match (condition.get("eq"), condition.get("in")) {
            (Some(eq), None) => value == Some(eq),
            (None, Some(options)) => value.is_some_and(|v| options.as_array().unwrap().contains(v)),
            _ => panic!("unknown condition form {condition}"),
        }
    }

    /// The conditional fields shown when the params hold `given`, a hidden controller counting
    /// as missing (worked out until nothing changes).
    pub(crate) fn shown(props: &serde_json::Map<String, Value>, given: &serde_json::Map<String, Value>) -> Vec<String> {
        let mut values = given.clone();
        loop {
            let hidden: Vec<String> = props
                .iter()
                .filter(|(k, p)| values.contains_key(*k) && p.get("x-solidcraft-visible-when").is_some_and(|c| !visible(c, &values)))
                .map(|(k, _)| k.clone())
                .collect();
            if hidden.is_empty() {
                break;
            }
            for k in hidden {
                values.remove(&k);
            }
        }
        props.iter().filter(|(_, p)| p.get("x-solidcraft-visible-when").is_some_and(|c| visible(c, &values))).map(|(k, _)| k.clone()).collect()
    }

    /// Whether `condition` holds with `values` held (as SolidCraft evaluates it).
    pub(crate) fn condition_holds(condition: &Value, values: &serde_json::Map<String, Value>) -> bool {
        visible(condition, values)
    }

    /// `values` as the dialog holds them: every key not given at its default, and the keys of
    /// hidden fields dropped (worked out until nothing changes), as SolidCraft evaluates the
    /// conditions on them.
    pub(crate) fn held(props: &serde_json::Map<String, Value>, given: &serde_json::Map<String, Value>) -> serde_json::Map<String, Value> {
        let mut values: serde_json::Map<String, Value> =
            props.iter().filter_map(|(k, p)| Some((k.clone(), p.get("default")?.clone()))).collect();
        values.extend(given.iter().filter(|(k, _)| props.contains_key(*k)).map(|(k, v)| (k.clone(), v.clone())));
        loop {
            let hidden: Vec<String> = props
                .iter()
                .filter(|(k, p)| values.contains_key(*k) && p.get("x-solidcraft-visible-when").is_some_and(|c| !visible(c, &values)))
                .map(|(k, _)| k.clone())
                .collect();
            if hidden.is_empty() {
                return values;
            }
            for k in hidden {
                values.remove(&k);
            }
        }
    }

    /// The options of choice `field` that its `x-solidcraft-when` conditions offer with `values`
    /// held (`held`), in schema order.
    pub(crate) fn available(props: &serde_json::Map<String, Value>, values: &serde_json::Map<String, Value>, field: &str) -> Vec<String> {
        props[field]["oneOf"]
            .as_array()
            .map(|options| {
                options
                    .iter()
                    .filter(|o| o.get("x-solidcraft-when").is_none_or(|c| visible(c, values)))
                    .map(|o| o["const"].as_str().unwrap().to_string())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// A script that leaves a controlling field out means its default: every conditional field
    /// of every entry is shown with its controllers absent exactly when it is shown with them at
    /// their declared defaults (SolidCraft drops the key of a field it does not show).
    #[test]
    fn fields_under_a_default_are_shown_without_their_controller() {
        let manifest: Value = serde_json::from_str(include_str!("../../../gears/plugin.json")).unwrap();
        for entry in manifest["runtime"]["entries"].as_array().unwrap() {
            let Some(props) = entry["input_schema"]["properties"].as_object() else { continue };
            let defaults: serde_json::Map<String, Value> =
                props.iter().filter_map(|(k, p)| Some((k.clone(), p.get("default")?.clone()))).collect();
            let absent = serde_json::Map::new();
            assert_eq!(shown(props, &absent), shown(props, &defaults), "entry {}", entry["name"]);
        }
    }

    #[test]
    fn ring_and_rack_read_without_centre_shift_or_fillet() {
        let s = parse(json!({"type": "ring", "teeth": 60, "bore_type": "round", "hub": true, "profile_shift_mode": "manual",
                             "profile_shift": 0.5, "root_fillet": true}))
        .unwrap()
        .spec;
        assert_eq!(s.gear_type, GearType::Ring);
        assert_eq!(s.centre, GearSpec::default().centre);
        assert_eq!((s.centre.bore.clone(), s.centre.hub), (Bore::None, None));
        assert_eq!(s.shift, ShiftMode::None);
        assert!(!s.print.root_fillet);
        assert_eq!((s.ring_rim, s.rack_height, s.form.clone()), (5.0, 0.0, Form::Straight));
        assert_eq!((s.groove_width, s.print.tooth_chamfer, s.helix_angle_deg, s.hand.clone()), (0.0, 0.0, 20.0, Hand::Right));

        let s = parse(json!({"type": "rack", "form": "helical", "hand": "left", "helix_angle": 15})).unwrap().spec;
        assert_eq!(s.gear_type, GearType::Rack);
        assert_eq!((s.rack_height, s.ring_rim, s.form.clone()), (12.0, 0.0, Form::Helical));
        assert_eq!((s.hand.clone(), s.helix_angle_deg), (Hand::Left, 15.0));
        assert_eq!(s.centre, GearSpec::default().centre);

        // the hidden bore oversize keeps the dialog's value, so the stored params give the spec back
        assert_eq!(parse(json!({"type": "ring", "bore_oversize": 0.9})).unwrap().spec.print.bore_oversize, 0.2);
        // a straight ring takes no helix, as a spur gear does
        let s = parse(json!({"type": "ring", "form": "straight", "hand": "left", "helix_angle": 15})).unwrap().spec;
        assert_eq!((s.helix_angle_deg, s.hand), (20.0, Hand::Right));
        // the centre keys are still type-checked, and so are the new ones
        bad(json!({"type": "ring", "bore_type": 5}), "bore_type");
        bad(json!({"type": "ring", "form": "spiral"}), "form");
        bad(json!({"type": "spur", "ring_rim": "thick"}), "ring_rim");
        bad(json!({"type": "spur", "rack_height": [12]}), "rack_height");
        // other types keep their reading: no form, rim or height
        let s = parse(json!({"type": "helical", "form": "herringbone", "ring_rim": 8, "rack_height": 20})).unwrap().spec;
        assert_eq!((s.form, s.ring_rim, s.rack_height), (Form::Straight, 0.0, 0.0));
    }

    /// A ring or rack spec as `read_create` gives it.
    fn ring_or_rack(gear_type: GearType, teeth: u32, form: Form) -> GearSpec {
        let ring = gear_type == GearType::Ring;
        let base = GearSpec::default();
        GearSpec {
            gear_type,
            teeth,
            form,
            ring_rim: if ring { 5.0 } else { 0.0 },
            rack_height: if ring { 0.0 } else { 12.0 },
            print: Print { root_fillet: false, ..base.print.clone() },
            ..base
        }
    }

    #[test]
    fn rings_and_racks_round_trip() {
        let placement = Placement { origin: [1.0, -2.0, 3.0], axis: Axis::Y };
        let helical_ring =
            GearSpec { hand: Hand::Left, ring_rim: 6.0, ..ring_or_rack(GearType::Ring, 45, Form::Helical) };
        let herringbone_ring = GearSpec { helix_angle_deg: 25.0, ..ring_or_rack(GearType::Ring, 60, Form::Herringbone) };
        let straight_rack = ring_or_rack(GearType::Rack, 10, Form::Straight);
        let helical_rack = GearSpec { helix_angle_deg: 15.0, rack_height: 14.0, ..ring_or_rack(GearType::Rack, 12, Form::Helical) };
        for spec in [helical_ring.clone(), herringbone_ring, straight_rack, helical_rack] {
            assert_eq!(spec.validate(), Ok(()), "{spec:?}");
            let back = parse(to_params(&spec, &placement, None)).unwrap();
            assert_eq!((back.spec, back.placement), (spec, placement.clone()));
        }
        let p = to_params(&helical_ring, &placement, None);
        for key in ["bore_type", "hub", "profile_shift_mode", "root_fillet", "bore_oversize", "tooth_chamfer", "body_style", "rack_height"] {
            assert!(p.get(key).is_none(), "{key} in {p}");
        }
        assert_eq!((&p["form"], &p["hand"], &p["ring_rim"]), (&json!("helical"), &json!("left"), &json!(6.0)));
        // a straight ring, as a spur gear, has no helix keys
        let straight_ring = GearSpec { ring_rim: 7.0, ..ring_or_rack(GearType::Ring, 60, Form::Straight) };
        assert_eq!(straight_ring.validate(), Ok(()));
        let p = to_params(&straight_ring, &placement, None);
        assert!(p.get("helix_angle").is_none() && p.get("hand").is_none() && p.get("rack_height").is_none(), "{p}");
        assert_eq!((&p["form"], &p["ring_rim"]), (&json!("straight"), &json!(7.0)));
        let back = parse(p).unwrap();
        assert_eq!((back.spec, back.placement), (straight_ring, placement.clone()));
        let straight = to_params(&ring_or_rack(GearType::Rack, 10, Form::Straight), &placement, None);
        assert!(straight.get("helix_angle").is_none() && straight.get("hand").is_none() && straight.get("ring_rim").is_none());
        assert_eq!(straight["rack_height"], 12.0);
        // the default spur's params carry none of the new keys
        let spur = to_params(&dialog_default(), &placement, None);
        for key in ["form", "ring_rim", "rack_height"] {
            assert!(spur.get(key).is_none(), "{key}");
        }
    }

    /// The stored shape (Review Focus 5): a ring's record has a `type` that 0.2.0 does not know,
    /// so 0.2.0's `read_create` refuses it and keeps the record aside as unreadable.
    #[test]
    fn a_ring_record_is_unknown_to_0_2_0() {
        let p = to_params(&ring_or_rack(GearType::Ring, 60, Form::Straight), &Placement { origin: [0.0; 3], axis: Axis::Z }, None);
        assert_eq!(p["type"], "ring");
        assert!(!["spur", "helical", "herringbone", "double_helical"].contains(&p["type"].as_str().unwrap()));
        assert_eq!(p["form"], "straight");
        let rack = to_params(&ring_or_rack(GearType::Rack, 10, Form::Straight), &Placement { origin: [0.0; 3], axis: Axis::Z }, None);
        assert_eq!((&rack["type"], &rack["form"]), (&json!("rack"), &json!("straight")));
    }

    #[test]
    fn create_hides_centre_fields_for_rings_and_racks() {
        let manifest: Value = serde_json::from_str(include_str!("../../../gears/plugin.json")).unwrap();
        let props = manifest["runtime"]["entries"][0]["input_schema"]["properties"].as_object().unwrap();
        let shown_for = |given: Value| shown(props, given.as_object().unwrap());
        let ring = shown_for(json!({"type": "ring", "form": "helical"}));
        for key in ["form", "ring_rim", "helix_angle", "hand"] {
            assert!(ring.iter().any(|k| k == key), "{key} not shown for a ring: {ring:?}");
        }
        for key in [
            "bore_type", "bore_diameter", "keyway", "hub", "body_style", "profile_shift_mode", "root_fillet", "bore_oversize",
            "tooth_chamfer", "rack_height",
        ] {
            assert!(!ring.iter().any(|k| k == key), "{key} shown for a ring: {ring:?}");
        }
        let rack = shown_for(json!({"type": "rack"}));
        for key in ["form", "rack_height"] {
            assert!(rack.iter().any(|k| k == key), "{key} not shown for a rack: {rack:?}");
        }
        for key in ["helix_angle", "hand", "ring_rim", "bore_type", "root_fillet"] {
            assert!(!rack.iter().any(|k| k == key), "{key} shown for a rack: {rack:?}");
        }
        let default = shown_for(json!({}));
        assert!(default.iter().any(|k| k == "bore_diameter") && default.iter().any(|k| k == "keyway"), "{default:?}");
        assert!(!default.iter().any(|k| k == "form"), "{default:?}");
    }

    /// A herringbone rack is refused on `form` (SolidCraft's own dialog refuses it first, unnamed:
    /// commands.md, "A conditional choice"; a stored or scripted value reaching the plugin is
    /// refused here, on the field the dialog shows).
    #[test]
    fn a_herringbone_rack_is_refused_on_form() {
        let e = parse(json!({"type": "rack", "form": "herringbone"})).unwrap_err();
        assert_eq!((e.field, e.reason.as_str()), ("form", "a rack is straight or helical"));
        assert!(parse(json!({"type": "ring", "form": "herringbone"})).is_ok());
    }

    /// Every create field the dialog shows for `gear_type`, every other field at its default,
    /// sorted: the fields without a condition and the conditional ones [`shown`].
    fn visible_for(manifest: &Value, gear_type: &str, set: &Value) -> Vec<String> {
        let props = manifest["runtime"]["entries"][0]["input_schema"]["properties"].as_object().unwrap();
        let mut given: serde_json::Map<String, Value> = props.iter().filter_map(|(k, p)| Some((k.clone(), p.get("default")?.clone()))).collect();
        given.insert("type".into(), json!(gear_type));
        given.extend(set.as_object().unwrap().clone());
        let mut keys = shown(props, &given);
        keys.extend(props.iter().filter(|(_, p)| p.get("x-solidcraft-visible-when").is_none()).map(|(k, _)| k.clone()));
        keys.sort();
        keys
    }

    /// What the dialog shows for the four wheel types is unchanged by rings and racks: the
    /// fields shown for each type (every other field at its default; with the shift, keyway, hub,
    /// set screw and spokes switched on; with a D bore) are those the 0.2.0 manifest (commit
    /// 9891495) shows by the same rule, written out here (compared with that manifest once, when
    /// this test was written).
    #[test]
    fn the_wheel_types_show_the_fields_they_showed() {
        let manifest: Value = serde_json::from_str(include_str!("../../../gears/plugin.json")).unwrap();
        let base = [
            "addendum", "axis", "backlash", "body_style", "bore_diameter", "bore_oversize", "bore_type", "dedendum", "face_width", "hub",
            "keyway", "module", "pos_x", "pos_y", "pos_z", "pressure_angle", "profile_shift_mode", "root_fillet", "teeth", "type",
        ];
        let on = json!({"profile_shift_mode": "manual", "keyway": true, "hub": true, "set_screw": "M3", "body_style": "spokes"});
        let switched_on = [
            "body_count", "hub_diameter", "hub_height", "keyway_depth", "keyway_width", "nut_trap", "profile_shift", "rim_thickness",
            "set_screw", "web_thickness",
        ];
        let sorted = |keys: Vec<&str>| {
            let mut keys: Vec<String> = keys.into_iter().map(String::from).collect();
            keys.sort();
            keys
        };
        for (t, own) in [
            ("spur", &["tooth_chamfer"][..]),
            ("helical", &["hand", "helix_angle"][..]),
            ("herringbone", &["hand", "helix_angle"][..]),
            ("double_helical", &["groove_width", "hand", "helix_angle"][..]),
        ] {
            let plain: Vec<&str> = base.iter().chain(own).copied().collect();
            assert_eq!(visible_for(&manifest, t, &json!({})), sorted(plain.clone()), "{t}");
            assert_eq!(visible_for(&manifest, t, &on), sorted(plain.iter().chain(&switched_on).copied().collect()), "{t} with its options on");
            let d: Vec<&str> = plain.iter().filter(|k| **k != "keyway").chain(&["d_flat_depth"]).copied().collect();
            assert_eq!(visible_for(&manifest, t, &json!({"bore_type": "d"})), sorted(d), "{t} with a D bore");
        }
    }

    /// The oversize a ring or rack keeps (it shows no bore field) is the dialog's and the spec's
    /// default, so its stored params give its spec back.
    #[test]
    fn the_hidden_bore_oversize_is_the_default() {
        let manifest: Value = serde_json::from_str(include_str!("../../../gears/plugin.json")).unwrap();
        let props = &manifest["runtime"]["entries"][0]["input_schema"]["properties"];
        assert_eq!(BORE_OVERSIZE_DEFAULT, GearSpec::default().print.bore_oversize);
        assert_eq!(props["bore_oversize"]["default"].as_f64(), Some(BORE_OVERSIZE_DEFAULT));
    }

    #[test]
    fn integers_may_be_written_with_a_zero_fraction() {
        assert_eq!(parse(json!({"teeth": 24.0})).unwrap().spec.teeth, 24);
    }

    /// The turntable worm as the dialog's defaults give it: module 2, 1 start, pitch diameter 20,
    /// 40 mm long, pressure angle 25, share 0.45, the dialog's round 5 mm bore, solid.
    fn turntable_worm() -> GearSpec {
        let base = GearSpec::default();
        GearSpec {
            gear_type: GearType::Worm,
            teeth: 1,
            pressure_angle_deg: 25.0,
            face_width: 40.0,
            helix_angle_deg: gear_math::worm::lead_angle(2.0, 1, 20.0).to_degrees(),
            centre: Centre { bore: Bore::Round { d: 5.0 }, ..base.centre.clone() },
            print: Print { root_fillet: false, ..base.print.clone() },
            worm_diameter: 20.0,
            thread_share: 0.45,
            worm_starts: 1,
            ..base
        }
    }

    #[test]
    fn worm_reads_and_round_trips() {
        let s = parse(json!({"type": "worm"})).unwrap().spec;
        assert_eq!(s, turntable_worm());
        assert!((s.helix_angle_deg - 5.710593).abs() < 1e-6, "{}", s.helix_angle_deg);
        assert_eq!((s.centre.body.clone(), s.shift.clone()), (BodyStyle::Solid, ShiftMode::None));
        // its teeth are its starts and its face width its length, whatever the hidden keys say
        let s = parse(json!({"type": "worm", "teeth": 30, "face_width": 5, "profile_shift_mode": "manual", "profile_shift": 0.3,
                             "tooth_chamfer": 0.5, "root_fillet": true, "body_style": "holes", "helix_angle": 30}))
        .unwrap()
        .spec;
        assert_eq!(s, turntable_worm());

        let placement = Placement { origin: [1.0, 2.0, 3.0], axis: Axis::X };
        let p = parse(json!({"type": "worm", "starts": 2, "hand": "left", "worm_length": 30, "bore_type": "round", "bore_diameter": 5,
                             "pos_x": 1, "pos_y": 2, "pos_z": 3, "axis": "X"}))
        .unwrap();
        assert_eq!((p.spec.teeth, p.spec.worm_starts, p.spec.face_width, p.spec.hand.clone()), (2, 2, 30.0, Hand::Left));
        let params = to_params(&p.spec, &placement, None);
        for key in ["teeth", "face_width", "helix_angle", "profile_shift_mode", "body_style", "root_fillet", "tooth_chamfer", "wheel_kind"] {
            assert!(params.get(key).is_none(), "{key} in {params}");
        }
        for key in ["starts", "worm_diameter", "worm_length", "pressure_angle", "hand", "thread_share", "bore_type", "bore_oversize"] {
            assert!(params.get(key).is_some(), "{key} not in {params}");
        }
        let back = parse_create(&params).unwrap();
        assert_eq!((back.spec, back.placement), (p.spec, placement));
    }

    #[test]
    fn worm_wheel_reads_and_round_trips() {
        let placement = Placement { origin: [0.0; 3], axis: Axis::Z };
        let given = json!({"type": "worm_wheel", "teeth": 40, "face_width": 12, "pressure_angle": 25, "root_fillet": true,
                           "bore_type": "none"});
        let strong = read_create(&given).unwrap().spec;
        assert_eq!((strong.gear_type.clone(), strong.wheel_kind.clone(), strong.worm_starts, strong.teeth), (GearType::WormWheel, WheelKind::Strong, 1, 40));
        assert!(!strong.print.root_fillet, "a strong wheel shows no root fillet");
        assert!((strong.helix_angle_deg - 5.710593).abs() < 1e-6);
        let mut plain_given = given.clone();
        plain_given["wheel_kind"] = json!("plain");
        let plain = read_create(&plain_given).unwrap().spec;
        assert!(plain.print.root_fillet && plain.wheel_kind == WheelKind::Plain);
        for spec in [strong, plain] {
            let p = to_params(&spec, &placement, None);
            assert_eq!(p.get("root_fillet").is_some(), spec.wheel_kind == WheelKind::Plain, "{p}");
            for key in ["helix_angle", "profile_shift_mode", "body_style", "worm_length", "tooth_chamfer"] {
                assert!(p.get(key).is_none(), "{key} in {p}");
            }
            assert_eq!(read_create(&p).unwrap().spec, spec);
        }
    }

    /// The stored shape: a worm's and a worm wheel's records carry their own `type`, `worm` and
    /// `worm_wheel`. That Gears 0.3.0 lists such a record as unreadable and keeps it unchanged is
    /// 0.3.0's behaviour, which only a run of a 0.3.0 build can show, not a test of this code: it
    /// was run on worm-drive.sc and on a helical gear given a worm (docs/versions.md).
    #[test]
    fn a_worm_record_is_unknown_to_0_3_0() {
        let placement = Placement { origin: [0.0; 3], axis: Axis::Z };
        let worm = to_params(&turntable_worm(), &placement, None);
        let wheel = to_params(&read_create(&json!({"type": "worm_wheel", "teeth": 40})).unwrap().spec, &placement, None);
        assert_eq!((&worm["type"], &wheel["type"]), (&json!("worm"), &json!("worm_wheel")));
    }

    #[test]
    fn create_shows_the_worm_fields() {
        let manifest: Value = serde_json::from_str(include_str!("../../../gears/plugin.json")).unwrap();
        let worm = visible_for(&manifest, "worm", &json!({}));
        let has = |keys: &[String], k: &str| keys.iter().any(|x| x == k);
        for key in ["starts", "worm_diameter", "worm_length", "thread_share", "pressure_angle", "hand", "bore_type", "bore_diameter",
                    "keyway", "bore_oversize", "hub"] {
            assert!(has(&worm, key), "{key} not shown for a worm: {worm:?}");
        }
        for key in ["teeth", "face_width", "helix_angle", "profile_shift_mode", "body_style", "tooth_chamfer", "root_fillet", "wheel_kind",
                    "form"] {
            assert!(!has(&worm, key), "{key} shown for a worm: {worm:?}");
        }
        let wheel = visible_for(&manifest, "worm_wheel", &json!({}));
        for key in ["teeth", "face_width", "wheel_kind", "starts", "worm_diameter", "thread_share", "hand", "bore_type"] {
            assert!(has(&wheel, key), "{key} not shown for a worm wheel: {wheel:?}");
        }
        for key in ["worm_length", "helix_angle", "profile_shift_mode", "body_style", "tooth_chamfer", "root_fillet", "form"] {
            assert!(!has(&wheel, key), "{key} shown for a strong worm wheel: {wheel:?}");
        }
        assert!(has(&visible_for(&manifest, "worm_wheel", &json!({"wheel_kind": "plain"})), "root_fillet"));
        // a worm's pressure angle defaults to 25 in the dialog as in the entry
        let props = &manifest["runtime"]["entries"][0]["input_schema"]["properties"];
        assert_eq!(props["pressure_angle"]["x-solidcraft-defaults"], json!([{"when": {"field": "type", "eq": "worm"}, "value": 25}]));
        assert_eq!(read_create(&json!({"type": "worm"})).unwrap().spec.pressure_angle_deg, WORM_PRESSURE_ANGLE);
        // a worm wheel read without its values gets the turntable's: 25°, 40 teeth, half its worm's
        // tip diameter wide to 0.5 mm (23.98 gives 12; a worm of pitch diameter 30, 33.98, gives 17)
        let wheel = |p: Value| read_create(&p).unwrap().spec;
        let w = wheel(json!({"type": "worm_wheel"}));
        assert_eq!((w.pressure_angle_deg, w.teeth, w.face_width), (25.0, 40, 12.0));
        assert_eq!(wheel(json!({"type": "worm_wheel", "worm_diameter": 30})).face_width, 17.0);
        assert_eq!(wheel(json!({"type": "worm_wheel", "face_width": 9, "teeth": 30, "pressure_angle": 20})).face_width, 9.0);
        // the dialog's defaults are the entry's
        for (key, value) in [("starts", json!(1)), ("worm_diameter", json!(20)), ("worm_length", json!(40)), ("thread_share", json!(0.45)),
                             ("wheel_kind", json!("strong"))] {
            assert_eq!(props[key]["default"], value, "{key}");
        }
    }

    #[test]
    fn placement_round_trips_through_json() {
        let p = Placement { origin: [1.0, 2.0, 3.0], axis: Axis::Y };
        let back: Placement = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert_eq!(back, p);
    }
}
