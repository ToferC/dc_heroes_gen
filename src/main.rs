use actix_web::{HttpServer, App, middleware, web};
use dotenv::dotenv;
use std::env;
use actix_identity::IdentityMiddleware;
use actix_web::cookie::Key;
use actix_web_static_files;

use dc_heroes_gen::APP_NAME;
use dc_heroes_gen::handlers;
use dc_heroes_gen::AppData;
use dc_heroes_gen::database;
use dc_heroes_gen::{session_middleware, templates};

// Setup for serving static files
include!(concat!(env!("OUT_DIR"), "/generated.rs"));

#[actix_web::main]
async fn main() -> std::io::Result<()> {

    dotenv().ok();
    std::env::set_var("RUST_LOG", "actix_web=info");
    env_logger::init();

    let environment = env::var("ENVIRONMENT");

    let environment = match environment {
        Ok(v) => v,
        Err(_) => String::from("test"),
    };

    // Platforms that assign PORT (Heroku, Render, Cloud Run) route to all interfaces;
    // local runs stay on loopback. HOST overrides either.
    let port = env::var("PORT").ok();
    let host = env::var("HOST").unwrap_or_else(|_| String::from(if port.is_some() { "0.0.0.0" } else { "127.0.0.1" }));
    let port = port.unwrap_or_else(|| String::from("8080"));

    let cookie_secret = env::var("COOKIE_SECRET_KEY").expect("Unable to find secret key");

    let cookie_secret_key: Key = Key::from(&cookie_secret.as_bytes());
    
    database::init();

    let mailer = dc_heroes_gen::models::Mailer::from_env();

    let google = handlers::GoogleConfig::from_env();

    println!("Serving {} on {}:{}", APP_NAME, &host, &port);

    HttpServer::new(move || {
        let data = web::Data::new(AppData {
            tmpl: templates(),
            mailer: mailer.clone(),
            google: google.clone(),
        });

        let generated = generate();

        App::new()
            .app_data(web::Data::new(dc_heroes_gen::graphql::schema()))
            .wrap(middleware::Logger::default())
            // Production runs behind HTTPS; send anyone arriving over HTTP there.
            .wrap(middleware::Condition::new(environment == "production", middleware::from_fn(dc_heroes_gen::redirect_to_https)))
            .configure(handlers::configure_services)
            .app_data(data.clone())
            .service(actix_web_static_files::ResourceFiles::new(
                "/static", generated,
            ))
            .wrap(IdentityMiddleware::default())
            .wrap(session_middleware(cookie_secret_key.clone(), environment == "production"))
    })
    .bind(format!("{}:{}", host, port))?
    .run()
    .await
}