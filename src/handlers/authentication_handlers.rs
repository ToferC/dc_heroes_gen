//! Accounts: registering, verifying the email address, signing in and out, and resetting a
//! forgotten password. A page opened with `?failed` shows its error message.
//!
//! Everything but the log in page and log out needs email, so without a mailer those routes
//! do not exist and accounts come from Google sign-in alone.

use actix_identity::Identity;
use actix_web::guard::GuardContext;
use actix_web::{get, post, web, HttpMessage, HttpRequest, HttpResponse};
use serde::Deserialize;
use tera::Context;

use super::characters::{render, HandlerResult};
use super::EmailForm;
use crate::auth::CurrentUser;
use crate::errors::CustomError;
use crate::models::{
    verify, EmailVerification, InsertablePasswordResetToken, InsertableVerification, PasswordResetToken, User,
    UserData, UserRole,
};
use crate::{generate_basic_context, generate_email_context, AppData, APP_NAME};

#[derive(Deserialize, Debug)]
pub struct LoginForm {
    email: String,
    password: String,
}

#[derive(Deserialize, Debug)]
pub struct RegisterForm {
    user_name: String,
    email: String,
    password: String,
}

#[derive(Deserialize, Debug)]
pub struct VerifyForm {
    code: String,
}

#[derive(Deserialize, Debug)]
pub struct PasswordForm {
    password: String,
}

/// Route guard: true when the app can send email.
pub fn email_on(ctx: &GuardContext) -> bool {
    ctx.app_data::<web::Data<AppData>>().is_some_and(|data| data.mailer.is_some())
}

pub(super) fn redirect(location: String) -> HttpResponse {
    HttpResponse::Found().append_header(("Location", location)).finish()
}

fn sign_in(req: &HttpRequest, user: &User) -> Result<(), CustomError> {
    Identity::login(&req.extensions(), user.slug.clone()).map_err(|err| CustomError::new(500, err.to_string()))?;
    Ok(())
}

/// Renders an account page, with whatever else it needs added to the context.
fn page(
    data: &AppData,
    req: &HttpRequest,
    id: Option<Identity>,
    lang: &str,
    template: &str,
    add: impl FnOnce(&mut Context),
) -> HandlerResult {
    let (mut ctx, ..) = generate_basic_context(id, lang, req.uri().path());
    ctx.insert("failed", &(req.query_string() == "failed"));
    ctx.insert("google_sign_in", &data.google.is_some());
    ctx.insert("email_sign_in", &data.mailer.is_some());
    add(&mut ctx);
    render(data, &format!("authentication/{template}.html"), &ctx)
}

/// Renders an email with links to the app and sends it, if email is on. A failure is logged
/// and the user can ask for another email, so it does not stop the request.
async fn send_email(data: &AppData, req: &HttpRequest, lang: &str, user: &User, subject: &str, template: &str, add: impl FnOnce(&mut Context)) {
    let Some(mailer) = &data.mailer else { return };
    let (mut ctx, ..) = generate_email_context(user.slug.clone(), user.role, lang, req.uri().path());
    ctx.insert("application_url", &mailer.app_url);
    ctx.insert("user", user);
    add(&mut ctx);
    let sent = match data.tmpl.render(template, &ctx) {
        Ok(html) => mailer.send(&user.email, &format!("{subject} - {APP_NAME}"), &html).await,
        Err(err) => Err(err.into()),
    };
    if let Err(err) = sent {
        eprintln!("Email not sent: {err}");
    }
}

pub(super) async fn send_verification(data: &AppData, req: &HttpRequest, lang: &str, user: &User) -> Result<(), CustomError> {
    let verification = EmailVerification::create(&InsertableVerification::new(&user.email))?;
    send_email(data, req, lang, user, "Email Verification Code", "emails/email_verification.html", |ctx| {
        ctx.insert("verification", &verification)
    })
    .await;
    Ok(())
}

#[get("/{lang}/log_in")]
pub async fn login_handler(path: web::Path<String>, data: web::Data<AppData>, req: HttpRequest, id: Option<Identity>) -> HandlerResult {
    page(&data, &req, id, &path, "log_in", |_| {})
}

#[post("/{lang}/log_in", guard = "email_on")]
pub async fn login_form_input(path: web::Path<String>, req: HttpRequest, form: web::Form<LoginForm>) -> HandlerResult {
    let lang = path.into_inner();
    let user = User::find_from_email(&form.email).ok().filter(|u| verify(u, form.password.trim()));
    Ok(match user {
        Some(user) => {
            sign_in(&req, &user)?;
            redirect(format!("/{lang}/user/{}", user.slug))
        }
        None => redirect(format!("/{lang}/log_in?failed")),
    })
}

#[get("/{lang}/register", guard = "email_on")]
pub async fn register_handler(path: web::Path<String>, data: web::Data<AppData>, req: HttpRequest, id: Option<Identity>) -> HandlerResult {
    page(&data, &req, id, &path, "register", |_| {})
}

#[get("/{lang}/registration_error", guard = "email_on")]
pub async fn registration_error(path: web::Path<String>, data: web::Data<AppData>, req: HttpRequest, id: Option<Identity>) -> HandlerResult {
    page(&data, &req, id, &path, "registration_error", |_| {})
}

#[post("/{lang}/register", guard = "email_on")]
pub async fn register_form_input(
    path: web::Path<String>,
    data: web::Data<AppData>,
    req: HttpRequest,
    form: web::Form<RegisterForm>,
) -> HandlerResult {
    let lang = path.into_inner();
    let created = User::create(UserData {
        email: form.email.clone(),
        user_name: form.user_name.trim().to_owned(),
        password: form.password.trim().to_owned(),
        role: UserRole::User,
        validated: false,
    });
    let user = match created {
        Ok(user) => user,
        // Invalid details, or the email or user name is taken.
        Err(_) => return Ok(redirect(format!("/{lang}/registration_error"))),
    };
    sign_in(&req, &user)?;
    send_verification(&data, &req, &lang, &user).await?;
    Ok(redirect(format!("/{lang}/email_verification")))
}

#[get("/{lang}/email_verification", guard = "email_on")]
pub async fn email_verification(
    path: web::Path<String>,
    data: web::Data<AppData>,
    req: HttpRequest,
    id: Option<Identity>,
    user: CurrentUser,
) -> HandlerResult {
    let lang = path.into_inner();
    if user.0.validated {
        return Ok(redirect(format!("/{lang}/user/{}", user.0.slug)));
    }
    page(&data, &req, id, &lang, "email_verification", |ctx| ctx.insert("user", &user.0))
}

#[get("/{lang}/resend_email_verification", guard = "email_on")]
pub async fn resend_email_verification(
    path: web::Path<String>,
    data: web::Data<AppData>,
    req: HttpRequest,
    user: CurrentUser,
) -> HandlerResult {
    let lang = path.into_inner();
    send_verification(&data, &req, &lang, &user.0).await?;
    Ok(redirect(format!("/{lang}/email_verification")))
}

#[post("/{lang}/verify_code", guard = "email_on")]
pub async fn verify_code(path: web::Path<String>, form: web::Form<VerifyForm>, user: CurrentUser) -> HandlerResult {
    let lang = path.into_inner();
    let user = user.0;
    if !EmailVerification::check(&user.email, &form.code)? {
        return Ok(redirect(format!("/{lang}/email_verification?failed")));
    }
    let user = User::update(User { validated: true, ..user })?;
    Ok(redirect(format!("/{lang}/user/{}", user.slug)))
}

#[get("/{lang}/log_out")]
pub async fn logout(path: web::Path<String>, id: Option<Identity>) -> HttpResponse {
    if let Some(id) = id {
        id.logout();
    }
    redirect(format!("/{}", path.into_inner()))
}

#[get("/{lang}/request_password_reset", guard = "email_on")]
pub async fn request_password_reset(path: web::Path<String>, data: web::Data<AppData>, req: HttpRequest, id: Option<Identity>) -> HandlerResult {
    page(&data, &req, id, &path, "request_password_reset", |_| {})
}

/// Emails a reset link if the address has an account. The reply is the same either way, so
/// it does not reveal who has an account.
#[post("/{lang}/request_password_reset", guard = "email_on")]
pub async fn request_password_reset_post(
    path: web::Path<String>,
    data: web::Data<AppData>,
    req: HttpRequest,
    form: web::Form<EmailForm>,
) -> HttpResponse {
    let lang = path.into_inner();
    if let Ok(user) = User::find_from_email(&form.email) {
        match PasswordResetToken::create(&InsertablePasswordResetToken::new(&user.email)) {
            Ok(token) => {
                send_email(&data, &req, &lang, &user, "Password Reset", "emails/password_reset_email.html", |ctx| {
                    ctx.insert("token", &token.reset_token)
                })
                .await
            }
            Err(err) => eprintln!("Reset token not created: {err}"),
        }
    }
    redirect(format!("/{lang}/password_email_sent"))
}

#[get("/{lang}/password_email_sent", guard = "email_on")]
pub async fn password_email_sent(path: web::Path<String>, data: web::Data<AppData>, req: HttpRequest, id: Option<Identity>) -> HandlerResult {
    page(&data, &req, id, &path, "password_email_sent", |_| {})
}

/// The account a reset token is for, while the token is valid.
fn reset_account(token: &str) -> Result<Option<(PasswordResetToken, User)>, CustomError> {
    match PasswordResetToken::find_valid(token)? {
        Some(t) => Ok(User::find_from_email(&t.email_address).ok().map(|user| (t, user))),
        None => Ok(None),
    }
}

#[get("/{lang}/password_reset/{token}", guard = "email_on")]
pub async fn password_reset(
    path: web::Path<(String, String)>,
    data: web::Data<AppData>,
    req: HttpRequest,
    id: Option<Identity>,
) -> HandlerResult {
    let (lang, token) = path.into_inner();
    let Some((_, user)) = reset_account(&token)? else {
        return Ok(redirect(format!("/{lang}/request_password_reset")));
    };
    page(&data, &req, id, &lang, "change_password", |ctx| {
        ctx.insert("user", &user);
        ctx.insert("token", &token);
    })
}

/// Sets the new password, uses up the token and signs the user in.
#[post("/{lang}/password_reset/{token}", guard = "email_on")]
pub async fn password_reset_post(path: web::Path<(String, String)>, req: HttpRequest, form: web::Form<PasswordForm>) -> HandlerResult {
    let (lang, token) = path.into_inner();
    let Some((reset, user)) = reset_account(&token)? else {
        return Ok(redirect(format!("/{lang}/request_password_reset")));
    };
    let user = match User::reset_password(user.id, form.password.trim()) {
        Ok(user) => user,
        Err(err) if err.error_status_code == 400 => return Ok(redirect(format!("/{lang}/password_reset/{token}?failed"))),
        Err(err) => return Err(err),
    };
    PasswordResetToken::delete(reset.id)?;
    sign_in(&req, &user)?;
    Ok(redirect(format!("/{lang}/user/{}", user.slug)))
}
