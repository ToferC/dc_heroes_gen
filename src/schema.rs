// @generated automatically by Diesel CLI.

pub mod sql_types {
    #[derive(diesel::query_builder::QueryId, diesel::sql_types::SqlType)]
    #[diesel(postgres_type(name = "user_roles"))]
    pub struct UserRoles;

    #[derive(diesel::query_builder::QueryId, diesel::sql_types::SqlType)]
    #[diesel(postgres_type(name = "trait_kinds"))]
    pub struct TraitKinds;

    #[derive(diesel::query_builder::QueryId, diesel::sql_types::SqlType)]
    #[diesel(postgres_type(name = "figures"))]
    pub struct Figures;
}

diesel::table! {
    use diesel::sql_types::*;
    use super::sql_types::Figures;

    characters (id) {
        id -> Uuid,
        owner_id -> Uuid,
        slug -> Varchar,
        name -> Varchar,
        alter_ego -> Varchar,
        motivation -> Varchar,
        occupation -> Varchar,
        background -> Text,
        description -> Text,
        personality -> Text,
        budget -> Int4,
        hero_points -> Nullable<Int4>,
        image_url -> Nullable<Varchar>,
        wealth -> Int4,
        dexterity -> Int4,
        strength -> Int4,
        body -> Int4,
        intelligence -> Int4,
        will -> Int4,
        mind -> Int4,
        influence -> Int4,
        aura -> Int4,
        spirit -> Int4,
        public -> Bool,
        created_at -> Timestamp,
        updated_at -> Timestamp,
        body_damage -> Int4,
        mind_damage -> Int4,
        spirit_damage -> Int4,
        figure -> Figures,
    }
}

diesel::table! {
    email_verification_code (id) {
        id -> Uuid,
        email_address -> Varchar,
        activation_code -> Varchar,
        expires_on -> Timestamp,
        attempts -> Int4,
    }
}

diesel::table! {
    password_reset_token (id) {
        id -> Uuid,
        email_address -> Varchar,
        reset_token -> Varchar,
        expires_on -> Timestamp,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use super::sql_types::UserRoles;

    users (id) {
        id -> Uuid,
        hash -> Nullable<Bytea>,
        salt -> Nullable<Varchar>,
        email -> Varchar,
        user_name -> Varchar,
        slug -> Varchar,
        created_at -> Timestamp,
        role -> UserRoles,
        validated -> Bool,
        google_sub -> Nullable<Varchar>,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use super::sql_types::TraitKinds;

    traits (id) {
        id -> Uuid,
        character_id -> Uuid,
        kind -> TraitKinds,
        name -> Varchar,
        aps -> Int4,
        linked -> Bool,
        level -> Nullable<Varchar>,
        value -> Nullable<Int4>,
        modifiers -> Jsonb,
        subskills -> Array<Text>,
        notes -> Text,
        created_at -> Timestamp,
        updated_at -> Timestamp,
    }
}

diesel::table! {
    gadgets (id) {
        id -> Uuid,
        character_id -> Uuid,
        design -> Jsonb,
        created_at -> Timestamp,
        updated_at -> Timestamp,
    }
}

diesel::joinable!(characters -> users (owner_id));
diesel::joinable!(gadgets -> characters (character_id));
diesel::joinable!(traits -> characters (character_id));

diesel::allow_tables_to_appear_in_same_query!(
    characters,
    gadgets,
    traits,
    email_verification_code,
    password_reset_token,
    users,
);
