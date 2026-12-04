use chrono::NaiveDateTime;
use diesel::deserialize::{self, FromSql, FromSqlRow};
use diesel::expression::AsExpression;
use diesel::pg::{Pg, PgValue};
use diesel::prelude::*;
use diesel::serialize::{self, Output, ToSql};
use diesel::sql_types::Jsonb;
use diesel_derive_enum::DbEnum;
use inflector::Inflector;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::fmt::Debug;
use uuid::Uuid;

use crate::database::connection;
use crate::errors::CustomError;
use crate::generate_unique_code;
use crate::rules::catalog::{self, DEFAULT_HERO_POINTS};
use crate::rules::cost::{self, Ability, AbilityKind, Attributes, Build, CostSheet, Pick};
use crate::rules::condition::{condition, Condition, Track};
use crate::rules::gadget::{GadgetDesign, RELIABILITY};
use crate::schema::{characters, gadgets, traits, users};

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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Queryable, Selectable, Insertable, AsChangeset)]
#[diesel(table_name = characters)]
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

/// APs are never negative; the database enforces it, this keeps the conversion total.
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
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, DbEnum, Serialize, Deserialize, async_graphql::Enum)]
#[ExistingTypePath = "crate::schema::sql_types::Figures"]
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Queryable, Selectable, Insertable, AsChangeset)]
#[diesel(table_name = characters)]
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
    pub image_url: Option<String>,
    #[serde(default)]
    pub figure: Figure,
    pub wealth: i32,
    /// Parsed separately from forms (see `handlers::characters`).
    #[diesel(embed)]
    #[serde(skip_deserializing)]
    pub attributes: AttributeAps,
    #[serde(default)]
    pub public: bool,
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
        if let Some(url) = &self.image_url {
            check_len("Image URL", url, 512)?;
            let scheme_ok = url.starts_with("https://") || url.starts_with("http://");
            let plain = !url.chars().any(|c| c.is_whitespace() || c.is_control() || matches!(c, '"' | '\'' | '<' | '>' | '\\'));
            check(scheme_ok && plain, "Image URL must be a plain http(s):// address")?;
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
            image_url: None,
            figure: Figure::default(),
            wealth: 0,
            attributes: AttributeAps::default(),
            public: false,
        }
    }

    /// Trims optional fields, treating blanks as unset.
    pub fn normalized(mut self) -> Self {
        self.image_url = self.image_url.map(|u| u.trim().to_owned()).filter(|u| !u.is_empty());
        self
    }

    /// Background, Description and Personality written.
    fn background_elements(&self) -> u32 {
        [&self.background, &self.description, &self.personality]
            .iter()
            .filter(|text| !text.trim().is_empty())
            .count() as u32
    }
}

#[derive(Debug, Clone, Serialize, Queryable, Selectable, Identifiable)]
#[diesel(table_name = characters)]
pub struct Character {
    pub id: Uuid,
    pub owner_id: Uuid,
    pub slug: String,
    #[diesel(embed)]
    #[serde(flatten)]
    pub data: CharacterData,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
    /// Damage taken in play; kept apart from the design so builder saves never touch it.
    #[diesel(embed)]
    pub damage: Damage,
}

/// Damage taken in play on each Resistance Attribute's track.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, Queryable, Selectable)]
#[diesel(table_name = characters)]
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
}

/// Largest damage recorded on a track.
pub const MAX_DAMAGE: i32 = 1000;

impl Character {
    /// Sets damage on one track (0 to MAX_DAMAGE).
    pub fn set_damage(id: Uuid, track: Track, damage: i32) -> Result<Self, CustomError> {
        check_range("Damage", damage, MAX_DAMAGE)?;
        let mut conn = connection()?;
        let target = diesel::update(characters::table.find(id));
        let query = match track {
            Track::Body => target.set(characters::body_damage.eq(damage)).returning(Character::as_returning()).get_result(&mut conn),
            Track::Mind => target.set(characters::mind_damage.eq(damage)).returning(Character::as_returning()).get_result(&mut conn),
            Track::Spirit => target.set(characters::spirit_damage.eq(damage)).returning(Character::as_returning()).get_result(&mut conn),
        };
        Ok(query?)
    }

    /// Clears damage on every track.
    pub fn recover(id: Uuid) -> Result<Self, CustomError> {
        let mut conn = connection()?;
        Ok(diesel::update(characters::table.find(id))
            .set((characters::body_damage.eq(0), characters::mind_damage.eq(0), characters::spirit_damage.eq(0)))
            .returning(Character::as_returning())
            .get_result(&mut conn)?)
    }

    /// Sets the Hero Points available in play.
    pub fn set_hero_points(id: Uuid, hero_points: i32) -> Result<Self, CustomError> {
        check_range("Hero Points", hero_points, MAX_HERO_POINTS)?;
        let mut conn = connection()?;
        Ok(diesel::update(characters::table.find(id))
            .set(characters::hero_points.eq(Some(hero_points)))
            .returning(Character::as_returning())
            .get_result(&mut conn)?)
    }

    pub fn create(owner_id: Uuid, data: &CharacterData) -> Result<Self, CustomError> {
        data.validate()?;
        let mut conn = connection()?;
        let slug = Self::unique_slug(&mut conn, &data.name)?;
        Ok(diesel::insert_into(characters::table)
            .values((characters::owner_id.eq(owner_id), characters::slug.eq(slug), data))
            .returning(Character::as_returning())
            .get_result(&mut conn)?)
    }

    /// Snake-cased name, with a random suffix if already taken.
    fn unique_slug(conn: &mut PgConnection, name: &str) -> Result<String, CustomError> {
        let slug = name.to_snake_case();
        let taken: i64 = characters::table
            .filter(characters::slug.eq(&slug))
            .count()
            .get_result(conn)?;
        Ok(match taken {
            0 => slug,
            _ => format!("{}_{}", slug, generate_unique_code(6, false).to_lowercase()),
        })
    }

    pub fn get_by_id(id: Uuid) -> Result<Self, CustomError> {
        let mut conn = connection()?;
        Ok(characters::table.find(id).select(Character::as_select()).first(&mut conn)?)
    }

    pub fn get_by_slug(slug: &str) -> Result<Self, CustomError> {
        let mut conn = connection()?;
        Ok(characters::table
            .filter(characters::slug.eq(slug))
            .select(Character::as_select())
            .first(&mut conn)?)
    }

    pub fn for_owner(owner_id: Uuid) -> Result<Vec<Self>, CustomError> {
        let mut conn = connection()?;
        Ok(characters::table
            .filter(characters::owner_id.eq(owner_id))
            .order(characters::name.asc())
            .select(Character::as_select())
            .load(&mut conn)?)
    }

    /// Characters `viewer` may see (public ones and their own) whose name, alter ego or any
    /// trait name contains `text`.
    pub fn search(text: &str, viewer: Option<Uuid>) -> Result<Vec<Self>, CustomError> {
        let mut conn = connection()?;
        let escaped = text.trim().replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
        let pattern = format!("%{escaped}%");
        let with_trait = traits::table.filter(traits::name.ilike(&pattern)).select(traits::character_id);
        Ok(characters::table
            .filter(characters::public.eq(true).or(characters::owner_id.nullable().eq(viewer)))
            .filter(
                characters::name.ilike(&pattern)
                    .or(characters::alter_ego.ilike(&pattern))
                    .or(characters::id.eq_any(with_trait)),
            )
            .order(characters::name.asc())
            .limit(100)
            .select(Character::as_select())
            .load(&mut conn)?)
    }

    pub fn public() -> Result<Vec<Self>, CustomError> {
        let mut conn = connection()?;
        Ok(characters::table
            .filter(characters::public.eq(true))
            .order(characters::name.asc())
            .select(Character::as_select())
            .load(&mut conn)?)
    }

    /// A page of public characters, newest first, each with its creator's user name.
    pub fn public_page(offset: i64, limit: i64) -> Result<Vec<(Self, String)>, CustomError> {
        let mut conn = connection()?;
        Ok(characters::table
            .inner_join(users::table.on(users::id.eq(characters::owner_id)))
            .filter(characters::public.eq(true))
            .order((characters::created_at.desc(), characters::id.desc()))
            .offset(offset)
            .limit(limit)
            .select((Character::as_select(), users::user_name))
            .load(&mut conn)?)
    }

    pub fn update(id: Uuid, data: &CharacterData) -> Result<Self, CustomError> {
        data.validate()?;
        let mut conn = connection()?;
        Ok(diesel::update(characters::table.find(id))
            .set((data, characters::updated_at.eq(diesel::dsl::now)))
            .returning(Character::as_returning())
            .get_result(&mut conn)?)
    }

    pub fn delete(id: Uuid) -> Result<usize, CustomError> {
        let mut conn = connection()?;
        Ok(diesel::delete(characters::table.find(id)).execute(&mut conn)?)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, DbEnum, Serialize, Deserialize)]
#[ExistingTypePath = "crate::schema::sql_types::TraitKinds"]
pub enum TraitKind {
    Power,
    Skill,
    Advantage,
    Drawback,
}

/// A typed JSONB column.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, AsExpression, FromSqlRow)]
#[diesel(sql_type = Jsonb)]
#[serde(transparent)]
pub struct Json<T>(pub T);

impl<T: DeserializeOwned + Debug> FromSql<Jsonb, Pg> for Json<T> {
    fn from_sql(bytes: PgValue<'_>) -> deserialize::Result<Self> {
        let value = <serde_json::Value as FromSql<Jsonb, Pg>>::from_sql(bytes)?;
        Ok(Json(serde_json::from_value(value)?))
    }
}

impl<T: Serialize + Debug> ToSql<Jsonb, Pg> for Json<T> {
    fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Pg>) -> serialize::Result {
        let value = serde_json::to_value(&self.0)?;
        <serde_json::Value as ToSql<Jsonb, Pg>>::to_sql(&value, &mut out.reborrow())
    }
}

/// A Power's bonuses and limitations.
pub type Modifiers = Json<Vec<Pick>>;

/// The fields a player edits on a Power, Skill, Advantage or Drawback.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Queryable, Selectable, Insertable, AsChangeset)]
#[diesel(table_name = traits)]
#[diesel(treat_none_as_null = true)]
pub struct TraitData {
    pub kind: TraitKind,
    pub name: String,
    pub aps: i32,
    pub linked: bool,
    pub level: Option<String>,
    pub value: Option<i32>,
    pub modifiers: Modifiers,
    pub subskills: Vec<String>,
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
        check(self.modifiers.0.len() <= MAX_LIST, "Too many bonuses and limitations")?;
        check_modifiers(&self.modifiers.0)?;
        for name in self.subskills.iter().chain(self.modifiers.0.iter().map(|m| &m.name)) {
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
            modifiers: Modifiers::default(),
            subskills: vec![],
            notes: String::new(),
        }
    }

    pub fn pick(&self) -> Pick {
        Pick { name: self.name.clone(), level: self.level.clone(), value: self.value }
    }

    pub fn ability(&self, kind: AbilityKind) -> Ability {
        Ability {
            kind,
            name: self.name.clone(),
            aps: aps(self.aps),
            linked: self.linked,
            modifiers: self.modifiers.0.clone(),
            subskills: self.subskills.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Queryable, Selectable, Identifiable, Associations)]
#[diesel(table_name = traits)]
#[diesel(belongs_to(Character))]
pub struct Trait {
    pub id: Uuid,
    pub character_id: Uuid,
    #[diesel(embed)]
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
        let mut conn = connection()?;
        Ok(diesel::insert_into(traits::table)
            .values((traits::character_id.eq(character_id), data))
            .returning(Trait::as_returning())
            .get_result(&mut conn)?)
    }

    pub fn get_by_id(id: Uuid) -> Result<Self, CustomError> {
        let mut conn = connection()?;
        Ok(traits::table.find(id).select(Trait::as_select()).first(&mut conn)?)
    }

    pub fn update(id: Uuid, data: &TraitData) -> Result<Self, CustomError> {
        data.validate()?;
        let mut conn = connection()?;
        Ok(diesel::update(traits::table.find(id))
            .set((data, traits::updated_at.eq(diesel::dsl::now)))
            .returning(Trait::as_returning())
            .get_result(&mut conn)?)
    }

    pub fn delete(id: Uuid) -> Result<usize, CustomError> {
        let mut conn = connection()?;
        Ok(diesel::delete(traits::table.find(id)).execute(&mut conn)?)
    }
}

#[derive(Debug, Clone, Serialize, Queryable, Selectable, Identifiable, Associations)]
#[diesel(table_name = gadgets)]
#[diesel(belongs_to(Character))]
pub struct CharacterGadget {
    pub id: Uuid,
    pub character_id: Uuid,
    pub design: Json<GadgetDesign>,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
}

/// Bonus and limitation values (Factor Cost changes) stay within ±10.
fn check_modifiers(modifiers: &[Pick]) -> Result<(), CustomError> {
    check(modifiers.iter().filter_map(|m| m.value).all(|v| (-10..=10).contains(&v)), "Bonus and limitation values must be between -10 and 10")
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
        let mut conn = connection()?;
        Ok(diesel::insert_into(gadgets::table)
            .values((gadgets::character_id.eq(character_id), gadgets::design.eq(Json(design))))
            .returning(CharacterGadget::as_returning())
            .get_result(&mut conn)?)
    }

    pub fn get_by_id(id: Uuid) -> Result<Self, CustomError> {
        let mut conn = connection()?;
        Ok(gadgets::table.find(id).select(CharacterGadget::as_select()).first(&mut conn)?)
    }

    pub fn update(id: Uuid, design: GadgetDesign) -> Result<Self, CustomError> {
        validate_gadget(&design)?;
        let mut conn = connection()?;
        Ok(diesel::update(gadgets::table.find(id))
            .set((gadgets::design.eq(Json(design)), gadgets::updated_at.eq(diesel::dsl::now)))
            .returning(CharacterGadget::as_returning())
            .get_result(&mut conn)?)
    }

    pub fn delete(id: Uuid) -> Result<usize, CustomError> {
        let mut conn = connection()?;
        Ok(diesel::delete(gadgets::table.find(id)).execute(&mut conn)?)
    }
}

/// A character with its traits and gadgets: everything needed to cost or display it.
#[derive(Debug, Clone, Serialize)]
pub struct CharacterSheet {
    pub character: Character,
    pub traits: Vec<Trait>,
    pub gadgets: Vec<CharacterGadget>,
}

impl CharacterSheet {
    pub fn load(slug: &str) -> Result<Self, CustomError> {
        let character = Character::get_by_slug(slug)?;
        Ok(Self::load_all(vec![character])?.remove(0))
    }

    /// Loads traits and gadgets for many characters in one query each.
    pub fn load_all(characters: Vec<Character>) -> Result<Vec<Self>, CustomError> {
        let mut conn = connection()?;
        let traits = Trait::belonging_to(&characters)
            .order((traits::kind.asc(), traits::created_at.asc()))
            .select(Trait::as_select())
            .load(&mut conn)?
            .grouped_by(&characters);
        let gadgets = CharacterGadget::belonging_to(&characters)
            .order(gadgets::created_at.asc())
            .select(CharacterGadget::as_select())
            .load(&mut conn)?
            .grouped_by(&characters);
        Ok(characters.into_iter()
            .zip(traits.into_iter().zip(gadgets))
            .map(|(character, (traits, gadgets))| CharacterSheet { character, traits, gadgets })
            .collect())
    }

    /// Copies this character, its traits and gadgets to `owner_id` as a new private
    /// character, in one transaction.
    pub fn clone_for(&self, owner_id: Uuid) -> Result<Character, CustomError> {
        let mut data = self.character.data.clone();
        let copy_suffix = " (copy)";
        data.name = data.name.chars().take(MAX_NAME - copy_suffix.len()).collect::<String>() + copy_suffix;
        data.public = false;
        data.validate()?;

        let mut conn = connection()?;
        conn.transaction(|conn| {
            let slug = Character::unique_slug(conn, &data.name)?;
            let copy: Character = diesel::insert_into(characters::table)
                .values((characters::owner_id.eq(owner_id), characters::slug.eq(slug), &data))
                .returning(Character::as_returning())
                .get_result(conn)?;
            let traits: Vec<_> = self.traits.iter()
                .map(|t| (traits::character_id.eq(copy.id), &t.data))
                .collect();
            diesel::insert_into(traits::table).values(traits).execute(conn)?;
            let gadgets: Vec<_> = self.gadgets.iter()
                .map(|g| (gadgets::character_id.eq(copy.id), gadgets::design.eq(&g.design)))
                .collect();
            diesel::insert_into(gadgets::table).values(gadgets).execute(conn)?;
            Ok(copy)
        })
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
            gadgets: self.gadgets.iter().map(|g| g.design.0.clone()).collect(),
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
            character: Character { id, owner_id: Uuid::new_v4(), slug: "s".into(), data, created_at: now, updated_at: now, damage: Damage::default() },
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
    fn image_urls_must_be_plain_http_addresses() {
        let with = |url: &str| CharacterData { image_url: Some(url.to_owned()), ..CharacterData::new("X") }.normalized();
        assert!(with("https://example.com/shadow-lass.png").validate().is_ok());
        assert!(with("  ").image_url.is_none());
        for bad in ["javascript:alert(1)", "data:image/png;base64,AAAA", "https://x.com/a\" onerror=\"x", "ftp://x.com/a.png"] {
            assert!(with(bad).validate().is_err(), "{bad}");
        }
    }

    #[test]
    fn modifiers_serialize_as_plain_json_array() {
        let mods: Modifiers = Json(vec![Pick { name: "No Range".into(), ..Default::default() }]);
        let json = serde_json::to_value(&mods).unwrap();
        assert_eq!(json, serde_json::json!([{"name": "No Range", "level": null, "value": null}]));
        assert_eq!(serde_json::from_value::<Modifiers>(json).unwrap(), mods);
    }
}
