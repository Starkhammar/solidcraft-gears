//! The ratio of a gear train, in plain words: for a pair being made or edited and for the whole
//! train it belongs to. Pure: it reads the stored gears and links, never the host.
//!
//! A train is the set of gears joined by links. Its root is the gear no link points to as `b`
//! (each partner is a link's `b`, made from the gear picked as its `a`); its ends are the gears
//! that are no link's `a`. A gear's speed is followed from the root through every link: a mesh
//! multiplies it by the driving teeth over the driven ones (so an idler drops out by itself), a
//! shaft keeps it, an external pair turns the other way, a ring pair the same way, and a crossed
//! pair's direction is left unsaid (it depends on the hands and the shaft angle), as is a worm
//! pair's (a worm's teeth are its starts: 40 : 1 for one start and 40 teeth; the worm drives, so
//! a train is read from it whichever of the two was picked). A rack moves:
//! its speed is a travel in mm, the pinion's pitch circle per turn.

use crate::store::{kinds, Link};
use gear_math::dims::cyl_dims;
use gear_math::spec::{GearSpec, GearType};
use serde_json::{json, Value};
use std::cmp::Ordering;
use std::collections::{BTreeMap, VecDeque};
use std::f64::consts::PI;

/// At most this many train lines in a hint; the rest are counted (`and N more`).
pub const MAX_TRAIN_LINES: usize = 6;
/// The longest hint SolidCraft takes, in bytes.
pub const HINT_MAX: usize = 1024;
/// Between the lines of a hint: SolidCraft refuses a hint with a line break (the whole reply).
pub const SEPARATOR: &str = " · ";

/// What the ratio needs of a gear.
#[derive(Clone, Debug, PartialEq)]
pub struct Wheel {
    pub teeth: u32,
    /// A rack moves instead of turning.
    pub rack: bool,
    /// The transverse module, mm: a rack's travel per pinion turn is pi times it times the
    /// pinion's teeth.
    pub m_t: f64,
}

impl Wheel {
    pub fn of(spec: &GearSpec) -> Wheel {
        Wheel { teeth: spec.teeth, rack: spec.gear_type == GearType::Rack, m_t: cyl_dims(spec).m_t }
    }
}

/// How a gear moves for one unit of the root's motion (a turn, or a mm for a rack root): turns,
/// or mm for a rack; the direction relative to the root when the data decides it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    pub amount: f64,
    pub linear: bool,
    /// true: the same way as the root, false: the opposite way, none: not known (a crossed pair
    /// or a rack on the way).
    pub same_way: Option<bool>,
}

/// A train: its root and the motion of each end per unit of the root's.
#[derive(Clone, Debug, PartialEq)]
pub struct Train {
    pub root: String,
    pub root_linear: bool,
    pub ends: Vec<(String, Motion)>,
}

/// Orders gear ids as people count them: g2 before g10.
pub fn id_order(a: &str, b: &str) -> Ordering {
    fn split(s: &str) -> (&str, Option<u64>) {
        let at = s.find(|c: char| c.is_ascii_digit()).unwrap_or(s.len());
        let (prefix, digits) = s.split_at(at);
        (prefix, if digits.bytes().all(|c| c.is_ascii_digit()) { digits.parse::<u64>().ok() } else { None })
    }
    let ((pa, na), (pb, nb)) = (split(a), split(b));
    pa.cmp(pb).then(na.cmp(&nb)).then(a.cmp(b))
}

/// The kinds of link a ratio follows.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Shaft,
    Gear,
    Internal,
    Crossed,
    Rack,
    Worm,
}

impl Kind {
    /// None for a kind this version does not know: it does not drive.
    fn of(kind: &str) -> Option<Kind> {
        match kind {
            kinds::SHAFT => Some(Kind::Shaft),
            kinds::GEAR => Some(Kind::Gear),
            kinds::INTERNAL => Some(Kind::Internal),
            kinds::CROSSED => Some(Kind::Crossed),
            kinds::RACK => Some(Kind::Rack),
            kinds::WORM => Some(Kind::Worm),
            _ => None,
        }
    }
}

/// The motion of `to` for `from`'s motion `m` along a link of `kind`, either way round (the
/// factor is the same), or none when the link does not drive (no teeth, or two racks).
fn step(from: &Wheel, to: &Wheel, kind: Kind, m: Motion) -> Option<Motion> {
    let (za, zb) = (from.teeth as f64, to.teeth as f64);
    if za <= 0.0 || zb <= 0.0 {
        return None;
    }
    let turn = |factor: f64, flips: Option<bool>| Motion {
        amount: m.amount * factor,
        linear: false,
        same_way: match (m.same_way, flips) {
            (Some(same), Some(flip)) => Some(same != flip),
            _ => None,
        },
    };
    match kind {
        Kind::Shaft => Some(Motion { linear: from.rack || to.rack, ..m }),
        Kind::Gear => Some(turn(za / zb, Some(true))),
        Kind::Internal => Some(turn(za / zb, Some(false))),
        Kind::Crossed | Kind::Worm => Some(turn(za / zb, None)),
        Kind::Rack => {
            let m_t = if from.rack { from.m_t } else { to.m_t };
            match (from.rack, to.rack) {
                // the pinion turns, the rack moves its pitch circle per turn
                (false, true) => Some(Motion { amount: m.amount * PI * m_t * za, linear: true, same_way: None }),
                (true, false) => Some(Motion { amount: m.amount / (PI * m_t * zb), linear: false, same_way: None }),
                _ => None,
            }
        }
    }
}

/// The gears and the links between them, by index: what a ratio follows. Built once, then every
/// question is a walk over indices (the dialog hook reads designs of a few hundred gears within
/// its fuel).
pub struct Net<'a> {
    /// The gears in counting order (g2 before g10), with their wheels.
    ids: Vec<&'a str>,
    wheels: Vec<Wheel>,
    /// Each gear's links: the other gear, the kind, and whether this gear is the link's `a`.
    adj: Vec<Vec<(usize, Kind, bool)>>,
}

impl<'a> Net<'a> {
    /// The net of `gears` and the `links` (a, b, kind) between two of them; a link naming a gear
    /// not among them, or of a kind this version does not know, is left out.
    pub fn new(gears: impl IntoIterator<Item = (&'a str, Wheel)>, links: impl IntoIterator<Item = (&'a str, &'a str, &'a str)>) -> Net<'a> {
        let mut pairs: Vec<(&str, Wheel)> = gears.into_iter().collect();
        pairs.sort_by(|a, b| id_order(a.0, b.0));
        pairs.dedup_by(|a, b| a.0 == b.0);
        let (ids, wheels): (Vec<&str>, Vec<Wheel>) = pairs.into_iter().unzip();
        let index: BTreeMap<&str, usize> = ids.iter().enumerate().map(|(i, id)| (*id, i)).collect();
        let mut adj = vec![Vec::new(); ids.len()];
        for (a, b, kind) in links {
            let (Some(&ia), Some(&ib), Some(kind)) = (index.get(a), index.get(b), Kind::of(kind)) else { continue };
            // the worm drives whichever of the two was picked: its teeth (its starts, at most
            // `WORM_STARTS_MAX`) are fewer than any wheel's, so the train is read from it
            let (ia, ib) = if kind == Kind::Worm && wheels[ia].teeth > wheels[ib].teeth { (ib, ia) } else { (ia, ib) };
            if ia != ib {
                adj[ia].push((ib, kind, true));
                adj[ib].push((ia, kind, false));
            }
        }
        Net { ids, wheels, adj }
    }

    fn index(&self, id: &str) -> Option<usize> {
        self.ids.binary_search_by(|probe| id_order(probe, id)).ok()
    }

    /// The gears joined to gear `i` by links, `i` among them, in counting order.
    fn component(&self, i: usize, seen: &mut [bool]) -> Vec<usize> {
        let mut members = vec![i];
        seen[i] = true;
        let mut next = 0;
        while next < members.len() {
            let g = members[next];
            next += 1;
            for &(other, _, _) in &self.adj[g] {
                if !seen[other] {
                    seen[other] = true;
                    members.push(other);
                }
            }
        }
        members.sort_unstable();
        members
    }

    /// The train gear `id` is in, or none when no mesh link joins its gears.
    pub fn train_of(&self, id: &str) -> Option<Train> {
        let i = self.index(id)?;
        let members = self.component(i, &mut vec![false; self.ids.len()]);
        self.train_in(&members)
    }

    /// Every train (each set of gears joined by a mesh link once), by root.
    pub fn trains(&self) -> Vec<Train> {
        let mut seen = vec![false; self.ids.len()];
        let mut out = Vec::new();
        for i in 0..self.ids.len() {
            if !seen[i] {
                let members = self.component(i, &mut seen);
                out.extend(self.train_in(&members));
            }
        }
        out
    }

    /// The train of `members` (one component, in counting order), or none without a mesh link.
    fn train_in(&self, members: &[usize]) -> Option<Train> {
        if !members.iter().any(|&g| self.adj[g].iter().any(|(_, k, _)| *k != Kind::Shaft)) {
            return None;
        }
        // a root is no link's b
        let is_b = |g: usize| self.adj[g].iter().any(|(_, _, is_a)| !is_a);
        let root = members.iter().copied().find(|&g| !is_b(g)).or(members.first().copied())?;
        let root_linear = self.wheels[root].rack;
        let mut motion: Vec<Option<Motion>> = vec![None; self.ids.len()];
        motion[root] = Some(Motion { amount: 1.0, linear: root_linear, same_way: Some(true) });
        let mut queue = VecDeque::from([root]);
        while let Some(g) = queue.pop_front() {
            let Some(m) = motion[g] else { continue };
            for &(other, kind, _) in &self.adj[g] {
                if motion[other].is_some() {
                    continue;
                }
                if let Some(next) = step(&self.wheels[g], &self.wheels[other], kind, m) {
                    motion[other] = Some(next);
                    queue.push_back(other);
                }
            }
        }
        // Ends are decided per shaft group (gears joined by shaft links, turning together): a
        // group is an end when none of its gears drives a mesh (is a mesh link's a) and one is
        // driven by a mesh; the end is named by that gear (the first in counting order when
        // several are). A gear stacked on a shaft with nothing mated on it is never an end itself.
        let mut group = vec![usize::MAX; self.ids.len()];
        for &g in members {
            if group[g] != usize::MAX {
                continue;
            }
            let mut stack = vec![g];
            group[g] = g;
            while let Some(h) = stack.pop() {
                for &(other, kind, _) in &self.adj[h] {
                    if kind == Kind::Shaft && group[other] == usize::MAX {
                        group[other] = g;
                        stack.push(other);
                    }
                }
            }
        }
        let drives = |g: usize| self.adj[g].iter().any(|(_, k, is_a)| *is_a && *k != Kind::Shaft);
        let driven = |g: usize| self.adj[g].iter().any(|(_, k, is_a)| !is_a && *k != Kind::Shaft);
        // per group (by its first gear): whether a gear of it drives, and its first driven gear
        let mut group_drives = vec![false; self.ids.len()];
        let mut first_driven = vec![usize::MAX; self.ids.len()];
        for &g in members {
            group_drives[group[g]] |= drives(g);
            if driven(g) && first_driven[group[g]] == usize::MAX {
                first_driven[group[g]] = g;
            }
        }
        let ends = members
            .iter()
            .filter(|&&g| group[g] != group[root] && first_driven[group[g]] == g && !group_drives[group[g]])
            .filter_map(|&e| motion[e].map(|m| (self.ids[e].to_string(), m)))
            .collect();
        Some(Train { root: self.ids[root].to_string(), root_linear, ends })
    }
}

fn net<'a>(gears: &'a BTreeMap<String, Wheel>, links: &'a [Link]) -> Net<'a> {
    Net::new(gears.iter().map(|(id, w)| (id.as_str(), w.clone())), links.iter().map(|l| (l.a.as_str(), l.b.as_str(), l.kind.as_str())))
}

/// The train gear `id` is in, or none when no mesh link joins its gears.
pub fn train_of(gears: &BTreeMap<String, Wheel>, links: &[Link], id: &str) -> Option<Train> {
    net(gears, links).train_of(id)
}

/// Every train in the design (each set of gears joined by a mesh link once), by root.
pub fn trains(gears: &BTreeMap<String, Wheel>, links: &[Link]) -> Vec<Train> {
    net(gears, links).trains()
}

/// A number for people: at most `decimals` decimals, no trailing zeros.
pub fn number(x: f64, decimals: usize) -> String {
    if !x.is_finite() {
        return "?".into();
    }
    let s = format!("{x:.decimals$}");
    let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s };
    if s == "-0" {
        "0".into()
    } else {
        s
    }
}

/// `r` turns of one gear for each turn of the other, as `1.9 : 1` (or `1 : 1.9` below one).
pub fn ratio_text(r: f64) -> String {
    if r >= 1.0 || r <= 0.0 {
        format!("{} : 1", number(r, 3))
    } else {
        format!("1 : {}", number(1.0 / r, 3))
    }
}

/// How `end` moves for the root's motion, after `<label> root → end: `.
fn motion_words(root: &str, root_linear: bool, end: &str, m: &Motion) -> String {
    match (root_linear, m.linear) {
        (false, false) => {
            let mut s = ratio_text(1.0 / m.amount);
            match m.same_way {
                Some(true) => s += &format!(", {end} turns the same way as {root}"),
                Some(false) => s += &format!(", {end} turns the opposite way to {root}"),
                None => {}
            }
            s
        }
        (false, true) => format!("{end} moves {} mm for each turn of {root}", number(m.amount, 2)),
        (true, false) => format!("{end} turns once for each {} mm {root} moves", number(1.0 / m.amount, 2)),
        (true, true) => format!("{end} moves {} mm for each mm {root} moves", number(m.amount, 3)),
    }
}

/// `g1 turns 1.9 times for each turn of g3`, turned round so the number is at least one.
fn plain_line(root: &str, end: &str, m: &Motion) -> Option<String> {
    if m.linear {
        return None;
    }
    let r = 1.0 / m.amount;
    let (faster, slower, times) = if r >= 1.0 { (root, end, r) } else { (end, root, 1.0 / r) };
    // a ratio that rounds to one reads as the same speed, never "turns 1 times"
    Some(match number(times, 3).as_str() {
        "1" => format!("{root} and {end} turn at the same speed"),
        n => format!("{faster} turns {n} times for each turn of {slower}"),
    })
}

/// The lines of a train: one per end (at most [`MAX_TRAIN_LINES`], then `and N more`), and the
/// plain sentence when it has one end.
pub fn train_lines(train: &Train) -> Vec<String> {
    let mut lines: Vec<String> = train
        .ends
        .iter()
        .take(MAX_TRAIN_LINES)
        .map(|(end, m)| format!("Whole train {} → {end}: {}", train.root, motion_words(&train.root, train.root_linear, end, m)))
        .collect();
    if train.ends.len() > MAX_TRAIN_LINES {
        lines.push(format!("and {} more", train.ends.len() - MAX_TRAIN_LINES));
    }
    if let [(end, m)] = &train.ends[..] {
        if !train.root_linear {
            lines.extend(plain_line(&train.root, end, m));
        }
    }
    lines
}

/// A pair's ratio after `label: `: `38 : 20 = 1.9 : 1` (driven teeth : driving teeth; a worm
/// pair's wheel teeth : starts, then in words, the worm driving whichever is `a`: `40 : 1, the
/// worm turns 40 times for each turn of the wheel`, `40 : 2 = 20 : 1, the worm turns 20 times
/// ...`), or how a rack moves for a turn of its pinion.
pub fn pair_words(a_id: &str, a: &Wheel, b_id: &str, b: &Wheel, kind: &str) -> String {
    match kind {
        kinds::SHAFT => format!("{b_id} turns with {a_id} on one shaft"),
        kinds::RACK => {
            let (pinion_id, pinion, rack_id, rack) = if a.rack { (b_id, b, a_id, a) } else { (a_id, a, b_id, b) };
            format!("{rack_id} moves {} mm for each turn of {pinion_id}", number(PI * rack.m_t * pinion.teeth as f64, 2))
        }
        // the worm drives whichever was picked: its teeth (its starts, at most `WORM_STARTS_MAX`)
        // are fewer than any wheel's (at least `WORM_WHEEL_TEETH_FLOOR`)
        kinds::WORM => {
            let (wheel, worm) = (a.teeth.max(b.teeth), a.teeth.min(b.teeth));
            let r = wheel as f64 / worm.max(1) as f64;
            let turns = format!("the worm turns {} times for each turn of the wheel", number(r, 3));
            if worm == 1 {
                format!("{wheel} : 1, {turns}")
            } else {
                format!("{wheel} : {worm} = {}, {turns}", ratio_text(r))
            }
        }
        _ => format!("{} : {} = {}", b.teeth, a.teeth, ratio_text(b.teeth as f64 / a.teeth.max(1) as f64)),
    }
}

/// The lines joined into one hint of at most [`HINT_MAX`] bytes: lines that do not fit are left
/// out, the last one kept saying how many.
pub fn join(lines: &[String]) -> String {
    // how many lines a line stands for: an `and N more` line its N, any other one
    let weight = |line: &String| {
        line.strip_prefix("and ").and_then(|r| r.strip_suffix(" more")).and_then(|n| n.parse::<usize>().ok()).unwrap_or(1)
    };
    let mut out = String::new();
    for (i, line) in lines.iter().enumerate() {
        let piece = if out.is_empty() { line.clone() } else { format!("{SEPARATOR}{line}") };
        let rest = lines.len() - i;
        let tail = format!("{SEPARATOR}and {} more", lines[i..].iter().map(weight).sum::<usize>());
        if out.len() + piece.len() + if rest > 1 { tail.len() } else { 0 } > HINT_MAX {
            if out.len() + tail.len() <= HINT_MAX {
                out += &tail;
            }
            break;
        }
        out += &piece;
    }
    out
}

/// `x` to nine decimals, so a ratio of whole teeth reads as written (1.9, not 1.9000000000000001).
fn tidy(x: f64) -> f64 {
    (x * 1e9).round() / 1e9
}

/// A train for List: its root, its gears, and each end's ratio (turns of the root per turn of
/// the end), travel (mm of a rack end per turn of the root) and direction.
pub fn train_reply(train: &Train) -> Value {
    let ends: Vec<Value> = train
        .ends
        .iter()
        .map(|(end, m)| {
            let mut v = json!({"gear": end, "text": format!("{} → {end}: {}", train.root, motion_words(&train.root, train.root_linear, end, m))});
            match (train.root_linear, m.linear) {
                (false, false) => v["ratio"] = json!(tidy(1.0 / m.amount)),
                (false, true) => v["travel_per_turn"] = json!(tidy(m.amount)),
                (true, false) => v["travel_per_turn"] = json!(tidy(1.0 / m.amount)),
                (true, true) => v["travel_ratio"] = json!(tidy(m.amount)),
            }
            v["direction"] = match (train.root_linear || m.linear, m.same_way) {
                (false, Some(true)) => json!("same"),
                (false, Some(false)) => json!("opposite"),
                _ => Value::Null,
            };
            v
        })
        .collect();
    json!({"root": train.root, "ends": ends})
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wheel(teeth: u32) -> Wheel {
        Wheel { teeth, rack: false, m_t: 2.0 }
    }
    fn rack(teeth: u32) -> Wheel {
        Wheel { teeth, rack: true, m_t: 2.0 }
    }
    fn link(a: &str, b: &str, kind: &str) -> Link {
        Link { a: a.into(), b: b.into(), kind: kind.into() }
    }
    fn gears(list: &[(&str, Wheel)]) -> BTreeMap<String, Wheel> {
        list.iter().map(|(id, w)| (id.to_string(), w.clone())).collect()
    }
    fn owner() -> (BTreeMap<String, Wheel>, Vec<Link>) {
        (gears(&[("g1", wheel(20)), ("g2", wheel(20)), ("g3", wheel(38))]), vec![link("g1", "g2", "gear"), link("g2", "g3", "gear")])
    }

    #[test]
    fn the_owners_train() {
        let (g, l) = owner();
        assert_eq!(pair_words("g2", &g["g2"], "g3", &g["g3"], "gear"), "38 : 20 = 1.9 : 1");
        let t = train_of(&g, &l, "g2").unwrap();
        assert_eq!(t.root, "g1");
        assert_eq!(
            train_lines(&t),
            ["Whole train g1 → g3: 1.9 : 1, g3 turns the same way as g1", "g1 turns 1.9 times for each turn of g3"]
        );
    }

    #[test]
    fn a_two_gear_train_turns_the_other_way() {
        let g = gears(&[("g1", wheel(20)), ("g2", wheel(30))]);
        let t = train_of(&g, &[link("g1", "g2", "gear")], "g1").unwrap();
        assert_eq!(train_lines(&t)[0], "Whole train g1 → g2: 1.5 : 1, g2 turns the opposite way to g1");
        // turned round below one
        let t = train_of(&gears(&[("g1", wheel(30)), ("g2", wheel(20))]), &[link("g1", "g2", "gear")], "g2").unwrap();
        assert_eq!(
            train_lines(&t),
            ["Whole train g1 → g2: 1 : 1.5, g2 turns the opposite way to g1", "g2 turns 1.5 times for each turn of g1"]
        );
    }

    #[test]
    fn an_idler_drops_out() {
        let g = gears(&[("g1", wheel(20)), ("g2", wheel(57)), ("g3", wheel(40))]);
        let t = train_of(&g, &[link("g1", "g2", "gear"), link("g2", "g3", "gear")], "g3").unwrap();
        assert_eq!(train_lines(&t)[0], "Whole train g1 → g3: 2 : 1, g3 turns the same way as g1");
    }

    #[test]
    fn a_compound_shaft_multiplies() {
        // g1 z20 drives g2 z40; g3 z15 on g2's shaft drives g4 z45: 2 x 3 = 6
        let g = gears(&[("g1", wheel(20)), ("g2", wheel(40)), ("g3", wheel(15)), ("g4", wheel(45))]);
        let l = [link("g1", "g2", "gear"), link("g2", "g3", "shaft"), link("g3", "g4", "gear")];
        let t = train_of(&g, &l, "g1").unwrap();
        assert_eq!(t.ends.len(), 1);
        assert_eq!(train_lines(&t), ["Whole train g1 → g4: 6 : 1, g4 turns the same way as g1", "g1 turns 6 times for each turn of g4"]);
        assert_eq!(pair_words("g2", &g["g2"], "g3", &g["g3"], "shaft"), "g3 turns with g2 on one shaft");
    }

    #[test]
    fn a_ring_pair_turns_the_same_way() {
        let g = gears(&[("g1", wheel(20)), ("g2", wheel(60))]);
        let t = train_of(&g, &[link("g1", "g2", "internal")], "g2").unwrap();
        assert_eq!(train_lines(&t)[0], "Whole train g1 → g2: 3 : 1, g2 turns the same way as g1");
        // a pinion in a picked ring: the ring is the root
        let t = train_of(&g, &[link("g2", "g1", "internal")], "g2").unwrap();
        assert_eq!(train_lines(&t)[0], "Whole train g2 → g1: 1 : 3, g1 turns the same way as g2");
    }

    #[test]
    fn a_crossed_pair_says_no_direction() {
        let g = gears(&[("g1", wheel(20)), ("g2", wheel(30)), ("g3", wheel(30))]);
        let t = train_of(&g, &[link("g1", "g2", "crossed"), link("g2", "g3", "gear")], "g1").unwrap();
        assert_eq!(train_lines(&t)[0], "Whole train g1 → g3: 1.5 : 1");
    }

    /// A worm's teeth are its starts: the pair reads wheel teeth : starts whichever was picked,
    /// with no direction said (it depends on the hand), and a worm drive's train slows by the
    /// ratio.
    #[test]
    fn a_worm_pair_reads_teeth_to_starts() {
        let g = gears(&[("g1", wheel(1)), ("g2", wheel(40)), ("g3", wheel(2))]);
        assert_eq!(pair_words("g1", &g["g1"], "g2", &g["g2"], "worm"), "40 : 1, the worm turns 40 times for each turn of the wheel");
        assert_eq!(pair_words("g2", &g["g2"], "g1", &g["g1"], "worm"), "40 : 1, the worm turns 40 times for each turn of the wheel");
        assert_eq!(pair_words("g3", &g["g3"], "g2", &g["g2"], "worm"), "40 : 2 = 20 : 1, the worm turns 20 times for each turn of the wheel");
        let t = train_of(&g, &[link("g1", "g2", "worm")], "g2").unwrap();
        assert_eq!(train_lines(&t), ["Whole train g1 → g2: 40 : 1", "g1 turns 40 times for each turn of g2"]);
        assert_eq!(train_reply(&t)["ends"][0]["ratio"], 40.0);
        assert_eq!(train_reply(&t)["ends"][0]["direction"], Value::Null);
        // a wheel picked first: the train is still read from the worm, which drives
        let t = train_of(&g, &[link("g2", "g1", "worm")], "g2").unwrap();
        assert_eq!(train_lines(&t), ["Whole train g1 → g2: 40 : 1", "g1 turns 40 times for each turn of g2"]);
    }

    /// A worm pair's line (the Mate hint's words), and a train through it: worm g1 drives wheel
    /// g2 of 40 teeth, g3 (20 teeth) on the wheel's shaft drives g4 (40): the worm turns 80 times
    /// for each turn of g4, with no direction said past the worm.
    #[test]
    fn a_worm_pair_line() {
        let g = gears(&[("g1", wheel(1)), ("g2", wheel(40)), ("g3", wheel(20)), ("g4", wheel(40)), ("g5", wheel(2))]);
        assert_eq!(pair_words("g1", &g["g1"], "g2", &g["g2"], "worm"), "40 : 1, the worm turns 40 times for each turn of the wheel");
        assert_eq!(pair_words("g5", &g["g5"], "g2", &g["g2"], "worm"), "40 : 2 = 20 : 1, the worm turns 20 times for each turn of the wheel");
        let links = [link("g1", "g2", "worm"), link("g2", "g3", "shaft"), link("g3", "g4", "gear")];
        let t = train_of(&g, &links, "g4").unwrap();
        assert_eq!(train_lines(&t), ["Whole train g1 → g4: 80 : 1", "g1 turns 80 times for each turn of g4"]);
        assert_eq!(train_reply(&t)["ends"][0]["direction"], Value::Null);
    }

    #[test]
    fn a_rack_end_moves_per_turn() {
        let g = gears(&[("g1", wheel(20)), ("g2", rack(30))]);
        let l = [link("g1", "g2", "rack")];
        let t = train_of(&g, &l, "g1").unwrap();
        // pi x 2 x 20
        assert_eq!(train_lines(&t), ["Whole train g1 → g2: g2 moves 125.66 mm for each turn of g1"]);
        assert_eq!(pair_words("g1", &g["g1"], "g2", &g["g2"], "rack"), "g2 moves 125.66 mm for each turn of g1");
        assert_eq!(train_reply(&t)["ends"][0]["travel_per_turn"].as_f64().map(|x| (x * 100.0).round()), Some(12566.0));
        // a pinion on a picked rack: the rack is the root
        let t = train_of(&g, &[link("g2", "g1", "rack")], "g1").unwrap();
        assert_eq!(train_lines(&t), ["Whole train g2 → g1: g1 turns once for each 125.66 mm g2 moves"]);
    }

    #[test]
    fn a_branch_has_a_line_per_end() {
        let mut list = vec![("g1", wheel(20))];
        let names: Vec<String> = (2..=10).map(|i| format!("g{i}")).collect();
        for n in &names {
            list.push((n.as_str(), wheel(40)));
        }
        let g = gears(&list);
        let l: Vec<Link> = names.iter().map(|n| link("g1", n, "gear")).collect();
        let t = train_of(&g, &l, "g5").unwrap();
        let lines = train_lines(&t);
        assert_eq!(lines.len(), MAX_TRAIN_LINES + 1);
        assert_eq!(lines[0], "Whole train g1 → g2: 2 : 1, g2 turns the opposite way to g1");
        assert_eq!(lines[MAX_TRAIN_LINES], "and 3 more");
        // ends in counting order: g10 last
        assert_eq!(t.ends.last().unwrap().0, "g10");
    }

    #[test]
    fn a_shaft_passenger_is_no_end() {
        // g2 on g1's shaft with nothing mated on it; g1 drives g3
        let g = gears(&[("g1", wheel(20)), ("g2", wheel(30)), ("g3", wheel(40))]);
        let t = train_of(&g, &[link("g1", "g2", "shaft"), link("g1", "g3", "gear")], "g2").unwrap();
        assert_eq!(t.ends.iter().map(|(e, _)| e.as_str()).collect::<Vec<_>>(), ["g3"]);
        // the last meshed gear carrying a stacked gear: its shaft group is the end, named by the
        // member that meshes (g2), at 40 / 20
        let g = gears(&[("g1", wheel(20)), ("g2", wheel(40)), ("g3", wheel(15))]);
        let t = train_of(&g, &[link("g1", "g2", "gear"), link("g2", "g3", "shaft")], "g3").unwrap();
        assert_eq!(t.ends.iter().map(|(e, _)| e.as_str()).collect::<Vec<_>>(), ["g2"]);
        assert_eq!(train_lines(&t)[0], "Whole train g1 → g2: 2 : 1, g2 turns the opposite way to g1");
        // a stacked gear under the last of three: still one end
        let g = gears(&[("g1", wheel(20)), ("g2", wheel(40)), ("g3", wheel(30)), ("g4", wheel(15))]);
        let t = train_of(&g, &[link("g1", "g2", "gear"), link("g2", "g3", "gear"), link("g3", "g4", "shaft")], "g1").unwrap();
        assert_eq!(t.ends.iter().map(|(e, _)| e.as_str()).collect::<Vec<_>>(), ["g3"]);
    }

    #[test]
    fn nearly_one_is_the_same_speed() {
        // 2001 : 2000 rounds to one at three decimals
        let m = Motion { amount: 2000.0 / 2001.0, linear: false, same_way: Some(true) };
        assert_eq!(plain_line("g1", "g2", &m).unwrap(), "g1 and g2 turn at the same speed");
        let m = Motion { amount: 1.0 / 1.9, linear: false, same_way: Some(true) };
        assert_eq!(plain_line("g1", "g2", &m).unwrap(), "g1 turns 1.9 times for each turn of g2");
        let m = Motion { amount: 1.9, linear: false, same_way: Some(true) };
        assert_eq!(plain_line("g1", "g2", &m).unwrap(), "g2 turns 1.9 times for each turn of g1");
    }

    #[test]
    fn no_train_without_a_mesh() {
        let g = gears(&[("g1", wheel(20)), ("g2", wheel(30))]);
        assert_eq!(train_of(&g, &[], "g1"), None);
        assert_eq!(train_of(&g, &[link("g1", "g2", "shaft")], "g1"), None);
        assert!(trains(&g, &[]).is_empty());
    }

    #[test]
    fn trains_lists_each_once() {
        let (mut g, mut l) = owner();
        g.insert("g4".into(), wheel(10));
        g.insert("g5".into(), wheel(30));
        l.push(link("g4", "g5", "gear"));
        let t = trains(&g, &l);
        assert_eq!(t.iter().map(|t| t.root.as_str()).collect::<Vec<_>>(), ["g1", "g4"]);
        let reply = train_reply(&t[0]);
        assert_eq!(reply["ends"][0]["direction"], "same");
        assert_eq!(reply["ends"][0]["ratio"], 1.9);
        assert_eq!(reply["ends"][0]["text"], "g1 → g3: 1.9 : 1, g3 turns the same way as g1");
    }

    #[test]
    fn numbers_and_ids() {
        assert_eq!(number(1.9000001, 3), "1.9");
        assert_eq!(number(2.0, 3), "2");
        assert_eq!(ratio_text(1.0), "1 : 1");
        assert_eq!(ratio_text(31.0 / 17.0), "1.824 : 1");
        assert_eq!(id_order("g2", "g10"), Ordering::Less);
        let mut ids = vec!["g10", "g9", "g1"];
        ids.sort_by(|a, b| id_order(a, b));
        assert_eq!(ids, ["g1", "g9", "g10"]);
    }

    #[test]
    fn join_keeps_within_the_hint_limit() {
        let lines: Vec<String> = (0..40).map(|i| format!("Whole train g{i} → g{}: {}", i + 1, "x".repeat(40))).collect();
        let hint = join(&lines);
        assert!(hint.len() <= HINT_MAX, "{}", hint.len());
        assert!(hint.ends_with("more"), "{hint}");
        // the lines left out, an `and N more` among them counting its N
        let kept = hint.split(SEPARATOR).count() - 1;
        assert!(hint.ends_with(&format!("and {} more", 40 - kept)), "{hint}");
        let mut lines = lines.clone();
        lines.push("and 5 more".into());
        let hint = join(&lines);
        let kept = hint.split(SEPARATOR).count() - 1;
        assert!(hint.ends_with(&format!("and {} more", 40 - kept + 5)), "{hint}");
        assert!(!hint.contains('\n'));
        assert_eq!(join(&["a".into(), "b".into()]), "a · b");
    }
}
