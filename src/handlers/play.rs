//! Play mode: the creator tracks damage on BODY, MIND and SPIRIT and spends or gains Hero
//! Points during a session, in a column beside the character sheet (`?play`). Every change
//! returns the play panel and the sheet's Hero Points.

use actix_identity::Identity;
use actix_web::{get, post, web, HttpRequest, HttpResponse};
use serde::Deserialize;
use tera::Context;

use super::characters::{owned, render, HandlerResult};
use crate::auth::CurrentUser;
use crate::errors::CustomError;
use crate::models::{Character, CharacterSheet, MAX_DAMAGE, MAX_HERO_POINTS};
use crate::rules::condition::{toggle, Track};
use crate::{generate_basic_context, AppData};

fn owned_sheet(user: &CurrentUser, slug: &str) -> Result<CharacterSheet, CustomError> {
    let sheet = CharacterSheet::load(slug)?;
    owned(user, sheet.character.clone())?;
    Ok(sheet)
}

pub(super) fn insert_play(ctx: &mut Context, sheet: &CharacterSheet) {
    ctx.insert("character", &sheet.character);
    ctx.insert("conditions", &sheet.conditions());
    ctx.insert("hero_points", &sheet.hero_points());
}

/// The play column on the character sheet.
#[get("/{lang}/character/{slug}/play")]
pub async fn play_character(path: web::Path<(String, String)>, user: CurrentUser) -> HandlerResult {
    let (lang, slug) = path.into_inner();
    let sheet = owned_sheet(&user, &slug)?;
    Ok(HttpResponse::SeeOther()
        .insert_header(("Location", format!("/{lang}/character/{}?play", sheet.character.slug)))
        .finish())
}

/// One play change: a damage box clicked, damage or Hero Points adjusted or set, or recovery.
#[derive(Debug, Default, Deserialize)]
pub struct PlayForm {
    track: Option<Track>,
    /// Damage box clicked (1-based).
    toggle: Option<u32>,
    /// Damage change from the -5/-1/+1/+5 buttons.
    delta: Option<i32>,
    /// RAPs of damage taken, typed in.
    #[serde(default)]
    raps: String,
    hero_delta: Option<i32>,
    /// Hero Points typed in.
    #[serde(default)]
    hero_points: String,
    action: Option<String>,
}

fn whole_number(label: &str, text: &str) -> Result<Option<i32>, CustomError> {
    match text.trim() {
        "" => Ok(None),
        t => t.parse().map(Some).map_err(|_| CustomError::new(400, format!("{label} must be a whole number"))),
    }
}

/// Applies a play change to the character.
fn apply(sheet: &CharacterSheet, form: PlayForm) -> Result<(), CustomError> {
    let id = sheet.character.id;
    if form.action.as_deref() == Some("recover") {
        Character::recover(id)?;
    }
    if let Some(track) = form.track {
        let damage = sheet.character.damage.get(track);
        let new = if let Some(n) = form.toggle {
            Some(toggle(damage.max(0) as u32, n) as i32)
        } else if let Some(delta) = form.delta {
            Some(damage.saturating_add(delta))
        } else {
            whole_number("RAPs", &form.raps)?.map(|raps| damage.saturating_add(raps.max(0)))
        };
        if let Some(new) = new {
            Character::set_damage(id, track, new.clamp(0, MAX_DAMAGE))?;
        }
    }
    let hero_points = match (form.hero_delta, whole_number("Hero Points", &form.hero_points)?) {
        (Some(delta), _) => Some(sheet.hero_points().saturating_add(delta)),
        (None, set) => set,
    };
    if let Some(value) = hero_points {
        Character::set_hero_points(id, value.clamp(0, MAX_HERO_POINTS))?;
    }
    Ok(())
}

#[post("/{lang}/character/{slug}/play")]
pub async fn update_play(
    data: web::Data<AppData>,
    path: web::Path<(String, String)>,
    id: Option<Identity>,
    user: CurrentUser,
    req: HttpRequest,
    body: web::Bytes,
) -> HandlerResult {
    let (lang, slug) = path.into_inner();
    let (mut ctx, _, _, _) = generate_basic_context(id, &lang, req.uri().path());
    let form: PlayForm = serde_html_form::from_bytes(&body)?;
    apply(&owned_sheet(&user, &slug)?, form)?;
    insert_play(&mut ctx, &CharacterSheet::load(&slug)?);
    ctx.insert("oob", &true);
    render(&data, "characters/_play.html", &ctx)
}
