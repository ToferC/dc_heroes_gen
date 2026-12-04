use actix_web::{HttpServer, App, middleware, web};
use dotenv::dotenv;
use std::env;
use actix_identity::IdentityMiddleware;
use actix_web::cookie::Key;
use actix_web_static_files;
use sendgrid::SGClient;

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

    // Containers set HOST=0.0.0.0; local runs stay on loopback.
    let host = env::var("HOST").unwrap_or_else(|_| String::from("127.0.0.1"));
    let port = env::var("PORT").unwrap_or_else(|_| String::from("8080"));

    let cookie_secret = env::var("COOKIE_SECRET_KEY").expect("Unable to find secret key");

    let cookie_secret_key: Key = Key::from(&cookie_secret.as_bytes());
    
    database::init();

    // SendGrid email API
    let sendgrid_var = env::var("SENDGRID_API_KEY");
    let sendgrid_key: String;

    match sendgrid_var {
        Ok(key) => sendgrid_key = key,
        Err(err) => panic!("Must supply API key in env variables to use: {}", err),
    };

    println!("Serving {} on {}:{}", APP_NAME, &host, &port);

    HttpServer::new(move || {
        // mail client
        let sg = SGClient::new(sendgrid_key.clone());

        let data = web::Data::new(AppData {
            tmpl: templates(),
            mail_client: sg,
            google: handlers::GoogleConfig::from_env(),
        });

        let generated = generate();

        App::new()
            .app_data(web::Data::new(dc_heroes_gen::graphql::schema()))
            .wrap(middleware::Logger::default())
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