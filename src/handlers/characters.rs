//! Character list, builder and sheet. The builder edits in place with htmx: every change
//! returns the changed fragment plus an out-of-band Hero Point budget bar.

use std::collections::HashMap;

use actix_identity::Identity;
use actix_web::{delete, get, post, web, HttpRequest, HttpResponse};
use serde::{Deserialize, Serialize};
use tera::Context;
use uuid::Uuid;

use crate::auth::CurrentUser;
use crate::errors::CustomError;
use crate::models::{Json, Figure, 
    AttributeAps, Character, CharacterData, CharacterSheet, Trait, TraitData, TraitKind,
};
use crate::rules::benchmark::{self, Units};
use crate::rules::catalog::{self, Attribute, Subskill, Value};
use crate::rules::cost::{Attributes, CostSheet};
use crate::{generate_basic_context, AppData};

use super::modifiers::{self, insert_modifier_choices, modifier_row, ModifierRow};

const KINDS: [TraitKind; 4] = [TraitKind::Power, TraitKind::Skill, TraitKind::Advantage, TraitKind::Drawback];

/// Form field for each Attribute, in rules order.
const ATTRIBUTE_FIELDS: [(&str, Attribute); 9] = [
    ("dexterity", Attribute::Dex), ("strength", Attribute::Str), ("body", Attribute::Body),
    ("intelligence", Attribute::Int), ("will", Attribute::Will), ("mind", Attribute::Mind),
    ("influence", Attribute::Infl), ("aura", Attribute::Aura), ("spirit", Attribute::Spirit),
];

pub(super) type HandlerResult = Result<HttpResponse, CustomError>;

/// The reader's unit preference (cookie set by the navbar toggle), metric by default.
pub(super) fn units(req: &HttpRequest) -> Units {
    Units::parse(req.cookie("units").as_ref().map(|c| c.value()))
}

pub(super) fn render(data: &AppData, template: &str, ctx: &Context) -> HandlerResult {
    Ok(HttpResponse::Ok().content_type("text/html; charset=utf-8").body(data.tmpl.render(template, ctx)?))
}

fn not_authorized() -> CustomError {
    CustomError::new(406, "Not authorized".to_owned())
}

fn not_found() -> CustomError {
    CustomError::new(404, "Record not found".to_owned())
}

fn is_owner(user: Option<&CurrentUser>, character: &Character) -> bool {
    user.is_some_and(|u| u.0.id == character.owner_id)
}

/// The character, if `user` created it: only creators may edit.
pub(super) fn owned(user: &CurrentUser, character: Character) -> Result<Character, CustomError> {
    match is_owner(Some(user), &character) {
        true => Ok(character),
        false => Err(not_authorized()),
    }
}

/// The sheet, if `user` may view it: public characters are open to all, private ones
/// only to their creator (others get "not found", not revealing they exist).
fn visible_sheet(user: Option<&CurrentUser>, slug: &str) -> Result<CharacterSheet, CustomError> {
    let sheet = CharacterSheet::load(slug)?;
    match sheet.character.data.public || is_owner(user, &sheet.character) {
        true => Ok(sheet),
        false => Err(not_found()),
    }
}

fn owned_sheet(user: &CurrentUser, slug: &str) -> Result<CharacterSheet, CustomError> {
    let sheet = CharacterSheet::load(slug)?;
    owned(user, sheet.character.clone())?;
    Ok(sheet)
}

/// Catalog facts shown alongside a trait.
#[derive(Serialize, Default)]
struct CatalogInfo {
    link: Option<String>,
    base_cost: Option<u32>,
    factor_cost: Option<u32>,
    range: Option<String>,
    page: u16,
    levels: Vec<&'static str>,
    variable: bool,
    subskills: &'static [Subskill],
}

fn catalog_info(kind: TraitKind, name: &str) -> Option<CatalogInfo> {
    let trait_info = |def: &catalog::TraitDef| CatalogInfo {
        page: def.page,
        levels: match def.value {
            Value::Levels(levels) => levels.iter().map(|(name, _)| *name).collect(),
            _ => vec![],
        },
        variable: matches!(def.value, Value::Variable),
        ..Default::default()
    };
    match kind {
        TraitKind::Power => catalog::power(name).map(|p| CatalogInfo {
            link: p.link.map(Attribute::label),
            base_cost: Some(p.base_cost),
            factor_cost: p.factor_cost,
            range: Some(p.range.label()),
            page: p.page,
            ..Default::default()
        }),
        TraitKind::Skill => catalog::skill(name).map(|s| CatalogInfo {
            link: Some(s.link.label()),
            base_cost: Some(s.base_cost),
            factor_cost: Some(s.factor_cost),
            page: s.page,
            subskills: s.subskills,
            ..Default::default()
        }),
        TraitKind::Advantage => catalog::advantage(name).map(trait_info),
        TraitKind::Drawback => catalog::drawback(name).map(trait_info),
    }
}

#[derive(Serialize)]
struct TraitView<'a> {
    t: &'a Trait,
    aps: i32,
    /// What the APs mean in the real world.
    description: Vec<String>,
    hero_points: Option<i32>,
    warnings: Vec<String>,
    info: Option<CatalogInfo>,
    modifiers: Vec<ModifierRow<'a>>,
}

fn trait_view<'a>(t: &'a Trait, attributes: &Attributes, units: Units) -> TraitView<'a> {
    let (hero_points, warnings) = t.hero_points(attributes);
    let aps = t.aps_used(attributes);
    let description = match (t.data.kind, catalog::power(&t.data.name)) {
        (TraitKind::Power, Some(def)) => benchmark::describe_power(def, aps.max(0) as u32, units),
        _ => vec![],
    };
    let modifiers = t.data.modifiers.0.iter().map(|pick| modifier_row(String::new(), String::new(), pick)).collect();
    TraitView { t, aps, description, hero_points, warnings, info: catalog_info(t.data.kind, &t.data.name), modifiers }
}

/// An Attribute or Wealth input with its value and real-world meaning.
#[derive(Serialize)]
struct StatField {
    field: &'static str,
    label: String,
    fc: u32,
    aps: i32,
    hint: String,
}

fn stat_fields(character: &Character, units: Units) -> Vec<StatField> {
    let stored = &character.data.attributes;
    let attributes = Attributes::from(stored);
    let mut fields: Vec<_> = ATTRIBUTE_FIELDS.iter()
        .map(|&(field, a)| StatField {
            field,
            label: a.label(),
            fc: a.factor_cost(),
            aps: attributes.get(a) as i32,
            hint: benchmark::describe_attribute(a, attributes.get(a), units).unwrap_or_default(),
        })
        .collect();
    let wealth = character.data.wealth.max(0);
    fields.push(StatField {
        field: "wealth",
        label: "Wealth".to_owned(),
        fc: catalog::WEALTH_FACTOR_COST,
        aps: wealth,
        hint: benchmark::describe_wealth(wealth as u32),
    });
    fields
}

/// A catalog entry for the "add" pickers. Entries with a group are listed under its heading.
#[derive(Clone, Serialize)]
struct CatalogOption {
    name: &'static str,
    detail: String,
    group: &'static str,
}

/// Powers are grouped by the kind of Attribute they link to.
fn power_group(link: Option<Attribute>) -> &'static str {
    use Attribute::*;
    match link {
        Some(Dex | Str | Body) => "physical",
        Some(Int | Will | Mind) => "mental",
        Some(Infl | Aura | Spirit) => "mystical",
        None => "other",
    }
}

/// Picker entries for each trait kind, and for gadgets (powers then skills).
fn catalog_options() -> HashMap<String, Vec<CatalogOption>> {
    let value = |v: &Value| match v {
        Value::Fixed(hp) => format!("{} HP", hp.abs()),
        Value::Levels(levels) => levels.iter().map(|(n, hp)| format!("{n} {hp}")).collect::<Vec<_>>().join(" / "),
        Value::Variable => "variable".to_owned(),
    };
    let mut powers: Vec<_> = catalog::POWERS.iter().map(|p| CatalogOption {
        name: p.name,
        detail: format!(
            "{} · BC {} · FC {} · {}",
            p.link.map_or("—".into(), Attribute::label),
            p.base_cost,
            p.factor_cost.map_or("—".into(), |fc| fc.to_string()),
            p.range.label(),
        ),
        group: power_group(p.link),
    }).collect();
    let order = ["physical", "mental", "mystical", "other"];
    powers.sort_by_key(|p| order.iter().position(|g| *g == p.group));
    let skills: Vec<_> = catalog::SKILLS.iter().map(|s| CatalogOption {
        name: s.name,
        detail: format!("{} · BC {} · FC {}", s.link.label(), s.base_cost, s.factor_cost),
        group: "",
    }).collect();
    let gadget = powers.iter().cloned().chain(skills.iter().map(|s| CatalogOption { group: "skill", ..s.clone() })).collect();
    let traits = |defs: &'static [catalog::TraitDef]| {
        defs.iter().map(|d| CatalogOption { name: d.name, detail: value(&d.value), group: "" }).collect::<Vec<_>>()
    };
    HashMap::from([
        ("Power".to_owned(), powers),
        ("Skill".to_owned(), skills),
        ("Advantage".to_owned(), traits(catalog::ADVANTAGES)),
        ("Drawback".to_owned(), traits(catalog::DRAWBACKS)),
        ("Gadget".to_owned(), gadget),
    ])
}

/// Budget bar data.
pub(super) fn insert_budget(ctx: &mut Context, cost: &CostSheet, oob: bool) {
    let pct = match cost.budget {
        b if b > 0 => (cost.spent.max(0) * 100 / b).min(100),
        _ => 100,
    };
    ctx.insert("cost", cost);
    ctx.insert("spent_pct", &pct);
    ctx.insert("budget_oob", &oob);
}

/// Everything the builder and sheet templates need about a character.
fn insert_sheet(ctx: &mut Context, sheet: &CharacterSheet, lists_oob: bool, units: Units) {
    let attributes = Attributes::from(&sheet.character.data.attributes);
    let mut traits: HashMap<String, Vec<TraitView>> =
        KINDS.iter().map(|k| (format!("{k:?}"), vec![])).collect();
    for t in &sheet.traits {
        traits.entry(format!("{:?}", t.data.kind)).or_default().push(trait_view(t, &attributes, units));
    }
    ctx.insert("character", &sheet.character);
    ctx.insert("traits", &traits);
    ctx.insert("kinds", &KINDS);
    ctx.insert("stat_fields", &stat_fields(&sheet.character, units));
    // Trait rows (re-rendered out of band on details saves) offer these.
    insert_modifier_choices(ctx);
    let gadgets: Vec<_> = sheet.gadgets.iter().map(super::gadgets::gadget_view).collect();
    ctx.insert("gadgets", &gadgets);
    ctx.insert("lists_oob", &lists_oob);
}

#[derive(Serialize)]
struct CharacterSummary<'a> {
    character: &'a Character,
    cost: CostSheet,
    can_edit: bool,
}

fn summaries<'a>(sheets: &'a [CharacterSheet], user: Option<&CurrentUser>) -> Vec<CharacterSummary<'a>> {
    sheets.iter()
        .map(|s| CharacterSummary { character: &s.character, cost: s.cost(), can_edit: is_owner(user, &s.character) })
        .collect()
}

#[derive(Deserialize)]
pub struct SearchQuery {
    q: Option<String>,
}

#[get("/{lang}/characters")]
pub async fn characters_index(
    data: web::Data<AppData>,
    path: web::Path<String>,
    id: Option<Identity>,
    user: Option<CurrentUser>,
    query: web::Query<SearchQuery>,
    req: HttpRequest,
) -> HandlerResult {
    let lang = path.into_inner();
    let (mut ctx, _, _, _) = generate_basic_context(id, &lang, req.uri().path());
    let user = user.as_ref();

    let text: String = query.q.as_deref().unwrap_or_default().trim().chars().take(100).collect();
    if !text.is_empty() {
        let found = CharacterSheet::load_all(Character::search(&text, user.map(|u| u.0.id))?)?;
        ctx.insert("results", &summaries(&found, user));
    } else {
        let mine = match user {
            Some(u) => CharacterSheet::load_all(Character::for_owner(u.0.id)?)?,
            None => vec![],
        };
        let public = CharacterSheet::load_all(Character::public()?)?;
        ctx.insert("mine", &summaries(&mine, user));
        ctx.insert("public", &summaries(&public, user));
    }
    ctx.insert("search_text", &text);
    ctx.insert("figures", &Figure::ALL);
    render(&data, "characters/index.html", &ctx)
}

#[derive(Deserialize)]
pub struct NewCharacterForm {
    name: String,
    #[serde(default)]
    figure: Figure,
}

#[post("/{lang}/characters")]
pub async fn create_character(
    path: web::Path<String>,
    user: CurrentUser,
    form: web::Form<NewCharacterForm>,
) -> HandlerResult {
    let lang = path.into_inner();
    let character = Character::create(user.0.id, &CharacterData { figure: form.figure, ..CharacterData::new(&form.name) })?;
    Ok(HttpResponse::SeeOther()
        .insert_header(("Location", format!("/{lang}/character/{}/edit", character.slug)))
        .finish())
}

#[get("/{lang}/character/{slug}")]
pub async fn view_character(
    data: web::Data<AppData>,
    path: web::Path<(String, String)>,
    id: Option<Identity>,
    user: Option<CurrentUser>,
    req: HttpRequest,
) -> HandlerResult {
    let (lang, slug) = path.into_inner();
    let (mut ctx, _, _, _) = generate_basic_context(id, &lang, req.uri().path());
    let sheet = visible_sheet(user.as_ref(), &slug)?;
    insert_sheet(&mut ctx, &sheet, false, units(&req));
    insert_budget(&mut ctx, &sheet.cost(), false);
    let can_edit = is_owner(user.as_ref(), &sheet.character);
    let playing = can_edit && req.query_string().split('&').any(|p| p == "play" || p.starts_with("play="));
    if playing {
        super::play::insert_play(&mut ctx, &sheet);
    }
    ctx.insert("can_edit", &can_edit);
    ctx.insert("playing", &playing);
    ctx.insert("signed_in", &user.is_some());
    ctx.insert("stat_block", &sheet.stat_block());
    render(&data, "characters/view.html", &ctx)
}

/// A printable play sheet; the browser's print dialog saves it as a PDF.
#[get("/{lang}/character/{slug}/print")]
pub async fn print_character(
    data: web::Data<AppData>,
    path: web::Path<(String, String)>,
    id: Option<Identity>,
    user: Option<CurrentUser>,
    req: HttpRequest,
) -> HandlerResult {
    let (lang, slug) = path.into_inner();
    let (mut ctx, ..) = generate_basic_context(id, &lang, req.uri().path());
    let sheet = visible_sheet(user.as_ref(), &slug)?;
    insert_sheet(&mut ctx, &sheet, false, units(&req));
    ctx.insert("stat_block", &sheet.stat_block());
    ctx.insert("conditions", &sheet.conditions());
    ctx.insert("cost", &sheet.cost());
    render(&data, "characters/print.html", &ctx)
}

/// Copies a visible character (any public one, or the user's own) to the user.
#[post("/{lang}/character/{slug}/clone")]
pub async fn clone_character(path: web::Path<(String, String)>, user: CurrentUser) -> HandlerResult {
    let (lang, slug) = path.into_inner();
    let copy = visible_sheet(Some(&user), &slug)?.clone_for(user.0.id)?;
    Ok(HttpResponse::SeeOther()
        .insert_header(("Location", format!("/{lang}/character/{}/edit", copy.slug)))
        .finish())
}

#[get("/{lang}/character/{slug}/edit")]
pub async fn edit_character(
    data: web::Data<AppData>,
    path: web::Path<(String, String)>,
    id: Option<Identity>,
    user: CurrentUser,
    req: HttpRequest,
) -> HandlerResult {
    let (lang, slug) = path.into_inner();
    let (mut ctx, _, _, _) = generate_basic_context(id, &lang, req.uri().path());
    let sheet = owned_sheet(&user, &slug)?;
    insert_sheet(&mut ctx, &sheet, false, units(&req));
    insert_budget(&mut ctx, &sheet.cost(), false);
    ctx.insert("catalog", &catalog_options());
    super::gadgets::insert_gadget_choices(&mut ctx);
    ctx.insert("default_budget", &catalog::DEFAULT_HERO_POINTS);
    ctx.insert("figures", &Figure::ALL);
    render(&data, "characters/builder.html", &ctx)
}

/// Saves the details, attributes and wealth form. Returns the budget bar, plus the trait
/// lists out of band since linked APs follow attributes.
#[post("/{lang}/character/{slug}")]
pub async fn update_character(
    data: web::Data<AppData>,
    path: web::Path<(String, String)>,
    id: Option<Identity>,
    user: CurrentUser,
    req: HttpRequest,
    body: web::Bytes,
) -> HandlerResult {
    let (lang, slug) = path.into_inner();
    let (mut ctx, _, _, _) = generate_basic_context(id, &lang, req.uri().path());
    let character = owned(&user, Character::get_by_slug(&slug)?)?;

    let mut form: CharacterData = serde_html_form::from_bytes::<CharacterData>(&body)?.normalized();
    form.attributes = serde_html_form::from_bytes::<AttributeAps>(&body)?;
    Character::update(character.id, &form)?;

    let sheet = CharacterSheet::load(&slug)?;
    insert_sheet(&mut ctx, &sheet, true, units(&req));
    insert_budget(&mut ctx, &sheet.cost(), false);
    render(&data, "characters/_details_response.html", &ctx)
}

#[post("/{lang}/character/{slug}/delete")]
pub async fn delete_character(path: web::Path<(String, String)>, user: CurrentUser) -> HandlerResult {
    let (lang, slug) = path.into_inner();
    let character = owned(&user, Character::get_by_slug(&slug)?)?;
    Character::delete(character.id)?;
    Ok(HttpResponse::SeeOther().insert_header(("Location", format!("/{lang}/characters"))).finish())
}

#[derive(Deserialize)]
pub struct NewTraitForm {
    kind: TraitKind,
    name: String,
}

/// Renders one trait row with the budget bar out of band.
fn trait_response(data: &AppData, mut ctx: Context, character_id: Uuid, trait_id: Option<Uuid>, units: Units) -> HandlerResult {
    let sheet = CharacterSheet::load(&Character::get_by_id(character_id)?.slug)?;
    let attributes = Attributes::from(&sheet.character.data.attributes);
    insert_modifier_choices(&mut ctx);
    insert_budget(&mut ctx, &sheet.cost(), true);
    ctx.insert("character", &sheet.character);
    if let Some(t) = trait_id.and_then(|id| sheet.traits.iter().find(|t| t.id == id)) {
        ctx.insert("tv", &trait_view(t, &attributes, units));
    }
    render(data, "characters/_trait_response.html", &ctx)
}

/// The catalog's spelling of a trait name, if the catalog has it.
pub(crate) fn catalog_name(kind: TraitKind, name: &str) -> Option<&'static str> {
    match kind {
        TraitKind::Power => catalog::power(name).map(|d| d.name),
        TraitKind::Skill => catalog::skill(name).map(|d| d.name),
        TraitKind::Advantage => catalog::advantage(name).map(|d| d.name),
        TraitKind::Drawback => catalog::drawback(name).map(|d| d.name),
    }
}

/// A new trait from the catalog, with 1 AP for Powers and Skills.
pub(crate) fn new_trait(kind: TraitKind, name: &'static str) -> TraitData {
    let mut data = TraitData::new(kind, name);
    if matches!(kind, TraitKind::Power | TraitKind::Skill) {
        data.aps = 1;
    }
    data
}

#[post("/{lang}/character/{slug}/traits")]
pub async fn add_trait(
    data: web::Data<AppData>,
    path: web::Path<(String, String)>,
    id: Option<Identity>,
    user: CurrentUser,
    req: HttpRequest,
    form: web::Form<NewTraitForm>,
) -> HandlerResult {
    let (lang, slug) = path.into_inner();
    let (mut ctx, _, _, _) = generate_basic_context(id, &lang, req.uri().path());
    let character = owned(&user, Character::get_by_slug(&slug)?)?;

    let Some(name) = catalog_name(form.kind, &form.name) else {
        ctx.insert("unknown", form.name.trim());
        return render(&data, "characters/_unknown_trait.html", &ctx);
    };

    let created = Trait::create(character.id, &new_trait(form.kind, name))?;
    trait_response(&data, ctx, character.id, Some(created.id), units(&req))
}

/// Editable trait fields; the kind and name are kept. Powers also carry bonus and
/// limitation rows, added and removed with `action` (`add_modifier`, `remove_modifier:<row>`).
#[derive(Debug, Default, Deserialize)]
pub struct TraitForm {
    aps: Option<i32>,
    #[serde(default)]
    linked: bool,
    level: Option<String>,
    value: Option<i32>,
    #[serde(default)]
    subskills: Vec<String>,
    #[serde(default)]
    notes: String,
    #[serde(default)]
    mod_name: Vec<String>,
    #[serde(default)]
    mod_level: Vec<String>,
    #[serde(default)]
    mod_value: Vec<String>,
    action: Option<String>,
    #[serde(default)]
    new_modifier: String,
}

/// Applies a submitted trait form to the stored trait.
pub fn apply_trait_form(form: TraitForm, stored: TraitData) -> Result<TraitData, CustomError> {
    let modifiers = match stored.kind {
        TraitKind::Power => {
            let mut rows = modifiers::parse_rows(&form.mod_name, &form.mod_level, &form.mod_value)?;
            let action = form.action.as_deref().unwrap_or_default();
            if action == "add_modifier" {
                rows.push(modifiers::new_pick(&form.new_modifier)?);
            }
            if let Some(i) = modifiers::removed_row(action).filter(|i| *i < rows.len()) {
                rows.remove(i);
            }
            Json(rows)
        }
        _ => stored.modifiers,
    };
    Ok(TraitData {
        aps: form.aps.unwrap_or(0),
        linked: form.linked,
        level: form.level.filter(|l| !l.is_empty()),
        value: form.value,
        subskills: form.subskills,
        notes: form.notes,
        modifiers,
        ..stored
    })
}

/// The trait and its character, if `user` may edit them.
fn owned_trait(user: &CurrentUser, trait_id: Uuid) -> Result<(Trait, Character), CustomError> {
    let t = Trait::get_by_id(trait_id)?;
    let character = owned(user, Character::get_by_id(t.character_id)?)?;
    Ok((t, character))
}

#[post("/{lang}/trait/{id}")]
pub async fn update_trait(
    data: web::Data<AppData>,
    path: web::Path<(String, Uuid)>,
    id: Option<Identity>,
    user: CurrentUser,
    req: HttpRequest,
    body: web::Bytes,
) -> HandlerResult {
    let (lang, trait_id) = path.into_inner();
    let (ctx, _, _, _) = generate_basic_context(id, &lang, req.uri().path());
    let (t, character) = owned_trait(&user, trait_id)?;
    let form: TraitForm = serde_html_form::from_bytes(&body)?;
    Trait::update(trait_id, &apply_trait_form(form, t.data)?)?;
    trait_response(&data, ctx, character.id, Some(trait_id), units(&req))
}

#[delete("/{lang}/trait/{id}")]
pub async fn delete_trait(
    data: web::Data<AppData>,
    path: web::Path<(String, Uuid)>,
    id: Option<Identity>,
    user: CurrentUser,
    req: HttpRequest,
) -> HandlerResult {
    let (lang, trait_id) = path.into_inner();
    let (ctx, _, _, _) = generate_basic_context(id, &lang, req.uri().path());
    let (_, character) = owned_trait(&user, trait_id)?;
    Trait::delete(trait_id)?;
    trait_response(&data, ctx, character.id, None, units(&req))
}

#[get("/{lang}/benchmarks")]
pub async fn benchmarks(
    data: web::Data<AppData>,
    path: web::Path<String>,
    id: Option<Identity>,
    req: HttpRequest,
) -> HandlerResult {
    let lang = path.into_inner();
    let (mut ctx, _, _, _) = generate_basic_context(id, &lang, req.uri().path());
    ctx.insert("benchmarks", &benchmark::table(units(&req)));
    render(&data, "benchmarks.html", &ctx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pickers_list_powers_by_group_and_gadgets_add_skills() {
        let options = catalog_options();
        let groups: Vec<_> = options["Power"].iter().map(|o| o.group).collect();
        let mut seen = groups.clone();
        seen.dedup();
        assert_eq!(seen, ["physical", "mental", "mystical", "other"], "each group listed once, in order");
        let gadget = &options["Gadget"];
        assert_eq!(gadget.len(), options["Power"].len() + options["Skill"].len());
        assert!(gadget.iter().skip(options["Power"].len()).all(|o| o.group == "skill"));
    }
}
