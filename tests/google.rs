//! Sign in with Google, end to end against a fake OpenID Connect provider that signs real
//! ID tokens (test key in `tests/fixtures`). Needs a Postgres `DATABASE_URL` and the admin
//! env vars: `cargo test -- --ignored`

use std::sync::{Arc, Mutex};

use actix_identity::IdentityMiddleware;
use actix_web::body::MessageBody;
use actix_web::cookie::{Cookie, Key};
use actix_web::dev::{Service, ServiceResponse};
use actix_web::http::header::LOCATION;
use actix_web::http::StatusCode;
use actix_web::{test, web, App, HttpResponse, HttpServer};
use chrono::{Duration, Utc};
use openidconnect::core::{
    CoreIdToken, CoreIdTokenClaims, CoreIdTokenFields, CoreJsonWebKeySet, CoreJwsSigningAlgorithm,
    CoreRsaPrivateSigningKey, CoreTokenResponse, CoreTokenType,
};
use openidconnect::{
    AccessToken, Audience, EmptyAdditionalClaims, EmptyExtraTokenFields, EndUserEmail, EndUserName,
    IssuerUrl, JsonWebKeyId, Nonce, PrivateSigningKey, StandardClaims, SubjectIdentifier,
};

use dc_heroes_gen::handlers::{configure_services, GoogleConfig};
use dc_heroes_gen::models::*;
use dc_heroes_gen::{database, generate_unique_code, session_middleware, templates, AppData};

const CLIENT_ID: &str = "test-client";

/// What the fake provider puts in the next ID token, and what it last received.
#[derive(Default)]
struct Provider {
    nonce: String,
    used_codes: Vec<String>,
    subject: String,
    email: String,
    email_verified: bool,
    token_requests: Vec<String>,
}

fn signing_key() -> CoreRsaPrivateSigningKey {
    CoreRsaPrivateSigningKey::from_pem(
        include_str!("fixtures/test_oidc_key.pem"),
        Some(JsonWebKeyId::new("test".to_owned())),
    )
    .unwrap()
}

/// Starts the fake provider; returns its issuer URL.
fn start_provider(provider: Arc<Mutex<Provider>>) -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let issuer = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    let config = issuer.clone();
    let server = HttpServer::new(move || {
        let (issuer, provider) = (config.clone(), provider.clone());
        App::new()
            .route("/.well-known/openid-configuration", web::get().to({
                let issuer = issuer.clone();
                move || {
                    let issuer = issuer.clone();
                    async move {
                        HttpResponse::Ok().json(serde_json::json!({
                            "issuer": issuer,
                            "authorization_endpoint": format!("{issuer}/authorize"),
                            "token_endpoint": format!("{issuer}/token"),
                            "jwks_uri": format!("{issuer}/jwks"),
                            "response_types_supported": ["code"],
                            "subject_types_supported": ["public"],
                            "id_token_signing_alg_values_supported": ["RS256"],
                        }))
                    }
                }
            }))
            .route("/jwks", web::get().to(|| async {
                HttpResponse::Ok().json(CoreJsonWebKeySet::new(vec![signing_key().as_verification_key()]))
            }))
            .route("/token", web::post().to(move |body: String| {
                let (issuer, provider) = (issuer.clone(), provider.clone());
                async move {
                    let mut p = provider.lock().unwrap();
                    // Like Google, accept each authorization code once.
                    let code = body.split('&').find_map(|kv| kv.strip_prefix("code=")).unwrap_or_default().to_owned();
                    if p.used_codes.contains(&code) {
                        return HttpResponse::BadRequest().json(serde_json::json!({ "error": "invalid_grant" }));
                    }
                    p.used_codes.push(code);
                    p.token_requests.push(body);
                    let claims = CoreIdTokenClaims::new(
                        IssuerUrl::new(issuer).unwrap(),
                        vec![Audience::new(CLIENT_ID.to_owned())],
                        Utc::now() + Duration::minutes(5),
                        Utc::now(),
                        StandardClaims::new(SubjectIdentifier::new(p.subject.clone()))
                            .set_email(Some(EndUserEmail::new(p.email.clone())))
                            .set_email_verified(Some(p.email_verified))
                            .set_name(Some(EndUserName::new("Kara Zor".to_owned()).into())),
                        EmptyAdditionalClaims {},
                    )
                    .set_nonce(Some(Nonce::new(p.nonce.clone())));
                    let id_token = CoreIdToken::new(claims, &signing_key(), CoreJwsSigningAlgorithm::RsaSsaPkcs1V15Sha256, None, None).unwrap();
                    HttpResponse::Ok().json(CoreTokenResponse::new(
                        AccessToken::new("access".to_owned()),
                        CoreTokenType::Bearer,
                        CoreIdTokenFields::new(Some(id_token), EmptyExtraTokenFields {}),
                    ))
                }
            }))
    })
    .workers(1)
    .listen(listener)
    .unwrap()
    .run();
    actix_web::rt::spawn(server);
    issuer
}

async fn send<S, B>(app: &S, req: test::TestRequest) -> ServiceResponse<B>
where
    S: Service<actix_http::Request, Response = ServiceResponse<B>, Error = actix_web::Error>,
    B: MessageBody,
{
    test::call_service(app, req.to_request()).await
}

fn location<B>(res: &ServiceResponse<B>) -> String {
    res.headers().get(LOCATION).map_or(String::new(), |v| v.to_str().unwrap().to_owned())
}

fn cookie<B>(res: &ServiceResponse<B>) -> Cookie<'static> {
    res.response().cookies().next().expect("session cookie").into_owned()
}

fn param(url: &str, name: &str) -> String {
    openidconnect::url::Url::parse(url).unwrap().query_pairs().find(|(k, _)| k == name).map(|(_, v)| v.into_owned()).unwrap_or_default()
}

#[actix_web::test]
#[ignore]
async fn signs_in_with_google_and_links_accounts_safely() {
    dotenv::dotenv().ok();
    database::init();
    let provider = Arc::new(Mutex::new(Provider::default()));
    let issuer = start_provider(provider.clone());
    let google = GoogleConfig {
        client_id: CLIENT_ID.to_owned(),
        client_secret: "secret".to_owned(),
        redirect_url: "http://localhost/auth/google/callback".to_owned(),
        issuer_url: issuer.clone(),
    };
    let app = test::init_service(
        App::new()
            .app_data(web::Data::new(AppData { tmpl: templates(), mailer: Mailer::new("test".to_owned(), "app@example.com".to_owned(), "http://localhost:8080"), google: Some(google) }))
            .configure(configure_services)
            .wrap(IdentityMiddleware::default())
            .wrap(session_middleware(Key::generate(), false)),
    )
    .await;

    let code = generate_unique_code(8, false).to_lowercase();
    let email = format!("kara{code}@example.com");

    // Start: redirect to the provider with state, nonce and an S256 PKCE challenge.
    let start = async || {
        let res = send(&app, test::TestRequest::get().uri("/en/auth/google")).await;
        assert_eq!(res.status(), StatusCode::FOUND);
        let url = location(&res);
        assert!(url.starts_with(&format!("{issuer}/authorize")), "{url}");
        assert_eq!(param(&url, "code_challenge_method"), "S256");
        assert!(param(&url, "scope").contains("email"));
        (cookie(&res), param(&url, "state"), param(&url, "nonce"))
    };
    let callback = |state: &str, cookie: &Cookie<'static>| {
        // Each sign-in gets its own authorization code.
        test::TestRequest::get().uri(&format!("/auth/google/callback?code=code-{state}&state={state}")).cookie(cookie.clone())
    };
    let set = |subject: &str, email: &str, verified: bool, nonce: &str| {
        let mut p = provider.lock().unwrap();
        (p.subject, p.email, p.email_verified, p.nonce) = (subject.to_owned(), email.to_owned(), verified, nonce.to_owned());
    };

    // A forged state is refused.
    let (session, _, nonce) = start().await;
    set(&format!("sub-{code}"), &email, true, &nonce);
    assert_eq!(send(&app, callback("forged", &session)).await.status(), StatusCode::BAD_REQUEST);

    // A token for a different sign-in (wrong nonce) is refused.
    let (session, state, _) = start().await;
    set(&format!("sub-{code}"), &email, true, "someone-elses-nonce");
    assert_eq!(location(&send(&app, callback(&state, &session)).await), "/en/internal_server_error");
    assert!(User::find_from_email(&email).is_err(), "no account created");

    // An unverified Google email is refused.
    let (session, state, nonce) = start().await;
    set(&format!("sub-{code}"), &email, false, &nonce);
    assert_eq!(send(&app, callback(&state, &session)).await.status(), StatusCode::BAD_REQUEST);

    // A valid sign-in creates a verified, password-less account and logs in.
    let (session, state, nonce) = start().await;
    set(&format!("sub-{code}"), &email, true, &nonce);
    let res = send(&app, callback(&state, &session)).await;
    let user = User::find_from_email(&email).unwrap();
    assert_eq!(location(&res), format!("/en/user/{}", user.slug));
    assert_eq!((user.google_sub.as_deref(), user.hash.is_none(), user.validated), (Some(&*format!("sub-{code}")), true, true));
    let body = test::read_body(send(&app, test::TestRequest::get().uri("/en/characters").cookie(cookie(&res))).await).await;
    assert!(String::from_utf8_lossy(&body).contains(r#"action="/en/characters""#), "signed in");
    assert!(provider.lock().unwrap().token_requests.iter().all(|r| r.contains("code_verifier=")), "PKCE verifier sent");

    // Replaying the callback with the old cookie fails: the code was already used.
    assert_eq!(location(&send(&app, callback(&state, &session)).await), "/en/internal_server_error");

    // Signing in again finds the same account by Google ID, even if the email changed.
    let (session, state, nonce) = start().await;
    set(&format!("sub-{code}"), &format!("new{code}@example.com"), true, &nonce);
    let res = send(&app, callback(&state, &session)).await;
    assert_eq!(location(&res), format!("/en/user/{}", user.slug));

    // Linking: a verified password account keeps its password; an unverified one loses it.
    let password_user = |name: &str, validated| User::create(UserData {
        user_name: format!("{name}{code}"),
        email: format!("{name}{code}@example.com"),
        password: "CORRECTHORSEBATTERY".to_owned(),
        validated,
        role: UserRole::User,
    }).unwrap();
    let verified = password_user("verified", true);
    let linked = User::sign_in_with_google(&GoogleAccount { subject: format!("v-{code}"), email: verified.email.clone(), name: None }).unwrap();
    assert_eq!((linked.id, linked.hash.is_some()), (verified.id, true));
    let squatted = password_user("squatted", false);
    let linked = User::sign_in_with_google(&GoogleAccount { subject: format!("s-{code}"), email: squatted.email.to_uppercase(), name: None }).unwrap();
    assert_eq!((linked.id, linked.hash.is_none(), linked.validated), (squatted.id, true, true));

    for id in [user.id, verified.id, squatted.id] {
        User::delete(id).unwrap();
    }
}
