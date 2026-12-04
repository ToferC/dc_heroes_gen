// example auth: https://github.com/actix/actix-extras/blob/master/actix-identity/src/lib.rs

use actix_web::{HttpRequest, HttpResponse, Responder, get, post, web, HttpMessage};
use actix_session::{Session, SessionExt};
use actix_identity::Identity;
use serde::Deserialize;
use tera::Context;

use crate::{AppData, generate_basic_context, generate_email_context, extract_identity_data, APP_NAME};
use crate::models::{User, verify, UserData, EmailVerification, 
    InsertableVerification, PasswordResetToken, 
    InsertablePasswordResetToken, UserRole};

use super::EmailForm;

/// Renders an email with links to the app and sends it. A failure is logged and the user can
/// ask for another email, so it does not stop the request.
async fn send_email(data: &AppData, mut ctx: Context, to: &str, subject: &str, template: &str) {
    ctx.insert("application_url", &data.mailer.app_url);
    let sent = match data.tmpl.render(template, &ctx) {
        Ok(html) => data.mailer.send(to, subject, &html).await,
        Err(err) => Err(err.into()),
    };
    if let Err(err) = sent {
        eprintln!("Email not sent: {err}");
    }
}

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

#[get("/{lang}/log_in")]
pub async fn login_handler(
    path: web::Path<String>,
    data: web::Data<AppData>,
    
    req:HttpRequest,
    id: Option<Identity>,
) -> impl Responder {

    let lang = path.into_inner();

    let (mut ctx, _session_user, _role, _lang) = generate_basic_context(id, &lang, req.uri().path());
    ctx.insert("google_sign_in", &data.google.is_some());

    let rendered = data.tmpl.render("authentication/log_in.html", &ctx).unwrap();
    HttpResponse::Ok().body(rendered)
}

#[post("/{lang}/log_in")]
pub async fn login_form_input(
    path: web::Path<String>,
    _data: web::Data<AppData>,
    req: HttpRequest, 
    form: web::Form<LoginForm>,
    _session: Session,
    _id: Option<Identity>,
) -> impl Responder {

    let lang = path.into_inner();

    // validate form has data or re-load form
    if form.email.is_empty() || form.password.is_empty() {
        println!("Form is empty");
        return HttpResponse::Found().append_header(("Location", format!("/{}/log_in", &lang))).finish()
    };
    
    let user = User::find_from_email(&form.email.to_lowercase().trim().to_string());

    match user {
        Ok(u) => {
            let user = u;
        
            if verify(&user, &form.password.trim().to_string()) {
                println!("Verified");

                actix_identity::Identity::login(&req.extensions(), user.slug.to_owned()).unwrap();
                        
                return HttpResponse::Found().append_header(("Location", format!("/{}/user/{}", &lang, user.slug))).finish()
            } else {
                // Invalid login
                println!("User not verified");
                return HttpResponse::Found().append_header(("Location", format!("/{}/log_in", &lang))).finish()
            }
        },
        _ => {
            println!("User not verified");
            return HttpResponse::Found().append_header(("Location", format!("/{}/log_in", &lang))).finish()
        },
    };

}

#[get("/{lang}/register")]
pub async fn register_handler(
    path: web::Path<String>,
    data: web::Data<AppData>,
    
    req:HttpRequest,
    id: Option<Identity>,
) -> impl Responder {

    let lang = path.into_inner();
    
    let (mut ctx, _session_user, _role, _lang) = generate_basic_context(id, &lang, req.uri().path());
    ctx.insert("google_sign_in", &data.google.is_some());

    let rendered = data.tmpl.render("authentication/register.html", &ctx).unwrap();
    HttpResponse::Ok().body(rendered)
}

#[get("/{lang}/registration_error")]
pub async fn registration_error(
    path: web::Path<String>,
    data: web::Data<AppData>,
    
    req:HttpRequest,
    id: Option<Identity>,
) -> impl Responder {

    let lang = path.into_inner();
    
    let (ctx, _session_user, _role, _lang) = generate_basic_context(id, &lang, req.uri().path());

    let rendered = data.tmpl.render("authentication/registration_error.html", &ctx).unwrap();
    HttpResponse::Ok().body(rendered)
}

#[post("/{lang}/register")]
pub async fn register_form_input(
    path: web::Path<String>,
    data: web::Data<AppData>,
    req: HttpRequest, 
    form: web::Form<RegisterForm>,
    _id: Option<Identity>,
) -> impl Responder {

    let lang = path.into_inner();


    // validate form has data or re-load form
    if form.email.is_empty() || form.password.is_empty() || form.user_name.is_empty() {
        return HttpResponse::Found().append_header(("Location", format!("/{}/register", &lang))).finish()
    };

    // create user

    let user_data = UserData {
        email: form.email.to_lowercase().trim().to_owned(),
        user_name: form.user_name.trim().to_owned(),
        password: form.password.trim().to_owned(),
        role: UserRole::User,
        validated: false,
    };

    let insert_user = User::create(user_data);

    match insert_user {
        Ok(user) => {
            println!("User {} created", &user.user_name);
        
            let session = req.get_session();
        
            session.insert("role", user.role.to_owned()).expect("Unable to set role cookie");
            session.insert("session_user", user.slug.to_owned()).expect("Unable to set user name");
        
            actix_identity::Identity::login(&req.extensions(), user.slug.to_owned()).unwrap();

            // send verification email
            let verification = EmailVerification::create(
                &InsertableVerification::new(&user.email)
            ).expect("Unable to create verification");

            let (mut email_ctx, _, _, _) = generate_email_context(user.slug.to_owned(), user.role, &lang, req.uri().path());
            email_ctx.insert("user", &user);
            email_ctx.insert("verification", &verification);

            send_email(&data, email_ctx, &user.email, &format!("Email Verification Code - {}", APP_NAME), "emails/email_verification.html").await;
            
            return HttpResponse::Found().append_header(("Location", format!("/{}/email_verification", &lang))).finish()
        },
        Err(err) => {
            println!("Error: {}", err);
            return HttpResponse::Found().append_header(("Location", format!("/{}/registration_error", &lang))).finish()
        },
    };
}

#[get("/{lang}/email_verification")]
pub async fn email_verification(
    path: web::Path<String>,
    data: web::Data<AppData>,
    
    req:HttpRequest,
    id: Option<Identity>,
) -> impl Responder {

    let lang = path.into_inner();
    
    let (mut ctx, session_user, role, _lang) = generate_basic_context(id, &lang, req.uri().path());

    if session_user == "".to_string() && role != UserRole::Admin {
        // person signed in shouldn't be here
        return HttpResponse::Found().append_header(("Location", format!("/{}", &lang))).finish()
    };

    let user = User::get_from_slug(&session_user);

    match user {
        Ok(user) => {
            ctx.insert("user", &user);
        
            let rendered = data.tmpl.render("authentication/email_verification.html", &ctx).unwrap();
            HttpResponse::Ok().body(rendered)
        },
        Err(err) => {
            println!("No user found: {}", err);
            return HttpResponse::Found().append_header(("Location", format!("/{}", &lang))).finish()
        },
    }
}

#[get("/{lang}/resend_email_verification")]
pub async fn resend_email_verification(
    path: web::Path<String>,
    data: web::Data<AppData>,
    req:HttpRequest,
    id: Option<Identity>,
) -> impl Responder {

    let lang = path.into_inner();
    
    let (mut ctx, session_user, role, _lang) = generate_basic_context(id, &lang, req.uri().path());

    if session_user == "".to_string() && role != UserRole::Admin {
        // person signed in shouldn't be here
        return HttpResponse::Found().append_header(("Location", format!("/{}", &lang))).finish()
    };

    let user = User::get_from_slug(&session_user);

    match user {
        Ok(user) => {
            ctx.insert("user", &user);

            // send verification email
            let verification = EmailVerification::create(
                &InsertableVerification::new(&user.email)
            ).expect("Unable to create verification");

            let (mut email_ctx, _, _, _) = generate_email_context(session_user, role, &lang, req.uri().path());
            email_ctx.insert("user", &user);
            email_ctx.insert("verification", &verification);

            send_email(&data, email_ctx, &user.email, &format!("Email Verification Code - {}", APP_NAME), "emails/email_verification.html").await;
        
            let rendered = data.tmpl.render("authentication/email_verification.html", &ctx).unwrap();
            HttpResponse::Ok().body(rendered)
        },
        Err(err) => {
            println!("No user found: {}", err);
            return HttpResponse::Found().append_header(("Location", format!("/{}", &lang))).finish()
        },
    }
}

#[post("/{lang}/verify_code")]
pub async fn verify_code(
    path: web::Path<String>,
    _data: web::Data<AppData>,
    _req: HttpRequest,
    form: web::Form<VerifyForm>,
    id: Option<Identity>,
) -> impl Responder {

    let lang = path.into_inner();

    // Get session data and add to context
    let (session_user, _role, _id) = extract_identity_data(id);

    // validate form has data or re-load form
    if form.code.is_empty() || session_user == "".to_string() {
        return HttpResponse::Found().append_header(("Location", format!("/{}/email_verification", &lang))).finish()
    };

    // load user
    let mut user = User::get_from_slug(&session_user).expect("Unable to load user");

    let verification_code = EmailVerification::find_by_email(&user.email).expect("Unable to load email verification");

    // verify code entered vs code in email
    if form.code.trim() != verification_code.activation_code || chrono::Utc::now().naive_local() > verification_code.expires_on {
        // code doesn't match or time expired
        return HttpResponse::Found().append_header(("Location", format!("/{}/email_verification", &lang))).finish()
    };
    
    // validate user
    user.validated = true;
    let user = User::update(user).expect("Unable to update user");

    // delete email_verification
    EmailVerification::delete(verification_code.id).expect("Unable to delete verification code");
    
    HttpResponse::Found().append_header(("Location", format!("/{}/user/{}", &lang, user.slug))).finish()
}

#[get("/{lang}/log_out")]
pub async fn logout(
     path: web::Path<String>,
    _data: web::Data<AppData>,
    req: HttpRequest,
    id: Identity,
) -> impl Responder {

    let lang = path.into_inner();


    let session = req.get_session();

    session.clear();
    id.logout();

    HttpResponse::Found().append_header(("Location", format!("/{}", &lang))).finish()
}

#[get("/{lang}/request_password_reset")]
pub async fn request_password_reset(
    path: web::Path<String>,
    data: web::Data<AppData>,
    
    req:HttpRequest,
    id: Option<Identity>,
) -> impl Responder {

    let lang = path.into_inner();
    
    let (ctx, _session_user, _role, _lang) = generate_basic_context(id, &lang, req.uri().path());

    let rendered = data.tmpl.render("authentication/request_password_reset.html", &ctx).unwrap();
    HttpResponse::Ok().body(rendered)
}

#[post("/{lang}/request_password_reset")]
pub async fn request_password_reset_post(
    path: web::Path<String>,
    data: web::Data<AppData>,
    req: HttpRequest, 
    form: web::Form<EmailForm>,
    
    id: Option<Identity>,
) -> impl Responder {

    let lang = path.into_inner();


    // Get session data and add to context
    let (_session_user, _role, id) = extract_identity_data(id);

    // validate form has data or re-load form
    if form.email.is_empty() {
        return HttpResponse::Found().append_header(("Location", format!("/{}/email_verification", &lang))).finish()
    };

    // load user
    let user = User::find_from_email(&form.email.trim().to_string());

    match user {
        Ok(user) => {

            // create token
            let token = PasswordResetToken::create(
                &InsertablePasswordResetToken::new(&user.email)
            ).expect("Unable to create verification");

            // render email
            let (mut email_ctx, _session_user, _role, _lang) = generate_basic_context(id, &lang, req.uri().path());

            email_ctx.insert("user", &user);
            email_ctx.insert("verification", &token);

            email_ctx.insert("token", &token.reset_token);
            send_email(&data, email_ctx, &user.email, &format!("Password Reset - {}", APP_NAME), "emails/password_reset_email.html").await;

            // redirect to page
            HttpResponse::Found().append_header(("Location", format!("/{}/password_email_sent", &lang))).finish()

        },
        Err(err) => {
            println!("Error: {}", err);
            HttpResponse::Found().append_header(("Location", format!("/{}/log_in", &lang))).finish()
        }
    }
}

#[get("/{lang}/password_email_sent")]
pub async fn password_email_sent(
    path: web::Path<String>,
    data: web::Data<AppData>,
    
    req:HttpRequest,
    id: Option<Identity>,
) -> impl Responder {

    let lang = path.into_inner();
    
    let (ctx, _session_user, _role, _lang) = generate_basic_context(id, &lang, req.uri().path());

    let rendered = data.tmpl.render("authentication/password_email_sent.html", &ctx).unwrap();
    HttpResponse::Ok().body(rendered)
}

#[get("/{lang}/password_reset/{token}")]
pub async fn password_reset(
    path: web::Path<(String, String)>,
    data: web::Data<AppData>,
    
    req:HttpRequest,
    id: Option<Identity>,
) -> impl Responder {

    let (lang, token) = path.into_inner();

    let result = PasswordResetToken::find_by_token(&token);

    match result {
        Ok(verified_token) => {
            let user = User::find_from_email(&verified_token.email_address).expect("Unable to load user from email");

            let (mut ctx, _session_user, _role, _lang) = generate_basic_context(id, &lang, req.uri().path());

            ctx.insert("user", &user);
            ctx.insert("token", &token);

            let rendered = data.tmpl.render("authentication/change_password.html", &ctx).unwrap();
            return HttpResponse::Ok().body(rendered)
        },
        Err(err) => {
            // token not valid return to login screen
            println!("Error: {}", &err);
            return HttpResponse::Found().append_header(("Location", format!("/{}/log_in", &lang))).finish()
        }
    };
}

#[post("/{lang}/password_reset/{token}")]
pub async fn password_reset_post(
    path: web::Path<(String, String)>,
    _data: web::Data<AppData>,
    req: HttpRequest, 
    form: web::Form<PasswordForm>,
    _id: Identity,
) -> impl Responder {

    let (lang, token) = path.into_inner();

    // validate form has data or re-load form
    if form.password.is_empty() || &token == "" {
        return HttpResponse::Found().append_header(("Location", format!("/{}/login", &lang))).finish()
    };

    // update user
    let reset_token = PasswordResetToken::find_by_token(&token);

    match reset_token {
        Ok(reset_token) => {

            // check token is valid
            if chrono::Utc::now().naive_local() > reset_token.expires_on {
                return HttpResponse::Found().append_header(("Location", format!("/{}/login", &lang))).finish()
            };

            let user = User::find_from_email(&reset_token.email_address).expect("Unable to load user from token email");

            let result = User::update_password(user.id, &form.password.trim().to_string());

            match result {
                Ok(user) => {
                    println!("User {} password updated", &user.user_name);

                    // delete token
                    PasswordResetToken::delete(reset_token.id).expect("Unable to delete token");

                    // log in user
                    actix_identity::Identity::login(&req.extensions(), user.slug.to_owned()).unwrap();
                        
                    return HttpResponse::Found().append_header(("Location", format!("/{}/user/{}", &lang, user.slug))).finish()
                },
                Err(err) => {
                    println!("Error: {}", err);
                    return HttpResponse::Found().append_header(("Location", format!("/{}/log_in", &lang))).finish()

                }
            };
        },
        Err(err) => {
            println!("Error: {}", err);
            return HttpResponse::Found().append_header(("Location", format!("/{}/log_in", &lang))).finish()
        }
    };
}