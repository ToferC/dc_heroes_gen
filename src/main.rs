//! Runs the character generator on this computer and opens it in the browser.
//!
//! `PORT` picks the port (any free one otherwise), `DC_HEROES_DATA` the folder characters are
//! saved in, and `DC_HEROES_NO_BROWSER` stops the browser opening.

use std::net::TcpListener;

use actix_web::{middleware, web, App, HttpServer};

use dc_heroes_gen::{graphql, handlers, store, templates, AppData, APP_NAME};

// Static files compiled into the binary by build.rs.
include!(concat!(env!("OUT_DIR"), "/generated.rs"));

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    env_logger::init_from_env(env_logger::Env::default().default_filter_or("warn"));

    let dir = store::default_dir();
    store::init(&dir).map_err(|e| std::io::Error::other(e.error_message))?;

    // Loopback only: the app is for this computer.
    let port = std::env::var("PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(0);
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    let url = format!("http://{}/en", listener.local_addr()?);

    println!("{APP_NAME}\n  Open:       {url}\n  Characters: {}\n  Press Ctrl+C to stop.", dir.display());
    if std::env::var_os("DC_HEROES_NO_BROWSER").is_none() && webbrowser::open(&url).is_err() {
        println!("Could not open a browser; open the address above.");
    }

    let data = web::Data::new(AppData { tmpl: templates() });
    let schema = web::Data::new(graphql::schema());
    HttpServer::new(move || {
        App::new()
            .wrap(middleware::Logger::default())
            .app_data(data.clone())
            .app_data(schema.clone())
            .configure(handlers::configure_services)
            .service(actix_web_static_files::ResourceFiles::new("/static", generate()))
    })
    .listen(listener)?
    .run()
    .await
}
