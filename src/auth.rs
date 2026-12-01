//! Request extractor for the signed-in user.

use std::future::{ready, Ready};

use actix_identity::Identity;
use actix_web::dev::Payload;
use actix_web::error::InternalError;
use actix_web::http::header::LOCATION;
use actix_web::{Error, FromRequest, HttpRequest, HttpResponse};

use crate::models::{User, UserRole};

/// The signed-in user. Requests without one are sent to the log in page
/// (via `HX-Redirect` for htmx requests).
pub struct CurrentUser(pub User);

impl CurrentUser {
    pub fn is_admin(&self) -> bool {
        self.0.role == UserRole::Admin
    }
}

impl FromRequest for CurrentUser {
    type Error = Error;
    type Future = Ready<Result<Self, Error>>;

    fn from_request(req: &HttpRequest, payload: &mut Payload) -> Self::Future {
        let user = Identity::from_request(req, payload)
            .into_inner()
            .ok()
            .and_then(|id| id.id().ok())
            .and_then(|slug| User::get_from_slug(&slug).ok());
        ready(user.map(CurrentUser).ok_or_else(|| login_redirect(req)))
    }
}

fn login_redirect(req: &HttpRequest) -> Error {
    let lang = match req.path().split('/').nth(1) {
        Some("fr") => "fr",
        _ => "en",
    };
    let location = format!("/{lang}/log_in");
    let response = if req.headers().contains_key("HX-Request") {
        HttpResponse::Ok().insert_header(("HX-Redirect", location)).finish()
    } else {
        HttpResponse::Found().insert_header((LOCATION, location)).finish()
    };
    InternalError::from_response("log in required", response).into()
}
