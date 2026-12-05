use actix_web::{get, web, HttpRequest, HttpResponse, Responder};
use serde::{Deserialize, Serialize};
use tera::Context;

use super::characters::{render, HandlerResult};
use crate::errors::CustomError;
use crate::models::{Character, CharacterSheet};
use crate::{generate_basic_context, AppData};

#[get("/")]
pub async fn raw_index() -> impl Responder {
    HttpResponse::Found().append_header(("Location", "/en")).finish()
}

/// Heroes shown on the home page at a time; scrolling to the end loads the next page.
pub const HEROES_PER_PAGE: usize = 36;

#[derive(Serialize)]
struct HeroCard<'a> {
    character: &'a Character,
    hero_points: i32,
}

/// Adds a page of heroes, newest first, to the context, and the next page's number if there is one.
fn insert_heroes(ctx: &mut Context, page: usize) -> Result<(), CustomError> {
    let mut sheets = CharacterSheet::newest(page * HEROES_PER_PAGE, HEROES_PER_PAGE + 1)?;
    let more = sheets.len() > HEROES_PER_PAGE;
    sheets.truncate(HEROES_PER_PAGE);
    let cards: Vec<_> = sheets.iter()
        .map(|s| HeroCard { character: &s.character, hero_points: s.cost().spent })
        .collect();
    ctx.insert("heroes", &cards);
    ctx.insert("next_page", &more.then_some(page + 1));
    Ok(())
}

#[get("/{lang}")]
pub async fn index(data: web::Data<AppData>, path: web::Path<String>, req: HttpRequest) -> HandlerResult {
    let mut ctx = generate_basic_context(&path, req.uri().path());
    insert_heroes(&mut ctx, 0)?;
    render(&data, "index.html", &ctx)
}

#[derive(Deserialize)]
pub struct PageQuery {
    page: usize,
}

/// The next page of hero cards, fetched as the grid scrolls into view.
#[get("/{lang}/heroes")]
pub async fn heroes(data: web::Data<AppData>, path: web::Path<String>, query: web::Query<PageQuery>, req: HttpRequest) -> HandlerResult {
    let mut ctx = generate_basic_context(&path, req.uri().path());
    insert_heroes(&mut ctx, query.page)?;
    render(&data, "_hero_cards.html", &ctx)
}

#[get("/{lang}/about")]
pub async fn about(data: web::Data<AppData>, path: web::Path<String>, req: HttpRequest) -> HandlerResult {
    render(&data, "about.html", &generate_basic_context(&path, req.uri().path()))
}
