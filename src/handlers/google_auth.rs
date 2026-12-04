//! Sign in with Google: OpenID Connect authorization code flow with PKCE.
//!
//! The provider's metadata and signing keys are discovered on each sign-in, so Google's key
//! rotation needs no restart. The pending `state`, `nonce` and PKCE verifier live in the
//! encrypted session cookie for up to 10 minutes. The cookie is client-side, so replaying an
//! old one is stopped by the provider accepting each authorization code only once.

use std::env;

use actix_identity::Identity;
use actix_session::Session;
use actix_web::{get, web, HttpMessage, HttpRequest, HttpResponse};
use openidconnect::core::{CoreAuthenticationFlow, CoreClient, CoreProviderMetadata};
use openidconnect::{
    reqwest, AuthorizationCode, ClientId, ClientSecret, CsrfToken, EndpointMaybeSet, EndpointNotSet,
    EndpointSet, IssuerUrl, Nonce, PkceCodeChallenge, PkceCodeVerifier, RedirectUrl, Scope, TokenResponse,
};
use serde::{Deserialize, Serialize};

use crate::errors::CustomError;
use crate::models::{GoogleAccount, User};
use crate::AppData;

const GOOGLE_ISSUER: &str = "https://accounts.google.com";
const PENDING_KEY: &str = "google_sign_in";
const PENDING_SECONDS: i64 = 600;

/// Google OAuth client settings, from `GOOGLE_CLIENT_ID`, `GOOGLE_CLIENT_SECRET` and
/// `GOOGLE_REDIRECT_URL` (e.g. `https://example.com/auth/google/callback`).
#[derive(Debug, Clone)]
pub struct GoogleConfig {
    pub client_id: String,
    pub client_secret: String,
    pub redirect_url: String,
    /// Google, or a test provider.
    pub issuer_url: String,
}

impl GoogleConfig {
    /// `None` (sign-in with Google disabled) unless all three variables are set; the log
    /// says which are missing, since the only other sign is a missing button.
    pub fn from_env() -> Option<Self> {
        const VARS: [&str; 3] = ["GOOGLE_CLIENT_ID", "GOOGLE_CLIENT_SECRET", "GOOGLE_REDIRECT_URL"];
        let values = VARS.map(|name| env::var(name).ok().filter(|v| !v.trim().is_empty()));
        if let [Some(client_id), Some(client_secret), Some(redirect_url)] = values {
            let redirect_url = redirect_url.trim().to_owned();
            return match check_redirect_url(&redirect_url) {
                Ok(()) => Some(GoogleConfig { client_id, client_secret, redirect_url, issuer_url: GOOGLE_ISSUER.to_owned() }),
                Err(problem) => {
                    eprintln!("Sign in with Google is off: GOOGLE_REDIRECT_URL {problem}: {redirect_url:?}");
                    None
                }
            };
        }
        let missing: Vec<_> = VARS.iter().zip(&values).filter(|(_, v)| v.is_none()).map(|(name, _)| *name).collect();
        eprintln!("Sign in with Google is off: set {}", missing.join(", "));
        None
    }
}

/// The callback address must parse and end at this app's callback route.
fn check_redirect_url(url: &str) -> Result<(), String> {
    let parsed = RedirectUrl::new(url.to_owned()).map_err(|err| format!("is not a valid URL ({err})"))?;
    match parsed.url().path() == "/auth/google/callback" {
        true => Ok(()),
        false => Err("must end in /auth/google/callback".to_owned()),
    }
}

type GoogleClient = CoreClient<EndpointSet, EndpointNotSet, EndpointNotSet, EndpointNotSet, EndpointMaybeSet, EndpointMaybeSet>;

/// What the callback needs to finish a sign-in this browser started.
#[derive(Serialize, Deserialize)]
struct Pending {
    state: String,
    nonce: String,
    pkce_verifier: String,
    lang: String,
    /// Unix time the sign-in started.
    started: i64,
}

fn failed(error: impl std::fmt::Display) -> CustomError {
    eprintln!("Google sign-in failed: {error}");
    CustomError::new(502, "Google sign-in failed".to_owned())
}

fn bad_request(message: &str) -> CustomError {
    CustomError::new(400, message.to_owned())
}

fn redirect(location: &str) -> HttpResponse {
    HttpResponse::Found().insert_header(("Location", location)).finish()
}

async fn google_client(config: &GoogleConfig) -> Result<(GoogleClient, reqwest::Client), CustomError> {
    // Following redirects would allow server-side request forgery.
    let http = reqwest::ClientBuilder::new()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(failed)?;
    let issuer = IssuerUrl::new(config.issuer_url.clone()).map_err(failed)?;
    let metadata = CoreProviderMetadata::discover_async(issuer, &http).await.map_err(failed)?;
    let client = CoreClient::from_provider_metadata(
        metadata,
        ClientId::new(config.client_id.clone()),
        Some(ClientSecret::new(config.client_secret.clone())),
    )
    .set_redirect_uri(RedirectUrl::new(config.redirect_url.clone()).map_err(failed)?);
    Ok((client, http))
}

#[get("/{lang}/auth/google")]
pub async fn google_sign_in(
    data: web::Data<AppData>,
    path: web::Path<String>,
    session: Session,
) -> Result<HttpResponse, CustomError> {
    let lang = match path.into_inner().as_str() {
        "fr" => "fr",
        _ => "en",
    };
    let config = data.google.as_ref().ok_or_else(|| CustomError::new(404, "Record not found".to_owned()))?;
    let (client, _) = google_client(config).await?;

    let (pkce_challenge, pkce_verifier) = PkceCodeChallenge::new_random_sha256();
    let (url, state, nonce) = client
        .authorize_url(CoreAuthenticationFlow::AuthorizationCode, CsrfToken::new_random, Nonce::new_random)
        .add_scope(Scope::new("email".to_owned()))
        .add_scope(Scope::new("profile".to_owned()))
        .set_pkce_challenge(pkce_challenge)
        .url();

    let pending = Pending {
        state: state.secret().clone(),
        nonce: nonce.secret().clone(),
        pkce_verifier: pkce_verifier.secret().clone(),
        lang: lang.to_owned(),
        started: chrono::Utc::now().timestamp(),
    };
    session.insert(PENDING_KEY, pending).map_err(failed)?;
    Ok(redirect(url.as_str()))
}

#[derive(Deserialize)]
pub struct Callback {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
}

#[get("/auth/google/callback")]
pub async fn google_callback(
    data: web::Data<AppData>,
    query: web::Query<Callback>,
    session: Session,
    req: HttpRequest,
) -> Result<HttpResponse, CustomError> {
    let config = data.google.as_ref().ok_or_else(|| CustomError::new(404, "Record not found".to_owned()))?;
    let pending: Pending = session
        .remove_as(PENDING_KEY)
        .and_then(Result::ok)
        .filter(|p: &Pending| chrono::Utc::now().timestamp() - p.started <= PENDING_SECONDS)
        .ok_or_else(|| bad_request("Sign-in expired; please try again"))?;

    if query.error.is_some() {
        return Ok(redirect(&format!("/{}/log_in", pending.lang)));
    }
    let (Some(code), Some(state)) = (&query.code, &query.state) else {
        return Err(bad_request("Missing sign-in response"));
    };
    if *state != pending.state {
        return Err(bad_request("Sign-in response does not match this browser"));
    }

    let (client, http) = google_client(config).await?;
    let token = client
        .exchange_code(AuthorizationCode::new(code.clone()))
        .map_err(failed)?
        .set_pkce_verifier(PkceCodeVerifier::new(pending.pkce_verifier))
        .request_async(&http)
        .await
        .map_err(failed)?;
    let id_token = token.id_token().ok_or_else(|| failed("no ID token"))?;
    // Checks signature, issuer, audience, expiry and nonce.
    let claims = id_token.claims(&client.id_token_verifier(), &Nonce::new(pending.nonce)).map_err(failed)?;

    let email = match (claims.email(), claims.email_verified()) {
        (Some(email), Some(true)) => email.to_string(),
        _ => return Err(bad_request("Your Google account's email address is not verified")),
    };
    let account = GoogleAccount {
        subject: claims.subject().to_string(),
        email,
        name: claims.name().and_then(|name| name.get(None)).map(|name| name.to_string()),
    };
    let user = User::sign_in_with_google(&account)?;

    session.renew();
    Identity::login(&req.extensions(), user.slug.clone()).map_err(failed)?;
    Ok(redirect(&format!("/{}/user/{}", pending.lang, user.slug)))
}

#[cfg(test)]
mod tests {
    use super::check_redirect_url;

    #[test]
    fn redirect_url_must_be_a_real_callback_address() {
        assert!(check_redirect_url("https://heroes.example.com/auth/google/callback").is_ok());
        for bad in [
            "https://dc-heroes-gen.<yourdomain>/auth/google/callback",
            "https://heroes.example.com /auth/google/callback",
            "https://heroes.example.com/",
        ] {
            assert!(check_redirect_url(bad).is_err(), "{bad}");
        }
    }
}
