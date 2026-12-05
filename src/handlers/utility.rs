use actix_web::{get, web, HttpResponse, Responder};

/// Switches the page at `/{lang}/{rest}` to the other language.
#[get("/toggle_language/{lang}{rest:.*}")]
pub async fn toggle_language(path: web::Path<(String, String)>) -> impl Responder {
    let (lang, rest) = path.into_inner();
    let other = if lang == "fr" { "en" } else { "fr" };
    HttpResponse::Found().append_header(("Location", format!("/{other}{rest}"))).finish()
}
