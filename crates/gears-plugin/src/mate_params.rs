//! The parameters of the Mate Gear command: a partner gear for a picked one. Read like create's:
//! every key first (a wrongly typed key is an error even when hidden), then each feature derived
//! from its controlling field, since SolidCraft drops the keys of hidden fields.

use crate::params::{read_centre, read_target, Reader, Target};
use gear_math::mesh::PartnerRequest;
use gear_math::spec::{Centre, GearSpec, GearType, Hand, ShiftMode, SpecError, WheelKind};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Relation {
    Meshes,
    Crossed,
    SameShaft,
    /// A worm and its wheel: a wheel for a picked worm, or a worm for a picked worm wheel or
    /// helical gear.
    WormDrive,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Side {
    Above,
    Below,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Size {
    Teeth(u32),
    /// Partner teeth / picked teeth.
    Ratio(f64),
}

/// The teeth a same-shaft gear is free to choose; the other relations take them from the picked gear.
#[derive(Clone, Debug, PartialEq)]
pub struct FreeTeeth {
    pub module: f64,
    pub pressure_angle_deg: f64,
    pub groove_width: f64,
    pub shift: ShiftMode,
    pub addendum: f64,
    pub dedendum: f64,
    pub backlash: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MateParams {
    pub target: Target,
    pub relation: Relation,
    /// None: the picked gear's type.
    pub gear_type: Option<GearType>,
    pub size: Size,
    pub angle_deg: f64,
    /// Some for same_shaft, and for the other relations only with `own_face_width`.
    pub face_width: Option<f64>,
    pub helix_angle_deg: f64,
    pub hand: Hand,
    pub side: Side,
    pub gap: f64,
    pub free: FreeTeeth,
    /// The bore and keyway are the picked gear's; `centre.bore` is then `Bore::None`.
    pub bore_same: bool,
    pub centre: Centre,
    pub bore_oversize: f64,
    pub tooth_chamfer: f64,
    pub root_fillet: bool,
    /// The rim of a ring partner (type ring), mm.
    pub ring_rim: f64,
    /// The height of a rack partner (type rack), from its tooth tips to its back, mm.
    pub rack_height: f64,
    /// Where a pinion for a picked rack stands along it, from its middle, mm: 0 when the dialog
    /// hides the field (crossed axes, the same shaft, a ring or rack partner).
    pub rack_offset: f64,
    /// A worm drive's wheel for a picked worm: strong (calculated from the worm) or plain.
    pub wheel_kind: WheelKind,
    /// Whether `wheel_kind` was given: left out, a worm of more starts than the strong wheel is
    /// made for gets the plain wheel.
    pub wheel_kind_given: bool,
    /// A worm drive's worm for a picked wheel: its starts and length (mm).
    pub starts: u32,
    pub worm_length: f64,
    /// Why `teeth` or `starts` could not be read as a count (not whole, or beyond any count): kept
    /// for Mate to refuse only where the pick uses the field (the dialog greys a picked wheel's
    /// Teeth and a picked worm's Starts, and a value left there counts for nothing).
    pub teeth_error: Option<SpecError>,
    pub starts_error: Option<SpecError>,
}

impl MateParams {
    /// The partner's centre: the bore and keyway from `picked` when `bore_same`, everything else
    /// (hub, body) its own.
    pub fn centre_for(&self, picked: &GearSpec) -> Centre {
        let mut centre = self.centre.clone();
        if self.bore_same {
            centre.bore = picked.centre.bore.clone();
            centre.keyway = picked.centre.keyway;
        }
        centre
    }

    pub fn request(&self, picked: &GearSpec, teeth: u32) -> PartnerRequest {
        PartnerRequest {
            gear_type: self.gear_type.clone(),
            teeth,
            face_width: self.face_width,
            centre: self.centre_for(picked),
            bore_oversize: self.bore_oversize,
            tooth_chamfer: self.tooth_chamfer,
            root_fillet: self.root_fillet,
        }
    }
}

/// The rules of Mate Gear that its own fields decide, whatever gear is picked: a ring gear or a
/// rack is no partner on a crossed axis or on the same shaft; crossed axes take a helical
/// partner (or the picked gear's type); a rack has no turning ratio (a partner rack sized by
/// ratio: a picked ring's rack partner is refused on its type, [`crate::mate::choice_rules`]).
/// The dialog makes these choices unavailable by `x-solidcraft-when` (gears/plugin.json; the
/// manifest tests hold the two to each other); a script that asks for one is refused here.
pub fn field_rules(relation: Relation, gear_type: Option<&GearType>, by_ratio: bool) -> Result<(), SpecError> {
    let refuse = |field, reason: &str| Err(SpecError { field, reason: reason.into() });
    let ring_or_rack = matches!(gear_type, Some(GearType::Ring | GearType::Rack));
    match relation {
        Relation::SameShaft if ring_or_rack => {
            refuse("type", "a ring gear or a rack cannot be on a shaft: choose a wheel type for the gear on the same shaft")
        }
        Relation::Crossed if ring_or_rack => refuse("relation", "a ring gear or a rack meshes only on a parallel axis"),
        Relation::Crossed if gear_type.is_some_and(|t| *t != GearType::Helical) => refuse("type", "crossed axes need two helical gears"),
        Relation::Meshes if by_ratio && gear_type == Some(&GearType::Rack) => refuse("ratio", "a rack has no turning ratio: give its tooth count"),
        _ => Ok(()),
    }
}

/// Reads the Mate Gear parameters and applies the dialog's defaults. The picked gear is not
/// consulted: nothing here is checked against it.
pub fn parse_mate(params: &Value) -> Result<MateParams, SpecError> {
    let Some(map) = params.as_object() else {
        return Err(SpecError { field: "params", reason: "the parameters must be an object".into() });
    };
    let target = read_target(params, "pick the gear to mate with")?;
    let r = Reader(map);

    let relation = r.choice("relation", "meshes", &["meshes", "crossed", "same_shaft", "worm_drive"])?;
    let worm_drive = relation == "worm_drive";
    let gear_type =
        r.choice("type", "same", &["same", "spur", "helical", "herringbone", "double_helical", "ring", "rack"])?;
    let size_by = r.choice("size_by", "teeth", &["teeth", "ratio"])?;
    // A worm wheel has the turntable's 40 teeth by default (the schema's conditional default).
    let teeth_default = if worm_drive { crate::params::WORM_WHEEL_TEETH } else { 20 };
    let (teeth, teeth_error) = match r.integer("teeth", teeth_default) {
        Ok(z) => (z, None),
        Err(e) => (teeth_default, Some(e)),
    };
    let ratio = r.number("ratio", 1.0)?;
    let angle_deg = r.number("angle", 0.0)?;
    let helix_angle_deg = r.number("helix_angle", 20.0)?;
    let hand = r.choice("hand", "right", &["right", "left"])?;
    let side = r.choice("side", "above", &["above", "below"])?;
    let gap = r.number("gap", 0.0)?;
    let own_face_width = r.boolean("own_face_width", false)?;
    let face_width = r.number("face_width", 10.0)?;

    let module = r.number("module", 2.0)?;
    let pressure_angle_deg = r.number("pressure_angle", 20.0)?;
    let groove_width = r.number("groove_width", 3.0)?;
    let shift_mode = r.choice("profile_shift_mode", "auto", &["none", "auto", "manual"])?;
    let profile_shift = r.number("profile_shift", 0.0)?;
    let addendum = r.number("addendum", 1.0)?;
    let dedendum = r.number("dedendum", 1.25)?;
    let backlash = r.number("backlash", 0.1)?;

    let (centre, bore_same) = read_centre(&r, true)?;
    let bore_oversize = r.number("bore_oversize", 0.2)?;
    let tooth_chamfer = r.number("tooth_chamfer", 0.0)?;
    let root_fillet = r.boolean("root_fillet", true)?;
    let ring_rim = r.number("ring_rim", 5.0)?;
    let rack_height = r.number("rack_height", 12.0)?;
    let rack_offset = r.number("rack_offset", 0.0)?;
    let wheel_kind = r.choice("wheel_kind", "strong", &["strong", "plain"])?;
    let wheel_kind_given = map.contains_key("wheel_kind");
    let (starts, starts_error) = match r.integer("starts", 1) {
        Ok(n) => (n, None),
        Err(e) => (1, Some(e)),
    };
    let worm_length = r.number("worm_length", 40.0)?;

    let refuse = |field, reason: &str| SpecError { field, reason: reason.into() };
    let relation_kind = match relation {
        "crossed" => Relation::Crossed,
        "same_shaft" => Relation::SameShaft,
        "worm_drive" => Relation::WormDrive,
        _ => Relation::Meshes,
    };
    // A worm drive's partner is a worm or a worm wheel: the dialog hides the type.
    let partner_type = match gear_type {
        _ if worm_drive => None,
        "spur" => Some(GearType::Spur),
        "helical" => Some(GearType::Helical),
        "herringbone" => Some(GearType::Herringbone),
        "double_helical" => Some(GearType::DoubleHelical),
        "ring" => Some(GearType::Ring),
        "rack" => Some(GearType::Rack),
        _ => None,
    };
    field_rules(relation_kind, partner_type.as_ref(), size_by == "ratio")?;
    gear_math::ranges::GAP.check("gap", gap, "", "")?;
    if !angle_deg.is_finite() {
        return Err(refuse("angle", "Angle must be a number"));
    }
    // `rack_offset` is shown (and counts) only beside a picked gear with a wheel partner.
    let offset_shown = relation == "meshes" && !matches!(gear_type, "ring" | "rack");
    let rack_offset = if offset_shown { rack_offset } else { 0.0 };
    if !rack_offset.is_finite() {
        return Err(refuse("rack_offset", "Offset along the rack must be a number"));
    }
    let same_shaft = relation == "same_shaft";
    // `ratio` is shown (and counts) only when it sizes the partner; its range (the ratios that
    // give a partner of 4 to 400 teeth) is the picked gear's, judged by `teeth_for_ratio`.
    let by_ratio = !same_shaft && size_by == "ratio";

    Ok(MateParams {
        target,
        relation: relation_kind,
        gear_type: partner_type,
        size: if by_ratio { Size::Ratio(ratio) } else { Size::Teeth(teeth) },
        angle_deg,
        face_width: (same_shaft || own_face_width).then_some(face_width),
        helix_angle_deg,
        hand: if hand == "left" { Hand::Left } else { Hand::Right },
        side: if side == "below" { Side::Below } else { Side::Above },
        gap,
        free: FreeTeeth {
            module,
            pressure_angle_deg,
            groove_width,
            shift: match shift_mode {
                "none" => ShiftMode::None,
                "manual" => ShiftMode::Manual(profile_shift),
                _ => ShiftMode::Auto,
            },
            addendum,
            dedendum,
            backlash,
        },
        bore_same,
        centre,
        bore_oversize,
        tooth_chamfer,
        root_fillet,
        ring_rim,
        rack_height,
        rack_offset,
        wheel_kind: if wheel_kind == "plain" { WheelKind::Plain } else { WheelKind::Strong },
        wheel_kind_given,
        starts,
        worm_length,
        teeth_error,
        starts_error,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::read_create;
    use gear_math::spec::{Bore, SetScrew};
    use serde_json::json;

    fn parse(v: Value) -> Result<MateParams, SpecError> {
        parse_mate(&v)
    }

    #[test]
    fn defaults() {
        let p = parse(json!({"gear_id": "g1"})).unwrap();
        assert_eq!(p.target, Target::Id("g1".into()));
        assert_eq!((p.relation, p.gear_type.clone(), p.size), (Relation::Meshes, None, Size::Teeth(20)));
        assert_eq!((p.angle_deg, p.face_width, p.helix_angle_deg, p.hand), (0.0, None, 20.0, Hand::Right));
        assert_eq!((p.side, p.gap), (Side::Above, 0.0));
        assert_eq!(
            p.free,
            FreeTeeth {
                module: 2.0,
                pressure_angle_deg: 20.0,
                groove_width: 3.0,
                shift: ShiftMode::Auto,
                addendum: 1.0,
                dedendum: 1.25,
                backlash: 0.1
            }
        );
        assert!(p.bore_same);
        assert_eq!(p.centre.bore, Bore::None);
        assert_eq!((p.bore_oversize, p.tooth_chamfer, p.root_fillet), (0.2, 0.0, true));
    }

    #[test]
    fn ratio_and_own_width() {
        let p = parse(json!({"gear_id": "g1", "size_by": "ratio", "ratio": 1.5, "own_face_width": true, "face_width": 6})).unwrap();
        assert_eq!((p.size, p.face_width), (Size::Ratio(1.5), Some(6.0)));
        // a width without own_face_width is dropped; same_shaft always has one
        assert_eq!(parse(json!({"gear_id": "g1", "face_width": 6})).unwrap().face_width, None);
        let s = parse(json!({"gear_id": "g1", "relation": "same_shaft"})).unwrap();
        assert_eq!(s.face_width, Some(10.0));
        // size_by is hidden for same_shaft: the teeth rule
        let s = parse(json!({"gear_id": "g1", "relation": "same_shaft", "size_by": "ratio", "teeth": 30})).unwrap();
        assert_eq!(s.size, Size::Teeth(30));
    }

    #[test]
    fn centre_for_copies_the_picked_bore_and_keyway() {
        let p = parse(json!({"gear_id": "g1"})).unwrap();
        let picked = read_create(&json!({"bore_type": "round", "bore_diameter": 6, "keyway": true, "keyway_width": 2, "keyway_depth": 1,
                                         "hub": true, "set_screw": "M3"}))
        .unwrap()
        .spec;
        let c = p.centre_for(&picked);
        assert_eq!((c.bore, c.keyway), (Bore::Round { d: 6.0 }, Some((2.0, 1.0))));
        assert_eq!((c.hub, c.set_screw), (None, SetScrew::None));
        let own = parse(json!({"gear_id": "g1", "bore_type": "hex", "bore_diameter": 8, "hub": true})).unwrap();
        assert!(!own.bore_same);
        let c = own.centre_for(&picked);
        assert_eq!((c.bore, c.keyway, c.hub.is_some()), (Bore::Hex { across_flats: 8.0 }, None, true));
        let req = p.request(&picked, 25);
        assert_eq!((req.teeth, req.gear_type, req.face_width, req.centre.bore), (25, None, None, Bore::Round { d: 6.0 }));
    }

    #[test]
    fn target_rules() {
        let field = |v: Value| parse(v).unwrap_err();
        let e = field(json!({}));
        assert_eq!((e.field, e.reason.as_str()), ("gear", "pick the gear to mate with"));
        assert_eq!(field(json!({"gear": [{"type": "body", "name": "g1 Gear"}], "gear_id": "g1"})).field, "gear");
        assert_eq!(field(json!({"gear": [{"type": "face", "body": "g1 Gear", "index": 2}]})).field, "gear");
        assert_eq!(field(json!({"gear_id": 4})).field, "gear_id");
        let p = parse(json!({"gear": [{"type": "body", "name": "g1 Gear"}]})).unwrap();
        assert_eq!(p.target, Target::Body("g1 Gear".into()));
    }

    #[test]
    fn refusals_name_their_field() {
        let base = |extra: Value| {
            let mut m = json!({"gear_id": "g1"});
            m.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            parse(m).unwrap_err().field
        };
        assert_eq!(base(json!({"gap": -1})), "gap");
        assert_eq!(base(json!({"angle": [1]})), "angle");
        assert_eq!(base(json!({"relation": "beside"})), "relation");
        assert_eq!(base(json!({"type": "worm"})), "type");
        assert_eq!(base(json!({"own_face_width": "yes"})), "own_face_width");
        // create does not take "same"
        assert_eq!(read_create(&json!({"bore_type": "same"})).unwrap_err().field, "bore_type");
    }

    /// The fields `mate` shares with `create` are copies of create's definitions: each has the same
    /// title, type, default, limits, unit and options, except where the manifest differs on
    /// purpose. Visibility conditions and sections are not compared: they follow each dialog's
    /// own layout (mate shows the tooth fields only on the same shaft, the others come from the
    /// picked gear).
    #[test]
    fn shared_fields_match_create() {
        let manifest: Value = serde_json::from_str(include_str!("../../../gears/plugin.json")).unwrap();
        let entry = |name: &str| {
            manifest["runtime"]["entries"].as_array().unwrap().iter().find(|e| e["name"] == name).unwrap()["input_schema"]["properties"]
                .as_object()
                .unwrap()
                .clone()
        };
        let (create, mate) = (entry("create"), entry("mate"));
        // Deliberate differences, (field, attribute):
        let deliberate = [
            // A partner's type defaults to the picked gear's ("same", decision 2), an option create has not.
            ("type", "default"),
            ("type", "oneOf"),
            // Likewise the partner's bore defaults to the picked gear's bore and keyway.
            ("bore_type", "default"),
            ("bore_type", "oneOf"),
            // Create's strong wheel is offered for the starts in its own form (an edited wheel's);
            // Mate's for the picked worm's, which the dialog hook offers (crate::dialog).
            ("wheel_kind", "oneOf"),
        ];
        let compared = ["title", "type", "default", "minimum", "maximum", "exclusiveMinimum", "exclusiveMaximum", "unit", "oneOf"];
        let mut shared = 0;
        for (key, field) in &mate {
            let Some(theirs) = create.get(key) else { continue };
            shared += 1;
            for attribute in compared {
                if deliberate.contains(&(key.as_str(), attribute)) {
                    continue;
                }
                assert_eq!(field.get(attribute), theirs.get(attribute), "mate's {key} {attribute} differs from create's");
            }
        }
        // ring_rim (stage 2b Task 7), rack_height (Task 8); wheel_kind, starts and worm_length
        // (the worm drive: a picked worm's wheel, a picked wheel's worm)
        assert_eq!(shared, 36);
        // The deliberate option lists are create's with "same" first. Only the manual page an
        // option names may differ: mate's ring partner is a ring round the picked pinion, so it
        // names "Pinion in a ring gear" where create's ring names "Ring gear" (manifest.rs pins both);
        // and mate's partner types are offered by the relation (`x-solidcraft-when`, field_rules).
        let without_page = |options: &[Value]| -> Vec<Value> {
            options
                .iter()
                .map(|o| {
                    let mut o = o.clone();
                    o.as_object_mut().unwrap().remove("description");
                    o.as_object_mut().unwrap().remove("x-solidcraft-when");
                    o
                })
                .collect()
        };
        // Mate's worm drive makes a worm or a worm wheel by its relation, not by this type.
        let not_worm = |o: &&Value| !matches!(o["const"].as_str(), Some("worm" | "worm_wheel"));
        for key in ["type", "bore_type"] {
            let options = mate[key]["oneOf"].as_array().unwrap();
            let theirs: Vec<Value> = create[key]["oneOf"].as_array().unwrap().iter().filter(not_worm).cloned().collect();
            assert_eq!(options[0]["const"], "same", "{key}");
            assert_eq!(without_page(&options[1..]), without_page(&theirs), "{key}");
            let pages = |options: &[Value]| options.iter().filter(|o| o["const"] != "ring").map(|o| o["description"].clone()).collect::<Vec<_>>();
            assert_eq!(pages(&options[1..]), pages(&theirs), "{key}");
            assert_eq!(mate[key]["default"], "same", "{key}");
        }
    }

    /// Worm drive: the wheel's 40 teeth by default, the strong wheel unless one is chosen (and
    /// whether it was), a picked wheel's worm of 1 start and 40 mm; the partner's type is no
    /// field of it.
    #[test]
    fn worm_drive_reads_its_own_fields() {
        let p = parse(json!({"gear_id": "g1", "relation": "worm_drive", "type": "rack"})).unwrap();
        assert_eq!((p.relation, p.gear_type.clone(), p.size), (Relation::WormDrive, None, Size::Teeth(40)));
        assert_eq!((p.wheel_kind.clone(), p.wheel_kind_given, p.starts, p.worm_length), (WheelKind::Strong, false, 1, 40.0));
        let p = parse(json!({"gear_id": "g1", "relation": "worm_drive", "wheel_kind": "plain", "starts": 3, "worm_length": 55, "teeth": 30})).unwrap();
        assert_eq!((p.wheel_kind, p.wheel_kind_given, p.starts, p.worm_length, p.size), (WheelKind::Plain, true, 3, 55.0, Size::Teeth(30)));
        assert_eq!(parse(json!({"gear_id": "g1", "relation": "worm_drive", "wheel_kind": "hollow"})).unwrap_err().field, "wheel_kind");
        // the other relations keep their 20 teeth
        assert_eq!(parse(json!({"gear_id": "g1"})).unwrap().size, Size::Teeth(20));
    }

    /// What Mate shows for a worm drive: the wheel's kind, its size and width, the worm's starts and
    /// length; not the partner's type nor the fields only a type shows.
    #[test]
    fn worm_drive_shows_its_fields() {
        let manifest: Value = serde_json::from_str(include_str!("../../../gears/plugin.json")).unwrap();
        let entry = manifest["runtime"]["entries"].as_array().unwrap().iter().find(|e| e["name"] == "mate").unwrap();
        let props = entry["input_schema"]["properties"].as_object().unwrap();
        let mut given: serde_json::Map<String, Value> = props.iter().filter_map(|(k, p)| Some((k.clone(), p.get("default")?.clone()))).collect();
        given.insert("relation".into(), json!("worm_drive"));
        given.insert("type".into(), json!("rack"));
        let shown = crate::params::tests::shown(props, &given);
        for key in ["wheel_kind", "size_by", "teeth", "starts", "worm_length", "own_face_width", "angle", "bore_type", "hub", "body_style", "bore_oversize", "root_fillet"] {
            assert!(shown.iter().any(|k| k == key), "{key} not shown: {shown:?}");
        }
        for key in ["type", "rack_height", "ring_rim", "rack_offset", "tooth_chamfer", "helix_angle", "hand", "module", "side", "gap"] {
            assert!(!shown.iter().any(|k| k == key), "{key} shown: {shown:?}");
        }
        for relation in ["meshes", "crossed", "same_shaft"] {
            given.insert("relation".into(), json!(relation));
            let shown = crate::params::tests::shown(props, &given);
            assert!(!shown.iter().any(|k| ["wheel_kind", "starts", "worm_length"].contains(&k.as_str())), "{relation}: {shown:?}");
        }
        assert_eq!(props["teeth"]["x-solidcraft-defaults"], json!([{"when": {"field": "relation", "eq": "worm_drive"}, "value": 40}]));
    }

    /// A ring partner is read with its rim (5 mm by default), a rack partner with its height (12
    /// mm by default).
    #[test]
    fn ring_and_rack_partners_are_read_with_their_sizes() {
        let p = parse(json!({"gear_id": "g1", "relation": "meshes", "type": "ring"})).unwrap();
        assert_eq!((p.gear_type, p.ring_rim), (Some(GearType::Ring), 5.0));
        let p = parse(json!({"gear_id": "g1", "relation": "meshes", "type": "ring", "ring_rim": 8})).unwrap();
        assert_eq!(p.ring_rim, 8.0);
        // the rim is read (and type-checked) whatever the type, as every key is
        assert_eq!(parse(json!({"gear_id": "g1", "ring_rim": 7})).unwrap().ring_rim, 7.0);
        assert_eq!(parse(json!({"gear_id": "g1", "ring_rim": "thick"})).unwrap_err().field, "ring_rim");
        let p = parse(json!({"gear_id": "g1", "relation": "meshes", "type": "rack"})).unwrap();
        assert_eq!((p.gear_type, p.rack_height, p.rack_offset), (Some(GearType::Rack), 12.0, 0.0));
        let p = parse(json!({"gear_id": "g1", "relation": "meshes", "type": "rack", "rack_height": 15})).unwrap();
        assert_eq!(p.rack_height, 15.0);
        assert_eq!(parse(json!({"gear_id": "g1", "rack_height": "tall"})).unwrap_err().field, "rack_height");
    }

    /// `rack_offset` is shown beside a picked gear with a wheel partner only, so it counts only
    /// then; its type is still read first, as every key's is.
    #[test]
    fn rack_offset_counts_only_where_it_is_shown() {
        let offset = |v: Value| parse(v).unwrap().rack_offset;
        assert_eq!(offset(json!({"gear_id": "g1", "relation": "meshes", "type": "same", "rack_offset": 3})), 3.0);
        assert_eq!(offset(json!({"gear_id": "g1", "rack_offset": -2.5})), -2.5);
        assert_eq!(offset(json!({"gear_id": "g1", "relation": "meshes", "type": "spur", "rack_offset": 3})), 3.0);
        for hidden in [json!({"relation": "crossed"}), json!({"relation": "same_shaft"}), json!({"type": "ring"}), json!({"type": "rack"})] {
            let mut p = json!({"gear_id": "g1", "rack_offset": 3});
            p.as_object_mut().unwrap().extend(hidden.as_object().unwrap().clone());
            assert_eq!(offset(p), 0.0, "{hidden}");
        }
        assert_eq!(parse(json!({"gear_id": "g1", "rack_offset": "far"})).unwrap_err().field, "rack_offset");
    }

    /// A ring gear or a rack meshes only on a parallel axis: crossed axes refuse either type on
    /// the relation; the same shaft refuses it on the type (as before).
    #[test]
    fn a_ring_or_rack_partner_meshes_only_on_a_parallel_axis() {
        for t in ["ring", "rack"] {
            let e = parse(json!({"gear_id": "g1", "relation": "crossed", "type": t})).unwrap_err();
            assert_eq!((e.field, e.reason.as_str()), ("relation", "a ring gear or a rack meshes only on a parallel axis"), "{t}");
            assert_eq!(parse(json!({"gear_id": "g1", "relation": "same_shaft", "type": t})).unwrap_err().field, "type", "{t}");
        }
    }

    /// `ratio` is shown only when sizing by ratio, so its range counts only then; its type is
    /// still read first, as every key's is. Its range is the picked gear's (the ratios that give
    /// 4 to 400 teeth), so it is judged with the picked gear (`teeth_for_ratio`).
    #[test]
    fn ratio_is_range_checked_only_when_it_sizes_the_partner() {
        let p = parse(json!({"gear_id": "g1", "ratio": 0})).unwrap();
        assert_eq!(p.size, Size::Teeth(20));
        let p = parse(json!({"gear_id": "g1", "size_by": "teeth", "ratio": -3, "teeth": 30})).unwrap();
        assert_eq!(p.size, Size::Teeth(30));
        let p = parse(json!({"gear_id": "g1", "relation": "same_shaft", "size_by": "ratio", "ratio": 0})).unwrap();
        assert_eq!(p.size, Size::Teeth(20));
        assert_eq!(parse(json!({"gear_id": "g1", "size_by": "ratio", "ratio": 0})).unwrap().size, Size::Ratio(0.0));
        assert_eq!(parse(json!({"gear_id": "g1", "relation": "crossed", "size_by": "ratio", "ratio": -1})).unwrap().size, Size::Ratio(-1.0));
        let e = gear_math::mesh::teeth_for_ratio(20, 0.0).unwrap_err();
        assert_eq!((e.field, e.reason.as_str()), ("ratio", "Ratio 0 is too small: use 0.2 to 20 (the partner needs 4 to 400 teeth)."));
        assert_eq!(parse(json!({"gear_id": "g1", "ratio": "two"})).unwrap_err().field, "ratio");
    }
}
