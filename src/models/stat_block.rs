//! A character's classic stat block, as printed in sourcebooks and fan write-ups:
//! attributes, Initiative, Hero Points, then one line each for Powers, Skills,
//! Advantages, Drawbacks and Equipment.

use serde::Serialize;

use crate::models::{CharacterSheet, Trait, TraitKind};
use crate::rules::catalog::Attribute;
use crate::rules::cost::{self, Attributes};

#[derive(Debug, Serialize)]
pub struct StatValue {
    pub label: String,
    pub aps: u32,
}

#[derive(Debug, Serialize)]
pub struct StatBlock {
    /// Physical, Mental and Mystical rows of Action, Effect and Resistance Attributes.
    pub attributes: Vec<Vec<StatValue>>,
    pub initiative: u32,
    /// Hero Points for play: as set, or those left unspent after design.
    pub hero_points: i32,
    pub powers: Vec<String>,
    pub skills: Vec<String>,
    pub advantages: Vec<String>,
    pub drawbacks: Vec<String>,
    pub equipment: Vec<String>,
    /// Some Power or Skill is linked (marked `*`).
    pub any_linked: bool,
}

const SEVERITIES: [&str; 3] = ["Minor", "Serious", "Catastrophic"];

/// " (notes)", or nothing without notes.
fn notes(t: &Trait) -> String {
    match t.data.notes.trim() {
        "" => String::new(),
        notes => format!(" ({notes})"),
    }
}

/// "Weaponry (Firearms, Melee Weapons): 4", with `*` when linked, then any bonuses,
/// limitations and notes: "Flight: 8 (Limitation: No Range) (only while airborne)".
fn ability(t: &Trait, attributes: &Attributes) -> String {
    let d = &t.data;
    let subskills = match d.subskills.is_empty() {
        true => String::new(),
        false => format!(" ({})", d.subskills.join(", ")),
    };
    format!(
        "{}{subskills}: {}{}{}{}",
        d.name,
        t.aps_used(attributes),
        if d.linked { "*" } else { "" },
        cost::modifier_note(&d.modifiers),
        notes(t),
    )
}

/// " (High)" for a level, " (25)" for a variable value.
fn suffix(t: &Trait) -> String {
    let d = &t.data;
    match (&d.level, d.value) {
        (Some(level), _) => format!(" ({level})"),
        (None, Some(value)) => format!(" ({value})"),
        _ => String::new(),
    }
}

/// Advantages, grouping repeats with notes: "Connection: Legion of Superheroes (High), Talok VIII (High)".
fn advantages(traits: &[&Trait]) -> Vec<String> {
    let mut names: Vec<&str> = traits.iter().map(|t| t.data.name.as_str()).collect();
    names.dedup();
    names.into_iter()
        .flat_map(|name| {
            let group: Vec<&&Trait> = traits.iter().filter(|t| t.data.name == name).collect();
            match group.iter().any(|t| !t.data.notes.trim().is_empty()) {
                true => vec![format!("{name}: {}", group.iter()
                    .map(|t| format!("{}{}", t.data.notes.trim(), suffix(t)))
                    .collect::<Vec<_>>()
                    .join(", "))],
                false => group.iter().map(|t| format!("{name}{}", suffix(t))).collect(),
            }
        })
        .collect()
}

/// "Catastrophic Irrational Fear (spiders)", "Alter Ego (Uncontrollable)", "Married".
fn drawback(t: &Trait) -> String {
    let d = &t.data;
    let notes = notes(t);
    match d.level.as_deref() {
        Some(level) if SEVERITIES.contains(&level) => format!("{level} {}{notes}", d.name),
        _ => format!("{}{}{notes}", d.name, suffix(t)),
    }
}

impl CharacterSheet {
    pub fn stat_block(&self) -> StatBlock {
        let build = self.build();
        let attributes = &build.attributes;
        let mut traits: Vec<&Trait> = self.traits.iter().collect();
        traits.sort_by(|a, b| a.data.name.to_lowercase().cmp(&b.data.name.to_lowercase()));
        let of = |kind| traits.iter().copied().filter(move |t| t.data.kind == kind);

        StatBlock {
            attributes: Attribute::ALL.chunks(3)
                .map(|row| row.iter().map(|a| StatValue { label: a.label(), aps: attributes.get(*a) }).collect())
                .collect(),
            initiative: cost::initiative(&build),
            hero_points: self.hero_points(),
            powers: of(TraitKind::Power).map(|t| ability(t, attributes)).collect(),
            skills: of(TraitKind::Skill).map(|t| ability(t, attributes)).collect(),
            advantages: advantages(&of(TraitKind::Advantage).collect::<Vec<_>>()),
            drawbacks: of(TraitKind::Drawback).map(drawback).collect(),
            equipment: self.gadgets.iter().map(|g| g.design.summary()).collect(),
            any_linked: of(TraitKind::Power).chain(of(TraitKind::Skill)).any(|t| t.data.linked),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Character, CharacterData, CharacterGadget, TraitData};
    use crate::rules::cost::Pick;
    use crate::rules::gadget::{Gadget, GadgetAttribute, GadgetDesign};
    use uuid::Uuid;

    fn shadow_lass() -> CharacterSheet {
        let now = chrono::Utc::now().naive_utc();
        let id = Uuid::new_v4();
        let mut data = CharacterData::new("Shadow Lass");
        let a = &mut data.attributes;
        (a.dexterity, a.strength, a.body, a.intelligence, a.will, a.mind, a.influence, a.aura, a.spirit) = (7, 3, 5, 5, 6, 6, 5, 4, 3);
        let t = |kind, name: &str, aps, level: Option<&str>, notes: &str| crate::models::Trait {
            id: Uuid::new_v4(), character_id: id, created_at: now, updated_at: now,
            data: TraitData { aps, level: level.map(str::to_owned), notes: notes.to_owned(), ..TraitData::new(kind, name) },
        };
        let bracers = GadgetDesign::Standard(Gadget {
            name: "Wrist Bracers".into(),
            attributes: vec![GadgetAttribute { attribute: Attribute::Body, aps: 10, italic: false, modifiers: vec![] }],
            ..Default::default()
        });
        CharacterSheet {
            character: Character { id, slug: "shadow_lass".into(), data, created_at: now, updated_at: now, damage: Default::default(), image: None },
            traits: vec![
                t(TraitKind::Power, "Ultra Vision", 10, None, ""),
                t(TraitKind::Power, "Darkness", 15, None, ""),
                t(TraitKind::Skill, "Martial Artist", 6, None, ""),
                t(TraitKind::Advantage, "Connection", 0, Some("High"), "Legion of Superheroes"),
                t(TraitKind::Advantage, "Connection", 0, Some("High"), "Government of Talok VIII"),
                t(TraitKind::Advantage, "Connection", 0, Some("Low"), "United Planets Governments"),
                t(TraitKind::Drawback, "Married", 0, None, ""),
            ],
            gadgets: vec![CharacterGadget { id: Uuid::new_v4(), character_id: id, design: bracers, created_at: now, updated_at: now }],
        }
    }

    #[test]
    fn matches_the_published_shadow_lass_write_up() {
        let block = shadow_lass().stat_block();
        let rows: Vec<Vec<_>> = block.attributes.iter().map(|r| r.iter().map(|v| (v.label.as_str(), v.aps)).collect()).collect();
        assert_eq!(rows, [
            vec![("DEX", 7), ("STR", 3), ("BODY", 5)],
            vec![("INT", 5), ("WILL", 6), ("MIND", 6)],
            vec![("INFL", 5), ("AURA", 4), ("SPIRIT", 3)],
        ]);
        assert_eq!(block.initiative, 19);
        assert_eq!(block.hero_points, 0, "over budget: nothing unspent");
        assert_eq!(block.powers, ["Darkness: 15", "Ultra Vision: 10"]);
        assert_eq!(block.skills, ["Martial Artist: 6"]);
        assert_eq!(block.advantages, ["Connection: Legion of Superheroes (High), Government of Talok VIII (High), United Planets Governments (Low)"]);
        assert_eq!(block.drawbacks, ["Married"]);
        assert_eq!(block.equipment, ["Wrist Bracers [Body: 10]"]);
        assert!(!block.any_linked);
    }

    #[test]
    fn hero_points_can_be_set_for_play() {
        let mut sheet = shadow_lass();
        sheet.character.data.hero_points = Some(60);
        assert_eq!(sheet.stat_block().hero_points, 60);
    }

    #[test]
    fn formats_subskills_links_and_severity() {
        let mut sheet = shadow_lass();
        let now = chrono::Utc::now().naive_utc();
        let t = |data| crate::models::Trait { id: Uuid::new_v4(), character_id: sheet.character.id, created_at: now, updated_at: now, data };
        sheet.traits = vec![
            t(TraitData { aps: 4, subskills: vec!["Firearms".into(), "Melee Weapons".into()], ..TraitData::new(TraitKind::Skill, "Weaponry") }),
            t(TraitData { linked: true, notes: "from her eyes".into(), ..TraitData::new(TraitKind::Power, "Energy Blast") }),
            t(TraitData { level: Some("Catastrophic".into()), notes: "spiders".into(), ..TraitData::new(TraitKind::Drawback, "Irrational Fear") }),
            t(TraitData { level: Some("Uncontrollable".into()), ..TraitData::new(TraitKind::Drawback, "Alter Ego") }),
            t(TraitData { level: Some("City".into()), ..TraitData::new(TraitKind::Advantage, "Area Knowledge") }),
        ];
        let block = sheet.stat_block();
        assert_eq!(block.skills, ["Weaponry (Firearms, Melee Weapons): 4"]);
        let mut sheet = shadow_lass();
        sheet.traits[1].data.modifiers = vec![Pick { name: "Power Burnout".into(), level: Some("Serious".into()), value: None, ..Default::default() }];
        assert_eq!(sheet.stat_block().powers[0], "Darkness: 15 (Limitation: Power Burnout (Serious))");
        assert_eq!(block.powers, ["Energy Blast: 5* (from her eyes)"]);
        assert!(block.any_linked);
        assert_eq!(block.drawbacks, ["Alter Ego (Uncontrollable)", "Catastrophic Irrational Fear (spiders)"]);
        assert_eq!(block.advantages, ["Area Knowledge (City)"]);
    }
}
