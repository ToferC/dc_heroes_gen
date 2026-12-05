use actix_web::web;

use crate::handlers::*;

pub fn configure_services(config: &mut web::ServiceConfig) {
    config
        // Uploads and imports may carry an image.
        .app_data(web::PayloadConfig::new(2 * crate::images::MAX_BYTES))
        // Before "/{lang}", which would otherwise match these.
        .service(crate::graphql::graphql)
        .service(crate::graphql::graphiql)
        .service(image)
        // base
        .service(index)
        .service(heroes)
        .service(about)
        .service(raw_index)
        .service(toggle_language)
        // errors
        .service(internal_server_error)
        .service(not_found)
        // characters ("import" before "{slug}" routes)
        .service(benchmarks)
        .service(characters_index)
        .service(import_character)
        .service(create_character)
        .service(print_character)
        .service(export_character)
        .service(upload_image)
        .service(remove_image)
        .service(edit_character)
        .service(view_character)
        .service(duplicate_character)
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
        .service(delete_gadget)
        .default_service(web::to(f404));
}
