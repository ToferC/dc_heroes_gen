//! Costing a character build: an itemised Hero Point sheet with warnings.
//!
//! - Attributes, Powers, Skills and Wealth cost `Base Cost + AP Purchase Chart(Factor Cost, APs)`.
//! - A Skill bought as only some of its Subskills has Factor Cost − 1 per Subskill left out.
//! - A linked Power or Skill has APs equal to its Link Attribute and Factor Cost − 2 (minimum 1).
//! - Bonuses and Limitations then modify a Power's Factor Cost (minimum 1); miscellaneous ones
//!   may also change its Base Cost (minimum 0).
//! - Advantages cost Hero Points; Drawbacks give Hero Points back.
//! - Gadgets are costed by `gadget::gadget_cost`.
//! - Background, Description and Personality each add 15 Hero Points to the budget.

use serde::{Deserialize, Serialize};

use super::ap::ap_cost;
use super::catalog::{self, Attribute, TraitDef, Value};
use super::gadget::{gadget_cost, GadgetDesign};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Attributes {
    pub dex: u32, pub str: u32, pub body: u32,
    pub int: u32, pub will: u32, pub mind: u32,
    pub infl: u32, pub aura: u32, pub spirit: u32,
}

impl Attributes {
    pub fn get(&self, attribute: Attribute) -> u32 {
        match attribute {
            Attribute::Dex => self.dex, Attribute::Str => self.str, Attribute::Body => self.body,
            Attribute::Int => self.int, Attribute::Will => self.will, Attribute::Mind => self.mind,
            Attribute::Infl => self.infl, Attribute::Aura => self.aura, Attribute::Spirit => self.spirit,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AbilityKind { Power, Skill }

/// Largest Factor Cost change of a miscellaneous bonus or limitation.
pub const MAX_MISC_FACTOR_COST: i32 = 10;
/// Largest Base Cost change of a miscellaneous bonus or limitation.
pub const MAX_MISC_BASE_COST: i32 = 250;
/// Longest description of a miscellaneous bonus or limitation.
pub const MAX_MODIFIER_NOTE: usize = 200;

/// A catalog trait choice: an advantage, drawback, bonus or limitation.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pick {
    pub name: String,
    /// Required for traits with levels.
    pub level: Option<String>,
    /// Required for variable traits; for bonuses and limitations, the Factor Cost change.
    pub value: Option<i32>,
    /// Miscellaneous bonuses and limitations: the Base Cost change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_cost: Option<i32>,
    /// Miscellaneous bonuses and limitations: what the modifier is and why it costs what it does.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

/// Bonuses and limitations as stat blocks print them, e.g.
/// " (Bonus: Area Effect; Limitations: Power Burnout (Serious), Miscellaneous Limitation (2, BC 5: only at night))";
/// empty when there are none.
pub fn modifier_note(picks: &[Pick]) -> String {
    let describe = |p: &&Pick| {
        let mut details: Vec<String> = p.level.iter().cloned().chain(p.value.map(|v| v.abs().to_string())).collect();
        if let Some(bc) = p.base_cost.filter(|bc| *bc != 0) {
            details.push(format!("BC {}", bc.abs()));
        }
        let mut details = details.join(", ");
        if !p.note.is_empty() {
            details = match details.is_empty() {
                true => p.note.clone(),
                false => format!("{details}: {}", p.note),
            };
        }
        match details.is_empty() {
            true => p.name.clone(),
            false => format!("{} ({details})", p.name),
        }
    };
    let (bonuses, limitations): (Vec<&Pick>, Vec<&Pick>) =
        picks.iter().partition(|p| catalog::bonus(&p.name).is_some());
    let group = |one: &str, many: &str, items: Vec<&Pick>| (!items.is_empty()).then(|| {
        let label = if items.len() == 1 { one } else { many };
        format!("{label}: {}", items.iter().map(describe).collect::<Vec<_>>().join(", "))
    });
    let parts: Vec<String> = [group("Bonus", "Bonuses", bonuses), group("Limitation", "Limitations", limitations)]
        .into_iter()
        .flatten()
        .collect();
    match parts.is_empty() {
        true => String::new(),
        false => format!(" ({})", parts.join("; ")),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ability {
    pub kind: AbilityKind,
    pub name: String,
    /// Ignored when linked: APs then equal the Link Attribute.
    #[serde(default)]
    pub aps: u32,
    #[serde(default)]
    pub linked: bool,
    /// Bonuses and limitations (Powers only).
    #[serde(default)]
    pub modifiers: Vec<Pick>,
    /// Subskills bought on their own (Skills only); empty buys the whole Skill.
    #[serde(default)]
    pub subskills: Vec<String>,
}

/// Missing fields default (0, empty, no budget), so partial builds can be quoted.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Build {
    pub budget: u32,
    /// Background, Description and Personality written (0–3).
    pub background_elements: u32,
    pub attributes: Attributes,
    pub wealth: u32,
    pub abilities: Vec<Ability>,
    pub advantages: Vec<Pick>,
    pub drawbacks: Vec<Pick>,
    #[serde(default)]
    pub gadgets: Vec<GadgetDesign>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LineItem {
    pub label: String,
    /// Negative for Drawbacks.
    pub hero_points: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CostSheet {
    pub items: Vec<LineItem>,
    pub spent: i32,
    pub budget: i32,
    pub remaining: i32,
    pub warnings: Vec<String>,
}

/// Hero Point cost of `aps` APs with a (possibly modified) Factor Cost.
pub(super) fn purchase(base_cost: u32, factor_cost: i32, aps: u32) -> i32 {
    let cost = base_cost.saturating_add(ap_cost(factor_cost.max(1) as u32, aps));
    i32::try_from(cost).unwrap_or(i32::MAX)
}

/// The Hero Point cost, bonus or Factor Cost modifier of a picked trait.
fn resolve(def: &TraitDef, pick: &Pick) -> Result<i32, String> {
    match def.value {
        Value::Fixed(v) => Ok(v),
        Value::Levels(levels) => {
            let level = pick.level.as_deref().unwrap_or_default();
            levels.iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(level))
                .map(|(_, v)| *v)
                .ok_or_else(|| format!("{}: choose a level", def.name))
        }
        Value::Variable => pick.value.ok_or_else(|| format!("{}: enter a value", def.name)),
    }
}

/// The value of a pick looked up in a catalog list.
pub fn pick_value(pick: &Pick, find: fn(&str) -> Option<&'static TraitDef>) -> Result<i32, String> {
    find(&pick.name)
        .ok_or_else(|| format!("Unknown: {}", pick.name))
        .and_then(|def| resolve(def, pick))
}

/// Resolves picks against a catalog list, collecting warnings for unknown or incomplete picks.
pub(super) fn resolve_all<'a>(
    picks: &'a [Pick],
    find: fn(&str) -> Option<&'static TraitDef>,
    warnings: &mut Vec<String>,
) -> Vec<(&'a Pick, i32)> {
    picks.iter()
        .filter_map(|pick| pick_value(pick, find).map_err(|w| warnings.push(w)).ok().map(|v| (pick, v)))
        .collect()
}

fn label(pick: &Pick) -> String {
    match &pick.level {
        Some(level) => format!("{} ({})", pick.name, level),
        None => pick.name.clone(),
    }
}

/// How picked bonuses and limitations change a Factor Cost and a Base Cost.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct ModifierTotal {
    pub factor_cost: i32,
    pub base_cost: i32,
}

impl ModifierTotal {
    /// The Base Cost after the change, not below 0.
    pub fn base_cost(&self, base_cost: u32) -> u32 {
        (base_cost as i32).saturating_add(self.base_cost).max(0) as u32
    }
}

/// Sum of the Factor Cost and Base Cost changes of picked bonuses and limitations.
pub(super) fn modifier_total(modifiers: &[Pick], warnings: &mut Vec<String>) -> ModifierTotal {
    let find = |name: &str| catalog::bonus(name).or_else(|| catalog::limitation(name));
    resolve_all(modifiers, find, warnings).iter().fold(ModifierTotal::default(), |sum, (pick, fc)| ModifierTotal {
        factor_cost: sum.factor_cost.saturating_add(*fc),
        base_cost: sum.base_cost.saturating_add(pick.base_cost.unwrap_or(0)),
    })
}

/// Factor Cost reduction for buying only some of a Skill's Subskills.
fn subskill_reduction(skill: &catalog::SkillDef, ability: &Ability, warnings: &mut Vec<String>) -> i32 {
    if ability.subskills.is_empty() {
        return 0;
    }
    let known = ability.subskills.iter()
        .filter(|name| {
            let found = skill.subskills.iter().any(|s| s.name.eq_ignore_ascii_case(name));
            if !found {
                warnings.push(format!("{}: unknown Subskill {}", skill.name, name));
            }
            found
        })
        .count();
    skill.subskills.len().saturating_sub(known) as i32
}

/// Hero Point cost of a Power or Skill. `attributes` supply linked APs (`None`: linking
/// not allowed, as on Gadgets); `fc_adjust` is any further Factor Cost change.
pub fn ability_cost(
    ability: &Ability,
    attributes: Option<&Attributes>,
    fc_adjust: i32,
    warnings: &mut Vec<String>,
) -> Option<i32> {
    let (link, base_cost, factor_cost) = match ability.kind {
        AbilityKind::Power => {
            let def = catalog::power(&ability.name)?;
            if !ability.subskills.is_empty() {
                warnings.push(format!("{}: only Skills have Subskills", ability.name));
            }
            (def.link, def.base_cost, def.factor_cost)
        }
        AbilityKind::Skill => {
            let def = catalog::skill(&ability.name)?;
            let fc = def.factor_cost as i32 - subskill_reduction(def, ability, warnings);
            (Some(def.link), def.base_cost, Some(fc.max(1) as u32))
        }
    };

    if !ability.modifiers.is_empty() && ability.kind == AbilityKind::Skill {
        warnings.push(format!("{}: Bonuses and Limitations apply only to Powers", ability.name));
    }
    let modifiers = modifier_total(&ability.modifiers, warnings);
    let base_cost = modifiers.base_cost(base_cost);

    // Flat-cost link modifiers (Mystic Link, Self-Link).
    let Some(mut fc) = factor_cost.map(|fc| fc as i32) else {
        return Some(base_cost as i32);
    };

    let mut aps = ability.aps;
    if ability.linked {
        match (link, attributes) {
            (Some(attribute), Some(attributes)) => {
                aps = attributes.get(attribute);
                fc = (fc - catalog::LINK_FACTOR_COST_REDUCTION as i32).max(1);
            }
            (None, _) => warnings.push(format!("{} has no Link Attribute", ability.name)),
            (_, None) => warnings.push(format!("{} cannot be linked here", ability.name)),
        }
    }

    fc = fc.saturating_add(fc_adjust).saturating_add(modifiers.factor_cost);

    Some(purchase(base_cost, fc, aps))
}

fn link(ability: &Ability) -> Option<Attribute> {
    match ability.kind {
        AbilityKind::Power => catalog::power(&ability.name).and_then(|p| p.link),
        AbilityKind::Skill => catalog::skill(&ability.name).map(|s| s.link),
    }
}

/// APs a Power or Skill is used at: its Link Attribute's APs when linked.
pub fn aps_used(ability: &Ability, attributes: &Attributes) -> u32 {
    match (ability.linked, link(ability)) {
        (true, Some(attribute)) => attributes.get(attribute),
        _ => ability.aps,
    }
}

/// Initiative: DEX + INT + INFL, +2 for Lightning Reflexes, +2 for Martial Artist and
/// + Superspeed's APs.
pub fn initiative(build: &Build) -> u32 {
    let a = &build.attributes;
    let has = |kind, name: &str| build.abilities.iter()
        .find(|ab| ab.kind == kind && ab.name.eq_ignore_ascii_case(name) && aps_used(ab, a) > 0);
    let lightning_reflexes = build.advantages.iter().any(|p| p.name.eq_ignore_ascii_case("Lightning Reflexes"));
    let superspeed = has(AbilityKind::Power, "Superspeed").map_or(0, |ab| aps_used(ab, a));

    a.dex.saturating_add(a.int).saturating_add(a.infl).saturating_add(superspeed)
        + if lightning_reflexes { 2 } else { 0 }
        + if has(AbilityKind::Skill, "Martial Artist").is_some() { 2 } else { 0 }
}

pub fn cost(build: &Build) -> CostSheet {
    let mut warnings = Vec::new();
    let mut items = Vec::new();

    for attribute in Attribute::ALL {
        let aps = build.attributes.get(attribute);
        items.push(LineItem {
            label: format!("{:?}", attribute).to_uppercase(),
            hero_points: purchase(0, attribute.factor_cost() as i32, aps),
        });
    }

    for ability in &build.abilities {
        match ability_cost(ability, Some(&build.attributes), 0, &mut warnings) {
            Some(hero_points) => items.push(LineItem { label: ability.name.clone(), hero_points }),
            None => warnings.push(format!("Unknown: {}", ability.name)),
        }
    }

    for (pick, v) in resolve_all(&build.advantages, catalog::advantage, &mut warnings) {
        items.push(LineItem { label: label(pick), hero_points: v });
    }
    for (pick, v) in resolve_all(&build.drawbacks, catalog::drawback, &mut warnings) {
        items.push(LineItem { label: label(pick), hero_points: -v });
    }

    for gadget in &build.gadgets {
        items.push(LineItem {
            label: format!("Gadget: {}", gadget.name()),
            hero_points: gadget_cost(gadget, &mut warnings),
        });
    }

    items.push(LineItem {
        label: "Wealth".to_owned(),
        hero_points: purchase(0, catalog::WEALTH_FACTOR_COST as i32, build.wealth),
    });

    let spent = items.iter().fold(0i32, |sum, i| sum.saturating_add(i.hero_points));
    let budget = build.budget
        .saturating_add(catalog::BACKGROUND_ELEMENT_BONUS * build.background_elements.min(3))
        .min(i32::MAX as u32) as i32;
    if spent > budget {
        warnings.push(format!("Over budget by {} Hero Points", spent - budget));
    }

    CostSheet { items, spent, budget, remaining: budget.saturating_sub(spent), warnings }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn power(name: &str, aps: u32) -> Ability {
        Ability {
            kind: AbilityKind::Power, name: name.to_owned(), aps, linked: false,
            modifiers: vec![], subskills: vec![],
        }
    }

    fn skill(name: &str, aps: u32) -> Ability {
        Ability { kind: AbilityKind::Skill, ..power(name, aps) }
    }

    fn pick(name: &str, level: Option<&str>) -> Pick {
        Pick { name: name.to_owned(), level: level.map(str::to_owned), value: None, ..Default::default() }
    }

    fn ability_hp(build: &Build, ability: Ability) -> i32 {
        ability_cost(&ability, Some(&build.attributes), 0, &mut vec![]).unwrap()
    }

    #[test]
    fn base_cost_is_paid_once() {
        // Flame Project, 10 APs: 48 + 15.
        assert_eq!(ability_hp(&Build::default(), power("Flame Project", 10)), 63);
    }

    #[test]
    fn linking_uses_attribute_aps_and_reduces_factor_cost() {
        // The book's example links to STR; Energy Blast's Link Attribute is BODY.
        let build = Build { attributes: Attributes { body: 5, ..Default::default() }, ..Default::default() };
        let linked = Ability { linked: true, ..power("Energy Blast", 0) };
        assert_eq!(ability_hp(&build, linked), 20);
        assert_eq!(ability_hp(&build, power("Energy Blast", 5)), 27);
    }

    #[test]
    fn modifiers_change_factor_cost_with_minimum_1() {
        let build = Build::default();
        let with = |mods: &[&str]| Ability {
            modifiers: mods.iter().map(|m| pick(m, None)).collect(),
            ..power("Energy Blast", 5)
        };
        // Usable On Others: FC 3 + 5 = 8.
        assert_eq!(ability_hp(&build, with(&["Usable On Others"])), 15 + 32);
        // No Range, Fatiguing, Lethal: FC 3 − 4 → 1.
        assert_eq!(ability_hp(&build, with(&["No Range", "Fatiguing", "Lethal"])), 15 + 5);
    }

    #[test]
    fn subskills_reduce_factor_cost_per_subskill_left_out() {
        let build = Build::default();
        let only = |name: &str, aps, subs: &[&str]| Ability {
            subskills: subs.iter().map(|s| s.to_string()).collect(),
            ..skill(name, aps)
        };
        // Detective (Law): FC 7 − 4 = 3; 4 APs at FC 3 = 9, plus Base Cost 10.
        assert_eq!(ability_hp(&build, only("Detective", 4, &["Law"])), 19);
        // Weaponry (Firearms, Melee Weapons): FC 6 − 3 = 3.
        assert_eq!(ability_hp(&build, only("Weaponry", 4, &["Firearms", "Melee Weapons"])), 14);
        // All Subskills is the whole Skill.
        let all = ["Analysis", "Drawing Plans"];
        assert_eq!(ability_hp(&build, only("Scientist", 4, &all)), ability_hp(&build, skill("Scientist", 4)));
    }

    #[test]
    fn hostile_values_do_not_overflow() {
        let build = Build {
            budget: u32::MAX,
            abilities: vec![Ability {
                modifiers: vec![Pick { name: "Miscellaneous Bonus".into(), level: None, value: Some(i32::MAX), ..Default::default() }],
                ..power("Energy Blast", u32::MAX)
            }],
            advantages: vec![Pick { name: "Gadget".into(), level: None, value: Some(i32::MAX), ..Default::default() }; 3],
            ..Default::default()
        };
        let sheet = cost(&build);
        assert_eq!(sheet.spent, i32::MAX);
    }

    #[test]
    fn initiative_matches_shadow_lass() {
        // DEX 7 + INT 5 + INFL 5 + Martial Artist 2 = 19, as published.
        let build = Build {
            attributes: Attributes { dex: 7, int: 5, infl: 5, ..Default::default() },
            abilities: vec![skill("Martial Artist", 6)],
            ..Default::default()
        };
        assert_eq!(initiative(&build), 19);
    }

    #[test]
    fn initiative_adds_lightning_reflexes_and_superspeed() {
        let build = Build {
            attributes: Attributes { dex: 5, int: 3, infl: 3, ..Default::default() },
            abilities: vec![Ability { linked: true, ..power("Superspeed", 0) }],
            advantages: vec![pick("Lightning Reflexes", None)],
            ..Default::default()
        };
        // 11 + linked Superspeed (DEX 5) + 2.
        assert_eq!(initiative(&build), 18);
    }

    #[test]
    fn modifier_notes_group_bonuses_and_limitations() {
        assert_eq!(modifier_note(&[]), "");
        let picks = [
            Pick { name: "Power Burnout".into(), level: Some("Serious".into()), value: None, ..Default::default() },
            Pick { name: "Area Effect".into(), level: None, value: None, ..Default::default() },
            Pick { name: "Miscellaneous Limitation".into(), level: None, value: Some(-2), ..Default::default() },
        ];
        assert_eq!(modifier_note(&picks),
            " (Bonus: Area Effect; Limitations: Power Burnout (Serious), Miscellaneous Limitation (2))");
    }

    #[test]
    fn miscellaneous_modifiers_change_base_cost_and_explain_themselves() {
        let build = Build::default();
        let misc = |name: &str, fc, bc| Pick { name: name.into(), value: Some(fc), base_cost: Some(bc), note: "Only at night".into(), ..Default::default() };
        let blast = |mods| Ability { modifiers: mods, ..power("Energy Blast", 5) };
        // Energy Blast 5: Base Cost 15 + 12. A limitation of 1 FC and 10 BC: 5 + 8.
        assert_eq!(ability_hp(&build, blast(vec![misc("Miscellaneous Limitation", -1, -10)])), 5 + 8);
        // A bonus of 0 FC and 5 BC: 20 + 12. Base Cost never drops below 0.
        assert_eq!(ability_hp(&build, blast(vec![misc("Miscellaneous Bonus", 0, 5)])), 20 + 12);
        assert_eq!(ability_hp(&build, blast(vec![misc("Miscellaneous Limitation", 0, -250)])), 12);
        assert_eq!(modifier_note(&[misc("Miscellaneous Limitation", -1, -10)]),
            " (Limitation: Miscellaneous Limitation (1, BC 10: Only at night))");
    }

    #[test]
    fn costs_pulsar_example() {
        let build = Build {
            budget: 450,
            wealth: 5,
            abilities: vec![
                power("Energy Blast", 8), power("Force Field", 4), power("Flight", 10),
                skill("Thief", 4), skill("Vehicles", 5),
            ],
            advantages: vec![
                pick("Connection", Some("Low")), pick("Connection", Some("Low")),
                pick("Area Knowledge", Some("City")),
            ],
            ..Default::default()
        };
        let sheet = cost(&build);
        let hp: Vec<_> = sheet.items.iter().skip(9).map(|i| i.hero_points).collect();
        assert_eq!(hp, [45, 48, 58, 34, 25, 10, 10, 20, 8]);
        assert!(sheet.warnings.is_empty());
    }

    #[test]
    fn drawbacks_refund_and_background_extends_budget() {
        let build = Build {
            budget: 450,
            background_elements: 5,
            drawbacks: vec![pick("Secret Identity", None)],
            ..Default::default()
        };
        let sheet = cost(&build);
        assert_eq!((sheet.spent, sheet.budget, sheet.remaining), (-10, 495, 505));
    }

    #[test]
    fn warns_about_incomplete_or_unknown_picks() {
        let build = Build {
            abilities: vec![power("Kryptonite Breath", 3)],
            advantages: vec![pick("Connection", None), pick("Gadget", None)],
            ..Default::default()
        };
        assert_eq!(cost(&build).warnings, [
            "Unknown: Kryptonite Breath", "Connection: choose a level", "Gadget: enter a value",
        ]);
    }
}
