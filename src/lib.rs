pub mod errors;
pub mod graphql;
pub mod handlers;
pub mod images;
pub mod models;
pub mod rules;
pub mod store;

use fluent_templates::{static_loader, FluentLoader};
use include_dir::{include_dir, Dir};
use rand::distributions::Alphanumeric;
use rand::{thread_rng, Rng};
use tera::{Context, Tera};

pub const APP_NAME: &str = "DC Heroes Character Generator";

static_loader! {
    static LOCALES = {
        locales: "./i18n/",
        fallback_language: "en",
        customise: |bundle| bundle.set_use_isolating(false),
    };
}

/// Templates are compiled into the binary, so it runs from any folder.
static TEMPLATES: Dir = include_dir!("$CARGO_MANIFEST_DIR/templates");

/// Templates with the `snake_case` filter and `fluent` translation function.
pub fn templates() -> Tera {
    fn files<'a>(dir: &'a Dir<'a>, out: &mut Vec<(&'a str, &'a str)>) {
        for file in dir.files() {
            if let (Some(name), Some(text)) = (file.path().to_str(), file.contents_utf8()) {
                out.push((name, text));
            }
        }
        dir.dirs().for_each(|d| files(d, out));
    }
    let mut all = vec![];
    files(&TEMPLATES, &mut all);
    let mut tera = Tera::default();
    tera.add_raw_templates(all).expect("Templates are valid");
    tera.register_filter("snake_case", tera_text_filters::snake_case);
    tera.register_function("fluent", FluentLoader::new(&*LOCALES));
    tera
}

#[derive(Clone, Debug)]
pub struct AppData {
    pub tmpl: Tera,
}

/// A page's context: its language (English unless French) and path.
pub fn generate_basic_context(lang: &str, path: &str) -> Context {
    let mut ctx = Context::new();
    ctx.insert("lang", if lang == "fr" { "fr" } else { "en" });
    ctx.insert("path", path);
    ctx
}

/// Random letters and digits (at most 64), optionally in dash-separated groups of four.
pub fn generate_unique_code(characters: usize, dashes: bool) -> String {
    let mut code: String = thread_rng()
        .sample_iter(&Alphanumeric)
        .take(characters.min(64))
        .map(char::from)
        .collect();
    if dashes {
        for i in 0..code.len() + code.len() / 4 {
            if i > 2 && i % 4 == 0 {
                code.insert(i, '-');
            }
        }
    }
    code
}
