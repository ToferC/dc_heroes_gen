use actix_web::{web, get, Responder, HttpResponse, HttpRequest};
use actix_identity::Identity;

use crate::{generate_basic_context, AppData};

#[get("/")]
pub async fn raw_index() -> impl Responder {
    return HttpResponse::Found().append_header(("Location", "/en")).finish()
}

#[get("/{lang}")]
pub async fn index(
    data: web::Data<AppData>,
    path: web::Path<String>,

    id: Option<Identity>,
    req: HttpRequest,
) -> impl Responder {

    let lang = path.into_inner();

    let (ctx, _, _, _) = generate_basic_context(id, &lang, req.uri().path());

    let rendered = data.tmpl.render("index.html", &ctx).unwrap();
    HttpResponse::Ok().body(rendered)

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
