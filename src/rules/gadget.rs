//! Gadget costing (Chapter Seven: Gadgetry).
//!
//! A Gadget is costed like a Character, then:
//! - its Reliability Number modifies the Factor Cost of every Ability;
//! - an italicized Attribute, and BODY with Hardened Defenses, add +2 Factor Cost;
//! - AV, EV and Range may be bought directly (Base Cost 5, Factor Cost 1);
//! - Drawbacks (including Ammo) reduce the cost, to no less than half (rounded up);
//! - finally the cost is divided by the Gadget Bonus: 4 if it can be Taken Away, else 2 (rounded up).
//!
//! Gadget Powers and Skills cannot be linked.
//!
//! An Omni-Gadget has a single AP rating: Base Cost 10, Factor Cost 5 plus its Ranges
//! and Reliability, divided by 5.

use serde::{Deserialize, Serialize};

use super::ap::ap_cost;
use super::catalog::{self, Attribute};
use super::cost::{ability_cost, modifier_note, modifier_total, purchase, resolve_all, Ability, Pick};

/// Reliability Number → Factor Cost modifier.
pub const RELIABILITY: &[(u32, i32)] = &[(0, 3), (2, 2), (3, 1), (5, 0), (7, -1), (9, -2), (11, -3)];

/// Ammo rating → Hero Point bonus. Ratings between rows use the row below.
pub const AMMO_BONUS: &[(u32, i32)] = &[(1, 20), (4, 10), (5, 8), (6, 6), (8, 5), (10, 4), (12, 3), (15, 2), (20, 1)];

const ITALIC_FACTOR_COST: i32 = 2;
const HARDENED_FACTOR_COST: i32 = 2;
const DIRECT_BASE_COST: u32 = 5;
const DIRECT_FACTOR_COST: i32 = 1;
const TAKEN_AWAY_DIVISOR: i32 = 4;
const FIXED_DIVISOR: i32 = 2;
const OMNI_BASE_COST: u32 = 10;
const OMNI_FACTOR_COST: i32 = 5;
const OMNI_DIVISOR: i32 = 5;
const LABORATORY_FACTOR_COST: u32 = 3;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GadgetAttribute {
    pub attribute: Attribute,
    pub aps: u32,
    /// The user may substitute it for their own in all situations.
    #[serde(default)]
    pub italic: bool,
    #[serde(default)]
    pub modifiers: Vec<Pick>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gadget {
    pub name: String,
    pub reliability: u32,
    pub taken_away: bool,
    #[serde(default)]
    pub hardened: bool,
    pub attributes: Vec<GadgetAttribute>,
    #[serde(default)]
    pub abilities: Vec<Ability>,
    #[serde(default)]
    pub av: u32,
    #[serde(default)]
    pub ev: u32,
    #[serde(default)]
    pub range: u32,
    pub ammo: Option<u32>,
    #[serde(default)]
    pub drawbacks: Vec<Pick>,
}

/// Kinds of Abilities an Omni-Gadget can mimic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OmniRange {
    /// Physical Attributes
    A,
    /// Mental Attributes
    B,
    /// Physical and Mental Powers
    C,
    /// Italicized Attributes (requires A or B)
    D,
}

impl OmniRange {
    fn factor_cost(self) -> i32 {
        match self {
            OmniRange::C => 2,
            _ => 1,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OmniGadget {
    pub name: String,
    pub aps: u32,
    pub reliability: u32,
    pub ranges: Vec<OmniRange>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum GadgetDesign {
    Standard(Gadget),
    Omni(OmniGadget),
}

impl GadgetDesign {
    pub fn name(&self) -> &str {
        match self {
            GadgetDesign::Standard(g) => &g.name,
            GadgetDesign::Omni(o) => &o.name,
        }
    }

    /// Stat block form, e.g. "Machinegun [Body: 6, AV: 5, EV: 5, Range: 5, Ammo: 10, R#: 2]".
    /// R# 0 (never breaks down) is not listed, as in the books.
    pub fn summary(&self) -> String {
        let reliability = |r: u32| (r > 0).then(|| format!("R#: {r}"));
        let parts: Vec<String> = match self {
            GadgetDesign::Standard(g) => g.attributes.iter()
                .map(|a| format!("{:?}: {}{}", a.attribute, a.aps, modifier_note(&a.modifiers)))
                .chain(g.abilities.iter().map(|a| format!("{}: {}{}", a.name, a.aps, modifier_note(&a.modifiers))))
                .chain([("AV", g.av), ("EV", g.ev), ("Range", g.range)].into_iter()
                    .filter(|(_, aps)| *aps > 0)
                    .map(|(label, aps)| format!("{label}: {aps}")))
                .chain(g.ammo.map(|ammo| format!("Ammo: {ammo}")))
                .chain(reliability(g.reliability))
                .collect(),
            GadgetDesign::Omni(o) => {
                let ranges: String = o.ranges.iter().map(|r| format!("{r:?}")).collect();
                [format!("Omni-Gadget {ranges}: {}", o.aps)].into_iter().chain(reliability(o.reliability)).collect()
            }
        };
        format!("{} [{}]", self.name(), parts.join(", "))
    }
}

fn div_ceil(n: i32, d: i32) -> i32 {
    n / d + i32::from(n % d > 0)
}

fn lookup(table: &[(u32, i32)], key: u32) -> Option<i32> {
    table.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
}

fn ammo_bonus(ammo: u32) -> i32 {
    AMMO_BONUS.iter().rev().find(|(rating, _)| *rating <= ammo).map_or(0, |(_, v)| *v)
}

/// Hero Point cost to build a Laboratory (or Workshop) of `aps` APs.
pub fn laboratory_cost(aps: u32) -> u32 {
    ap_cost(LABORATORY_FACTOR_COST, aps)
}

pub fn gadget_cost(design: &GadgetDesign, warnings: &mut Vec<String>) -> i32 {
    match design {
        GadgetDesign::Standard(g) => standard_cost(g, warnings),
        GadgetDesign::Omni(o) => omni_cost(o, warnings),
    }
}

/// Factor Cost modifier for a Reliability Number (0 with a warning if invalid).
fn reliability_modifier(name: &str, reliability: u32, warnings: &mut Vec<String>) -> i32 {
    lookup(RELIABILITY, reliability).unwrap_or_else(|| {
        warnings.push(format!("{name}: Reliability Number must be one of 0, 2, 3, 5, 7, 9, 11"));
        0
    })
}

fn standard_cost(g: &Gadget, warnings: &mut Vec<String>) -> i32 {
    let reliability = reliability_modifier(&g.name, g.reliability, warnings);
    if !g.attributes.iter().any(|a| a.attribute == Attribute::Body) {
        warnings.push(format!("{}: every Gadget needs a BODY", g.name));
    }

    let mut cost: i32 = 0;
    for a in &g.attributes {
        let fc = a.attribute.factor_cost() as i32
            + reliability
            + if a.italic { ITALIC_FACTOR_COST } else { 0 }
            + if g.hardened && a.attribute == Attribute::Body { HARDENED_FACTOR_COST } else { 0 };
        let modifiers = modifier_total(&a.modifiers, warnings);
        cost = cost.saturating_add(purchase(modifiers.base_cost(0), fc.saturating_add(modifiers.factor_cost), a.aps));
    }
    for ability in &g.abilities {
        match ability_cost(ability, None, reliability, warnings) {
            Some(hp) => cost = cost.saturating_add(hp),
            None => warnings.push(format!("{}: unknown {}", g.name, ability.name)),
        }
    }
    for aps in [g.av, g.ev, g.range].into_iter().filter(|aps| *aps > 0) {
        cost = cost.saturating_add(purchase(DIRECT_BASE_COST, DIRECT_FACTOR_COST + reliability, aps));
    }

    let drawbacks = resolve_all(&g.drawbacks, catalog::drawback, warnings).iter()
        .fold(g.ammo.map_or(0, ammo_bonus), |sum, (_, v)| sum.saturating_add(*v));
    let cost = cost.saturating_sub(drawbacks).max(div_ceil(cost, 2));

    div_ceil(cost, if g.taken_away { TAKEN_AWAY_DIVISOR } else { FIXED_DIVISOR })
}

fn omni_cost(o: &OmniGadget, warnings: &mut Vec<String>) -> i32 {
    let has = |r| o.ranges.contains(&r);
    if has(OmniRange::D) && !(has(OmniRange::A) || has(OmniRange::B)) {
        warnings.push(format!("{}: Range D requires Range A or B", o.name));
    }
    let fc = OMNI_FACTOR_COST
        + o.ranges.iter().map(|r| r.factor_cost()).take(4).sum::<i32>()
        + reliability_modifier(&o.name, o.reliability, warnings);
    div_ceil(purchase(OMNI_BASE_COST, fc, o.aps), OMNI_DIVISOR)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::cost::AbilityKind;

    fn attr(attribute: Attribute, aps: u32) -> GadgetAttribute {
        GadgetAttribute { attribute, aps, italic: false, modifiers: vec![] }
    }

    fn power(name: &str, aps: u32) -> Ability {
        Ability { kind: AbilityKind::Power, name: name.into(), aps, linked: false, modifiers: vec![], subskills: vec![] }
    }

    fn cost(g: Gadget) -> (i32, Vec<String>) {
        let mut warnings = vec![];
        (gadget_cost(&GadgetDesign::Standard(g), &mut warnings), warnings)
    }

    #[test]
    fn costs_machinegun_example() {
        // AV, EV, Range at FC 3: 12 each; BODY at FC 8: 48; Base Costs 15; Ammo −4; ÷ 4.
        let machinegun = Gadget {
            name: "Machinegun".into(), reliability: 2, taken_away: true,
            attributes: vec![attr(Attribute::Body, 6)],
            av: 5, ev: 5, range: 5, ammo: Some(10),
            ..Default::default()
        };
        assert_eq!(cost(machinegun), (24, vec![]));
    }

    #[test]
    fn costs_batarang_with_catalog_gliding() {
        // The book's example prices Gliding at FC 1, Base Cost 10 (total 22); the formula
        // with Appendix D's FC 2, Base Cost 5 gives BODY 72 + Gliding 5 + 5 = 82, ÷ 4 = 21.
        let batarang = Gadget {
            name: "Batarang".into(), reliability: 0, taken_away: true,
            attributes: vec![attr(Attribute::Body, 7)],
            abilities: vec![power("Gliding", 2)],
            ..Default::default()
        };
        assert_eq!(cost(batarang).0, 21);
    }

    #[test]
    fn costs_giant_robot_example() {
        use Attribute::*;
        let bomb = Ability {
            modifiers: vec![Pick { name: "Miscellaneous Limitation".into(), level: None, value: Some(-2), ..Default::default() }],
            ..power("Bomb", 20)
        };
        let robot = Gadget {
            name: "Giant Robot".into(), reliability: 5, taken_away: false,
            attributes: vec![attr(Dex, 10), attr(Str, 20), attr(Body, 15), attr(Int, 5), attr(Will, 5), attr(Mind, 5)],
            abilities: vec![bomb, power("Skin Armor", 5)],
            drawbacks: vec![Pick { name: "Miscellaneous Drawback".into(), level: Some("Serious".into()), value: None, ..Default::default() }],
            ..Default::default()
        };
        // 973 − 25 = 948, ÷ 2.
        assert_eq!(cost(robot), (474, vec![]));
    }

    #[test]
    fn drawbacks_cannot_halve_cost_further() {
        // Booster Gold's suit gains Running 8 at R# 2: FC 4 → 40, ÷ 2 = 20.
        let suit = Gadget {
            name: "Battlesuit".into(), reliability: 2,
            attributes: vec![attr(Attribute::Body, 0)],
            abilities: vec![power("Running", 8)],
            ..Default::default()
        };
        assert_eq!(cost(suit.clone()).0, 20);
        let restricted = Gadget { ammo: Some(1), drawbacks: vec![Pick { name: "Guilt".into(), ..Default::default() }], ..suit };
        assert_eq!(cost(restricted).0, 10);
    }

    #[test]
    fn gadget_abilities_cannot_be_linked() {
        let g = Gadget {
            name: "Gun".into(), reliability: 5,
            attributes: vec![attr(Attribute::Body, 4)],
            abilities: vec![Ability { linked: true, ..power("Energy Blast", 5) }],
            ..Default::default()
        };
        // Linking ignored: Energy Blast 5 APs at FC 3 = 12 + 15; BODY 18; 45 ÷ 2.
        assert_eq!(cost(g), (23, vec!["Energy Blast cannot be linked here".to_owned()]));
    }

    #[test]
    fn italic_and_hardened_add_factor_cost() {
        let armor = |italic, hardened| Gadget {
            name: "Armor".into(), reliability: 5, hardened,
            attributes: vec![GadgetAttribute { italic, ..attr(Attribute::Body, 4) }],
            ..Default::default()
        };
        assert_eq!(cost(armor(false, false)).0, 9); // FC 6: 18 ÷ 2
        assert_eq!(cost(armor(true, true)).0, 15); // FC 10: 30 ÷ 2
    }

    #[test]
    fn costs_omni_gadget_example() {
        let fan = |reliability| GadgetDesign::Omni(OmniGadget {
            name: "Miniature Fan".into(), aps: 10, reliability,
            ranges: vec![OmniRange::A, OmniRange::B, OmniRange::C, OmniRange::D],
        });
        // FC 10: 160 + 10 = 170, ÷ 5 (the book's example, at R# 5).
        assert_eq!(gadget_cost(&fan(5), &mut vec![]), 34);
        // R# 0 adds +3: FC 13 = FC 10 + FC 3: 160 + 48 + 10 = 218, ÷ 5.
        assert_eq!(gadget_cost(&fan(0), &mut vec![]), 44);
    }

    #[test]
    fn warns_about_invalid_designs() {
        let (_, warnings) = cost(Gadget { name: "Thing".into(), reliability: 4, ..Default::default() });
        assert_eq!(warnings.len(), 2);
        let mut warnings = vec![];
        gadget_cost(&GadgetDesign::Omni(OmniGadget { name: "X".into(), aps: 5, reliability: 5, ranges: vec![OmniRange::D] }), &mut warnings);
        assert_eq!(warnings, ["X: Range D requires Range A or B"]);
    }

    #[test]
    fn summarizes_like_the_books() {
        let machinegun = GadgetDesign::Standard(Gadget {
            name: "Machinegun".into(), reliability: 2, taken_away: true,
            attributes: vec![attr(Attribute::Body, 6)],
            av: 5, ev: 5, range: 5, ammo: Some(10),
            ..Default::default()
        });
        assert_eq!(machinegun.summary(), "Machinegun [Body: 6, AV: 5, EV: 5, Range: 5, Ammo: 10, R#: 2]");
        let bracers = GadgetDesign::Standard(Gadget {
            name: "Wrist Bracers".into(), reliability: 0, attributes: vec![attr(Attribute::Body, 10)], ..Default::default()
        });
        assert_eq!(bracers.summary(), "Wrist Bracers [Body: 10]");
        let bomb = Ability {
            modifiers: vec![Pick { name: "Miscellaneous Limitation".into(), level: None, value: Some(-2), ..Default::default() }],
            ..power("Bomb", 20)
        };
        let robot = GadgetDesign::Standard(Gadget {
            name: "Giant Robot".into(), reliability: 5, attributes: vec![attr(Attribute::Body, 15)], abilities: vec![bomb],
            ..Default::default()
        });
        assert_eq!(robot.summary(), "Giant Robot [Body: 15, Bomb: 20 (Limitation: Miscellaneous Limitation (2)), R#: 5]");
        let fan = GadgetDesign::Omni(OmniGadget { name: "Fan".into(), aps: 10, reliability: 5, ranges: vec![OmniRange::A, OmniRange::C] });
        assert_eq!(fan.summary(), "Fan [Omni-Gadget AC: 10, R#: 5]");
    }

    #[test]
    fn laboratory_uses_factor_cost_3() {
        assert_eq!(laboratory_cost(15), 120);
    }
}
