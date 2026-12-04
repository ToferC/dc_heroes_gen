pub mod models;
pub mod handlers;
pub mod database;
pub mod errors;
pub mod rules;
pub mod auth;
pub mod graphql;
pub mod schema;

use models::UserRole;
use tera::{Tera, Context};
use actix_identity::Identity;
use actix_session::Session;

use rand::{thread_rng, Rng};
use rand::distributions::Alphanumeric;


#[macro_use]
extern crate diesel;

use fluent_templates::{static_loader, FluentLoader};

static_loader! {
    static LOCALES = {
        locales: "./i18n/",
        fallback_language: "en",
        customise: |bundle| bundle.set_use_isolating(false),
    };
}

/// Templates with the `snake_case` filter and `fluent` translation function.
pub fn templates() -> Tera {
    let mut tera = Tera::new("templates/**/*").expect("Unable to load templates");
    tera.register_filter("snake_case", tera_text_filters::snake_case);
    tera.register_function("fluent", FluentLoader::new(&*LOCALES));
    tera
}

/// Signed session cookie; `secure` (HTTPS only) in production.
pub fn session_middleware(
    key: actix_web::cookie::Key,
    secure: bool,
) -> actix_session::SessionMiddleware<actix_session::storage::CookieSessionStore> {
    actix_session::SessionMiddleware::builder(actix_session::storage::CookieSessionStore::default(), key)
        .cookie_secure(secure)
        .cookie_http_only(true)
        .cookie_same_site(actix_web::cookie::SameSite::Lax)
        .build()
}

/// Sends plain-HTTP requests to the same address over HTTPS. Behind Heroku's router (or any
/// TLS-terminating proxy) the app itself only sees HTTP, so `X-Forwarded-Proto` says what the
/// browser used. 308 keeps the method, so a form posted over HTTP is posted again.
pub async fn redirect_to_https(
    req: actix_web::dev::ServiceRequest,
    next: actix_web::middleware::Next<impl actix_web::body::MessageBody + 'static>,
) -> Result<actix_web::dev::ServiceResponse<impl actix_web::body::MessageBody>, actix_web::Error> {
    if req.headers().get("x-forwarded-proto").is_some_and(|proto| proto == "http") {
        let host = req.connection_info().host().to_owned();
        let path = req.uri().path_and_query().map_or("/", |p| p.as_str()).to_owned();
        let response = actix_web::HttpResponse::PermanentRedirect()
            .insert_header((actix_web::http::header::LOCATION, format!("https://{host}{path}")))
            .finish();
        return Ok(req.into_response(response).map_into_right_body());
    }
    next.call(req).await.map(actix_web::dev::ServiceResponse::map_into_left_body)
}

#[cfg(test)]
mod https_tests {
    use actix_web::{middleware::from_fn, test, web, App, HttpResponse};

    #[actix_web::test]
    async fn redirects_only_plain_http_requests() {
        let app = test::init_service(
            App::new().wrap(from_fn(super::redirect_to_https)).route("/{tail:.*}", web::to(HttpResponse::Ok)),
        ).await;
        let get = |proto: Option<&str>| {
            let req = test::TestRequest::get().uri("/en/character/x?play").insert_header(("host", "heroes.example.com"));
            match proto { Some(p) => req.insert_header(("x-forwarded-proto", p)), None => req }.to_request()
        };
        let res = test::call_service(&app, get(Some("http"))).await;
        assert_eq!(res.status(), 308);
        assert_eq!(res.headers().get("location").unwrap(), "https://heroes.example.com/en/character/x?play");
        assert_eq!(test::call_service(&app, get(Some("https"))).await.status(), 200);
        assert_eq!(test::call_service(&app, get(None)).await.status(), 200, "local runs have no proxy header");
    }
}

extern crate diesel_migrations;

pub const APP_NAME: &str = "DC Heroes Character Generator";

#[derive(Clone, Debug)]
pub struct AppData {
    pub tmpl: Tera,
    /// Email sign-in, registration and password reset are only offered with a mailer.
    pub mailer: Option<models::Mailer>,
    /// Sign in with Google, when configured.
    pub google: Option<handlers::GoogleConfig>,
}

/// Generate context, session_user, role and node_names from id and lang
pub fn generate_basic_context(
    id: Option<Identity>,
    lang: &str,
    path: &str,
) -> (Context, String, UserRole, String) 
{    
    let mut ctx = Context::new();

    // Get session data and add to context
    let (session_user, role, _id) = extract_identity_data(id);
    ctx.insert("session_user", &session_user);
    ctx.insert("role", &role);

    let validated_lang = match lang {
        "fr" => "fr",
        "en" => "en",
        _ => "en",
    };

    ctx.insert("lang", &validated_lang);
    ctx.insert("path", &path);

    (ctx, session_user, role, lang.to_owned())
}

pub fn extract_session_data(session: &Session) -> (String, String) {

    let role_data = session.get::<String>("role").expect("Unable to get role from cookie");

    let role = match role_data {
        Some(r) => r,
        None => "".to_string(),
    };

    let user_data = session.get::<String>("user_name").expect("Unable to get user_name from cookie");

    let session_user = match user_data {
        Some(u) => u,
        None => "".to_string(),
    };

    println!("{}-{}", &session_user, &role);

    (session_user, role)
}

pub fn extract_identity_data(id: Option<Identity>) -> (String, UserRole, Option<Identity>) {

    if let Some(id) = id {
        
        let id_data = id.id();
    
        let session_user = match id_data {
            Ok(u) => u,
            Err(_e) => "".to_string(),
        };
    
        let user = models::User::find_slim_from_slug(&session_user);
    
        let role = match user {
            Ok(u) => u.role,
            _ => models::UserRole::Visitor,
        };
    
        println!("{}-{:?}", &session_user, &role);
    
        (session_user, role, Some(id))
    } else {
        ("".to_string(), UserRole::Visitor, None)
    }

}

/// Generate context, session_user and role from id and lang
pub fn generate_email_context(
    session_user: String,
    role: UserRole,
    lang: &str,
    path: &str,) -> (Context, String, UserRole, String) 
{    
let mut ctx = Context::new();

// Get session data and add to context
ctx.insert("session_user", &session_user);
ctx.insert("role", &role);

let validated_lang = match lang {
    "fr" => "fr",
    "en" => "en",
    _ => "en",
};

ctx.insert("lang", &validated_lang);
ctx.insert("path", &path);

(ctx, session_user, role, lang.to_owned())
}

pub fn generate_unique_code(mut characters: usize, dashes: bool) -> String {

    if characters > 64 {
        characters = 64;
    };

    let mut rand_string: String = thread_rng()
        .sample_iter(&Alphanumeric)
        .take(characters)
        .map(char::from)
        .collect();

    if dashes {
        for i in 0..rand_string.len() + rand_string.len() / 4 {
            if i > 2 && i % 4 == 0 {
                rand_string.insert(i, '-');
            }
        }
    };

    rand_string
}