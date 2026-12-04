// Modeling from: https://github.com/clifinger/canduma/blob/master/src/user/handler.rs

use uuid::Uuid;
use chrono::prelude::*;
use serde::{Serialize, Deserialize};
use inflector::Inflector;
use diesel_derive_enum::DbEnum;

use crate::schema::users;
use crate::database;
use crate::errors::CustomError;

use shrinkwraprs::Shrinkwrap;
use diesel::prelude::*;
use diesel::RunQueryDsl;

#[derive(Serialize, Deserialize, Queryable, Insertable, Debug, Identifiable, AsChangeset, Clone)]
#[diesel(table_name = users)]
pub struct User {
    pub id: Uuid,
    /// `None` for accounts that only sign in with Google.
    #[serde(skip_serializing)]
    pub hash: Option<Vec<u8>>,
    #[serde(skip_serializing)]
    pub salt: Option<String>,
    pub email: String,
    pub user_name: String,
    pub slug: String,
    pub created_at: NaiveDateTime,
    pub role: UserRole,
    pub validated: bool,
    /// Google's stable account ID, once linked.
    #[serde(skip_serializing)]
    pub google_sub: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, DbEnum, Serialize, Deserialize, QueryId)]
#[ExistingTypePath = "crate::schema::sql_types::UserRoles"]
pub enum UserRole {
    Visitor,
    User,
    Admin,
}

#[derive(Debug, Insertable)]
#[diesel(table_name = users)]
pub struct InsertableUser {
    pub hash: Option<Vec<u8>>,
    pub salt: Option<String>,
    pub email: String,
    pub user_name: String,
    pub slug: String,
    pub created_at: NaiveDateTime,
    pub role: UserRole,
    pub validated: bool,
    pub google_sub: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct SlimUser {
    pub user_name: String,
    pub email: String,
    pub slug: String,
    pub role: UserRole,
}

#[derive(Debug, Deserialize, Clone)]
pub struct UserData {
    pub user_name: String,
    pub email: String,
    pub password: String,
    pub role: UserRole,
    pub validated: bool,
}

#[derive(Shrinkwrap, Clone, Default)]
pub struct LoggedUser(pub Option<SlimUser>);

impl From<SlimUser> for LoggedUser {
    fn from(slim_user: SlimUser) -> Self {
        LoggedUser(Some(slim_user))
    }
}

/// Shortest password accepted.
pub const MIN_PASSWORD_LEN: usize = 12;

/// Emails are compared and stored in lower case, without surrounding spaces.
pub fn normalize_email(email: &str) -> String {
    email.trim().to_lowercase()
}

diesel::define_sql_function!(fn lower(x: diesel::sql_types::Text) -> diesel::sql_types::Text);

fn bad_request(message: &str) -> CustomError {
    CustomError::new(400, message.to_owned())
}

fn check_password(password: &str) -> Result<(), CustomError> {
    match password.chars().count() >= MIN_PASSWORD_LEN {
        true => Ok(()),
        false => Err(bad_request("Password too short")),
    }
}

/// A user name of 1 to 32 characters with letters or digits, so it makes a slug.
fn check_user_name(name: &str) -> Result<(), CustomError> {
    match !name.is_empty() && name.chars().count() <= 32 && !name.to_snake_case().is_empty() {
        true => Ok(()),
        false => Err(bad_request("User name must be 1 to 32 characters, with letters or digits")),
    }
}

fn check_email(email: &str) -> Result<(), CustomError> {
    match email.len() <= 128 && email.contains('@') {
        true => Ok(()),
        false => Err(bad_request("Invalid email address")),
    }
}

impl UserData {
    fn validate(&self) -> Result<(), CustomError> {
        check_user_name(self.user_name.trim())?;
        check_email(&normalize_email(&self.email))?;
        check_password(&self.password)
    }
}

impl From<UserData> for InsertableUser {
    fn from(user_data: UserData) -> Self {
        let UserData {
            user_name,
            email,
            password,
            role,
            validated,
            ..
        } = user_data;

        let salt = make_salt();
        let hash = make_hash(&password, &salt).as_bytes().to_vec();
        
        Self {
            slug: user_name.to_snake_case(),
            user_name,
            email: normalize_email(&email),
            hash: Some(hash),
            created_at: chrono::Local::now().naive_local(),
            salt: Some(salt),
            role,
            validated,
            google_sub: None,
        }
    }
}

impl User {
    pub fn create(user_data: UserData) -> Result<Self, CustomError> {
        user_data.validate()?;
        let mut conn = database::connection()?;
        let insertable_user = InsertableUser::from(user_data.clone());
        let user = diesel::insert_into(users::table)
            .values(insertable_user)
            .on_conflict(users::id)
            .do_update()
            .set((
                users::role.eq(&user_data.role),
                users::validated.eq(&user_data.validated),
            ))
            .get_result(&mut conn)?;
        Ok(user)
    }

    pub fn find_all() -> Result<Vec<Self>, CustomError> {
        let mut conn = database::connection()?;
        let users = users::table.load::<User>(&mut conn)?;
        Ok(users)
    }

    pub fn find_admins() -> Result<Vec<Self>, CustomError> {
        let mut conn = database::connection()?;
        let users = users::table
            .filter(users::role.eq(UserRole::Admin))
            .load::<User>(&mut conn)?;
        Ok(users)
    }

    pub fn find(id: Uuid) -> Result<Self, CustomError> {
        let mut conn = database::connection()?;
        let user = users::table.filter(users::id.eq(id)).first(&mut conn)?;
        Ok(user)
    }

    /// The account with this email, in any case (older accounts may be stored in mixed case).
    pub fn find_from_email(email: &str) -> Result<Self, CustomError> {
        let mut conn = database::connection()?;
        Ok(users::table.filter(lower(users::email).eq(normalize_email(email))).first(&mut conn)?)
    }

    pub fn find_slim_from_email(email: &str) -> Result<SlimUser, CustomError> {
        Self::find_from_email(email).map(SlimUser::from)
    }

    pub fn get_from_slug(slug: &String) -> Result<User, CustomError> {
        let mut conn = database::connection()?;
        let user: User = users::table.filter(users::slug.eq(slug)).first(&mut conn)?;
        Ok(user)
    }

    pub fn find_id_from_slug(slug: &String) -> Result<Uuid, CustomError> {
        let mut conn = database::connection()?;
        let id: Uuid = users::table.select(users::id).filter(users::slug.eq(slug)).first(&mut conn)?;
        Ok(id)
    }

    pub fn find_slim_from_slug(slug: &String) -> Result<SlimUser, CustomError> {
        let mut conn = database::connection()?;
        let user: User = users::table.filter(users::slug.eq(slug)).first(&mut conn)?;
        Ok(SlimUser::from(user))
    }

    pub fn find_from_user_name(user_name: &String) -> Result<SlimUser, CustomError> {
        let mut conn = database::connection()?;
        let user: User = users::table.filter(users::user_name.eq(user_name)).first(&mut conn)?;
        let sl = SlimUser::from(user);
        Ok(sl)
    }

    pub fn update(user: User) -> Result<Self, CustomError> {
        let mut conn = database::connection()?;
        let user = diesel::update(users::table)
            .filter(users::id.eq(user.id))
            .set(user)
            .get_result(&mut conn)?;
        Ok(user)
    }

    /// Changes the user name (and so the slug) and email. A new email must be verified again.
    /// A name or email already taken is a conflict (409).
    pub fn update_profile(user: User, user_name: &str, email: &str) -> Result<Self, CustomError> {
        let (user_name, email) = (user_name.trim(), normalize_email(email));
        check_user_name(user_name)?;
        check_email(&email)?;
        let validated = user.validated && email == user.email;
        let mut conn = database::connection()?;
        Ok(diesel::update(users::table.find(user.id))
            .set((
                users::user_name.eq(user_name),
                users::slug.eq(user_name.to_snake_case()),
                users::email.eq(&email),
                users::validated.eq(validated),
            ))
            .get_result(&mut conn)?)
    }

    /// Sets a new password from a reset link, which also proves the email address.
    pub fn reset_password(user_id: Uuid, password: &str) -> Result<Self, CustomError> {
        check_password(password)?;
        let mut conn = database::connection()?;
        let salt = make_salt();
        Ok(diesel::update(users::table.find(user_id))
            .set((
                users::hash.eq(Some(make_hash(password, &salt).into_bytes())),
                users::salt.eq(Some(salt)),
                users::validated.eq(true),
            ))
            .get_result(&mut conn)?)
    }

    pub fn delete(id: Uuid) -> Result<usize, CustomError> {
        let mut conn = database::connection()?;
        let res = diesel::delete(users::table.filter(users::id.eq(id))).execute(&mut conn)?;
        Ok(res)
    }

    pub fn dummy() -> Self {
        User {
            id: Uuid::new_v4(),
            hash: None,
            salt: None,
            email: "".to_string(),
            user_name: "dummy".to_string(),
            slug: "".to_string(),
            created_at: chrono::DateTime::from_timestamp(1_000_000_000, 0).unwrap().naive_utc(),
            role: UserRole::User,
            validated: false,
            google_sub: None,
        }
    }
}

impl From<User> for SlimUser {
    fn from(user: User) -> Self {
        let User {
            user_name,
            email,
            role,
            slug,
            ..
        } = user;

        Self {
            user_name,
            email,
            role,
            slug,
        }
    }
}

/// A Google account whose ID token has been verified, with a verified email.
#[derive(Debug, Clone)]
pub struct GoogleAccount {
    /// Google's stable account ID (`sub`).
    pub subject: String,
    pub email: String,
    pub name: Option<String>,
}

impl User {
    /// Signs in with Google: the linked account, else the account with this email (linked
    /// now), else a new account. An unverified account's password is cleared when linking,
    /// so whoever registered the address without proving it loses access.
    pub fn sign_in_with_google(account: &GoogleAccount) -> Result<User, CustomError> {
        let mut conn = database::connection()?;
        let email = account.email.trim().to_lowercase();
        conn.transaction(|conn| {
            let linked = users::table
                .filter(users::google_sub.eq(&account.subject))
                .first::<User>(conn)
                .optional()?;
            if let Some(user) = linked {
                return Ok(user);
            }

            let existing = users::table.filter(users::email.eq(&email)).first::<User>(conn).optional()?;
            if let Some(user) = existing {
                let (hash, salt) = match user.validated {
                    true => (user.hash, user.salt),
                    false => (None, None),
                };
                return Ok(diesel::update(users::table.find(user.id))
                    .set((
                        users::google_sub.eq(&account.subject),
                        users::validated.eq(true),
                        users::hash.eq(hash),
                        users::salt.eq(salt),
                    ))
                    .get_result(conn)?);
            }

            let user_name = unique_user_name(conn, account.name.as_deref().unwrap_or(&email))?;
            Ok(diesel::insert_into(users::table)
                .values(InsertableUser {
                    hash: None,
                    salt: None,
                    slug: user_name.to_snake_case(),
                    user_name,
                    email,
                    created_at: chrono::Utc::now().naive_utc(),
                    role: UserRole::User,
                    validated: true,
                    google_sub: Some(account.subject.clone()),
                })
                .get_result(conn)?)
        })
    }
}

/// A user name (max 32 characters) from a display name or email, unique by name and slug.
fn unique_user_name(conn: &mut PgConnection, from: &str) -> Result<String, CustomError> {
    let base: String = from
        .split('@')
        .next()
        .unwrap_or_default()
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == ' ')
        .take(24)
        .collect::<String>()
        .trim()
        .to_owned();
    let base = if base.is_empty() { "hero".to_owned() } else { base };
    let mut name = base.clone();
    loop {
        let taken: i64 = users::table
            .filter(users::user_name.eq(&name).or(users::slug.eq(name.to_snake_case())))
            .count()
            .get_result(conn)?;
        if taken == 0 {
            return Ok(name);
        }
        name = format!("{base} {}", crate::generate_unique_code(4, false).to_lowercase());
    }
}

// Utility Functions
pub fn make_salt() -> String {
    use rand::Rng;
    const CHARSET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ\
                            abcdefghijklmnopqrstuvwxyz\
                            0123456789)(*&^%$#@!~";
    const PASSWORD_LEN: usize = 128;
    let mut rng = rand::thread_rng();

    let password: String = (0..PASSWORD_LEN)
        .map(|_| {
            let idx = rng.gen_range(0..CHARSET.len());
            CHARSET[idx] as char
        })
        .collect();
    password
}

pub fn make_hash(password: &str, salt: &str) -> String {
    let config = argon2::Config::default();
    argon2::hash_encoded(password.as_bytes(), salt.as_bytes(), &config).unwrap()
}

/// Checks a password; accounts without one (Google sign-in only) never match.
pub fn verify(user: &User, password: &str) -> bool {
    user.hash.as_deref()
        .and_then(|hash| std::str::from_utf8(hash).ok())
        .is_some_and(|encoded| argon2::verify_encoded(encoded, password.as_bytes()).unwrap_or(false))
}

pub fn has_role(user: &LoggedUser, role: UserRole) -> Result<bool, CustomError> {
    match user.0 {
        Some(ref user) if user.role == role => Ok(true),
        _ => Err(CustomError::new(002, "Role not present".to_string())),
    }
}