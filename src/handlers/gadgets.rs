//! Gadget designer. Each gadget is edited in place as one htmx form: field changes save on
//! `change`, and the add/remove buttons submit an `action`. Every response returns the
//! gadget card plus the Hero Point budget bar out of band.

use actix_identity::Identity;
use actix_web::{delete, post, web, HttpRequest};
use serde::{Deserialize, Serialize};
use tera::Context;
use uuid::Uuid;

use super::characters::{insert_budget, owned, render, HandlerResult};
use super::modifiers::{self, insert_modifier_choices, modifier_row, ModifierRow};
use crate::auth::CurrentUser;
use crate::errors::CustomError;
use crate::models::{Character, CharacterGadget, CharacterSheet};
use crate::rules::catalog::{self, Attribute, Value};
use crate::rules::cost::{Ability, AbilityKind, Pick};
use crate::rules::gadget::{gadget_cost, Gadget, GadgetAttribute, GadgetDesign, OmniGadget, OmniRange, RELIABILITY};
use crate::{generate_basic_context, AppData};

fn bad_request(message: impl Into<String>) -> CustomError {
    CustomError::new(400, message.into())
}

/// A gadget's editable fields. Rows are parallel arrays; italic attributes are listed by row.
#[derive(Debug, Default, Deserialize)]
pub struct GadgetForm {
    #[serde(default)]
    name: String,
    reliability: Option<u32>,
    #[serde(default)]
    taken_away: bool,
    #[serde(default)]
    hardened: bool,
    #[serde(default)]
    av: String,
    #[serde(default)]
    ev: String,
    #[serde(default)]
    range: String,
    #[serde(default)]
    ammo: String,
    #[serde(default)]
    attr_attribute: Vec<Attribute>,
    #[serde(default)]
    attr_aps: Vec<String>,
    #[serde(default)]
    attr_italic: Vec<usize>,
    #[serde(default)]
    ab_name: Vec<String>,
    #[serde(default)]
    ab_aps: Vec<String>,
    #[serde(default)]
    dr_name: Vec<String>,
    #[serde(default)]
    dr_level: Vec<String>,
    #[serde(default)]
    dr_value: Vec<String>,
    /// Omni-Gadget APs.
    #[serde(default)]
    aps: String,
    #[serde(default)]
    ranges: Vec<OmniRange>,
    /// `add_attribute`, `remove_attribute:<row>`, `add_ability`, `remove_ability:<row>`,
    /// `add_drawback`, `remove_drawback:<row>`.
    action: Option<String>,
    new_attribute: Option<Attribute>,
    #[serde(default)]
    new_ability: String,
    #[serde(default)]
    new_drawback: String,
    /// Bonus and limitation rows: owner (`attr:<row>` or `ab:<row>`), name, level, size.
    #[serde(default)]
    mod_owner: Vec<String>,
    #[serde(default)]
    mod_name: Vec<String>,
    #[serde(default)]
    mod_level: Vec<String>,
    #[serde(default)]
    mod_value: Vec<String>,
    /// For `add_modifier`: the row it goes on and its name.
    #[serde(default)]
    new_modifier_owner: String,
    #[serde(default)]
    new_modifier: String,
}

/// APs from a form field; blank is 0.
fn number(label: &str, text: &str) -> Result<u32, CustomError> {
    match text.trim() {
        "" => Ok(0),
        t => t.parse().map_err(|_| bad_request(format!("{label} must be a whole number of 0 or more"))),
    }
}

fn optional_number(label: &str, text: &str) -> Result<Option<u32>, CustomError> {
    match text.trim() {
        "" => Ok(None),
        t => number(label, t).map(Some),
    }
}

/// The catalog's Power or Skill of that name, as a gadget ability.
fn catalog_ability(name: &str, aps: u32) -> Option<Ability> {
    let (kind, name) = match (catalog::power(name), catalog::skill(name)) {
        (Some(p), _) => (AbilityKind::Power, p.name),
        (None, Some(s)) => (AbilityKind::Skill, s.name),
        _ => return None,
    };
    Some(Ability { kind, name: name.to_owned(), aps, linked: false, modifiers: vec![], subskills: vec![] })
}

/// Row index of an action such as `remove_attribute:2`.
fn row(action: &str, prefix: &str) -> Option<usize> {
    action.strip_prefix(prefix)?.strip_prefix(':')?.parse().ok()
}

/// Applies a submitted form to the stored design; the gadget's type never changes.
pub fn apply(form: GadgetForm, stored: &GadgetDesign) -> Result<GadgetDesign, CustomError> {
    let action = form.action.as_deref().unwrap_or_default();
    match stored {
        GadgetDesign::Omni(o) => {
            let mut ranges = form.ranges;
            ranges.sort_by_key(|r| *r as u8);
            ranges.dedup();
            Ok(GadgetDesign::Omni(OmniGadget {
                name: form.name.trim().to_owned(),
                aps: number("APs", &form.aps)?,
                reliability: form.reliability.unwrap_or(o.reliability),
                ranges,
            }))
        }
        GadgetDesign::Standard(g) => {
            // Bonuses and limitations, edited first so they then move with their rows.
            let mut modifiers: Vec<(String, Pick)> = form.mod_owner.iter().cloned()
                .zip(modifiers::parse_rows(&form.mod_name, &form.mod_level, &form.mod_value)?)
                .collect();
            if let Some(i) = modifiers::removed_row(action).filter(|i| *i < modifiers.len()) {
                modifiers.remove(i);
            }
            if action == "add_modifier" {
                modifiers.push((form.new_modifier_owner.clone(), modifiers::new_pick(&form.new_modifier)?));
            }
            let of = |owner: String| -> Vec<Pick> {
                modifiers.iter().filter(|(o, _)| *o == owner).map(|(_, pick)| pick.clone()).collect()
            };

            let mut attributes = form.attr_attribute.iter().zip(&form.attr_aps).enumerate()
                .map(|(i, (attribute, aps))| Ok(GadgetAttribute {
                    attribute: *attribute,
                    aps: number("APs", aps)?,
                    italic: form.attr_italic.contains(&i),
                    modifiers: of(format!("attr:{i}")),
                }))
                .collect::<Result<Vec<_>, CustomError>>()?;
            let mut abilities = form.ab_name.iter().zip(&form.ab_aps).enumerate()
                .map(|(i, (name, aps))| {
                    let mut ability = catalog_ability(name, number("APs", aps)?)
                        .ok_or_else(|| bad_request(format!("Not in the rules catalog: {name}")))?;
                    ability.modifiers = of(format!("ab:{i}"));
                    Ok(ability)
                })
                .collect::<Result<Vec<_>, CustomError>>()?;
            let mut drawbacks = form.dr_name.iter().enumerate()
                .map(|(i, name)| Ok(Pick {
                    name: name.clone(),
                    level: form.dr_level.get(i).filter(|l| !l.is_empty()).cloned(),
                    value: optional_number("Value", form.dr_value.get(i).map_or("", String::as_str))?
                        .map(|v| i32::try_from(v).unwrap_or(i32::MAX)),
                }))
                .collect::<Result<Vec<_>, CustomError>>()?;

            match action {
                "add_attribute" => {
                    let attribute = form.new_attribute
                        .or_else(|| Attribute::ALL.into_iter().find(|a| !attributes.iter().any(|x| x.attribute == *a)))
                        .unwrap_or(Attribute::Body);
                    attributes.push(GadgetAttribute { attribute, aps: 1, italic: false, modifiers: vec![] });
                }
                "add_ability" => abilities.push(catalog_ability(&form.new_ability, 1)
                    .ok_or_else(|| bad_request(format!("Not in the rules catalog: {}", form.new_ability.trim())))?),
                "add_drawback" => {
                    let def = catalog::drawback(&form.new_drawback)
                        .ok_or_else(|| bad_request(format!("Not a drawback: {}", form.new_drawback.trim())))?;
                    drawbacks.push(Pick { name: def.name.to_owned(), level: None, value: None });
                }
                _ => {}
            }
            let remove = |rows: usize, prefix| row(action, prefix).filter(|i| *i < rows);
            if let Some(i) = remove(attributes.len(), "remove_attribute") {
                attributes.remove(i);
            }
            if let Some(i) = remove(abilities.len(), "remove_ability") {
                abilities.remove(i);
            }
            if let Some(i) = remove(drawbacks.len(), "remove_drawback") {
                drawbacks.remove(i);
            }

            Ok(GadgetDesign::Standard(Gadget {
                name: form.name.trim().to_owned(),
                reliability: form.reliability.unwrap_or(g.reliability),
                taken_away: form.taken_away,
                hardened: form.hardened,
                attributes,
                abilities,
                av: number("AV", &form.av)?,
                ev: number("EV", &form.ev)?,
                range: number("Range", &form.range)?,
                ammo: optional_number("Ammo", &form.ammo)?,
                drawbacks,
            }))
        }
    }
}

/// A drawback row with its catalog choices.
#[derive(Serialize)]
struct DrawbackRow<'a> {
    pick: &'a Pick,
    levels: Vec<&'static str>,
    variable: bool,
}

/// A row a bonus or limitation can go on.
#[derive(Serialize)]
struct ModifierOwner {
    key: String,
    label: String,
}

#[derive(Serialize)]
pub(super) struct GadgetView<'a> {
    id: Uuid,
    design: &'a GadgetDesign,
    summary: String,
    hero_points: i32,
    warnings: Vec<String>,
    drawbacks: Vec<DrawbackRow<'a>>,
    modifiers: Vec<ModifierRow<'a>>,
    /// Attributes and Powers (Skills take no bonuses or limitations).
    modifier_owners: Vec<ModifierOwner>,
}

pub(super) fn gadget_view(g: &CharacterGadget) -> GadgetView<'_> {
    let design = &g.design.0;
    let mut warnings = vec![];
    let hero_points = gadget_cost(design, &mut warnings);
    let drawbacks = match design {
        GadgetDesign::Standard(s) => s.drawbacks.iter()
            .map(|pick| {
                let value = catalog::drawback(&pick.name).map(|d| d.value);
                DrawbackRow {
                    pick,
                    levels: match value {
                        Some(Value::Levels(levels)) => levels.iter().map(|(name, _)| *name).collect(),
                        _ => vec![],
                    },
                    variable: matches!(value, Some(Value::Variable)),
                }
            })
            .collect(),
        GadgetDesign::Omni(_) => vec![],
    };
    let (mut modifiers, mut modifier_owners) = (vec![], vec![]);
    if let GadgetDesign::Standard(s) = design {
        let rows = s.attributes.iter().enumerate()
            .map(|(i, a)| (format!("attr:{i}"), a.attribute.label(), &a.modifiers, true))
            .chain(s.abilities.iter().enumerate()
                .map(|(i, a)| (format!("ab:{i}"), a.name.clone(), &a.modifiers, a.kind == AbilityKind::Power)));
        for (key, label, picks, accepts) in rows {
            modifiers.extend(picks.iter().map(|pick| modifier_row(key.clone(), label.clone(), pick)));
            if accepts {
                modifier_owners.push(ModifierOwner { key, label });
            }
        }
    }
    GadgetView { id: g.id, design, summary: design.summary(), hero_points, warnings, drawbacks, modifiers, modifier_owners }
}

/// Choices the gadget cards offer: attributes, Reliability Numbers and drawbacks.
pub(super) fn insert_gadget_choices(ctx: &mut Context) {
    let attributes: Vec<_> = Attribute::ALL.iter()
        .map(|a| serde_json::json!({ "value": a, "label": a.label() }))
        .collect();
    ctx.insert("gadget_attributes", &attributes);
    ctx.insert("reliability_numbers", &RELIABILITY.iter().map(|(n, _)| *n).collect::<Vec<_>>());
    ctx.insert("drawback_names", &catalog::DRAWBACKS.iter().map(|d| d.name).collect::<Vec<_>>());
}

/// Renders one gadget card with the budget bar out of band.
fn gadget_response(data: &AppData, mut ctx: Context, character: &Character, gadget_id: Option<Uuid>) -> HandlerResult {
    insert_gadget_choices(&mut ctx);
    insert_modifier_choices(&mut ctx);
    let sheet = CharacterSheet::load(&character.slug)?;
    insert_budget(&mut ctx, &sheet.cost(), true);
    ctx.insert("character", &sheet.character);
    if let Some(g) = gadget_id.and_then(|id| sheet.gadgets.iter().find(|g| g.id == id)) {
        ctx.insert("gv", &gadget_view(g));
    }
    render(data, "characters/_gadget_response.html", &ctx)
}

#[derive(Deserialize)]
pub struct NewGadgetForm {
    name: String,
    omni: Option<String>,
}

#[post("/{lang}/character/{slug}/gadgets")]
pub async fn add_gadget(
    data: web::Data<AppData>,
    path: web::Path<(String, String)>,
    id: Option<Identity>,
    user: CurrentUser,
    req: HttpRequest,
    form: web::Form<NewGadgetForm>,
) -> HandlerResult {
    let (lang, slug) = path.into_inner();
    let (ctx, _, _, _) = generate_basic_context(id, &lang, req.uri().path());
    let character = owned(&user, Character::get_by_slug(&slug)?)?;
    let name = form.name.trim().to_owned();
    let design = match form.omni.is_some() {
        true => GadgetDesign::Omni(OmniGadget { name, aps: 5, reliability: 5, ranges: vec![OmniRange::A] }),
        false => GadgetDesign::Standard(Gadget {
            name,
            reliability: 5,
            taken_away: true,
            attributes: vec![GadgetAttribute { attribute: Attribute::Body, aps: 2, italic: false, modifiers: vec![] }],
            ..Default::default()
        }),
    };
    let created = CharacterGadget::create(character.id, design)?;
    gadget_response(&data, ctx, &character, Some(created.id))
}

/// The gadget and its character, if `user` may edit them.
fn owned_gadget(user: &CurrentUser, gadget_id: Uuid) -> Result<(CharacterGadget, Character), CustomError> {
    let gadget = CharacterGadget::get_by_id(gadget_id)?;
    let character = owned(user, Character::get_by_id(gadget.character_id)?)?;
    Ok((gadget, character))
}

#[post("/{lang}/gadget/{id}")]
pub async fn update_gadget(
    data: web::Data<AppData>,
    path: web::Path<(String, Uuid)>,
    id: Option<Identity>,
    user: CurrentUser,
    req: HttpRequest,
    body: web::Bytes,
) -> HandlerResult {
    let (lang, gadget_id) = path.into_inner();
    let (ctx, _, _, _) = generate_basic_context(id, &lang, req.uri().path());
    let (gadget, character) = owned_gadget(&user, gadget_id)?;
    let form: GadgetForm = serde_html_form::from_bytes(&body)?;
    CharacterGadget::update(gadget_id, apply(form, &gadget.design.0)?)?;
    gadget_response(&data, ctx, &character, Some(gadget_id))
}

#[delete("/{lang}/gadget/{id}")]
pub async fn delete_gadget(
    data: web::Data<AppData>,
    path: web::Path<(String, Uuid)>,
    id: Option<Identity>,
    user: CurrentUser,
    req: HttpRequest,
) -> HandlerResult {
    let (lang, gadget_id) = path.into_inner();
    let (ctx, _, _, _) = generate_basic_context(id, &lang, req.uri().path());
    let (_, character) = owned_gadget(&user, gadget_id)?;
    CharacterGadget::delete(gadget_id)?;
    gadget_response(&data, ctx, &character, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn standard() -> GadgetDesign {
        GadgetDesign::Standard(Gadget {
            name: "Gun".into(),
            reliability: 5,
            attributes: vec![GadgetAttribute { attribute: Attribute::Body, aps: 4, italic: false, modifiers: vec![] }],
            ..Default::default()
        })
    }

    fn form(body: &str) -> GadgetForm {
        serde_html_form::from_bytes(body.as_bytes()).unwrap()
    }

    fn as_standard(design: GadgetDesign) -> Gadget {
        match design {
            GadgetDesign::Standard(g) => g,
            GadgetDesign::Omni(_) => panic!("expected a standard gadget"),
        }
    }

    #[test]
    fn reads_rows_and_italic_indexes() {
        let g = as_standard(apply(form(
            "name=Armor&reliability=2&taken_away=true&attr_attribute=Body&attr_aps=6&attr_attribute=Str&attr_aps=4\
             &attr_italic=1&ab_name=flight&ab_aps=5&av=3&ammo=&dr_name=Miscellaneous+Drawback&dr_level=Serious&dr_value="),
            &standard()).unwrap());
        assert_eq!((g.name.as_str(), g.reliability, g.taken_away, g.av, g.ammo), ("Armor", 2, true, 3, None));
        assert_eq!(g.attributes.iter().map(|a| (a.attribute, a.aps, a.italic)).collect::<Vec<_>>(),
            [(Attribute::Body, 6, false), (Attribute::Str, 4, true)]);
        assert_eq!((g.abilities[0].name.as_str(), g.abilities[0].kind, g.abilities[0].aps), ("Flight", AbilityKind::Power, 5));
        assert_eq!(g.drawbacks[0].level.as_deref(), Some("Serious"));
    }

    #[test]
    fn adds_and_removes_rows() {
        let base = "name=Gun&reliability=5&attr_attribute=Body&attr_aps=4";
        let g = as_standard(apply(form(&format!("{base}&action=add_attribute")), &standard()).unwrap());
        assert_eq!(g.attributes.iter().map(|a| a.attribute).collect::<Vec<_>>(), [Attribute::Body, Attribute::Dex]);
        let g = as_standard(apply(form(&format!("{base}&action=add_ability&new_ability=Energy+Blast")), &standard()).unwrap());
        assert_eq!(g.abilities[0].name, "Energy Blast");
        let g = as_standard(apply(form(&format!("{base}&action=add_drawback&new_drawback=guilt")), &standard()).unwrap());
        assert_eq!(g.drawbacks[0].name, "Guilt");
        let g = as_standard(apply(form(&format!("{base}&action=remove_attribute:0")), &standard()).unwrap());
        assert!(g.attributes.is_empty());
        let g = as_standard(apply(form(&format!("{base}&action=remove_attribute:9")), &standard()).unwrap());
        assert_eq!(g.attributes.len(), 1, "out-of-range rows are ignored");
    }

    #[test]
    fn rejects_bad_input() {
        let err = |body: &str| apply(form(body), &standard()).unwrap_err().error_status_code;
        assert_eq!(err("name=Gun&attr_attribute=Body&attr_aps=lots"), 400);
        assert_eq!(err("name=Gun&ab_name=Kryptonite+Breath&ab_aps=3"), 400);
        assert_eq!(err("name=Gun&action=add_ability&new_ability=nope"), 400);
    }

    #[test]
    fn modifiers_follow_their_rows() {
        let base = "name=Robot&reliability=5&attr_attribute=Body&attr_aps=15&ab_name=Bomb&ab_aps=20";
        // The Giant Robot's Bomb: a miscellaneous limitation worth -2 Factor Cost.
        let g = as_standard(apply(form(&format!(
            "{base}&action=add_modifier&new_modifier_owner=ab:0&new_modifier=Miscellaneous+Limitation")), &standard()).unwrap());
        assert_eq!(g.abilities[0].modifiers[0].name, "Miscellaneous Limitation");
        let g = as_standard(apply(form(&format!(
            "{base}&mod_owner=ab:0&mod_name=Miscellaneous+Limitation&mod_level=&mod_value=2")), &standard()).unwrap());
        assert_eq!(g.abilities[0].modifiers[0].value, Some(-2));
        assert!(g.attributes[0].modifiers.is_empty());
        // Removing the attribute row above keeps the Bomb's limitation with the Bomb.
        let g = as_standard(apply(form(&format!(
            "{base}&mod_owner=ab:0&mod_name=No+Range&mod_level=&mod_value=&action=remove_attribute:0")), &standard()).unwrap());
        assert_eq!((g.attributes.len(), g.abilities[0].modifiers[0].name.as_str()), (0, "No Range"));
        // Removing the modifier itself.
        let g = as_standard(apply(form(&format!(
            "{base}&mod_owner=ab:0&mod_name=No+Range&mod_level=&mod_value=&action=remove_modifier:0")), &standard()).unwrap());
        assert!(g.abilities[0].modifiers.is_empty());
    }

    #[test]
    fn keeps_omni_gadgets_omni() {
        let omni = GadgetDesign::Omni(OmniGadget { name: "Belt".into(), aps: 5, reliability: 5, ranges: vec![] });
        match apply(form("name=Belt&aps=10&reliability=0&ranges=C&ranges=A&ranges=A"), &omni).unwrap() {
            GadgetDesign::Omni(o) => assert_eq!((o.aps, o.reliability, o.ranges), (10, 0, vec![OmniRange::A, OmniRange::C])),
            GadgetDesign::Standard(_) => panic!("type changed"),
        }
    }
}
