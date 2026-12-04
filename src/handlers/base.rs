use actix_web::{web, get, Responder, HttpResponse, HttpRequest};
use actix_identity::Identity;

use serde::{Deserialize, Serialize};
use tera::Context;

use super::characters::{render, HandlerResult};
use crate::errors::CustomError;
use crate::models::{Character, CharacterSheet};
use crate::{generate_basic_context, AppData};

#[get("/")]
pub async fn raw_index() -> impl Responder {
    return HttpResponse::Found().append_header(("Location", "/en")).finish()
}

/// Heroes shown on the home page at a time; scrolling to the end loads the next page.
pub const HEROES_PER_PAGE: i64 = 36;

#[derive(Serialize)]
struct HeroCard<'a> {
    character: &'a Character,
    hero_points: i32,
    creator: String,
}

/// Adds a page of public heroes to the context, and the next page's number if there is one.
fn insert_heroes(ctx: &mut Context, page: i64) -> Result<(), CustomError> {
    let rows = Character::public_page(page * HEROES_PER_PAGE, HEROES_PER_PAGE + 1)?;
    let more = rows.len() as i64 > HEROES_PER_PAGE;
    let (characters, creators): (Vec<_>, Vec<_>) = rows.into_iter().take(HEROES_PER_PAGE as usize).unzip();
    let sheets = CharacterSheet::load_all(characters)?;
    let cards: Vec<_> = sheets.iter()
        .zip(creators)
        .map(|(s, creator)| HeroCard { character: &s.character, hero_points: s.cost().spent, creator })
        .collect();
    ctx.insert("heroes", &cards);
    ctx.insert("next_page", &more.then_some(page + 1));
    Ok(())
}

#[get("/{lang}")]
pub async fn index(data: web::Data<AppData>, path: web::Path<String>, id: Option<Identity>, req: HttpRequest) -> HandlerResult {
    let (mut ctx, ..) = generate_basic_context(id, &path, req.uri().path());
    insert_heroes(&mut ctx, 0)?;
    render(&data, "index.html", &ctx)
}

#[derive(Deserialize)]
pub struct PageQuery {
    page: i64,
}

/// The next page of hero cards, fetched as the grid scrolls into view.
#[get("/{lang}/heroes")]
pub async fn heroes(data: web::Data<AppData>, path: web::Path<String>, query: web::Query<PageQuery>) -> HandlerResult {
    let mut ctx = Context::new();
    ctx.insert("lang", &path.into_inner());
    insert_heroes(&mut ctx, query.page.max(0))?;
    render(&data, "_hero_cards.html", &ctx)
}

#[get("/{lang}/about")]
pub async fn about(
    data: web::Data<AppData>,
    path: web::Path<String>,

    id: Option<Identity>,
    req: HttpRequest,
) -> impl Responder {

    let lang = path.into_inner();

    let (ctx, _, _, _) = generate_basic_context(id, &lang, req.uri().path());

    let rendered = data.tmpl.render("about.html", &ctx).unwrap();
    HttpResponse::Ok().body(rendered)

}

/// Liveness and readiness: 200 when the database answers, 503 otherwise.
#[get("/health")]
pub async fn health() -> impl Responder {
    use diesel::RunQueryDsl;
    let database_ok = crate::database::connection()
        .map(|mut conn| diesel::sql_query("SELECT 1").execute(&mut conn).is_ok())
        .unwrap_or(false);
    match database_ok {
        true => HttpResponse::Ok().body("ok"),
        false => HttpResponse::ServiceUnavailable().body("database unavailable"),
    }
}
