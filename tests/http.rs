//! HTTP-level access control: the real app, two signed-in users and an anonymous visitor.
//! Needs a Postgres `DATABASE_URL` and the admin env vars: `cargo test -- --ignored`

use actix_identity::IdentityMiddleware;
use actix_web::body::MessageBody;
use actix_web::cookie::{Cookie, Key};
use actix_web::dev::{Service, ServiceResponse};
use actix_web::http::header::LOCATION;
use actix_web::http::StatusCode;
use actix_web::{test, web, App};
use sendgrid::SGClient;

use dc_heroes_gen::handlers::configure_services;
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

#[actix_web::test]
#[ignore]
async fn only_creators_edit_and_others_view_or_clone_public_characters() {
    dotenv::dotenv().ok();
    database::init();
    let app = test::init_service(
        App::new()
            .app_data(web::Data::new(AppData { tmpl: templates(), mail_client: SGClient::new("test".to_owned()), google: None }))
            .configure(configure_services)
            .wrap(IdentityMiddleware::default())
            .wrap(session_middleware(Key::generate(), false)),
    )
    .await;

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
