//! Characters, their traits and gadgets, kept in the JSON file store (`crate::store`): one
//! file per character holding its whole sheet.

use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use chrono::{NaiveDateTime, Utc};
use inflector::Inflector;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::errors::CustomError;
use crate::generate_unique_code;
use crate::rules::catalog::{self, DEFAULT_HERO_POINTS};
use crate::rules::cost::{self, Ability, AbilityKind, Attributes, Build, CostSheet, Pick, MAX_MISC_BASE_COST, MAX_MISC_FACTOR_COST, MAX_MODIFIER_NOTE};
use crate::rules::condition::{condition, Condition, Track};
use crate::rules::gadget::{GadgetDesign, RELIABILITY};
use crate::{images, store};

/// Largest APs accepted for any Attribute, Power, Skill or Wealth.
pub const MAX_APS: i32 = 100;
/// Largest Hero Point budget or trait value accepted.
pub const MAX_HERO_POINTS: i32 = 100_000;
const MAX_NAME: usize = 128;
const MAX_TEXT: usize = 10_000;
const MAX_LIST: usize = 20;

/// A 400 error with `message` unless `ok`.
fn check(ok: bool, message: impl Into<String>) -> Result<(), CustomError> {
    match ok {
        true => Ok(()),
        false => Err(CustomError::new(400, message.into())),
    }
}

fn check_len(label: &str, text: &str, max: usize) -> Result<(), CustomError> {
    check(text.chars().count() <= max, format!("{label} is limited to {max} characters"))
}

fn check_range(label: &str, value: i32, max: i32) -> Result<(), CustomError> {
    check((0..=max).contains(&value), format!("{label} must be between 0 and {max}"))
}

/// The nine Attributes as stored (APs).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttributeAps {
    pub dexterity: i32, pub strength: i32, pub body: i32,
    pub intelligence: i32, pub will: i32, pub mind: i32,
    pub influence: i32, pub aura: i32, pub spirit: i32,
}

impl Default for AttributeAps {
    fn default() -> Self {
        AttributeAps {
            dexterity: 2, strength: 2, body: 2,
            intelligence: 2, will: 2, mind: 2,
            influence: 2, aura: 2, spirit: 2,
        }
    }
}

/// APs are never negative once validated; this keeps the conversion total.
fn aps(value: i32) -> u32 {
    u32::try_from(value).unwrap_or(0)
}

impl From<&AttributeAps> for Attributes {
    fn from(a: &AttributeAps) -> Self {
        Attributes {
            dex: aps(a.dexterity), str: aps(a.strength), body: aps(a.body),
            int: aps(a.intelligence), will: aps(a.will), mind: aps(a.mind),
            infl: aps(a.influence), aura: aps(a.aura), spirit: aps(a.spirit),
        }
    }
}

/// The silhouette shown for a character without an image.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, async_graphql::Enum)]
#[serde(rename_all = "snake_case")]
pub enum Figure {
    SlightMale,
    SlightFemale,
    #[default]
    MuscularMale,
    MuscularFemale,
}

impl Figure {
    pub const ALL: [Figure; 4] = [Figure::SlightMale, Figure::SlightFemale, Figure::MuscularMale, Figure::MuscularFemale];
}

/// The fields a player edits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CharacterData {
    pub name: String,
    #[serde(default)]
    pub alter_ego: String,
    #[serde(default)]
    pub motivation: String,
    #[serde(default)]
    pub occupation: String,
    #[serde(default)]
    pub background: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub personality: String,
    pub budget: i32,
    /// Hero Points for play; `None` uses those left unspent after design.
    #[serde(default)]
    pub hero_points: Option<i32>,
    #[serde(default)]
    pub figure: Figure,
    pub wealth: i32,
    /// Parsed separately from forms (see `handlers::characters`), so missing in them.
    #[serde(default)]
    pub attributes: AttributeAps,
}

impl CharacterData {
    pub fn validate(&self) -> Result<(), CustomError> {
        check(!self.name.trim().is_empty(), "A character needs a name")?;
        for (label, text) in [("Name", &self.name), ("Alter ego", &self.alter_ego), ("Motivation", &self.motivation), ("Occupation", &self.occupation)] {
            check_len(label, text, MAX_NAME)?;
        }
        for (label, text) in [("Background", &self.background), ("Description", &self.description), ("Personality", &self.personality)] {
            check_len(label, text, MAX_TEXT)?;
        }
        check_range("Budget", self.budget, MAX_HERO_POINTS)?;
        if let Some(hero_points) = self.hero_points {
            check_range("Hero Points", hero_points, MAX_HERO_POINTS)?;
        }
        check_range("Wealth", self.wealth, MAX_APS)?;
        let a = &self.attributes;
        for aps in [a.dexterity, a.strength, a.body, a.intelligence, a.will, a.mind, a.influence, a.aura, a.spirit] {
            check_range("Attributes", aps, MAX_APS)?;
        }
        Ok(())
    }

    pub fn new(name: &str) -> Self {
        CharacterData {
            name: name.trim().to_owned(),
            alter_ego: String::new(),
            motivation: String::new(),
            occupation: String::new(),
            background: String::new(),
            description: String::new(),
            personality: String::new(),
            budget: DEFAULT_HERO_POINTS as i32,
            hero_points: None,
            figure: Figure::default(),
            wealth: 0,
            attributes: AttributeAps::default(),
        }
    }

    /// Background, Description and Personality written.
    fn background_elements(&self) -> u32 {
        [&self.background, &self.description, &self.personality]
            .iter()
            .filter(|text| !text.trim().is_empty())
            .count() as u32
    }
}

fn now() -> NaiveDateTime {
    Utc::now().naive_utc()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Character {
    pub id: Uuid,
    /// The character's address in the app and the name of its file; kept when renamed.
    pub slug: String,
    #[serde(flatten)]
    pub data: CharacterData,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
    /// Damage taken in play; kept apart from the design so builder saves never touch it.
    #[serde(default)]
    pub damage: Damage,
    /// The character's image file (see `crate::images`); also kept apart from the design.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
}

/// Damage taken in play on each Resistance Attribute's track.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Damage {
    pub body_damage: i32,
    pub mind_damage: i32,
    pub spirit_damage: i32,
}

impl Damage {
    pub fn get(&self, track: Track) -> i32 {
        match track {
            Track::Body => self.body_damage,
            Track::Mind => self.mind_damage,
            Track::Spirit => self.spirit_damage,
        }
    }

    fn get_mut(&mut self, track: Track) -> &mut i32 {
        match track {
            Track::Body => &mut self.body_damage,
            Track::Mind => &mut self.mind_damage,
            Track::Spirit => &mut self.spirit_damage,
        }
    }
}

/// Largest damage recorded on a track.
pub const MAX_DAMAGE: i32 = 1000;

impl Character {
    /// Changes the character's own fields and saves it, returning the result.
    fn change(id: Uuid, change: impl FnOnce(&mut Character) -> Result<(), CustomError>) -> Result<Self, CustomError> {
        store::change(id, |sheet| {
            change(&mut sheet.character)?;
            Ok(sheet.character.clone())
        })
    }

    /// Sets damage on one track (0 to MAX_DAMAGE).
    pub fn set_damage(id: Uuid, track: Track, damage: i32) -> Result<Self, CustomError> {
        check_range("Damage", damage, MAX_DAMAGE)?;
        Self::change(id, |c| {
            *c.damage.get_mut(track) = damage;
            Ok(())
        })
    }

    /// Clears damage on every track.
    pub fn recover(id: Uuid) -> Result<Self, CustomError> {
        Self::change(id, |c| {
            c.damage = Damage::default();
            Ok(())
        })
    }

    /// Sets the Hero Points available in play.
    pub fn set_hero_points(id: Uuid, hero_points: i32) -> Result<Self, CustomError> {
        check_range("Hero Points", hero_points, MAX_HERO_POINTS)?;
        Self::change(id, |c| {
            c.data.hero_points = Some(hero_points);
            Ok(())
        })
    }

    pub fn create(data: &CharacterData) -> Result<Self, CustomError> {
        Ok(CharacterSheet::create(data, vec![], vec![], None)?.character)
    }

    /// Replaces the character's image with `image` (PNG, JPEG, GIF or WebP), or removes it.
    pub fn set_image(id: Uuid, image: Option<&[u8]>) -> Result<Self, CustomError> {
        let new = image.map(images::save).transpose()?;
        let mut old = None;
        let result = Self::change(id, |c| {
            old = std::mem::replace(&mut c.image, new.clone());
            c.updated_at = now();
            Ok(())
        });
        // Whichever image the character no longer has goes.
        let unused = if result.is_ok() { old } else { new };
        unused.as_deref().map(images::remove).transpose()?;
        result
    }

    /// Lower-case letters, digits and underscores from the name, with a random suffix if
    /// already taken. It also names the character's file, so nothing else gets in.
    fn unique_slug(name: &str) -> Result<String, CustomError> {
        let slug: String = name.to_snake_case().chars().filter(|c| c.is_alphanumeric() || *c == '_').collect();
        let slug = if slug.is_empty() { "character".to_owned() } else { slug };
        let taken = store::all()?.iter().any(|s| s.character.slug == slug);
        Ok(match taken {
            false => slug,
            true => format!("{}_{}", slug, generate_unique_code(6, false).to_lowercase()),
        })
    }

    pub fn get_by_id(id: Uuid) -> Result<Self, CustomError> {
        Ok(store::find(|s| s.character.id == id)?.character)
    }

    pub fn get_by_slug(slug: &str) -> Result<Self, CustomError> {
        Ok(store::find(|s| s.character.slug == slug)?.character)
    }

    pub fn update(id: Uuid, data: &CharacterData) -> Result<Self, CustomError> {
        data.validate()?;
        Self::change(id, |c| {
            c.data = data.clone();
            c.updated_at = now();
            Ok(())
        })
    }

    pub fn delete(id: Uuid) -> Result<(), CustomError> {
        let image = Self::get_by_id(id)?.image;
        store::remove(id)?;
        image.as_deref().map(images::remove).transpose()?;
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum TraitKind {
    Power,
    Skill,
    Advantage,
    Drawback,
}

/// The fields a player edits on a Power, Skill, Advantage or Drawback.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraitData {
    pub kind: TraitKind,
    pub name: String,
    pub aps: i32,
    pub linked: bool,
    pub level: Option<String>,
    pub value: Option<i32>,
    /// A Power's bonuses and limitations.
    #[serde(default)]
    pub modifiers: Vec<Pick>,
    #[serde(default)]
    pub subskills: Vec<String>,
    #[serde(default)]
    pub notes: String,
}

impl TraitData {
    pub fn validate(&self) -> Result<(), CustomError> {
        check_range("APs", self.aps, MAX_APS)?;
        if let Some(value) = self.value {
            check_range("Value", value, MAX_HERO_POINTS)?;
        }
        check_len("Level", self.level.as_deref().unwrap_or_default(), MAX_NAME)?;
        check_len("Notes", &self.notes, MAX_TEXT)?;
        check(self.subskills.len() <= MAX_LIST, "Too many subskills")?;
        check(self.modifiers.len() <= MAX_LIST, "Too many bonuses and limitations")?;
        check_modifiers(&self.modifiers)?;
        for name in self.subskills.iter().chain(self.modifiers.iter().map(|m| &m.name)) {
            check_len("Names", name, MAX_NAME)?;
        }
        Ok(())
    }

    pub fn new(kind: TraitKind, name: &str) -> Self {
        TraitData {
            kind,
            name: name.to_owned(),
            aps: 0,
            linked: false,
            level: None,
            value: None,
            modifiers: vec![],
            subskills: vec![],
            notes: String::new(),
        }
    }

    pub fn pick(&self) -> Pick {
        Pick { name: self.name.clone(), level: self.level.clone(), value: self.value, ..Default::default() }
    }

    pub fn ability(&self, kind: AbilityKind) -> Ability {
        Ability {
            kind,
            name: self.name.clone(),
            aps: aps(self.aps),
            linked: self.linked,
            modifiers: self.modifiers.clone(),
            subskills: self.subskills.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Trait {
    pub id: Uuid,
    /// Set from the file it is in (see `CharacterSheet::linked`).
    #[serde(skip)]
    pub character_id: Uuid,
    #[serde(flatten)]
    pub data: TraitData,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
}

impl Trait {
    /// APs the trait is used at: its Link Attribute's APs when linked.
    pub fn aps_used(&self, attributes: &Attributes) -> i32 {
        let d = &self.data;
        match d.kind {
            TraitKind::Power => cost::aps_used(&d.ability(AbilityKind::Power), attributes) as i32,
            TraitKind::Skill => cost::aps_used(&d.ability(AbilityKind::Skill), attributes) as i32,
            _ => d.aps,
        }
    }

    /// Hero Points for this trait alone (negative for Drawbacks), or why it can't be costed.
    pub fn hero_points(&self, attributes: &Attributes) -> (Option<i32>, Vec<String>) {
        let d = &self.data;
        let mut warnings = vec![];
        let hp = match d.kind {
            TraitKind::Power | TraitKind::Skill => {
                let kind = if d.kind == TraitKind::Power { AbilityKind::Power } else { AbilityKind::Skill };
                cost::ability_cost(&d.ability(kind), Some(attributes), 0, &mut warnings)
            }
            TraitKind::Advantage => cost::pick_value(&d.pick(), catalog::advantage).map_err(|w| warnings.push(w)).ok(),
            TraitKind::Drawback => cost::pick_value(&d.pick(), catalog::drawback).map_err(|w| warnings.push(w)).ok().map(|v| -v),
        };
        (hp, warnings)
    }

    pub fn create(character_id: Uuid, data: &TraitData) -> Result<Self, CustomError> {
        data.validate()?;
        store::change(character_id, |sheet| {
            let t = Trait { id: Uuid::new_v4(), character_id, data: data.clone(), created_at: now(), updated_at: now() };
            sheet.traits.push(t.clone());
            sheet.touched();
            Ok(t)
        })
    }

    pub fn get_by_id(id: Uuid) -> Result<Self, CustomError> {
        let sheet = store::find(|s| s.traits.iter().any(|t| t.id == id))?;
        sheet.traits.into_iter().find(|t| t.id == id).ok_or_else(store::not_found)
    }

    pub fn update(id: Uuid, data: &TraitData) -> Result<Self, CustomError> {
        data.validate()?;
        store::change(Self::get_by_id(id)?.character_id, |sheet| {
            let t = sheet.traits.iter_mut().find(|t| t.id == id).ok_or_else(store::not_found)?;
            t.data = data.clone();
            t.updated_at = now();
            let t = t.clone();
            sheet.touched();
            Ok(t)
        })
    }

    pub fn delete(id: Uuid) -> Result<(), CustomError> {
        store::change(Self::get_by_id(id)?.character_id, |sheet| {
            sheet.traits.retain(|t| t.id != id);
            sheet.touched();
            Ok(())
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterGadget {
    pub id: Uuid,
    /// Set from the file it is in (see `CharacterSheet::linked`).
    #[serde(skip)]
    pub character_id: Uuid,
    pub design: GadgetDesign,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
}

/// Bonus and limitation Factor Cost and Base Cost changes and notes stay within their limits.
fn check_modifiers(modifiers: &[Pick]) -> Result<(), CustomError> {
    for m in modifiers {
        let fc = MAX_MISC_FACTOR_COST;
        check(m.value.is_none_or(|v| (-fc..=fc).contains(&v)), format!("Bonus and limitation Factor Cost changes must be between -{fc} and {fc}"))?;
        let bc = MAX_MISC_BASE_COST;
        check(m.base_cost.is_none_or(|v| (-bc..=bc).contains(&v)), format!("Bonus and limitation Base Cost changes must be between -{bc} and {bc}"))?;
        check_len("A bonus or limitation description", &m.note, MAX_MODIFIER_NOTE)?;
    }
    Ok(())
}

/// Checks a gadget design's name, sizes and AP values.
pub fn validate_gadget(design: &GadgetDesign) -> Result<(), CustomError> {
    check(!design.name().trim().is_empty(), "A gadget needs a name")?;
    check_len("Gadget name", design.name(), MAX_NAME)?;
    let aps = |label: &str, value: u32| check_range(label, i32::try_from(value).unwrap_or(i32::MAX), MAX_APS);
    let reliability = |r: u32| check(RELIABILITY.iter().any(|(n, _)| *n == r), "Reliability Number must be one of 0, 2, 3, 5, 7, 9, 11");
    match design {
        GadgetDesign::Standard(g) => {
            reliability(g.reliability)?;
            check(g.attributes.len() <= MAX_LIST && g.abilities.len() <= MAX_LIST && g.drawbacks.len() <= MAX_LIST, "Too many gadget rows")?;
            for value in g.attributes.iter().map(|a| a.aps).chain(g.abilities.iter().map(|a| a.aps)).chain([g.av, g.ev, g.range]) {
                aps("APs", value)?;
            }
            if let Some(ammo) = g.ammo {
                aps("Ammo", ammo)?;
            }
            for name in g.abilities.iter().map(|a| &a.name).chain(g.drawbacks.iter().map(|d| &d.name)) {
                check_len("Names", name, MAX_NAME)?;
            }
            for modifiers in g.attributes.iter().map(|a| &a.modifiers).chain(g.abilities.iter().map(|a| &a.modifiers)) {
                check(modifiers.len() <= MAX_LIST, "Too many bonuses and limitations")?;
                check_modifiers(modifiers)?;
            }
        }
        GadgetDesign::Omni(o) => {
            reliability(o.reliability)?;
            aps("APs", o.aps)?;
            check(o.ranges.len() <= 4, "Too many Omni-Gadget ranges")?;
        }
    }
    Ok(())
}

impl CharacterGadget {
    pub fn create(character_id: Uuid, design: GadgetDesign) -> Result<Self, CustomError> {
        validate_gadget(&design)?;
        store::change(character_id, |sheet| {
            let g = CharacterGadget { id: Uuid::new_v4(), character_id, design, created_at: now(), updated_at: now() };
            sheet.gadgets.push(g.clone());
            sheet.touched();
            Ok(g)
        })
    }

    pub fn get_by_id(id: Uuid) -> Result<Self, CustomError> {
        let sheet = store::find(|s| s.gadgets.iter().any(|g| g.id == id))?;
        sheet.gadgets.into_iter().find(|g| g.id == id).ok_or_else(store::not_found)
    }

    pub fn update(id: Uuid, design: GadgetDesign) -> Result<Self, CustomError> {
        validate_gadget(&design)?;
        store::change(Self::get_by_id(id)?.character_id, |sheet| {
            let g = sheet.gadgets.iter_mut().find(|g| g.id == id).ok_or_else(store::not_found)?;
            g.design = design;
            g.updated_at = now();
            let g = g.clone();
            sheet.touched();
            Ok(g)
        })
    }

    pub fn delete(id: Uuid) -> Result<(), CustomError> {
        store::change(Self::get_by_id(id)?.character_id, |sheet| {
            sheet.gadgets.retain(|g| g.id != id);
            sheet.touched();
            Ok(())
        })
    }
}

/// An exported character: its sheet plus its image as base64, if it has one.
#[derive(Serialize, Deserialize)]
struct ExportFile {
    #[serde(flatten)]
    sheet: CharacterSheet,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    image: Option<String>,
}

/// A character with its traits and gadgets: everything needed to cost or display it, and
/// what each character's file holds.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterSheet {
    pub character: Character,
    #[serde(default)]
    pub traits: Vec<Trait>,
    #[serde(default)]
    pub gadgets: Vec<CharacterGadget>,
}

impl CharacterSheet {
    pub fn load(slug: &str) -> Result<Self, CustomError> {
        store::find(|s| s.character.slug == slug)
    }

    /// Every character, by name.
    pub fn all() -> Result<Vec<Self>, CustomError> {
        let mut sheets = store::all()?;
        sheets.sort_by_cached_key(|s| (s.character.data.name.to_lowercase(), s.character.id));
        Ok(sheets)
    }

    /// Characters whose name, alter ego or any trait name contains `text`, ignoring case.
    pub fn search(text: &str) -> Result<Vec<Self>, CustomError> {
        let text = text.trim().to_lowercase();
        let has = |field: &str| field.to_lowercase().contains(&text);
        Ok(Self::all()?.into_iter()
            .filter(|s| {
                let d = &s.character.data;
                has(&d.name) || has(&d.alter_ego) || s.traits.iter().any(|t| has(&t.data.name))
            })
            .collect())
    }

    /// A page of characters, newest first.
    pub fn newest(offset: usize, limit: usize) -> Result<Vec<Self>, CustomError> {
        let mut sheets = store::all()?;
        sheets.sort_by_key(|s| std::cmp::Reverse((s.character.created_at, s.character.id)));
        Ok(sheets.into_iter().skip(offset).take(limit).collect())
    }

    /// Saves a new character with these traits, gadgets and image, with fresh ids and a slug.
    fn create(data: &CharacterData, traits: Vec<TraitData>, gadgets: Vec<GadgetDesign>, image: Option<&[u8]>) -> Result<Self, CustomError> {
        data.validate()?;
        traits.iter().try_for_each(TraitData::validate)?;
        gadgets.iter().try_for_each(validate_gadget)?;
        let image = image.map(images::save).transpose()?;
        let id = Uuid::new_v4();
        let character = Character {
            id,
            slug: Character::unique_slug(&data.name)?,
            data: data.clone(),
            created_at: now(),
            updated_at: now(),
            damage: Damage::default(),
            image,
        };
        let traits = traits.into_iter()
            .map(|data| Trait { id: Uuid::new_v4(), character_id: id, data, created_at: now(), updated_at: now() })
            .collect();
        let gadgets = gadgets.into_iter()
            .map(|design| CharacterGadget { id: Uuid::new_v4(), character_id: id, design, created_at: now(), updated_at: now() })
            .collect();
        store::insert(CharacterSheet { character, traits, gadgets })
    }

    /// Copies this character, its traits and gadgets as a new character named "… (copy)".
    pub fn duplicate(&self) -> Result<Character, CustomError> {
        let mut data = self.character.data.clone();
        let copy_suffix = " (copy)";
        data.name = data.name.chars().take(MAX_NAME - copy_suffix.len()).collect::<String>() + copy_suffix;
        Ok(self.copy_as(&data, self.image()?.as_deref())?.character)
    }

    /// The image's bytes, if the character has one.
    fn image(&self) -> Result<Option<Vec<u8>>, CustomError> {
        Ok(self.character.image.as_deref().map(images::read).transpose()?.map(|(bytes, _)| bytes))
    }

    /// Adds a character from an exported file as a new character, so it never replaces one.
    pub fn import(json: &[u8]) -> Result<Character, CustomError> {
        let file: ExportFile = serde_json::from_slice(json)?;
        let image = file.image.as_deref()
            .map(|data| BASE64.decode(data).map_err(|_| CustomError::new(400, "Invalid character file: the image is damaged".to_owned())))
            .transpose()?;
        Ok(file.sheet.copy_as(&file.sheet.character.data, image.as_deref())?.character)
    }

    fn copy_as(&self, data: &CharacterData, image: Option<&[u8]>) -> Result<Self, CustomError> {
        let traits = self.traits.iter().map(|t| t.data.clone()).collect();
        let gadgets = self.gadgets.iter().map(|g| g.design.clone()).collect();
        Self::create(data, traits, gadgets, image)
    }

    /// The export file: the sheet with its image embedded, so it can be shared on its own.
    pub fn to_json(&self) -> Result<String, CustomError> {
        let image = self.image()?.map(|bytes| BASE64.encode(bytes));
        Ok(serde_json::to_string_pretty(&ExportFile { sheet: self.clone(), image })?)
    }

    /// Points traits and gadgets read from a file at their character, and keeps traits in
    /// kind order (Powers, Skills, Advantages, Drawbacks), each kind in the order added.
    pub(crate) fn linked(mut self) -> Self {
        let id = self.character.id;
        self.traits.iter_mut().for_each(|t| t.character_id = id);
        self.gadgets.iter_mut().for_each(|g| g.character_id = id);
        self.traits.sort_by_key(|t| t.data.kind);
        self
    }

    /// Marks the design as changed and keeps traits in kind order.
    fn touched(&mut self) {
        self.traits.sort_by_key(|t| t.data.kind);
        self.character.updated_at = now();
    }

    /// BODY, MIND and SPIRIT Current Conditions in play.
    pub fn conditions(&self) -> Vec<Condition> {
        let attributes = Attributes::from(&self.character.data.attributes);
        Track::ALL.iter()
            .map(|&t| condition(t, attributes.get(t.attribute()), aps(self.character.damage.get(t))))
            .collect()
    }

    /// Hero Points available in play: as set, or those left unspent after design.
    pub fn hero_points(&self) -> i32 {
        self.character.data.hero_points.unwrap_or_else(|| self.cost().remaining.max(0))
    }

    pub fn build(&self) -> Build {
        let data = &self.character.data;
        let mut build = Build {
            budget: aps(data.budget),
            background_elements: data.background_elements(),
            attributes: Attributes::from(&data.attributes),
            wealth: aps(data.wealth),
            gadgets: self.gadgets.iter().map(|g| g.design.clone()).collect(),
            ..Default::default()
        };
        for t in &self.traits {
            let d = &t.data;
            match d.kind {
                TraitKind::Power => build.abilities.push(d.ability(AbilityKind::Power)),
                TraitKind::Skill => build.abilities.push(d.ability(AbilityKind::Skill)),
                TraitKind::Advantage => build.advantages.push(d.pick()),
                TraitKind::Drawback => build.drawbacks.push(d.pick()),
            }
        }
        build
    }

    pub fn cost(&self) -> CostSheet {
        cost::cost(&self.build())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn figures_are_named_as_in_forms_and_css() {
        let names: Vec<_> = Figure::ALL.iter().map(|f| serde_json::to_string(f).unwrap()).collect();
        assert_eq!(names, [r#""slight_male""#, r#""slight_female""#, r#""muscular_male""#, r#""muscular_female""#]);
    }

    fn sheet(data: CharacterData, traits: Vec<TraitData>) -> CharacterSheet {
        let now = chrono::Utc::now().naive_utc();
        let id = Uuid::new_v4();
        CharacterSheet {
            character: Character { id, slug: "s".into(), data, created_at: now, updated_at: now, damage: Damage::default(), image: None },
            traits: traits.into_iter()
                .map(|data| Trait { id: Uuid::new_v4(), character_id: id, data, created_at: now, updated_at: now })
                .collect(),
            gadgets: vec![],
        }
    }

    #[test]
    fn builds_rules_input_from_stored_character() {
        let mut data = CharacterData::new("Pulsar");
        data.background = "Street thug turned hero.".into();
        data.description = "  ".into();
        data.wealth = 5;
        data.attributes.body = 5;

        let blast = TraitData { aps: 8, ..TraitData::new(TraitKind::Power, "Energy Blast") };
        let link = TraitData { level: Some("Low".into()), ..TraitData::new(TraitKind::Advantage, "Connection") };
        let build = sheet(data, vec![blast, link]).build();

        assert_eq!((build.budget, build.background_elements, build.wealth), (500, 1, 5));
        assert_eq!(build.attributes.body, 5);
        assert_eq!(build.abilities[0].aps, 8);
        assert_eq!(build.advantages[0].level.as_deref(), Some("Low"));
    }

    #[test]
    fn a_sheet_survives_its_file() {
        let blast = TraitData { aps: 8, modifiers: vec![Pick { name: "No Range".into(), ..Default::default() }], ..TraitData::new(TraitKind::Power, "Energy Blast") };
        let mut original = sheet(CharacterData::new("Pulsar"), vec![blast]);
        original.character.damage.mind_damage = 3;
        let json = original.to_json().unwrap();
        assert!(json.contains(r#""name": "No Range""#), "plain, readable JSON");
        let read = serde_json::from_str::<CharacterSheet>(&json).unwrap().linked();
        assert_eq!(read.character.data, original.character.data);
        assert_eq!(read.character.damage, original.character.damage);
        assert_eq!(read.traits[0].data, original.traits[0].data);
        assert_eq!(read.traits[0].character_id, read.character.id);
    }

    #[test]
    fn files_from_other_versions_load_with_defaults() {
        let json = r#"{"character": {"id": "67e55044-10b1-426f-9247-bb680e5fe0c8", "slug": "old", "name": "Old",
            "budget": 450, "wealth": 0, "created_at": "2026-01-01T00:00:00", "updated_at": "2026-01-01T00:00:00",
            "public": true}}"#;
        let read = serde_json::from_str::<CharacterSheet>(json).unwrap();
        assert_eq!(read.character.data.attributes, AttributeAps::default());
        assert!(read.traits.is_empty() && read.gadgets.is_empty());
    }
}
