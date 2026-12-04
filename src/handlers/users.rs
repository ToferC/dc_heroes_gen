// example auth: https://github.com/actix/actix-extras/blob/master/actix-identity/src/lib.rs

use actix_web::{HttpRequest, HttpResponse, Responder, get, post, web, ResponseError, HttpMessage};
use actix_identity::Identity;
use inflector::Inflector;
use serde::Deserialize;

use crate::{AppData, extract_identity_data, generate_basic_context};
use crate::auth::CurrentUser;
use crate::models::{normalize_email, User, UserRole};
use super::authentication_handlers::{redirect, send_verification};
use super::characters::{render, HandlerResult};
use crate::handlers::DeleteForm;
use crate::errors::CustomError;

#[derive(Deserialize, Debug)]
pub struct UserForm {
    user_name: String,
    email: String,
}

#[derive(Deserialize, Debug)]
pub struct AdminUserForm {
    user_name: String,
    email: String,
    role: UserRole,
    validated: String,
}

#[get("/{lang}/user_index")]
pub async fn user_index(
    data: web::Data<AppData>,
    path: web::Path<String>,
    id: Identity,
    req:HttpRequest) -> impl Responder {

    let lang = path.into_inner();

    let (mut ctx, _session_user, role, _lang) = generate_basic_context(Some(id), &lang, req.uri().path());

    if role != UserRole::Admin {
        let err = CustomError::new(
            406,
            "Not authorized".to_string(),
        );
        println!("{}", &err);
        return err.error_response()
    } else {

        let user_data = User::find_all();

        let users = match user_data {
            Ok(u) => u,
            Err(e) => {
                println!("{:?}", e);
                Vec::new()
            }
        };

        ctx.insert("users", &users);

        let rendered = data.tmpl.render("users/user_index.html", &ctx).unwrap();
        HttpResponse::Ok().body(rendered)
    }
}

#[get("/{lang}/user/{slug}")]
pub async fn user_page_handler(
    path: web::Path<(String, String)>,
    data: web::Data<AppData>,
    
    req:HttpRequest,
    id: Option<Identity>,
) -> impl Responder {

    let (lang, slug) = path.into_inner();
    
    let (mut ctx, session_user, role, _lang) = generate_basic_context(id, &lang, req.uri().path());
    
    if session_user.to_lowercase() != slug.to_lowercase() && role != UserRole::Admin {
        let err = CustomError::new(
            406,
            "Not authorized".to_string(),
        );
        println!("{}", &err);
        return err.error_response()

    } else {
    
        let user_select = User::get_from_slug(&slug);

        match user_select {
            Ok(user) => {
                ctx.insert("user", &user);
                ctx.insert("email_sign_in", &data.mailer.is_some());
            
                let rendered = data.tmpl.render("users/user_page.html", &ctx).unwrap();
                HttpResponse::Ok().body(rendered)
            },
            Err(err) => {
                println!("{}", &err);
                return err.error_response()
            },
        }
    
    }
}

/// The account at `slug`, if it is the user's own or the user is an admin.
fn editable(current: &User, slug: &str) -> Result<User, CustomError> {
    if current.slug != slug && current.role != UserRole::Admin {
        return Err(CustomError::new(406, "Not authorized".to_owned()));
    }
    User::get_from_slug(&slug.to_owned())
}

#[get("/{lang}/edit_user/{slug}")]
pub async fn edit_user(
    data: web::Data<AppData>,
    path: web::Path<(String, String)>,
    req: HttpRequest,
    id: Option<Identity>,
    current: CurrentUser,
) -> HandlerResult {
    let (lang, slug) = path.into_inner();
    let user = editable(&current.0, &slug)?;
    let (mut ctx, ..) = generate_basic_context(id, &lang, req.uri().path());
    ctx.insert("user", &user);
    ctx.insert("failed", &(req.query_string() == "failed"));
    render(&data, "users/edit_user.html", &ctx)
}

/// Saves a new user name or email. A changed email is sent a verification code; on their
/// own account, the user is signed in under the new name and asked for the code.
#[post("/{lang}/edit_user/{slug}")]
pub async fn edit_user_post(
    data: web::Data<AppData>,
    path: web::Path<(String, String)>,
    req: HttpRequest,
    form: web::Form<UserForm>,
    current: CurrentUser,
) -> HandlerResult {
    let (lang, slug) = path.into_inner();
    let user = editable(&current.0, &slug)?;
    let own = user.id == current.0.id;
    // A new address is verified by email, when the app can send it.
    let verify = normalize_email(&form.email) != user.email && data.mailer.is_some();
    let user = match User::update_profile(user, &form.user_name, &form.email) {
        Ok(user) => user,
        // Invalid, or the name or email is taken.
        Err(err) if matches!(err.error_status_code, 400 | 409) => {
            return Ok(redirect(format!("/{lang}/edit_user/{slug}?failed")));
        }
        Err(err) => return Err(err),
    };
    if own {
        Identity::login(&req.extensions(), user.slug.clone()).map_err(|err| CustomError::new(500, err.to_string()))?;
    }
    if verify {
        send_verification(&data, &req, &lang, &user).await?;
    }
    Ok(redirect(match own && verify {
        true => format!("/{lang}/email_verification"),
        false => format!("/{lang}/user/{}", user.slug),
    }))
}

#[get("/{lang}/admin_edit_user/{slug}")]
pub async fn admin_edit_user(
    data: web::Data<AppData>,
    path: web::Path<(String, String)>,
    
    req:HttpRequest,
    id: Option<Identity>,
) -> impl Responder {

    let (lang, slug) = path.into_inner();

    if let Some(id) = id {
        let (mut ctx, _session_user, role, _lang) = generate_basic_context(Some(id), &lang, req.uri().path());
    
        if &role != &UserRole::Admin {
            let err = CustomError::new(
                406,
                "Not authorized".to_string(),
            );
            println!("{}", &err);
            return err.error_response()
        };
    
        let user = User::get_from_slug(&slug);
    
        match user {
            Ok(user) => {
    
                ctx.insert("user", &user);
            
                let rendered = data.tmpl.render("users/admin_edit_user.html", &ctx).unwrap();
                return HttpResponse::Ok().body(rendered)
            },
            Err(err) => {
                println!("{}", &err);
                return err.error_response()
            },
        };
    } else {
        // redirect to login
        return HttpResponse::Found().append_header(("Location", format!("/{}/log_in", &lang))).finish()

    }
    
}

#[post("/{lang}/admin_edit_user/{slug}")]
pub async fn admin_edit_user_post(
    _data: web::Data<AppData>,
    path: web::Path<(String, String)>,
    _req: HttpRequest, 
    form: web::Form<AdminUserForm>,
    id: Option<Identity>,
) -> impl Responder {

    let (lang, slug) = path.into_inner();

    if let Some(id) = id {
        
        let (_session_user, role, _id) = extract_identity_data(Some(id));
    
        if form.email.is_empty() || 
        form.user_name.is_empty() ||
        role != UserRole::Admin {
            // validate form has data or and permissions exist
            return HttpResponse::Found().append_header(("Location", format!("/{}/admin_edit_user/{}", &lang, &slug))).finish()
        };
    } else {
        // Redirect to Login
        return HttpResponse::Found().append_header(("Location", format!("/{}/log_in", &lang))).finish()
    }


    // update user
    let user = User::get_from_slug(&slug);

    match user {
        Ok(mut user) => {

            let mut validated: bool = false;

            if form.validated == "true" {
                validated = true;
            };

            user.validated = validated;
            user.role = form.role;

            // update user email
            if &form.email.to_lowercase().trim() != &user.email {
                user.email = form.email.to_lowercase().trim().to_owned();
            };

            if &form.user_name.trim() != &user.user_name {
                user.user_name = form.user_name.trim().to_owned();
                user.slug = user.user_name.clone().to_snake_case();
            };

            
            // changes registered, update user
            let user_update = User::update(user);

            match user_update {
                Ok(user) => {
                    println!("User {} updated", &user.user_name);
    
                    // return to user page
                    return HttpResponse::Found().append_header(("Location", format!("/{}/user/{}", &lang, &user.slug))).finish()
                },
                Err(err) => {
                    println!("{}", err);
                    return err.error_response()
                },
            };
        },
        Err(err) => {
            println!("Error - {}", err);
            return err.error_response()
        },
    };
}

#[get("/{lang}/delete_user/{slug}")]
pub async fn delete_user_handler(
    path: web::Path<(String, String)>,
    data: web::Data<AppData>,
    req: HttpRequest,
    id: Option<Identity>,
    current: CurrentUser,
) -> HandlerResult {
    let (lang, slug) = path.into_inner();
    let user = editable(&current.0, &slug)?;
    let (mut ctx, ..) = generate_basic_context(id, &lang, req.uri().path());
    ctx.insert("user", &user);
    ctx.insert("failed", &(req.query_string() == "failed"));
    render(&data, "users/delete_user.html", &ctx)
}

/// Deletes the account, with its characters, once its user name is typed to confirm.
/// Users delete their own account and are signed out; admins delete others'.
#[post("/{lang}/delete_user/{slug}")]
pub async fn delete_user(
    path: web::Path<(String, String)>,
    id: Identity,
    current: CurrentUser,
    form: web::Form<DeleteForm>,
) -> HandlerResult {
    let (lang, slug) = path.into_inner();
    let user = editable(&current.0, &slug)?;
    if form.verify.trim() != user.user_name {
        return Ok(redirect(format!("/{lang}/delete_user/{slug}?failed")));
    }
    User::delete(user.id)?;
    Ok(if user.id == current.0.id {
        id.logout();
        redirect(format!("/{lang}"))
    } else {
        redirect(format!("/{lang}/user_index"))
    })
}
