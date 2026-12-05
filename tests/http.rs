//! HTTP-level access control: the real app, two signed-in users and an anonymous visitor.
//! Needs a Postgres `DATABASE_URL` and the admin env vars: `cargo test -- --ignored`

use actix_identity::IdentityMiddleware;
use actix_web::body::MessageBody;
use actix_web::cookie::{Cookie, Key};
use actix_web::dev::{Service, ServiceResponse};
use actix_web::http::header::LOCATION;
use actix_web::http::StatusCode;
use actix_web::{test, web, App};

use dc_heroes_gen::handlers::{configure_services, HEROES_PER_PAGE};
use dc_heroes_gen::models::*;
use dc_heroes_gen::{database, generate_unique_code, session_middleware, templates, AppData};

const PASSWORD: &str = "CORRECTHORSEBATTERY";

fn new_user(code: &str, name: &str) -> User {
    User::create(UserData {
        user_name: format!("{name}{code}"),
        email: format!("{name}{code}@example.com"),
        password: PASSWORD.to_owned(),
        validated: true,
        role: UserRole::User,
    })
    .unwrap()
}

async fn send<S, B>(app: &S, req: test::TestRequest) -> ServiceResponse<B>
where
    S: Service<actix_http::Request, Response = ServiceResponse<B>, Error = actix_web::Error>,
    B: MessageBody,
{
    test::call_service(app, req.to_request()).await
}

async fn log_in<S, B>(app: &S, user: &User) -> Cookie<'static>
where
    S: Service<actix_http::Request, Response = ServiceResponse<B>, Error = actix_web::Error>,
    B: MessageBody,
{
    let res = send(app, test::TestRequest::post().uri("/en/log_in")
        .set_form([("email", user.email.as_str()), ("password", PASSWORD)])).await;
    res.response().cookies().next().expect("session cookie").into_owned()
}

fn location<B>(res: &ServiceResponse<B>) -> &str {
    res.headers().get(LOCATION).map_or("", |v| v.to_str().unwrap())
}

/// The builder's details form.
fn details(name: &str, strength: &str) -> Vec<(&'static str, String)> {
    let mut form: Vec<_> = ["dexterity", "body", "intelligence", "will", "mind", "influence", "aura", "spirit"]
        .iter().map(|f| (*f, "2".to_owned())).collect();
    form.extend([
        ("name", name.to_owned()), ("alter_ego", String::new()), ("motivation", String::new()), ("occupation", String::new()),
        ("background", String::new()), ("description", String::new()), ("personality", String::new()),
        ("budget", "500".to_owned()), ("wealth", "0".to_owned()), ("strength", strength.to_owned()),
        ("public", "true".to_owned()),
    ]);
    form
}

/// The real app, with a fresh session key, against the test database; with email unless
/// given `None`.
macro_rules! app {
    () => {
        app!(Some(Mailer::new("test".to_owned(), "app@example.com".to_owned(), "http://localhost:8080")))
    };
    ($mailer:expr) => {{
        dotenv::dotenv().ok();
        database::init();
        test::init_service(
            App::new()
                .app_data(web::Data::new(AppData { tmpl: templates(), mailer: $mailer, google: None }))
                .app_data(web::Data::new(dc_heroes_gen::graphql::schema()))
                .configure(configure_services)
                .wrap(IdentityMiddleware::default())
                .wrap(session_middleware(Key::generate(), false)),
        )
        .await
    }};
}

#[actix_web::test]
#[ignore]
async fn only_creators_edit_and_others_view_or_clone_public_characters() {
    let app = app!();

    let code = generate_unique_code(8, false).to_lowercase();
    let (alice, bob) = (new_user(&code, "alice"), new_user(&code, "bob"));
    let (alice_cookie, bob_cookie) = (log_in(&app, &alice).await, log_in(&app, &bob).await);

    let public = Character::create(alice.id, &CharacterData { public: true, ..CharacterData::new(&format!("Zephyr {code}")) }).unwrap();
    let secret = Character::create(alice.id, &CharacterData::new(&format!("Zephyr Secret {code}"))).unwrap();
    let flight = Trait::create(public.id, &TraitData { aps: 5, ..TraitData::new(TraitKind::Power, "Flight") }).unwrap();

    let get = |uri: String| test::TestRequest::get().uri(&uri);
    let as_user = |req: test::TestRequest, cookie: &Cookie<'static>| req.cookie(cookie.clone());

    let health = send(&app, get("/health".to_owned())).await;
    assert_eq!(health.status(), StatusCode::OK);
    assert_eq!(test::read_body(health).await, "ok", "the health check, not a page");

    // Anonymous: public characters are open, private ones and editing are not.
    assert_eq!(send(&app, get(format!("/en/character/{}", public.slug))).await.status(), StatusCode::OK);
    assert_eq!(location(&send(&app, get(format!("/en/character/{}", secret.slug))).await), "/en/not_found");
    assert_eq!(location(&send(&app, get(format!("/en/character/{}/edit", public.slug))).await), "/en/log_in");
    let res = send(&app, test::TestRequest::post().uri(&format!("/en/character/{}", public.slug))
        .insert_header(("HX-Request", "true")).set_form(details("Hacked", "2"))).await;
    assert_eq!(res.headers().get("HX-Redirect").unwrap(), "/en/log_in");

    // Bob cannot edit, delete or change the traits of Alice's character.
    let not_authorized = "/en/not_authorized";
    let bob_tries = [
        get(format!("/en/character/{}/edit", public.slug)),
        test::TestRequest::post().uri(&format!("/en/character/{}", public.slug)).set_form(details("Hacked", "2")),
        test::TestRequest::post().uri(&format!("/en/character/{}/traits", public.slug)).set_form([("kind", "Power"), ("name", "Acid")]),
        test::TestRequest::post().uri(&format!("/en/trait/{}", flight.id)).set_form([("aps", "50")]),
        test::TestRequest::delete().uri(&format!("/en/trait/{}", flight.id)),
        test::TestRequest::post().uri(&format!("/en/character/{}/delete", public.slug)),
    ];
    for req in bob_tries {
        assert_eq!(location(&send(&app, as_user(req, &bob_cookie)).await), not_authorized);
    }
    let sheet = CharacterSheet::load(&public.slug).unwrap();
    assert_eq!(sheet.character.data.name, public.data.name, "name unchanged");
    assert_eq!(sheet.traits.len(), 1, "no trait added or removed");
    assert_eq!(sheet.traits[0].data.aps, 5, "trait unchanged");

    // Bob cannot see or clone Alice's private character.
    assert_eq!(location(&send(&app, as_user(get(format!("/en/character/{}", secret.slug)), &bob_cookie)).await), "/en/not_found");
    let res = send(&app, as_user(test::TestRequest::post().uri(&format!("/en/character/{}/clone", secret.slug)), &bob_cookie)).await;
    assert_eq!(location(&res), "/en/not_found");

    // Bob clones the public character and can edit his private copy; Alice cannot.
    let res = send(&app, as_user(test::TestRequest::post().uri(&format!("/en/character/{}/clone", public.slug)), &bob_cookie)).await;
    assert_eq!(res.status(), StatusCode::SEE_OTHER);
    let copy_slug = location(&res).trim_start_matches("/en/character/").trim_end_matches("/edit").to_owned();
    let copy = CharacterSheet::load(&copy_slug).unwrap();
    assert_eq!((copy.character.owner_id, copy.character.data.public), (bob.id, false));
    assert_eq!(copy.character.data.name, format!("Zephyr {code} (copy)"));
    assert_eq!(copy.traits.iter().map(|t| (&*t.data.name, t.data.aps)).collect::<Vec<_>>(), [("Flight", 5)]);
    assert_eq!(send(&app, as_user(get(format!("/en/character/{copy_slug}/edit")), &bob_cookie)).await.status(), StatusCode::OK);
    assert_eq!(location(&send(&app, as_user(get(format!("/en/character/{copy_slug}/edit")), &alice_cookie)).await), not_authorized);

    // Search shows public characters to everyone and private ones only to their creator.
    let search = |q: &str| get(format!("/en/characters?q={q}"));
    let body = |res: ServiceResponse<_>| async { String::from_utf8(test::read_body(res).await.to_vec()).unwrap() };
    let anon = body(send(&app, search(&code)).await).await;
    assert!(anon.contains(&public.data.name) && !anon.contains(&secret.data.name));
    let mine = body(send(&app, as_user(search(&code), &alice_cookie)).await).await;
    assert!(mine.contains(&public.data.name) && mine.contains(&secret.data.name));
    let wildcard = body(send(&app, search("%25")).await).await;
    assert!(!wildcard.contains(&public.data.name), "LIKE wildcards are escaped");

    // Alice edits her own character; out-of-range input is rejected.
    assert_eq!(send(&app, as_user(get(format!("/en/character/{}/edit", public.slug)), &alice_cookie)).await.status(), StatusCode::OK);
    let update = |form| as_user(test::TestRequest::post().uri(&format!("/en/character/{}", public.slug)).set_form(form), &alice_cookie);
    assert_eq!(send(&app, update(details(&public.data.name, "6"))).await.status(), StatusCode::OK);
    assert_eq!(Character::get_by_id(public.id).unwrap().data.attributes.strength, 6);
    assert_eq!(send(&app, update(details(&public.data.name, "1000"))).await.status(), StatusCode::BAD_REQUEST);
    assert_eq!(send(&app, update(details("  ", "6"))).await.status(), StatusCode::BAD_REQUEST);
    let with = |extra: [(&'static str, &str); 2]| {
        let mut form = details(&public.data.name, "6");
        form.extend(extra.map(|(k, v)| (k, v.to_owned())));
        form
    };
    let ok = send(&app, update(with([("hero_points", ""), ("image_url", " ")]))).await;
    assert_eq!(ok.status(), StatusCode::OK);
    let saved = Character::get_by_id(public.id).unwrap().data;
    assert_eq!((saved.hero_points, saved.image_url), (None, None), "blank optional fields are unset");
    let ok = send(&app, update(with([("hero_points", "60"), ("image_url", "https://example.com/zephyr.png")]))).await;
    assert_eq!(ok.status(), StatusCode::OK);
    let saved = Character::get_by_id(public.id).unwrap().data;
    assert_eq!((saved.hero_points, saved.image_url.as_deref()), (Some(60), Some("https://example.com/zephyr.png")));
    let bad = send(&app, update(with([("hero_points", "60"), ("image_url", "javascript:alert(1)")]))).await;
    assert_eq!(bad.status(), StatusCode::BAD_REQUEST);
    let res = send(&app, as_user(test::TestRequest::post().uri(&format!("/en/trait/{}", flight.id)).set_form([("aps", "1000")]), &alice_cookie)).await;
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);

    User::delete(alice.id).unwrap();
    User::delete(bob.id).unwrap();
}

#[actix_web::test]
#[ignore]
async fn only_creators_design_gadgets() {
    let app = app!();
    let code = generate_unique_code(8, false).to_lowercase();
    let (alice, bob) = (new_user(&code, "gadgeteer"), new_user(&code, "meddler"));
    let (alice_cookie, bob_cookie) = (log_in(&app, &alice).await, log_in(&app, &bob).await);
    let hero = Character::create(alice.id, &CharacterData { public: true, ..CharacterData::new(&format!("Tinker {code}")) }).unwrap();
    let post = |uri: String, form: &str, cookie: &Cookie<'static>| test::TestRequest::post()
        .uri(&uri)
        .insert_header(("content-type", "application/x-www-form-urlencoded"))
        .set_payload(form.to_owned())
        .cookie(cookie.clone());
    let body = |res: ServiceResponse<_>| async { String::from_utf8(test::read_body(res).await.to_vec()).unwrap() };

    // Alice adds a gadget: the card and the budget bar come back.
    let res = send(&app, post(format!("/en/character/{}/gadgets", hero.slug), "name=Machinegun", &alice_cookie)).await;
    assert_eq!(res.status(), StatusCode::OK);
    let html = body(res).await;
    assert!(html.contains("Machinegun [Body: 2, R#: 5]") && html.contains(r#"id="budget""#), "{html}");
    let gadget = CharacterSheet::load(&hero.slug).unwrap().gadgets.remove(0);

    // She designs the book's Machinegun: 24 Hero Points.
    let design = "name=Machinegun&reliability=2&taken_away=true&attr_attribute=Body&attr_aps=6&av=5&ev=5&range=5&ammo=10";
    let html = body(send(&app, post(format!("/en/gadget/{}", gadget.id), design, &alice_cookie)).await).await;
    assert!(html.contains("Machinegun [Body: 6, AV: 5, EV: 5, Range: 5, Ammo: 10, R#: 2]"), "{html}");
    assert!(html.contains("24 HP"), "{html}");
    let sheet = CharacterSheet::load(&hero.slug).unwrap();
    assert!(sheet.cost().items.iter().any(|i| i.label == "Gadget: Machinegun" && i.hero_points == 24));

    // Adding a power by name; unknown names and out-of-range values are refused.
    let html = body(send(&app, post(format!("/en/gadget/{}", gadget.id), &format!("{design}&action=add_ability&new_ability=flight"), &alice_cookie)).await).await;
    assert!(html.contains("Flight: 1"), "{html}");
    let refused = |form: String| send(&app, post(format!("/en/gadget/{}", gadget.id), &form, &alice_cookie));
    assert_eq!(refused(format!("{design}&action=add_ability&new_ability=Kryptonite")).await.status(), StatusCode::BAD_REQUEST);
    assert_eq!(refused(design.replace("attr_aps=6", "attr_aps=1000")).await.status(), StatusCode::BAD_REQUEST);
    assert_eq!(refused(design.replace("reliability=2", "reliability=4")).await.status(), StatusCode::BAD_REQUEST);

    // Bob can neither add to, change nor delete Alice's gadgets.
    let not_authorized = "/en/not_authorized";
    assert_eq!(location(&send(&app, post(format!("/en/character/{}/gadgets", hero.slug), "name=Bomb", &bob_cookie)).await), not_authorized);
    assert_eq!(location(&send(&app, post(format!("/en/gadget/{}", gadget.id), "name=Hacked", &bob_cookie)).await), not_authorized);
    let res = send(&app, test::TestRequest::delete().uri(&format!("/en/gadget/{}", gadget.id)).cookie(bob_cookie.clone())).await;
    assert_eq!(location(&res), not_authorized);
    assert_eq!(CharacterSheet::load(&hero.slug).unwrap().gadgets[0].design.0.name(), "Machinegun");

    // Alice deletes it.
    let res = send(&app, test::TestRequest::delete().uri(&format!("/en/gadget/{}", gadget.id)).cookie(alice_cookie.clone())).await;
    assert_eq!(res.status(), StatusCode::OK);
    assert!(CharacterSheet::load(&hero.slug).unwrap().gadgets.is_empty());

    User::delete(alice.id).unwrap();
    User::delete(bob.id).unwrap();
}

#[actix_web::test]
#[ignore]
async fn power_bonuses_and_limitations_change_cost() {
    let app = app!();
    let code = generate_unique_code(8, false).to_lowercase();
    let (alice, bob) = (new_user(&code, "blaster"), new_user(&code, "lurker"));
    let (alice_cookie, bob_cookie) = (log_in(&app, &alice).await, log_in(&app, &bob).await);
    let hero = Character::create(alice.id, &CharacterData::new(&format!("Blaster {code}"))).unwrap();
    let blast = Trait::create(hero.id, &TraitData { aps: 5, ..TraitData::new(TraitKind::Power, "Energy Blast") }).unwrap();
    let post = |form: &str, cookie: &Cookie<'static>| test::TestRequest::post()
        .uri(&format!("/en/trait/{}", blast.id))
        .insert_header(("content-type", "application/x-www-form-urlencoded"))
        .set_payload(form.to_owned())
        .cookie(cookie.clone());
    let cost = || {
        let sheet = CharacterSheet::load(&hero.slug).unwrap();
        sheet.cost().items.iter().find(|i| i.label == "Energy Blast").unwrap().hero_points
    };
    assert_eq!(cost(), 27); // 5 APs at FC 3: 12 + 15

    // No Range: FC 2 → 8 + 15.
    let res = send(&app, post("aps=5&action=add_modifier&new_modifier=No+Range", &alice_cookie)).await;
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(cost(), 23);
    // Add a miscellaneous limitation of 1: stored as -1, FC 3 - 1 - 1 = 1 → 5 + 15.
    let rows = "aps=5&mod_name=No+Range&mod_level=&mod_value=&mod_name=Miscellaneous+Limitation&mod_level=&mod_value=1";
    send(&app, post(rows, &alice_cookie)).await;
    let stored = Trait::get_by_id(blast.id).unwrap().data.modifiers.0;
    assert_eq!(stored.iter().map(|m| (m.name.as_str(), m.value)).collect::<Vec<_>>(), [("No Range", None), ("Miscellaneous Limitation", Some(-1))]);
    assert_eq!(cost(), 20);
    // Remove No Range.
    send(&app, post(&format!("{rows}&action=remove_modifier:0"), &alice_cookie)).await;
    assert_eq!(Trait::get_by_id(blast.id).unwrap().data.modifiers.0.len(), 1);

    // Unknown names and oversized values are refused; Bob cannot add modifiers.
    assert_eq!(send(&app, post("aps=5&action=add_modifier&new_modifier=Kryptonite", &alice_cookie)).await.status(), StatusCode::BAD_REQUEST);
    assert_eq!(send(&app, post("aps=5&mod_name=Miscellaneous+Bonus&mod_level=&mod_value=50", &alice_cookie)).await.status(), StatusCode::BAD_REQUEST);
    assert_eq!(location(&send(&app, post("aps=5&action=add_modifier&new_modifier=Usable+On+Others", &bob_cookie)).await), "/en/not_authorized");
    assert_eq!(Trait::get_by_id(blast.id).unwrap().data.modifiers.0.len(), 1);

    User::delete(alice.id).unwrap();
    User::delete(bob.id).unwrap();
}

#[actix_web::test]
#[ignore]
async fn graphql_api_follows_the_same_rules() {
    let app = app!();
    let code = generate_unique_code(8, false).to_lowercase();
    let (alice, bob) = (new_user(&code, "apiuser"), new_user(&code, "apiother"));
    let (alice_cookie, bob_cookie) = (log_in(&app, &alice).await, log_in(&app, &bob).await);
    let gql = |query: String, variables: serde_json::Value, cookie: Option<&Cookie<'static>>| {
        let req = test::TestRequest::post().uri("/graphql")
            .set_json(serde_json::json!({ "query": query, "variables": variables }));
        match cookie {
            Some(c) => req.cookie(c.clone()),
            None => req,
        }
    };
    let json = |res: ServiceResponse<_>| async { serde_json::from_slice::<serde_json::Value>(&test::read_body(res).await).unwrap() };
    let fields = "slug public heroPoints traits { id name apsUsed heroPoints modifiers { name value } } \
                  statBlock { initiative powers text } conditions { track current status } cost { spent }";

    // Alice builds a character through the API.
    let name = format!("Api Hero {code}");
    let created = json(send(&app, gql(format!("mutation($n: String!) {{ createCharacter(name: $n) {{ {fields} }} }}"), serde_json::json!({ "n": name }), Some(&alice_cookie))).await).await;
    let slug = created["data"]["createCharacter"]["slug"].as_str().unwrap().to_owned();
    let vars = serde_json::json!({ "s": slug });
    let r = json(send(&app, gql(format!(r#"mutation($s: String!) {{ updateCharacter(slug: $s, input: {{attributes: {{dex: 7, int: 5, infl: 5, body: 5}}}}) {{ slug }}
        addTrait(slug: $s, kind: POWER, name: "energy blast") {{ {fields} }} }}"#), vars.clone(), Some(&alice_cookie))).await).await;
    assert!(r["errors"].is_null(), "{r}");
    let blast = &r["data"]["addTrait"]["traits"][0];
    assert_eq!((blast["name"].as_str(), blast["heroPoints"].as_i64()), (Some("Energy Blast"), Some(17))); // 1 AP at FC 3 (2) + 15
    let r = json(send(&app, gql(format!(r#"mutation($id: UUID!) {{ updateTrait(id: $id, input: {{aps: 5, modifiers: [{{name: "No Range"}}, {{name: "Miscellaneous Limitation", size: 1}}]}}) {{ {fields} }} }}"#),
        serde_json::json!({ "id": blast["id"] }), Some(&alice_cookie))).await).await;
    let t = &r["data"]["updateTrait"]["traits"][0];
    assert_eq!(t["heroPoints"].as_i64(), Some(20), "{r}");
    assert_eq!(t["modifiers"][1]["value"].as_i64(), Some(-1));
    assert_eq!(r["data"]["updateTrait"]["statBlock"]["initiative"].as_i64(), Some(17));
    assert_eq!(r["data"]["updateTrait"]["statBlock"]["powers"][0].as_str(),
        Some("Energy Blast: 5 (Limitations: No Range, Miscellaneous Limitation (1))"));

    // Play: damage and Hero Points.
    let r = json(send(&app, gql(format!(r#"mutation($s: String!) {{ takeDamage(slug: $s, track: BODY, delta: 7) {{ slug }} setHeroPoints(slug: $s, heroPoints: 30) {{ slug }}
        adjustHeroPoints(slug: $s, delta: -5) {{ {fields} }} }}"#), vars.clone(), Some(&alice_cookie))).await).await;
    let c = &r["data"]["adjustHeroPoints"];
    assert_eq!(c["heroPoints"].as_i64(), Some(25), "{r}");
    assert_eq!((c["conditions"][0]["current"].as_i64(), c["conditions"][0]["status"].as_str()), (Some(-2), Some("Down")));
    let r = json(send(&app, gql("mutation($s: String!) { recover(slug: $s) { conditions { current } } }".into(), vars.clone(), Some(&alice_cookie))).await).await;
    assert_eq!(r["data"]["recover"]["conditions"][0]["current"].as_i64(), Some(5));

    // Others: a private character reads as not found; Bob cannot change it; anonymous cannot mutate.
    let code_of = |r: &serde_json::Value| r["errors"][0]["extensions"]["code"].as_str().map(str::to_owned);
    let r = json(send(&app, gql("query($s: String!) { character(slug: $s) { name } }".into(), vars.clone(), None)).await).await;
    assert_eq!(code_of(&r).as_deref(), Some("NOT_FOUND"));
    let r = json(send(&app, gql("mutation($s: String!) { takeDamage(slug: $s, track: MIND, delta: 3) { slug } }".into(), vars.clone(), Some(&bob_cookie))).await).await;
    assert_eq!(code_of(&r).as_deref(), Some("FORBIDDEN"));
    let r = json(send(&app, gql("mutation($s: String!) { deleteCharacter(slug: $s) }".into(), vars.clone(), None)).await).await;
    assert_eq!(code_of(&r).as_deref(), Some("UNAUTHENTICATED"));
    // Once public, anyone can read it, and Bob can clone it.
    send(&app, gql("mutation($s: String!) { updateCharacter(slug: $s, input: {public: true}) { slug } }".into(), vars.clone(), Some(&alice_cookie))).await;
    let r = json(send(&app, gql("query($s: String!) { character(slug: $s) { statBlock { text } } }".into(), vars.clone(), None)).await).await;
    assert!(r["data"]["character"]["statBlock"]["text"].as_str().unwrap().contains("Initiative: 17"), "{r}");
    let r = json(send(&app, gql("mutation($s: String!) { cloneCharacter(slug: $s) { slug public } }".into(), vars.clone(), Some(&bob_cookie))).await).await;
    assert_eq!(r["data"]["cloneCharacter"]["public"], false);
    // Validation applies, and unknown catalog names are refused.
    let r = json(send(&app, gql("mutation($s: String!) { updateCharacter(slug: $s, input: {wealth: 1000}) { slug } }".into(), vars.clone(), Some(&alice_cookie))).await).await;
    assert_eq!(code_of(&r).as_deref(), Some("BAD_REQUEST"));
    let r = json(send(&app, gql(r#"mutation($s: String!) { addTrait(slug: $s, kind: POWER, name: "Kryptonite") { slug } }"#.into(), vars.clone(), Some(&alice_cookie))).await).await;
    assert_eq!(code_of(&r).as_deref(), Some("BAD_REQUEST"));

    // Only JSON POSTs execute; GET serves GraphiQL.
    let res = send(&app, test::TestRequest::post().uri("/graphql")
        .insert_header(("content-type", "text/plain"))
        .set_payload(r#"{"query":"{ viewer }"}"#)
        .cookie(alice_cookie.clone())).await;
    assert_eq!(res.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);
    let res = send(&app, test::TestRequest::get().uri("/graphql")).await;
    assert!(String::from_utf8_lossy(&test::read_body(res).await).contains("graphiql"));

    User::delete(alice.id).unwrap();
    User::delete(bob.id).unwrap();
}

#[actix_web::test]
#[ignore]
async fn play_tracks_damage_and_hero_points() {
    let app = app!();
    let code = generate_unique_code(8, false).to_lowercase();
    let (alice, bob) = (new_user(&code, "player"), new_user(&code, "watcher"));
    let (alice_cookie, bob_cookie) = (log_in(&app, &alice).await, log_in(&app, &bob).await);
    let mut data = CharacterData { hero_points: Some(40), public: true, ..CharacterData::new(&format!("Player {code}")) };
    data.attributes.body = 5;
    let hero = Character::create(alice.id, &data).unwrap();
    let play = |form: &str, cookie: &Cookie<'static>| test::TestRequest::post()
        .uri(&format!("/en/character/{}/play", hero.slug))
        .insert_header(("content-type", "application/x-www-form-urlencoded"))
        .set_payload(form.to_owned())
        .cookie(cookie.clone());
    let state = || {
        let c = Character::get_by_id(hero.id).unwrap();
        (c.damage.body_damage, c.damage.mind_damage, c.data.hero_points)
    };

    let sheet = |query: &str, cookie: &Cookie<'static>| test::TestRequest::get()
        .uri(&format!("/en/character/{}{query}", hero.slug)).cookie(cookie.clone());
    assert_eq!(location(&send(&app, sheet("/play", &alice_cookie)).await), format!("/en/character/{}?play", hero.slug));
    let body = |res| async { String::from_utf8(test::read_body(res).await.to_vec()).unwrap() };
    assert!(body(send(&app, sheet("?play", &alice_cookie)).await).await.contains(r#"id="play""#), "the sheet shows the play column");
    assert!(!body(send(&app, sheet("", &alice_cookie)).await).await.contains(r#"id="play""#));
    send(&app, play("track=Body&toggle=3", &alice_cookie)).await;
    assert_eq!(state().0, 3);
    send(&app, play("track=Body&toggle=3", &alice_cookie)).await;
    assert_eq!(state().0, 2, "clicking the last marked box clears it");
    send(&app, play("track=Body&delta=5", &alice_cookie)).await;
    send(&app, play("track=Mind&raps=4", &alice_cookie)).await;
    send(&app, play("track=Mind&delta=-9", &alice_cookie)).await;
    assert_eq!((state().0, state().1), (7, 0), "healing stops at 0");
    let html = String::from_utf8(test::read_body(send(&app, play("hero_delta=-5", &alice_cookie)).await).await.to_vec()).unwrap();
    assert_eq!(state().2, Some(35));
    assert!(html.contains("Unconscious") && html.contains(">35<"), "BODY 5 with 7 damage is down");
    assert!(html.contains(r#"id="sheet-hero-points" class="attr-value" hx-swap-oob="true">35<"#), "the sheet's Hero Points update too");
    send(&app, play("hero_points=50", &alice_cookie)).await;
    send(&app, play("action=recover", &alice_cookie)).await;
    assert_eq!(state(), (0, 0, Some(50)));
    assert_eq!(send(&app, play("raps=lots&track=Body", &alice_cookie)).await.status(), StatusCode::BAD_REQUEST);

    // Only the creator plays the character.
    assert_eq!(location(&send(&app, play("track=Body&delta=5", &bob_cookie)).await), "/en/not_authorized");
    assert_eq!(location(&send(&app, sheet("/play", &bob_cookie)).await), "/en/not_authorized");
    let bob_view = body(send(&app, sheet("?play", &bob_cookie)).await).await;
    assert!(bob_view.contains(&hero.data.name) && !bob_view.contains(r#"id="play""#), "others see the sheet without the play column");
    assert_eq!(state().0, 0);

    User::delete(alice.id).unwrap();
    User::delete(bob.id).unwrap();
}

#[actix_web::test]
#[ignore]
async fn account_flow_registers_verifies_signs_out_and_resets_password() {
    let app = app!();
    let code = generate_unique_code(8, false).to_lowercase();
    let email = format!("Flow{code}@Example.com");
    let cookie = |res: &ServiceResponse<_>| res.response().cookies().next().map(|c| c.into_owned());
    let form = |uri: &str, fields: &[(&str, &str)]| test::TestRequest::post().uri(uri).set_form(fields.to_vec());
    let log_in = |password: &str| form("/en/log_in", &[("email", &email), ("password", password)]);

    // Short passwords are refused by the server, not just the browser.
    let res = send(&app, form("/en/register", &[("email", &email), ("user_name", &format!("Flow {code}")), ("password", "short")])).await;
    assert_eq!(location(&res), "/en/registration_error");

    // Register: signed in, unverified, email stored in lower case.
    let res = send(&app, form("/en/register", &[("email", &email), ("user_name", &format!("Flow {code}")), ("password", PASSWORD)])).await;
    assert_eq!(location(&res), "/en/email_verification");
    let session = cookie(&res).expect("signed in");
    let user = User::find_from_email(&email.to_lowercase()).unwrap();
    assert!(!user.validated);

    // Verify: a wrong code is refused with a message; the right one, in any case, validates.
    let res = send(&app, form("/en/verify_code", &[("code", "WRONG")]).cookie(session.clone())).await;
    assert_eq!(location(&res), "/en/email_verification?failed");
    let page = send(&app, test::TestRequest::get().uri("/en/email_verification?failed").cookie(session.clone())).await;
    assert!(String::from_utf8_lossy(&test::read_body(page).await).contains("alert-danger"), "the page says the code was wrong");
    let good = EmailVerification::find_by_email(&user.email).unwrap().activation_code.to_lowercase();
    let res = send(&app, form("/en/verify_code", &[("code", &good)]).cookie(session.clone())).await;
    assert_eq!(location(&res), format!("/en/user/{}", user.slug));
    assert!(User::find(user.id).unwrap().validated);

    // Too many wrong codes withdraw the code.
    EmailVerification::create(&InsertableVerification::new(&user.email)).unwrap();
    for _ in 0..MAX_CODE_ATTEMPTS {
        assert!(!EmailVerification::check(&user.email, "WRONG").unwrap());
    }
    assert!(EmailVerification::find_by_email(&user.email).is_err());

    // Sign out, then sign in with the email in another case; a wrong password says so.
    let res = send(&app, test::TestRequest::get().uri("/en/log_out").cookie(session)).await;
    assert_eq!(location(&res), "/en");
    assert_eq!(send(&app, test::TestRequest::get().uri("/en/log_out")).await.status(), StatusCode::FOUND, "signing out twice is harmless");
    assert_eq!(location(&send(&app, log_in("WRONGPASSWORD1")).await), "/en/log_in?failed");
    assert_eq!(location(&send(&app, log_in(PASSWORD)).await), format!("/en/user/{}", user.slug));

    // Reset: unknown addresses look the same as known ones.
    let sent = "/en/password_email_sent";
    assert_eq!(location(&send(&app, form("/en/request_password_reset", &[("email", "nobody@example.com")])).await), sent);
    assert_eq!(location(&send(&app, form("/en/request_password_reset", &[("email", &email)])).await), sent);
    let token = PasswordResetToken::find_by_email(&user.email).unwrap().reset_token;
    let reset = format!("/en/password_reset/{token}");

    // Signed out, the link opens the form; a short password is refused; a good one signs in.
    assert_eq!(send(&app, test::TestRequest::get().uri(&reset)).await.status(), StatusCode::OK);
    assert_eq!(location(&send(&app, form(&reset, &[("password", "short")])).await), format!("{reset}?failed"));
    let res = send(&app, form(&reset, &[("password", "ANEWPASSWORD99")])).await;
    assert_eq!(location(&res), format!("/en/user/{}", user.slug));
    assert!(cookie(&res).is_some(), "signed in after reset");
    assert_eq!(location(&send(&app, log_in(PASSWORD)).await), "/en/log_in?failed", "old password no longer works");
    assert_eq!(location(&send(&app, log_in("ANEWPASSWORD99")).await), format!("/en/user/{}", user.slug));

    // The token works once.
    assert_eq!(location(&send(&app, test::TestRequest::get().uri(&reset)).await), "/en/request_password_reset");

    User::delete(user.id).unwrap();
}

#[actix_web::test]
#[ignore]
async fn owners_and_admins_edit_profiles() {
    let app = app!();
    let code = generate_unique_code(8, false).to_lowercase();
    let (alice, bob) = (new_user(&code, "editor"), new_user(&code, "other"));
    let admin = User::create(UserData {
        user_name: format!("boss{code}"), email: format!("boss{code}@example.com"), password: PASSWORD.to_owned(), validated: true, role: UserRole::Admin,
    }).unwrap();
    let (alice_cookie, bob_cookie, admin_cookie) = (log_in(&app, &alice).await, log_in(&app, &bob).await, log_in(&app, &admin).await);
    let edit = |slug: &str, name: &str, email: &str, cookie: &Cookie<'static>| test::TestRequest::post()
        .uri(&format!("/en/edit_user/{slug}"))
        .set_form([("user_name", name), ("email", email)])
        .cookie(cookie.clone());

    // Others can't open or save someone's profile.
    assert_eq!(location(&send(&app, test::TestRequest::get().uri(&format!("/en/edit_user/{}", alice.slug)).cookie(bob_cookie.clone())).await), "/en/not_authorized");
    assert_eq!(location(&send(&app, edit(&alice.slug, "Hacked", &bob.email, &bob_cookie)).await), "/en/not_authorized");

    // A taken name is refused with a message.
    assert_eq!(location(&send(&app, edit(&alice.slug, &bob.user_name, &alice.email, &alice_cookie)).await), format!("/en/edit_user/{}?failed", alice.slug));

    // The owner renames and changes email: signed in under the new name, asked to verify.
    let new_name = format!("Renamed {code}");
    let res = send(&app, edit(&alice.slug, &new_name, &format!("New{code}@Example.com"), &alice_cookie)).await;
    assert_eq!(location(&res), "/en/email_verification");
    let renamed = User::find(alice.id).unwrap();
    assert_eq!((renamed.user_name.as_str(), renamed.email.as_str(), renamed.validated), (new_name.as_str(), format!("new{code}@example.com").as_str(), false));
    let alice_cookie = res.response().cookies().next().expect("signed in again").into_owned();
    assert_eq!(send(&app, test::TestRequest::get().uri(&format!("/en/edit_user/{}", renamed.slug)).cookie(alice_cookie)).await.status(), StatusCode::OK);

    // An admin edits someone else and stays signed in as the admin.
    let res = send(&app, edit(&renamed.slug, &format!("Admin set {code}"), &renamed.email, &admin_cookie)).await;
    let by_admin = User::find(alice.id).unwrap();
    assert_eq!(location(&res), format!("/en/user/{}", by_admin.slug));
    assert!(res.response().cookies().next().is_none(), "the admin's session is unchanged");

    for user in [alice.id, bob.id, admin.id] {
        User::delete(user).unwrap();
    }
}

#[actix_web::test]
#[ignore]
async fn users_delete_their_own_account_and_admins_any() {
    let app = app!();
    let code = generate_unique_code(8, false).to_lowercase();
    let (alice, bob, carol) = (new_user(&code, "leaver"), new_user(&code, "bystander"), new_user(&code, "removed"));
    let admin = User::create(UserData {
        user_name: format!("chief{code}"), email: format!("chief{code}@example.com"), password: PASSWORD.to_owned(), validated: true, role: UserRole::Admin,
    }).unwrap();
    let (alice_cookie, bob_cookie, admin_cookie) = (log_in(&app, &alice).await, log_in(&app, &bob).await, log_in(&app, &admin).await);
    let page = |user: &User, cookie: &Cookie<'static>| test::TestRequest::get().uri(&format!("/en/delete_user/{}", user.slug)).cookie(cookie.clone());
    let delete = |user: &User, typed: &str, cookie: &Cookie<'static>| test::TestRequest::post()
        .uri(&format!("/en/delete_user/{}", user.slug)).set_form([("verify", typed)]).cookie(cookie.clone());
    let exists = |user: &User| User::find(user.id).is_ok();

    // Others can't delete someone's account.
    assert_eq!(location(&send(&app, page(&alice, &bob_cookie)).await), "/en/not_authorized");
    assert_eq!(location(&send(&app, delete(&alice, &alice.user_name, &bob_cookie)).await), "/en/not_authorized");

    // The wrong name is refused with a message; the right one deletes and signs out.
    assert_eq!(send(&app, page(&alice, &alice_cookie)).await.status(), StatusCode::OK);
    assert_eq!(location(&send(&app, delete(&alice, "nope", &alice_cookie)).await), format!("/en/delete_user/{}?failed", alice.slug));
    assert!(exists(&alice));
    assert_eq!(location(&send(&app, delete(&alice, &alice.user_name, &alice_cookie)).await), "/en");
    assert!(!exists(&alice));

    // An admin deletes someone else.
    assert_eq!(location(&send(&app, delete(&carol, &carol.user_name, &admin_cookie)).await), "/en/user_index");
    assert!(!exists(&carol) && exists(&bob));

    for user in [bob.id, admin.id] {
        User::delete(user).unwrap();
    }
}

#[actix_web::test]
#[ignore]
async fn home_grid_loads_heroes_a_page_at_a_time_with_their_figures() {
    let app = app!();
    let code = generate_unique_code(8, false).to_lowercase();
    let carol = new_user(&code, "carol");
    let cookie = log_in(&app, &carol).await;

    // A figure is chosen at creation and shown when there is no image.
    let res = send(&app, test::TestRequest::post().uri("/en/characters").cookie(cookie.clone())
        .set_form([("name", format!("Wisp {code}")), ("figure", "slight_female".to_owned())])).await;
    let slug = location(&res).trim_start_matches("/en/character/").trim_end_matches("/edit").to_owned();
    assert_eq!(CharacterSheet::load(&slug).unwrap().character.data.figure, Figure::SlightFemale);

    let names: Vec<_> = (0..HEROES_PER_PAGE + 1).map(|i| format!("Grid {code} {i:02}")).collect();
    for name in &names {
        Character::create(carol.id, &CharacterData { public: true, ..CharacterData::new(name) }).unwrap();
    }

    // The newest hero comes first, and the last card on each page loads the next.
    let home = String::from_utf8(test::read_body(send(&app, test::TestRequest::get().uri("/en")).await).await.to_vec()).unwrap();
    assert!(home.contains(names.last().unwrap()), "newest hero on the first page");
    assert!(home.contains(&format!("by carol{code}")) && home.contains(" HP</span>"));
    assert_eq!(home.matches("class=\"hero-card\"").count() as i64, HEROES_PER_PAGE);
    assert!(home.contains("hx-get=\"/en/heroes?page=1\""));

    // Following the pages reaches every hero, and the last page has no loader.
    let (mut page, mut seen) = (1, home);
    loop {
        let body = String::from_utf8(test::read_body(send(&app, test::TestRequest::get().uri(&format!("/en/heroes?page={page}"))).await).await.to_vec()).unwrap();
        seen.push_str(&body);
        if !body.contains("hx-get") { break; }
        page += 1;
    }
    assert!(names.iter().all(|n| seen.contains(n)), "every hero appears");
}

#[actix_web::test]
#[ignore]
async fn without_email_there_is_no_email_sign_in() {
    let app = app!(None);
    let code = generate_unique_code(8, false).to_lowercase();
    let dave = new_user(&code, "dave");

    let page = send(&app, test::TestRequest::get().uri("/en/log_in")).await;
    assert_eq!(page.status(), StatusCode::OK, "the log in page stays, for Google sign-in");
    let page = String::from_utf8(test::read_body(page).await.to_vec()).unwrap();
    assert!(!page.contains("name=\"password\"") && !page.contains("/en/register"));

    let off = [
        test::TestRequest::post().uri("/en/log_in").set_form([("email", dave.email.as_str()), ("password", PASSWORD)]),
        test::TestRequest::get().uri("/en/register"),
        test::TestRequest::post().uri("/en/register").set_form([("user_name", "bot"), ("email", "bot@example.com"), ("password", PASSWORD)]),
        test::TestRequest::get().uri("/en/request_password_reset"),
        test::TestRequest::post().uri("/en/request_password_reset").set_form([("email", dave.email.as_str())]),
    ];
    for req in off {
        let res = send(&app, req).await;
        assert!(res.response().cookies().next().is_none(), "no session");
        assert_ne!(res.status(), StatusCode::OK);
        assert_ne!(location(&res), format!("/en/user/{}", dave.slug), "not signed in");
    }
    assert!(User::find_from_email("bot@example.com").is_err(), "no account made");
}

#[actix_web::test]
#[ignore]
async fn anyone_who_can_see_a_character_can_print_it() {
    let app = app!();
    let code = generate_unique_code(8, false).to_lowercase();
    let erin = new_user(&code, "erin");
    let public = Character::create(erin.id, &CharacterData { public: true, ..CharacterData::new(&format!("Lumen {code}")) }).unwrap();
    let secret = Character::create(erin.id, &CharacterData::new(&format!("Umbra {code}"))).unwrap();
    Trait::create(public.id, &TraitData { aps: 6, ..TraitData::new(TraitKind::Power, "Flight") }).unwrap();

    let res = send(&app, test::TestRequest::get().uri(&format!("/en/character/{}/print", public.slug))).await;
    assert_eq!(res.status(), StatusCode::OK);
    let page = String::from_utf8(test::read_body(res).await.to_vec()).unwrap();
    assert!(page.contains(&public.data.name) && page.contains("Flight") && page.contains("class=\"boxes\""));

    let res = send(&app, test::TestRequest::get().uri(&format!("/en/character/{}/print", secret.slug))).await;
    assert_eq!(location(&res), "/en/not_found", "private characters stay private");
}
