use actix_web::{get, web, HttpRequest};

use super::characters::{render, HandlerResult};
use crate::{generate_basic_context, AppData};

fn page(data: &AppData, lang: &str, req: &HttpRequest, template: &str) -> HandlerResult {
    render(data, template, &generate_basic_context(lang, req.uri().path()))
}

/// Any path no route matches.
pub async fn f404(data: web::Data<AppData>, req: HttpRequest) -> HandlerResult {
    let lang = req.uri().path().split('/').nth(1).unwrap_or("en").to_owned();
    page(&data, &lang, &req, "errors/404.html")
}

#[get("/{lang}/not_found")]
pub async fn not_found(data: web::Data<AppData>, path: web::Path<String>, req: HttpRequest) -> HandlerResult {
    page(&data, &path, &req, "errors/not_found.html")
}

#[get("/{lang}/internal_server_error")]
pub async fn internal_server_error(data: web::Data<AppData>, path: web::Path<String>, req: HttpRequest) -> HandlerResult {
    page(&data, &path, &req, "errors/internal_server_error.html")
}
