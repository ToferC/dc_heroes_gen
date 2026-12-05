use actix_web::web;

use crate::handlers::*;

pub fn configure_services(config: &mut web::ServiceConfig) {
    config
        // Before "/{lang}", which would otherwise match these.
        .service(health)
        .service(crate::graphql::graphql)
        .service(crate::graphql::graphiql)
        // base
        .service(index)
        .service(heroes)
        .service(about)
        .service(raw_index)
        .service(toggle_language)
        .service(toggle_language_index)
        .service(toggle_language_two)
        .service(toggle_language_three)
        // admin
        .service(admin_edit_user)
        .service(admin_edit_user_post)
        // errors
        .service(internal_server_error)
        .service(not_found)
        // password reset
        .service(request_password_reset)
        .service(request_password_reset_post)
        .service(password_email_sent)
        .service(password_reset)
        .service(password_reset_post)
        // login and logout
        .service(login_handler)
        .service(login_form_input)
        .service(logout)
        .service(google_sign_in)
        .service(google_callback)
        // registration and validation
        .service(register_handler)
        .service(register_form_input)
        .service(registration_error)
        .service(email_verification)
        .service(resend_email_verification)
        .service(verify_code)
        // users
        .service(user_page_handler)
        .service(user_index)
        .service(edit_user)
        .service(edit_user_post)
        .service(delete_user)
        .service(delete_user_handler)
        // characters
        .service(benchmarks)
        .service(characters_index)
        .service(print_character)
        .service(create_character)
        .service(edit_character)
        .service(view_character)
        .service(clone_character)
        .service(play_character)
        .service(update_play)
        .service(update_character)
        .service(delete_character)
        .service(add_trait)
        .service(update_trait)
        .service(delete_trait)
        // gadgets
        .service(add_gadget)
        .service(update_gadget)
        .service(delete_gadget);
}
