//! The real app against a temporary character folder.

use std::path::Path;
use std::sync::OnceLock;

use actix_web::body::MessageBody;
use actix_web::dev::{Service, ServiceResponse};
use actix_web::http::header::LOCATION;
use actix_web::http::StatusCode;
use actix_web::{test, web, App};

use dc_heroes_gen::handlers::{configure_services, HEROES_PER_PAGE};
use dc_heroes_gen::models::*;
use dc_heroes_gen::rules::catalog::Attribute;
use dc_heroes_gen::rules::cost::Pick;
use dc_heroes_gen::rules::gadget::{Gadget, GadgetAttribute, GadgetDesign};
use dc_heroes_gen::{generate_unique_code, store, templates, AppData};

/// The store's folder, shared by every test in this file (each uses its own names).
fn data_dir() -> &'static Path {
    static DIR: OnceLock<tempfile::TempDir> = OnceLock::new();
    let dir = DIR.get_or_init(|| tempfile::tempdir().unwrap()).path();
    store::init(dir).unwrap();
    dir
}

/// A name no other test uses.
fn unique(name: &str) -> String {
    format!("{name} {}", generate_unique_code(8, false).to_lowercase())
}

async fn send<S, B>(app: &S, req: test::TestRequest) -> ServiceResponse<B>
where
    S: Service<actix_http::Request, Response = ServiceResponse<B>, Error = actix_web::Error>,
    B: MessageBody,
{
    test::call_service(app, req.to_request()).await
}

async fn body<B: MessageBody>(res: ServiceResponse<B>) -> String {
    String::from_utf8(test::read_body(res).await.to_vec()).unwrap()
}

fn location<B>(res: &ServiceResponse<B>) -> &str {
    res.headers().get(LOCATION).map_or("", |v| v.to_str().unwrap())
}

/// The slug in a builder address: `/en/character/{slug}/edit`.
fn slug_in(path: &str) -> String {
    path.trim_start_matches("/en/character/").trim_end_matches("/edit").to_owned()
}

fn form(uri: String, form: &str) -> test::TestRequest {
    test::TestRequest::post()
        .uri(&uri)
        .insert_header(("content-type", "application/x-www-form-urlencoded"))
        .set_payload(form.to_owned())
}

/// The builder's details form.
fn details(name: &str, strength: &str) -> Vec<(&'static str, String)> {
    let mut form: Vec<_> = ["dexterity", "body", "intelligence", "will", "mind", "influence", "aura", "spirit"]
        .iter().map(|f| (*f, "2".to_owned())).collect();
    form.extend([
        ("name", name.to_owned()), ("alter_ego", String::new()), ("motivation", String::new()), ("occupation", String::new()),
        ("background", String::new()), ("description", String::new()), ("personality", String::new()),
        ("budget", "500".to_owned()), ("wealth", "0".to_owned()), ("strength", strength.to_owned()),
    ]);
    form
}

macro_rules! app {
    () => {{
        data_dir();
        test::init_service(
            App::new()
                .app_data(web::Data::new(AppData { tmpl: templates() }))
                .app_data(web::Data::new(dc_heroes_gen::graphql::schema()))
                .configure(configure_services),
        )
        .await
    }};
}

#[actix_web::test]
async fn characters_are_saved_as_files() {
    let dir = data_dir();
    let mut data = CharacterData::new(&unique("Pulsar"));
    data.attributes.body = 5;
    let pulsar = Character::create(&data).unwrap();
    let twin = Character::create(&data).unwrap();
    assert_ne!(pulsar.slug, twin.slug, "slugs are unique");

    let blast = TraitData {
        aps: 8,
        modifiers: vec![Pick { name: "No Range".into(), ..Default::default() }],
        ..TraitData::new(TraitKind::Power, "Energy Blast")
    };
    let blast_row = Trait::create(pulsar.id, &blast).unwrap();
    Trait::create(pulsar.id, &TraitData::new(TraitKind::Drawback, "Secret Identity")).unwrap();
    Trait::create(pulsar.id, &TraitData { aps: 4, subskills: vec!["Law".into()], ..TraitData::new(TraitKind::Skill, "Detective") }).unwrap();
    let vest = GadgetDesign::Standard(Gadget {
        name: "Vest".into(), reliability: 5, taken_away: true,
        attributes: vec![GadgetAttribute { attribute: Attribute::Body, aps: 4, italic: true, modifiers: vec![] }],
        ..Default::default()
    });
    CharacterGadget::create(pulsar.id, vest.clone()).unwrap();

    // The file holds everything, and reads back as the same sheet.
    let file = dir.join(format!("{}.json", pulsar.slug));
    let saved: CharacterSheet = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    let sheet = CharacterSheet::load(&pulsar.slug).unwrap();
    assert_eq!(serde_json::to_value(&saved).unwrap(), serde_json::to_value(&sheet).unwrap());
    assert_eq!(sheet.traits.iter().map(|t| &*t.data.name).collect::<Vec<_>>(), ["Energy Blast", "Detective", "Secret Identity"], "kind order");
    assert_eq!(sheet.traits[0].data, blast);
    assert_eq!(sheet.gadgets[0].design, vest);
    // Energy Blast 8 APs at FC 3 − 1 = 2: 15 + 20; Detective (Law) 4 APs at FC 3: 9 + 10;
    // Secret Identity −10; Vest BODY 4 at FC 8: 24 ÷ 4 = 6.
    let items: Vec<_> = sheet.cost().items.iter().skip(9).map(|i| i.hero_points).collect();
    assert_eq!(items, [35, 19, -10, 6, 0]);

    Trait::update(blast_row.id, &TraitData { linked: true, ..blast }).unwrap();
    data.background = "Street thug turned hero.".into();
    Character::update(pulsar.id, &data).unwrap();
    let sheet = CharacterSheet::load(&pulsar.slug).unwrap();
    assert!(sheet.traits[0].data.linked);
    assert_eq!(sheet.cost().budget, 515);
    assert!(sheet.character.updated_at >= sheet.character.created_at);

    Character::delete(pulsar.id).unwrap();
    assert!(!file.exists(), "deleting removes the file");
    assert!(Character::get_by_id(pulsar.id).is_err());
    assert!(!std::fs::read_dir(dir).unwrap().any(|e| e.unwrap().path().extension().is_some_and(|x| x == "tmp")), "no temporary files left");
}

#[actix_web::test]
async fn build_view_search_duplicate_and_delete() {
    let app = app!();
    let name = unique("Zephyr");

    // Create from the characters page, with a figure.
    let res = send(&app, test::TestRequest::post().uri("/en/characters")
        .set_form([("name", name.as_str()), ("figure", "slight_female")])).await;
    assert_eq!(res.status(), StatusCode::SEE_OTHER);
    let slug = slug_in(location(&res));
    let character = Character::get_by_slug(&slug).unwrap();
    assert_eq!(character.data.figure, Figure::SlightFemale);
    let flight = Trait::create(character.id, &TraitData { aps: 5, ..TraitData::new(TraitKind::Power, "Flight") }).unwrap();

    for page in ["", "/edit", "/print"] {
        assert_eq!(send(&app, test::TestRequest::get().uri(&format!("/en/character/{slug}{page}"))).await.status(), StatusCode::OK, "{page}");
    }
    assert_eq!(location(&send(&app, test::TestRequest::get().uri("/en/character/nobody")).await), "/en/not_found");

    // Search by name or trait.
    let code = name.split(' ').last().unwrap();
    let found = body(send(&app, test::TestRequest::get().uri(&format!("/en/characters?q={code}"))).await).await;
    assert!(found.contains(&name));
    assert!(!body(send(&app, test::TestRequest::get().uri("/en/characters?q=%25")).await).await.contains(&name));

    // Edits are validated.
    let update = |form| test::TestRequest::post().uri(&format!("/en/character/{slug}")).set_form(form);
    assert_eq!(send(&app, update(details(&name, "6"))).await.status(), StatusCode::OK);
    assert_eq!(Character::get_by_id(character.id).unwrap().data.attributes.strength, 6);
    assert_eq!(send(&app, update(details(&name, "1000"))).await.status(), StatusCode::BAD_REQUEST);
    assert_eq!(send(&app, update(details("  ", "6"))).await.status(), StatusCode::BAD_REQUEST);
    let with = |hero_points: &str| {
        let mut form = details(&name, "6");
        form.push(("hero_points", hero_points.to_owned()));
        form
    };
    assert_eq!(send(&app, update(with(""))).await.status(), StatusCode::OK);
    assert_eq!(Character::get_by_id(character.id).unwrap().data.hero_points, None, "blank is unset");
    assert_eq!(send(&app, update(with("60"))).await.status(), StatusCode::OK);
    assert_eq!(Character::get_by_id(character.id).unwrap().data.hero_points, Some(60));
    assert_eq!(send(&app, update(with("lots"))).await.status(), StatusCode::BAD_REQUEST);
    let res = send(&app, test::TestRequest::post().uri(&format!("/en/trait/{}", flight.id)).set_form([("aps", "1000")])).await;
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);

    // Duplicate copies traits under a new name.
    let res = send(&app, test::TestRequest::post().uri(&format!("/en/character/{slug}/duplicate"))).await;
    let copy = CharacterSheet::load(&slug_in(location(&res))).unwrap();
    assert_eq!(copy.character.data.name, format!("{name} (copy)"));
    assert_eq!(copy.traits.iter().map(|t| (&*t.data.name, t.data.aps)).collect::<Vec<_>>(), [("Flight", 5)]);
    assert_ne!(copy.traits[0].id, flight.id, "the copy has its own traits");

    // Delete.
    let res = send(&app, test::TestRequest::post().uri(&format!("/en/character/{slug}/delete"))).await;
    assert_eq!(location(&res), "/en/characters");
    assert!(Character::get_by_slug(&slug).is_err());
    assert!(CharacterSheet::load(&copy.character.slug).is_ok(), "the copy stays");
}

#[actix_web::test]
async fn export_and_import_add_a_new_character() {
    let app = app!();
    let name = unique("Courier");
    let hero = Character::create(&CharacterData::new(&name)).unwrap();
    Trait::create(hero.id, &TraitData { aps: 6, ..TraitData::new(TraitKind::Power, "Flight") }).unwrap();

    let res = send(&app, test::TestRequest::get().uri(&format!("/en/character/{}/export", hero.slug))).await;
    assert_eq!(res.status(), StatusCode::OK);
    assert!(res.headers().get("content-disposition").unwrap().to_str().unwrap().contains(&format!("{}.json", hero.slug)));
    let file = test::read_body(res).await;

    // Importing the same file twice gives two new characters; the original is untouched.
    let import = || test::TestRequest::post().uri("/en/characters/import")
        .insert_header(("content-type", "application/json")).set_payload(file.clone());
    let first = slug_in(&body(send(&app, import()).await).await);
    let second = slug_in(&body(send(&app, import()).await).await);
    assert!(first != second && first != hero.slug && second != hero.slug);
    let imported = CharacterSheet::load(&first).unwrap();
    assert_eq!(imported.character.data.name, name);
    assert_ne!(imported.character.id, hero.id);
    assert_eq!(imported.traits.iter().map(|t| (&*t.data.name, t.data.aps)).collect::<Vec<_>>(), [("Flight", 6)]);

    // Broken or invalid files are refused with a reason.
    let refused = |payload: &str| test::TestRequest::post().uri("/en/characters/import").set_payload(payload.to_owned());
    let res = send(&app, refused("not json")).await;
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    assert!(body(res).await.starts_with("Invalid character file"));
    let mut bad: serde_json::Value = serde_json::from_slice(&file).unwrap();
    bad["character"]["name"] = "  ".into();
    assert_eq!(send(&app, refused(&bad.to_string())).await.status(), StatusCode::BAD_REQUEST);
}

/// A tiny image of each format the app accepts.
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n-not-really-but-the-header-is";
const JPEG: &[u8] = b"\xFF\xD8\xFF\xE0-jpeg";

#[actix_web::test]
async fn images_are_uploaded_shown_copied_exported_and_removed() {
    let app = app!();
    let images = data_dir().join("images");
    let hero = Character::create(&CharacterData::new(&unique("Portrait"))).unwrap();
    let upload = |bytes: &'static [u8]| test::TestRequest::post().uri(&format!("/en/character/{}/image", hero.slug)).set_payload(bytes);
    let image = || Character::get_by_id(hero.id).unwrap().image;

    // Only images are accepted.
    let res = send(&app, upload(b"<svg onload=alert(1)>")).await;
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    assert_eq!(image(), None);

    // Uploaded, it is saved in the images folder, served, and shown on every page.
    assert_eq!(send(&app, upload(PNG)).await.status(), StatusCode::NO_CONTENT);
    let first = image().unwrap();
    assert!(images.join(&first).exists());
    let res = send(&app, test::TestRequest::get().uri(&format!("/images/{first}"))).await;
    assert_eq!(res.headers().get("content-type").unwrap(), "image/png");
    assert_eq!(test::read_body(res).await, PNG);
    for page in ["", "/edit", "/print"] {
        assert!(body(send(&app, test::TestRequest::get().uri(&format!("/en/character/{}{page}", hero.slug))).await).await.contains(&format!("/images/{first}")), "{page}");
    }
    assert!(body(send(&app, test::TestRequest::get().uri("/en/heroes?page=0")).await).await.contains(&format!("/images/{first}")));

    // Saving the details keeps it; replacing it removes the old file.
    send(&app, test::TestRequest::post().uri(&format!("/en/character/{}", hero.slug)).set_form(details(&hero.data.name, "2"))).await;
    assert_eq!(image().as_deref(), Some(first.as_str()));
    send(&app, upload(JPEG)).await;
    let second = image().unwrap();
    assert!(second.ends_with(".jpg") && !images.join(&first).exists());

    // Duplicates and imports get their own copy; the export carries it.
    let res = send(&app, test::TestRequest::post().uri(&format!("/en/character/{}/duplicate", hero.slug))).await;
    let copy = Character::get_by_slug(&slug_in(location(&res))).unwrap();
    assert!(copy.image.as_ref().is_some_and(|i| *i != second && images.join(i).exists()));
    let file = test::read_body(send(&app, test::TestRequest::get().uri(&format!("/en/character/{}/export", hero.slug))).await).await;
    let imported = slug_in(&body(send(&app, test::TestRequest::post().uri("/en/characters/import").set_payload(file)).await).await);
    let imported = Character::get_by_slug(&imported).unwrap().image.unwrap();
    assert_eq!(std::fs::read(images.join(imported)).unwrap(), JPEG);

    // Removing it, or deleting the character, removes the file.
    send(&app, test::TestRequest::post().uri(&format!("/en/character/{}/image/delete", hero.slug))).await;
    assert!(image().is_none() && !images.join(&second).exists());
    let copy_image = copy.image.unwrap();
    Character::delete(copy.id).unwrap();
    assert!(!images.join(copy_image).exists());

    // Nothing outside the images folder is served.
    for name in ["..%2Fcharacters.json", "x.png", "0123456789abcdef0123456789abcdef.svg"] {
        assert_eq!(location(&send(&app, test::TestRequest::get().uri(&format!("/images/{name}"))).await), "/en/not_found", "{name}");
    }
}

#[actix_web::test]
async fn gadgets_are_designed_and_costed() {
    let app = app!();
    let hero = Character::create(&CharacterData::new(&unique("Tinker"))).unwrap();

    let res = send(&app, form(format!("/en/character/{}/gadgets", hero.slug), "name=Machinegun")).await;
    assert_eq!(res.status(), StatusCode::OK);
    let html = body(res).await;
    assert!(html.contains("Machinegun [Body: 2, R#: 5]") && html.contains(r#"id="budget""#), "{html}");
    let gadget = CharacterSheet::load(&hero.slug).unwrap().gadgets.remove(0);

    // The book's Machinegun: 24 Hero Points.
    let design = "name=Machinegun&reliability=2&taken_away=true&attr_attribute=Body&attr_aps=6&av=5&ev=5&range=5&ammo=10";
    let html = body(send(&app, form(format!("/en/gadget/{}", gadget.id), design)).await).await;
    assert!(html.contains("Machinegun [Body: 6, AV: 5, EV: 5, Range: 5, Ammo: 10, R#: 2]"), "{html}");
    assert!(html.contains("24 HP"), "{html}");

    let html = body(send(&app, form(format!("/en/gadget/{}", gadget.id), &format!("{design}&action=add_ability&new_ability=flight"))).await).await;
    assert!(html.contains("Flight: 1"), "{html}");
    let refused = |f: String| send(&app, form(format!("/en/gadget/{}", gadget.id), &f));
    assert_eq!(refused(format!("{design}&action=add_ability&new_ability=Kryptonite")).await.status(), StatusCode::BAD_REQUEST);
    assert_eq!(refused(design.replace("attr_aps=6", "attr_aps=1000")).await.status(), StatusCode::BAD_REQUEST);
    assert_eq!(refused(design.replace("reliability=2", "reliability=4")).await.status(), StatusCode::BAD_REQUEST);

    let res = send(&app, test::TestRequest::delete().uri(&format!("/en/gadget/{}", gadget.id))).await;
    assert_eq!(res.status(), StatusCode::OK);
    assert!(CharacterSheet::load(&hero.slug).unwrap().gadgets.is_empty());
}

#[actix_web::test]
async fn power_bonuses_and_limitations_change_cost() {
    let app = app!();
    let hero = Character::create(&CharacterData::new(&unique("Blaster"))).unwrap();
    let blast = Trait::create(hero.id, &TraitData { aps: 5, ..TraitData::new(TraitKind::Power, "Energy Blast") }).unwrap();
    let post = |f: &str| form(format!("/en/trait/{}", blast.id), f);
    let cost = || {
        let sheet = CharacterSheet::load(&hero.slug).unwrap();
        sheet.cost().items.iter().find(|i| i.label == "Energy Blast").unwrap().hero_points
    };
    let modifiers = || Trait::get_by_id(blast.id).unwrap().data.modifiers;
    assert_eq!(cost(), 27); // 5 APs at FC 3: 12 + 15

    // No Range: FC 2 → 8 + 15.
    assert_eq!(send(&app, post("aps=5&action=add_modifier&new_modifier=No+Range")).await.status(), StatusCode::OK);
    assert_eq!(cost(), 23);
    // A miscellaneous limitation of 1 is stored as -1: FC 3 - 1 - 1 = 1 → 5 + 15.
    let rows = "aps=5&mod_name=No+Range&mod_level=&mod_value=&mod_name=Miscellaneous+Limitation&mod_level=&mod_value=1";
    send(&app, post(rows)).await;
    assert_eq!(modifiers().iter().map(|m| (m.name.as_str(), m.value)).collect::<Vec<_>>(), [("No Range", None), ("Miscellaneous Limitation", Some(-1))]);
    assert_eq!(cost(), 20);
    send(&app, post(&format!("{rows}&action=remove_modifier:0"))).await;
    assert_eq!(modifiers().len(), 1);

    // A miscellaneous limitation may also lower the Base Cost, with a note: 15 - 10 + FC 2 (8).
    send(&app, post("aps=5&mod_name=Miscellaneous+Limitation&mod_level=&mod_value=1&mod_base=10&mod_note=Only+at+night")).await;
    assert_eq!(modifiers()[0], Pick { name: "Miscellaneous Limitation".into(), value: Some(-1), base_cost: Some(-10), note: "Only at night".into(), ..Default::default() });
    assert_eq!(cost(), 5 + 8);
    let sheet = body(send(&app, test::TestRequest::get().uri(&format!("/en/character/{}", hero.slug))).await).await;
    assert!(sheet.contains("Miscellaneous Limitation (1, BC 10: Only at night)"), "the stat block explains it");
    assert_eq!(send(&app, post("aps=5&action=add_modifier&new_modifier=Kryptonite")).await.status(), StatusCode::BAD_REQUEST);
    assert_eq!(send(&app, post("aps=5&mod_name=Miscellaneous+Bonus&mod_level=&mod_value=50")).await.status(), StatusCode::BAD_REQUEST);
    assert_eq!(modifiers().len(), 1);
}

#[actix_web::test]
async fn graphql_api_builds_plays_and_validates() {
    let app = app!();
    let gql = |query: String, variables: serde_json::Value| {
        test::TestRequest::post().uri("/graphql").set_json(serde_json::json!({ "query": query, "variables": variables }))
    };
    let json = |res: ServiceResponse<_>| async { serde_json::from_slice::<serde_json::Value>(&test::read_body(res).await).unwrap() };
    let fields = "slug heroPoints traits { id name apsUsed heroPoints modifiers { name value } } \
                  statBlock { initiative powers text } conditions { track current status } cost { spent }";

    let created = json(send(&app, gql(format!("mutation($n: String!) {{ createCharacter(name: $n) {{ {fields} }} }}"), serde_json::json!({ "n": unique("Api Hero") }))).await).await;
    let slug = created["data"]["createCharacter"]["slug"].as_str().unwrap().to_owned();
    let vars = serde_json::json!({ "s": slug });
    let r = json(send(&app, gql(format!(r#"mutation($s: String!) {{ updateCharacter(slug: $s, input: {{attributes: {{dex: 7, int: 5, infl: 5, body: 5}}}}) {{ slug }}
        addTrait(slug: $s, kind: POWER, name: "energy blast") {{ {fields} }} }}"#), vars.clone())).await).await;
    assert!(r["errors"].is_null(), "{r}");
    let blast = &r["data"]["addTrait"]["traits"][0];
    assert_eq!((blast["name"].as_str(), blast["heroPoints"].as_i64()), (Some("Energy Blast"), Some(17))); // 1 AP at FC 3 (2) + 15
    let r = json(send(&app, gql(format!(r#"mutation($id: UUID!) {{ updateTrait(id: $id, input: {{aps: 5, modifiers: [{{name: "No Range"}}, {{name: "Miscellaneous Limitation", size: 1}}]}}) {{ {fields} }} }}"#),
        serde_json::json!({ "id": blast["id"] }))).await).await;
    let t = &r["data"]["updateTrait"]["traits"][0];
    assert_eq!(t["heroPoints"].as_i64(), Some(20), "{r}");
    assert_eq!(t["modifiers"][1]["value"].as_i64(), Some(-1));
    assert_eq!(r["data"]["updateTrait"]["statBlock"]["initiative"].as_i64(), Some(17));
    assert_eq!(r["data"]["updateTrait"]["statBlock"]["powers"][0].as_str(),
        Some("Energy Blast: 5 (Limitations: No Range, Miscellaneous Limitation (1))"));

    // Play: damage and Hero Points.
    let r = json(send(&app, gql(format!(r#"mutation($s: String!) {{ takeDamage(slug: $s, track: BODY, delta: 7) {{ slug }} setHeroPoints(slug: $s, heroPoints: 30) {{ slug }}
        adjustHeroPoints(slug: $s, delta: -5) {{ {fields} }} }}"#), vars.clone())).await).await;
    let c = &r["data"]["adjustHeroPoints"];
    assert_eq!(c["heroPoints"].as_i64(), Some(25), "{r}");
    assert_eq!((c["conditions"][0]["current"].as_i64(), c["conditions"][0]["status"].as_str()), (Some(-2), Some("Down")));
    let r = json(send(&app, gql("mutation($s: String!) { recover(slug: $s) { conditions { current } } }".into(), vars.clone())).await).await;
    assert_eq!(r["data"]["recover"]["conditions"][0]["current"].as_i64(), Some(5));

    // Reads, duplicates and validation.
    let r = json(send(&app, gql("query($s: String!) { character(slug: $s) { statBlock { text } } }".into(), vars.clone())).await).await;
    assert!(r["data"]["character"]["statBlock"]["text"].as_str().unwrap().contains("Initiative: 17"), "{r}");
    let r = json(send(&app, gql("mutation($s: String!) { duplicateCharacter(slug: $s) { slug traits { name } } }".into(), vars.clone())).await).await;
    assert_eq!(r["data"]["duplicateCharacter"]["traits"][0]["name"], "Energy Blast");
    let code_of = |r: &serde_json::Value| r["errors"][0]["extensions"]["code"].as_str().map(str::to_owned);
    let r = json(send(&app, gql("{ character(slug: \"nobody\") { name } }".into(), serde_json::Value::Null)).await).await;
    assert_eq!(code_of(&r).as_deref(), Some("NOT_FOUND"));
    let r = json(send(&app, gql("mutation($s: String!) { updateCharacter(slug: $s, input: {wealth: 1000}) { slug } }".into(), vars.clone())).await).await;
    assert_eq!(code_of(&r).as_deref(), Some("BAD_REQUEST"));
    let r = json(send(&app, gql(r#"mutation($s: String!) { addTrait(slug: $s, kind: POWER, name: "Kryptonite") { slug } }"#.into(), vars.clone())).await).await;
    assert_eq!(code_of(&r).as_deref(), Some("BAD_REQUEST"));
    let r = json(send(&app, gql("mutation($s: String!) { deleteCharacter(slug: $s) }".into(), vars.clone())).await).await;
    assert_eq!(r["data"]["deleteCharacter"], true);

    // Only JSON POSTs execute; GET serves GraphiQL.
    let res = send(&app, test::TestRequest::post().uri("/graphql")
        .insert_header(("content-type", "text/plain"))
        .set_payload(r#"{"query":"{ characters { name } }"}"#)).await;
    assert_eq!(res.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);
    assert!(body(send(&app, test::TestRequest::get().uri("/graphql")).await).await.contains("graphiql"));
}

#[actix_web::test]
async fn play_tracks_damage_and_hero_points() {
    let app = app!();
    let mut data = CharacterData { hero_points: Some(40), ..CharacterData::new(&unique("Player")) };
    data.attributes.body = 5;
    let hero = Character::create(&data).unwrap();
    let play = |f: &str| form(format!("/en/character/{}/play", hero.slug), f);
    let state = || {
        let c = Character::get_by_id(hero.id).unwrap();
        (c.damage.body_damage, c.damage.mind_damage, c.data.hero_points)
    };
    let sheet = |query: &str| test::TestRequest::get().uri(&format!("/en/character/{}{query}", hero.slug));

    assert_eq!(location(&send(&app, sheet("/play")).await), format!("/en/character/{}?play", hero.slug));
    Trait::create(hero.id, &TraitData { aps: 6, notes: "only in darkness".into(), ..TraitData::new(TraitKind::Power, "Flight") }).unwrap();
    for view in ["", "?play"] {
        assert!(body(send(&app, sheet(view)).await).await.contains("Flight: 6 (only in darkness)"), "{view} shows power notes");
    }
    assert!(body(send(&app, sheet("?play")).await).await.contains(r#"id="play""#), "the sheet shows the play column");
    assert!(!body(send(&app, sheet("")).await).await.contains(r#"id="play""#));
    send(&app, play("track=Body&toggle=3")).await;
    assert_eq!(state().0, 3);
    send(&app, play("track=Body&toggle=3")).await;
    assert_eq!(state().0, 2, "clicking the last marked box clears it");
    send(&app, play("track=Body&delta=5")).await;
    send(&app, play("track=Mind&raps=4")).await;
    send(&app, play("track=Mind&delta=-9")).await;
    assert_eq!((state().0, state().1), (7, 0), "healing stops at 0");
    let html = body(send(&app, play("hero_delta=-5")).await).await;
    assert_eq!(state().2, Some(35));
    assert!(html.contains("Unconscious") && html.contains(">35<"), "BODY 5 with 7 damage is down");
    assert!(html.contains(r#"id="sheet-hero-points" class="attr-value" hx-swap-oob="true">35<"#), "the sheet's Hero Points update too");
    send(&app, play("hero_points=50")).await;
    send(&app, play("action=recover")).await;
    assert_eq!(state(), (0, 0, Some(50)));
    assert_eq!(send(&app, play("raps=lots&track=Body")).await.status(), StatusCode::BAD_REQUEST);
}

#[actix_web::test]
async fn home_grid_loads_heroes_a_page_at_a_time() {
    let app = app!();
    let names: Vec<_> = (0..HEROES_PER_PAGE + 1).map(|i| unique(&format!("Grid {i:02}"))).collect();
    for name in &names {
        Character::create(&CharacterData::new(name)).unwrap();
    }

    let home = body(send(&app, test::TestRequest::get().uri("/en")).await).await;
    assert!(home.contains(" HP</span>"));
    assert_eq!(home.matches("class=\"hero-card\"").count(), HEROES_PER_PAGE);
    assert!(home.contains("hx-get=\"/en/heroes?page=1\""));

    // Following the pages reaches every hero, newest first, and the last page has no loader.
    let (mut page, mut seen) = (1, home);
    loop {
        let next = body(send(&app, test::TestRequest::get().uri(&format!("/en/heroes?page={page}"))).await).await;
        seen.push_str(&next);
        if !next.contains("hx-get") { break; }
        page += 1;
    }
    let positions: Vec<_> = names.iter().map(|n| seen.find(n.as_str()).expect("every hero appears")).collect();
    assert!(positions.windows(2).all(|w| w[0] > w[1]), "newest first");
}

#[actix_web::test]
async fn pages_render_with_nothing_from_the_internet() {
    let app = app!();
    let hero = Character::create(&CharacterData::new(&unique("Offline"))).unwrap();
    let pages = ["/en", "/fr", "/en/characters", "/en/about", "/en/benchmarks", "/en/not_found", "/en/no/such/page"]
        .map(str::to_owned)
        .into_iter()
        .chain(["", "/edit", "/print", "?play"].map(|p| format!("/en/character/{}{p}", hero.slug)));
    for uri in pages {
        let res = send(&app, test::TestRequest::get().uri(&uri)).await;
        assert_eq!(res.status(), StatusCode::OK, "{uri}");
        let html = body(res).await;
        for attr in ["src=\"http", "href=\"http"] {
            let external: Vec<_> = html.match_indices(attr).map(|(i, _)| &html[i..(i + 80).min(html.len())]).collect();
            assert!(external.iter().all(|e| e.contains("github.com")), "{uri} loads {external:?}");
        }
    }
    assert_eq!(location(&send(&app, test::TestRequest::get().uri("/")).await), "/en");
    assert_eq!(location(&send(&app, test::TestRequest::get().uri("/toggle_language/en")).await), "/fr");
    assert_eq!(location(&send(&app, test::TestRequest::get().uri("/toggle_language/fr/character/x/edit")).await), "/en/character/x/edit");
}
