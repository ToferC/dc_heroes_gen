//! Costing a character build: an itemised Hero Point sheet with warnings.
//!
//! - Attributes, Powers, Skills and Wealth cost `Base Cost + AP Purchase Chart(Factor Cost, APs)`.
//! - A linked Power or Skill has APs equal to its Link Attribute and Factor Cost − 2 (minimum 1).
//! - Bonuses and Limitations then modify a Power's Factor Cost (minimum 1).
//! - Advantages cost Hero Points; Drawbacks give Hero Points back.
//! - Background, Description and Personality each add 15 Hero Points to the budget.

use serde::{Deserialize, Serialize};

use super::ap::ap_cost;
use super::catalog::{self, Attribute, TraitDef, Value};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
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

/// A catalog trait choice: an advantage, drawback, bonus or limitation.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pick {
    pub name: String,
    /// Required for traits with levels.
    pub level: Option<String>,
    /// Required for variable traits.
    pub value: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ability {
    pub kind: AbilityKind,
    pub name: String,
    /// Ignored when linked: APs then equal the Link Attribute.
    pub aps: u32,
    pub linked: bool,
    /// Bonuses and limitations (Powers only).
    pub modifiers: Vec<Pick>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Build {
    pub budget: u32,
    /// Background, Description and Personality written (0–3).
    pub background_elements: u32,
    pub attributes: Attributes,
    pub wealth: u32,
    pub abilities: Vec<Ability>,
    pub advantages: Vec<Pick>,
    pub drawbacks: Vec<Pick>,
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
fn purchase(base_cost: u32, factor_cost: i32, aps: u32) -> i32 {
    (base_cost + ap_cost(factor_cost.max(1) as u32, aps)) as i32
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

/// Resolves picks against a catalog list, collecting warnings for unknown or incomplete picks.
fn resolve_all<'a>(
    picks: &'a [Pick],
    find: fn(&str) -> Option<&'static TraitDef>,
    warnings: &mut Vec<String>,
) -> Vec<(&'a Pick, i32)> {
    picks.iter()
        .filter_map(|pick| {
            let resolved = find(&pick.name)
                .ok_or_else(|| format!("Unknown: {}", pick.name))
                .and_then(|def| resolve(def, pick));
            resolved.map_err(|w| warnings.push(w)).ok().map(|v| (pick, v))
        })
        .collect()
}

fn label(pick: &Pick) -> String {
    match &pick.level {
        Some(level) => format!("{} ({})", pick.name, level),
        None => pick.name.clone(),
    }
}

fn ability_cost(build: &Build, ability: &Ability, warnings: &mut Vec<String>) -> Option<i32> {
    let (link, base_cost, factor_cost) = match ability.kind {
        AbilityKind::Power => {
            let def = catalog::power(&ability.name)?;
            (def.link, def.base_cost, def.factor_cost)
        }
        AbilityKind::Skill => {
            let def = catalog::skill(&ability.name)?;
            (Some(def.link), def.base_cost, Some(def.factor_cost))
        }
    };

    // Flat-cost link modifiers (Mystic Link, Self-Link).
    let Some(mut fc) = factor_cost.map(|fc| fc as i32) else {
        return Some(base_cost as i32);
    };

    let mut aps = ability.aps;
    if ability.linked {
        match link {
            Some(attribute) => {
                aps = build.attributes.get(attribute);
                fc = (fc - catalog::LINK_FACTOR_COST_REDUCTION as i32).max(1);
            }
            None => warnings.push(format!("{} has no Link Attribute", ability.name)),
        }
    }

    if !ability.modifiers.is_empty() && ability.kind == AbilityKind::Skill {
        warnings.push(format!("{}: Bonuses and Limitations apply only to Powers", ability.name));
    }
    let find = |name: &str| catalog::bonus(name).or_else(|| catalog::limitation(name));
    fc += resolve_all(&ability.modifiers, find, warnings).iter().map(|(_, v)| v).sum::<i32>();

    Some(purchase(base_cost, fc, aps))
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
        match ability_cost(build, ability, &mut warnings) {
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

    items.push(LineItem {
        label: "Wealth".to_owned(),
        hero_points: purchase(0, catalog::WEALTH_FACTOR_COST as i32, build.wealth),
    });

    let spent = items.iter().map(|i| i.hero_points).sum();
    let budget = (build.budget
        + catalog::BACKGROUND_ELEMENT_BONUS * build.background_elements.min(3)) as i32;
    if spent > budget {
        warnings.push(format!("Over budget by {} Hero Points", spent - budget));
    }

    CostSheet { items, spent, budget, remaining: budget - spent, warnings }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn power(name: &str, aps: u32) -> Ability {
        Ability { kind: AbilityKind::Power, name: name.to_owned(), aps, linked: false, modifiers: vec![] }
    }

    fn skill(name: &str, aps: u32) -> Ability {
        Ability { kind: AbilityKind::Skill, ..power(name, aps) }
    }

    fn pick(name: &str, level: Option<&str>) -> Pick {
        Pick { name: name.to_owned(), level: level.map(str::to_owned), value: None }
    }

    fn ability_hp(build: &Build, ability: Ability) -> i32 {
        ability_cost(build, &ability, &mut vec![]).unwrap()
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
