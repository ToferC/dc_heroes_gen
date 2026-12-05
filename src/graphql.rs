//! GraphQL API at `/graphql` (POST to query; GET serves GraphiQL).
//!
//! All writes go through the model layer, so the web app's validation applies.

use actix_web::{get, http::header, post, web, HttpRequest, HttpResponse};
use async_graphql::http::GraphiQLSource;
use async_graphql::{
    EmptySubscription, Enum, Error, ErrorExtensions, InputObject, Json, Object, Result, Schema,
    SimpleObject,
};
use async_graphql_actix_web::{GraphQLRequest, GraphQLResponse};
use uuid::Uuid;

use crate::errors::CustomError;
use crate::handlers::characters::{catalog_name, new_trait};
use crate::handlers::modifiers::{to_pick, MiscFields};
use crate::models::{
    Character, CharacterData, CharacterGadget, CharacterSheet, Figure, Trait, TraitData, TraitKind,
    MAX_DAMAGE, MAX_HERO_POINTS,
};
use crate::rules::benchmark::{self, Units};
use crate::rules::catalog::{self, Value};
use crate::rules::condition::Track;
use crate::rules::cost::{self, Build, CostSheet};
use crate::rules::gadget::{gadget_cost, GadgetDesign};

pub type ApiSchema = Schema<QueryRoot, MutationRoot, EmptySubscription>;

/// Depth and complexity limits keep a single request from doing unbounded work.
pub fn schema() -> ApiSchema {
    Schema::build(QueryRoot, MutationRoot, EmptySubscription).limit_depth(12).limit_complexity(5_000).finish()
}

fn gql(error: CustomError) -> Error {
    let code = match error.error_status_code {
        400 => "BAD_REQUEST",
        404 => "NOT_FOUND",
        _ => "INTERNAL",
    };
    Error::new(error.error_message).extend_with(|_, e| e.set("code", code))
}

trait OrGql<T> {
    fn or_gql(self) -> Result<T>;
}

impl<T> OrGql<T> for std::result::Result<T, CustomError> {
    fn or_gql(self) -> Result<T> {
        self.map_err(gql)
    }
}

fn character(slug: &str) -> Result<Character> {
    Character::get_by_slug(slug).or_gql()
}

fn sheet(slug: &str) -> Result<CharacterObject> {
    Ok(CharacterObject(CharacterSheet::load(slug).or_gql()?))
}

// ---- Enums ----

#[derive(Enum, Copy, Clone, Eq, PartialEq)]
#[graphql(name = "TraitKind")]
pub enum GqlTraitKind {
    Power,
    Skill,
    Advantage,
    Drawback,
}

impl From<GqlTraitKind> for TraitKind {
    fn from(kind: GqlTraitKind) -> Self {
        match kind {
            GqlTraitKind::Power => TraitKind::Power,
            GqlTraitKind::Skill => TraitKind::Skill,
            GqlTraitKind::Advantage => TraitKind::Advantage,
            GqlTraitKind::Drawback => TraitKind::Drawback,
        }
    }
}

impl From<TraitKind> for GqlTraitKind {
    fn from(kind: TraitKind) -> Self {
        match kind {
            TraitKind::Power => GqlTraitKind::Power,
            TraitKind::Skill => GqlTraitKind::Skill,
            TraitKind::Advantage => GqlTraitKind::Advantage,
            TraitKind::Drawback => GqlTraitKind::Drawback,
        }
    }
}

/// A Resistance Attribute's damage track.
#[derive(Enum, Copy, Clone, Eq, PartialEq)]
#[graphql(name = "Track")]
pub enum GqlTrack {
    Body,
    Mind,
    Spirit,
}

impl From<GqlTrack> for Track {
    fn from(track: GqlTrack) -> Self {
        match track {
            GqlTrack::Body => Track::Body,
            GqlTrack::Mind => Track::Mind,
            GqlTrack::Spirit => Track::Spirit,
        }
    }
}

#[derive(Enum, Copy, Clone, Eq, PartialEq, Default)]
#[graphql(name = "Units")]
pub enum GqlUnits {
    #[default]
    Metric,
    Imperial,
}

impl From<GqlUnits> for Units {
    fn from(units: GqlUnits) -> Self {
        match units {
            GqlUnits::Metric => Units::Metric,
            GqlUnits::Imperial => Units::Imperial,
        }
    }
}

// ---- Output types ----

#[derive(SimpleObject)]
struct Attributes {
    dex: i32,
    str: i32,
    body: i32,
    int: i32,
    will: i32,
    mind: i32,
    infl: i32,
    aura: i32,
    spirit: i32,
}

#[derive(SimpleObject)]
#[graphql(name = "CostLine")]
struct CostLine {
    label: String,
    hero_points: i32,
}

#[derive(SimpleObject)]
#[graphql(name = "CostSheet")]
struct CostSheetObject {
    items: Vec<CostLine>,
    spent: i32,
    budget: i32,
    remaining: i32,
    warnings: Vec<String>,
}

impl From<CostSheet> for CostSheetObject {
    fn from(c: CostSheet) -> Self {
        CostSheetObject {
            items: c.items.into_iter().map(|i| CostLine { label: i.label, hero_points: i.hero_points }).collect(),
            spent: c.spent,
            budget: c.budget,
            remaining: c.remaining,
            warnings: c.warnings,
        }
    }
}

/// The classic stat block, as printed in sourcebooks.
#[derive(SimpleObject)]
struct StatBlock {
    initiative: i32,
    hero_points: i32,
    powers: Vec<String>,
    skills: Vec<String>,
    advantages: Vec<String>,
    drawbacks: Vec<String>,
    equipment: Vec<String>,
    /// Plain text, as the "Copy stat block" button gives it.
    text: String,
}

/// Current Condition on one track.
#[derive(SimpleObject)]
struct ConditionObject {
    track: String,
    aps: i32,
    damage: i32,
    current: i32,
    /// Unharmed, Hurt, Down (0 or less) or Critical (minus the APs or less).
    status: String,
}

#[derive(SimpleObject)]
struct Modifier {
    name: String,
    level: Option<String>,
    /// Factor Cost change for a miscellaneous bonus (positive) or limitation (negative).
    value: Option<i32>,
    /// Base Cost change for a miscellaneous bonus (positive) or limitation (negative).
    base_cost: Option<i32>,
    /// What a miscellaneous bonus or limitation is, and why it costs what it does.
    note: String,
}

struct TraitObject(Trait, cost::Attributes);

#[Object(name = "Trait")]
impl TraitObject {
    async fn id(&self) -> Uuid {
        self.0.id
    }
    async fn kind(&self) -> GqlTraitKind {
        self.0.data.kind.into()
    }
    async fn name(&self) -> &str {
        &self.0.data.name
    }
    /// APs as bought; see `apsUsed` for linked traits.
    async fn aps(&self) -> i32 {
        self.0.data.aps
    }
    /// APs the trait is used at (a linked trait uses its Link Attribute's APs).
    async fn aps_used(&self) -> i32 {
        self.0.aps_used(&self.1)
    }
    async fn linked(&self) -> bool {
        self.0.data.linked
    }
    async fn level(&self) -> Option<&str> {
        self.0.data.level.as_deref()
    }
    async fn value(&self) -> Option<i32> {
        self.0.data.value
    }
    async fn subskills(&self) -> &[String] {
        &self.0.data.subskills
    }
    async fn notes(&self) -> &str {
        &self.0.data.notes
    }
    async fn modifiers(&self) -> Vec<Modifier> {
        self.0.data.modifiers.iter()
            .map(|m| Modifier { name: m.name.clone(), level: m.level.clone(), value: m.value, base_cost: m.base_cost, note: m.note.clone() })
            .collect()
    }
    /// Hero Points for this trait (negative for drawbacks), if complete.
    async fn hero_points(&self) -> Option<i32> {
        self.0.hero_points(&self.1).0
    }
    async fn warnings(&self) -> Vec<String> {
        self.0.hero_points(&self.1).1
    }
    /// What a Power's APs mean in the real world.
    async fn description(&self, #[graphql(default)] units: GqlUnits) -> Vec<String> {
        match (self.0.data.kind, catalog::power(&self.0.data.name)) {
            (TraitKind::Power, Some(def)) => {
                benchmark::describe_power(def, self.0.aps_used(&self.1).max(0) as u32, units.into())
            }
            _ => vec![],
        }
    }
}

struct GadgetObject(CharacterGadget);

#[Object(name = "Gadget")]
impl GadgetObject {
    async fn id(&self) -> Uuid {
        self.0.id
    }
    async fn name(&self) -> &str {
        self.0.design.name()
    }
    /// Stat block form, e.g. "Machinegun [Body: 6, AV: 5, ..., R#: 2]".
    async fn summary(&self) -> String {
        self.0.design.summary()
    }
    async fn hero_points(&self) -> i32 {
        gadget_cost(&self.0.design, &mut vec![])
    }
    async fn warnings(&self) -> Vec<String> {
        let mut warnings = vec![];
        gadget_cost(&self.0.design, &mut warnings);
        warnings
    }
    /// The full design, in the same JSON shape `addGadget` and `updateGadget` take.
    async fn design(&self) -> Json<GadgetDesign> {
        Json(self.0.design.clone())
    }
}

struct CharacterObject(CharacterSheet);

#[Object(name = "Character")]
impl CharacterObject {
    async fn id(&self) -> Uuid {
        self.0.character.id
    }
    async fn slug(&self) -> &str {
        &self.0.character.slug
    }
    async fn name(&self) -> &str {
        &self.0.character.data.name
    }
    async fn alter_ego(&self) -> &str {
        &self.0.character.data.alter_ego
    }
    async fn motivation(&self) -> &str {
        &self.0.character.data.motivation
    }
    async fn occupation(&self) -> &str {
        &self.0.character.data.occupation
    }
    async fn background(&self) -> &str {
        &self.0.character.data.background
    }
    async fn description(&self) -> &str {
        &self.0.character.data.description
    }
    async fn personality(&self) -> &str {
        &self.0.character.data.personality
    }
    /// The uploaded image's address on this server, if there is one.
    async fn image_url(&self) -> Option<String> {
        self.0.character.image.as_ref().map(|name| format!("/images/{name}"))
    }
    /// The default art shown when there is no image.
    async fn figure(&self) -> Figure {
        self.0.character.data.figure
    }
    async fn budget(&self) -> i32 {
        self.0.character.data.budget
    }
    async fn wealth(&self) -> i32 {
        self.0.character.data.wealth
    }
    async fn attributes(&self) -> Attributes {
        let a = &self.0.character.data.attributes;
        Attributes {
            dex: a.dexterity, str: a.strength, body: a.body,
            int: a.intelligence, will: a.will, mind: a.mind,
            infl: a.influence, aura: a.aura, spirit: a.spirit,
        }
    }
    /// Hero Points available in play.
    async fn hero_points(&self) -> i32 {
        self.0.hero_points()
    }
    async fn traits(&self, kind: Option<GqlTraitKind>) -> Vec<TraitObject> {
        let attributes = cost::Attributes::from(&self.0.character.data.attributes);
        self.0.traits.iter()
            .filter(|t| kind.is_none_or(|k| TraitKind::from(k) == t.data.kind))
            .map(|t| TraitObject(t.clone(), attributes.clone()))
            .collect()
    }
    async fn gadgets(&self) -> Vec<GadgetObject> {
        self.0.gadgets.iter().cloned().map(GadgetObject).collect()
    }
    async fn cost(&self) -> CostSheetObject {
        self.0.cost().into()
    }
    async fn stat_block(&self) -> StatBlock {
        let b = self.0.stat_block();
        let d = &self.0.character.data;
        let mut text = vec![d.name.to_uppercase()];
        text.extend(b.attributes.iter().map(|row| {
            row.iter().map(|v| format!("{}: {}", v.label, v.aps)).collect::<Vec<_>>().join("  ")
        }));
        text.push(format!("Initiative: {}  Hero Points: {}", b.initiative, b.hero_points));
        for (label, entries) in [("Powers", &b.powers), ("Skills", &b.skills), ("Advantages", &b.advantages), ("Drawbacks", &b.drawbacks), ("Equipment", &b.equipment)] {
            if !entries.is_empty() {
                text.push(format!("{label}: {}", entries.join("; ")));
            }
        }
        for (label, value) in [("Alter Ego", &d.alter_ego), ("Motivation", &d.motivation), ("Occupation", &d.occupation)] {
            if !value.is_empty() {
                text.push(format!("{label}: {value}"));
            }
        }
        text.push(format!("Wealth: {}", d.wealth));
        StatBlock {
            initiative: b.initiative as i32,
            hero_points: b.hero_points,
            powers: b.powers,
            skills: b.skills,
            advantages: b.advantages,
            drawbacks: b.drawbacks,
            equipment: b.equipment,
            text: text.join("\n"),
        }
    }
    /// BODY, MIND and SPIRIT Current Conditions in play.
    async fn conditions(&self) -> Vec<ConditionObject> {
        self.0.conditions().into_iter()
            .map(|c| ConditionObject {
                track: c.label,
                aps: c.aps as i32,
                damage: c.damage as i32,
                current: c.current.clamp(i32::MIN as i64, i32::MAX as i64) as i32,
                status: format!("{:?}", c.status),
            })
            .collect()
    }
    async fn created_at(&self) -> String {
        self.0.character.created_at.to_string()
    }
    async fn updated_at(&self) -> String {
        self.0.character.updated_at.to_string()
    }
}

// ---- Catalog ----

#[derive(SimpleObject)]
struct PowerEntry {
    name: String,
    link: Option<String>,
    base_cost: i32,
    /// None for flat-cost link modifiers (Mystic Link, Self-Link).
    factor_cost: Option<i32>,
    range: String,
    page: i32,
}

#[derive(SimpleObject)]
struct SubskillEntry {
    name: String,
    /// Can be attempted through Unskilled Use.
    unskilled: bool,
}

#[derive(SimpleObject)]
struct SkillEntry {
    name: String,
    link: String,
    base_cost: i32,
    factor_cost: i32,
    unskilled: bool,
    subskills: Vec<SubskillEntry>,
    page: i32,
}

#[derive(SimpleObject)]
struct Level {
    name: String,
    value: i32,
}

/// An advantage (Hero Point cost), drawback (Hero Point bonus), bonus or limitation (Factor
/// Cost modifier).
#[derive(SimpleObject)]
struct TraitEntry {
    name: String,
    /// Fixed value, if it has one.
    value: Option<i32>,
    /// Named levels, if it has them.
    levels: Vec<Level>,
    /// Takes a value of the player's choosing.
    variable: bool,
    page: i32,
}

fn trait_entries(defs: &[catalog::TraitDef], search: &Option<String>) -> Vec<TraitEntry> {
    defs.iter()
        .filter(|d| matches(d.name, search))
        .map(|d| TraitEntry {
            name: d.name.to_owned(),
            value: match d.value {
                Value::Fixed(v) => Some(v),
                _ => None,
            },
            levels: match d.value {
                Value::Levels(levels) => levels.iter().map(|(n, v)| Level { name: (*n).to_owned(), value: *v }).collect(),
                _ => vec![],
            },
            variable: matches!(d.value, Value::Variable),
            page: i32::from(d.page),
        })
        .collect()
}

fn matches(name: &str, search: &Option<String>) -> bool {
    search.as_deref().is_none_or(|s| name.to_lowercase().contains(&s.to_lowercase()))
}

#[derive(SimpleObject)]
struct BenchmarkEntry {
    aps: i32,
    time: String,
    distance: String,
    weight: String,
    volume: String,
    money: String,
    information: String,
}

// ---- Queries ----

pub struct QueryRoot;

#[Object]
impl QueryRoot {
    async fn character(&self, slug: String) -> Result<CharacterObject> {
        sheet(&slug)
    }

    /// Every character by name, or those whose name, alter ego or any trait matches `search`.
    async fn characters(&self, search: Option<String>) -> Result<Vec<CharacterObject>> {
        let found = match search.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(text) => CharacterSheet::search(&text.chars().take(100).collect::<String>()),
            None => CharacterSheet::all(),
        };
        Ok(found.or_gql()?.into_iter().map(CharacterObject).collect())
    }

    /// Costs a character design without saving it. `build` is the rules engine's Build as JSON:
    /// `{"budget":500,"attributes":{"dex":5,...},"wealth":3,"abilities":[{"kind":"Power",
    /// "name":"Flight","aps":10,"linked":false}],"advantages":[{"name":"Connection",
    /// "level":"Low"}],"drawbacks":[],"gadgets":[]}`.
    async fn quote(&self, build: Json<Build>) -> CostSheetObject {
        cost::cost(&build.0).into()
    }

    async fn powers(&self, search: Option<String>) -> Vec<PowerEntry> {
        catalog::POWERS.iter()
            .filter(|p| matches(p.name, &search))
            .map(|p| PowerEntry {
                name: p.name.to_owned(),
                link: p.link.map(|a| a.label()),
                base_cost: p.base_cost as i32,
                factor_cost: p.factor_cost.map(|fc| fc as i32),
                range: p.range.label(),
                page: i32::from(p.page),
            })
            .collect()
    }

    async fn skills(&self, search: Option<String>) -> Vec<SkillEntry> {
        catalog::SKILLS.iter()
            .filter(|s| matches(s.name, &search))
            .map(|s| SkillEntry {
                name: s.name.to_owned(),
                link: s.link.label(),
                base_cost: s.base_cost as i32,
                factor_cost: s.factor_cost as i32,
                unskilled: s.unskilled,
                subskills: s.subskills.iter().map(|x| SubskillEntry { name: x.name.to_owned(), unskilled: x.unskilled }).collect(),
                page: i32::from(s.page),
            })
            .collect()
    }

    async fn advantages(&self, search: Option<String>) -> Vec<TraitEntry> {
        trait_entries(catalog::ADVANTAGES, &search)
    }

    async fn drawbacks(&self, search: Option<String>) -> Vec<TraitEntry> {
        trait_entries(catalog::DRAWBACKS, &search)
    }

    async fn bonuses(&self) -> Vec<TraitEntry> {
        trait_entries(catalog::BONUSES, &None)
    }

    async fn limitations(&self) -> Vec<TraitEntry> {
        trait_entries(catalog::LIMITATIONS, &None)
    }

    /// The Benchmark APs table.
    async fn benchmarks(&self, #[graphql(default)] units: GqlUnits) -> Vec<BenchmarkEntry> {
        benchmark::table(units.into()).into_iter()
            .map(|b| BenchmarkEntry {
                aps: b.aps as i32,
                time: b.time,
                distance: b.distance,
                weight: b.weight,
                volume: b.volume,
                money: b.money,
                information: b.information.to_owned(),
            })
            .collect()
    }
}

// ---- Inputs ----

#[derive(InputObject)]
struct AttributesInput {
    dex: Option<i32>,
    str: Option<i32>,
    body: Option<i32>,
    int: Option<i32>,
    will: Option<i32>,
    mind: Option<i32>,
    infl: Option<i32>,
    aura: Option<i32>,
    spirit: Option<i32>,
}

/// Fields to change; omitted fields keep their values.
#[derive(InputObject)]
struct CharacterInput {
    name: Option<String>,
    alter_ego: Option<String>,
    motivation: Option<String>,
    occupation: Option<String>,
    background: Option<String>,
    description: Option<String>,
    personality: Option<String>,
    figure: Option<Figure>,
    budget: Option<i32>,
    wealth: Option<i32>,
    attributes: Option<AttributesInput>,
}

#[derive(InputObject)]
struct ModifierInput {
    name: String,
    level: Option<String>,
    /// For miscellaneous bonuses and limitations: how much they change the Factor Cost (0-10).
    size: Option<i32>,
    /// For miscellaneous bonuses and limitations: how much they change the Base Cost (0-250).
    base_size: Option<i32>,
    /// For miscellaneous bonuses and limitations: what they are, and why they cost what they do.
    note: Option<String>,
}

/// Fields to change; omitted fields keep their values.
#[derive(InputObject)]
struct TraitInput {
    aps: Option<i32>,
    linked: Option<bool>,
    level: Option<String>,
    value: Option<i32>,
    subskills: Option<Vec<String>>,
    notes: Option<String>,
    /// Replaces all bonuses and limitations (Powers only).
    modifiers: Option<Vec<ModifierInput>>,
}

fn apply_character(data: &mut CharacterData, input: CharacterInput) {
    let set = |field: &mut String, value: Option<String>| {
        if let Some(value) = value {
            *field = value;
        }
    };
    set(&mut data.name, input.name);
    set(&mut data.alter_ego, input.alter_ego);
    set(&mut data.motivation, input.motivation);
    set(&mut data.occupation, input.occupation);
    set(&mut data.background, input.background);
    set(&mut data.description, input.description);
    set(&mut data.personality, input.personality);
    data.figure = input.figure.unwrap_or(data.figure);
    data.budget = input.budget.unwrap_or(data.budget);
    data.wealth = input.wealth.unwrap_or(data.wealth);
    if let Some(a) = input.attributes {
        let t = &mut data.attributes;
        for (field, value) in [
            (&mut t.dexterity, a.dex), (&mut t.strength, a.str), (&mut t.body, a.body),
            (&mut t.intelligence, a.int), (&mut t.will, a.will), (&mut t.mind, a.mind),
            (&mut t.influence, a.infl), (&mut t.aura, a.aura), (&mut t.spirit, a.spirit),
        ] {
            *field = value.unwrap_or(*field);
        }
    }
}

/// The trait's or gadget's character, as a sheet.
fn owner_sheet(character_id: Uuid) -> Result<CharacterObject> {
    sheet(&Character::get_by_id(character_id).or_gql()?.slug)
}

// ---- Mutations ----

pub struct MutationRoot;

#[Object]
impl MutationRoot {
    async fn create_character(&self, name: String) -> Result<CharacterObject> {
        let character = Character::create(&CharacterData::new(&name)).or_gql()?;
        sheet(&character.slug)
    }

    async fn update_character(&self, slug: String, input: CharacterInput) -> Result<CharacterObject> {
        let character = character(&slug)?;
        let mut data = character.data.clone();
        apply_character(&mut data, input);
        Character::update(character.id, &data).or_gql()?;
        sheet(&slug)
    }

    async fn delete_character(&self, slug: String) -> Result<bool> {
        let character = character(&slug)?;
        Character::delete(character.id).or_gql()?;
        Ok(true)
    }

    /// Copies a character, its traits and gadgets as a new character.
    async fn duplicate_character(&self, slug: String) -> Result<CharacterObject> {
        let copy = CharacterSheet::load(&slug).or_gql()?.duplicate().or_gql()?;
        sheet(&copy.slug)
    }

    async fn add_trait(&self, slug: String, kind: GqlTraitKind, name: String) -> Result<CharacterObject> {
        let character = character(&slug)?;
        let name = catalog_name(kind.into(), &name)
            .ok_or_else(|| gql(CustomError::new(400, format!("Not in the rules catalog: {}", name.trim()))))?;
        Trait::create(character.id, &new_trait(kind.into(), name)).or_gql()?;
        sheet(&slug)
    }

    async fn update_trait(&self, id: Uuid, input: TraitInput) -> Result<CharacterObject> {
        let t = Trait::get_by_id(id).or_gql()?;
        let mut data: TraitData = t.data;
        data.aps = input.aps.unwrap_or(data.aps);
        data.linked = input.linked.unwrap_or(data.linked);
        if input.level.is_some() {
            data.level = input.level.filter(|l| !l.is_empty());
        }
        if input.value.is_some() {
            data.value = input.value;
        }
        data.subskills = input.subskills.unwrap_or(data.subskills);
        data.notes = input.notes.unwrap_or(data.notes);
        if let Some(modifiers) = input.modifiers {
            if data.kind != TraitKind::Power {
                return Err(gql(CustomError::new(400, "Bonuses and Limitations apply only to Powers".to_owned())));
            }
            data.modifiers = modifiers.into_iter().map(|m| to_pick(&m.name, MiscFields { level: m.level, size: m.size, base: m.base_size, note: m.note })).collect::<std::result::Result<_, _>>().or_gql()?;
        }
        Trait::update(id, &data).or_gql()?;
        owner_sheet(t.character_id)
    }

    async fn delete_trait(&self, id: Uuid) -> Result<CharacterObject> {
        let t = Trait::get_by_id(id).or_gql()?;
        Trait::delete(id).or_gql()?;
        owner_sheet(t.character_id)
    }

    /// Adds a gadget from its design JSON (see `Gadget.design`).
    async fn add_gadget(&self, slug: String, design: Json<GadgetDesign>) -> Result<CharacterObject> {
        let character = character(&slug)?;
        CharacterGadget::create(character.id, design.0).or_gql()?;
        sheet(&slug)
    }

    async fn update_gadget(&self, id: Uuid, design: Json<GadgetDesign>) -> Result<CharacterObject> {
        let gadget = CharacterGadget::get_by_id(id).or_gql()?;
        CharacterGadget::update(id, design.0).or_gql()?;
        owner_sheet(gadget.character_id)
    }

    async fn delete_gadget(&self, id: Uuid) -> Result<CharacterObject> {
        let gadget = CharacterGadget::get_by_id(id).or_gql()?;
        CharacterGadget::delete(id).or_gql()?;
        owner_sheet(gadget.character_id)
    }

    /// Play: changes damage on one track by `delta` RAPs (negative heals).
    async fn take_damage(&self, slug: String, track: GqlTrack, delta: i32) -> Result<CharacterObject> {
        let character = character(&slug)?;
        let damage = character.damage.get(track.into()).saturating_add(delta).clamp(0, MAX_DAMAGE);
        Character::set_damage(character.id, track.into(), damage).or_gql()?;
        sheet(&slug)
    }

    /// Play: sets damage on one track.
    async fn set_damage(&self, slug: String, track: GqlTrack, damage: i32) -> Result<CharacterObject> {
        let character = character(&slug)?;
        Character::set_damage(character.id, track.into(), damage).or_gql()?;
        sheet(&slug)
    }

    /// Play: clears damage on every track.
    async fn recover(&self, slug: String) -> Result<CharacterObject> {
        let character = character(&slug)?;
        Character::recover(character.id).or_gql()?;
        sheet(&slug)
    }

    /// Play: changes Hero Points by `delta` (negative spends), not below 0.
    async fn adjust_hero_points(&self, slug: String, delta: i32) -> Result<CharacterObject> {
        let current = CharacterSheet::load(&slug).or_gql()?;
        let value = current.hero_points().saturating_add(delta).clamp(0, MAX_HERO_POINTS);
        Character::set_hero_points(current.character.id, value).or_gql()?;
        sheet(&slug)
    }

    /// Play: sets Hero Points.
    async fn set_hero_points(&self, slug: String, hero_points: i32) -> Result<CharacterObject> {
        let character = character(&slug)?;
        Character::set_hero_points(character.id, hero_points).or_gql()?;
        sheet(&slug)
    }
}

/// Requests only arrive as JSON POSTs: browsers cannot send those cross-site without a CORS
/// preflight, so other web pages cannot change characters through the local server.
#[post("/graphql")]
pub async fn graphql(
    schema: web::Data<ApiSchema>,
    http: HttpRequest,
    request: GraphQLRequest,
) -> std::result::Result<GraphQLResponse, actix_web::Error> {
    let json = http.headers().get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("application/json"));
    if !json {
        return Err(actix_web::error::ErrorUnsupportedMediaType("Send GraphQL requests as application/json"));
    }
    let request = request.into_inner();
    Ok(schema.execute(request).await.into())
}

#[get("/graphql")]
pub async fn graphiql() -> HttpResponse {
    HttpResponse::Ok()
        .content_type("text/html; charset=utf-8")
        .body(GraphiQLSource::build().endpoint("/graphql").finish())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_builds_and_exports() {
        let sdl = schema().sdl();
        for needle in ["type Character", "createCharacter(", "takeDamage(", "quote(build: JSON!)", "enum Track"] {
            assert!(sdl.contains(needle), "{needle}");
        }
    }

    #[actix_web::test]
    async fn quotes_without_a_store() {
        let response = schema()
            .execute(r#"{ quote(build: {budget: 450, wealth: 5, abilities: [{kind: "Power", name: "Energy Blast", aps: 8}]})
                { spent budget items { label heroPoints } } }"#)
            .await;
        assert!(response.errors.is_empty(), "{:?}", response.errors);
        let data = response.data.into_json().unwrap();
        assert_eq!(data["quote"]["spent"], 45 + 8);
        assert_eq!(data["quote"]["budget"], 450);
    }

    #[actix_web::test]
    async fn catalog_queries_need_no_store() {
        let response = schema().execute(r#"{ powers(search: "flight") { name factorCost link } }"#).await;
        assert_eq!(response.data.into_json().unwrap()["powers"][0]["factorCost"], 3);
    }
}
