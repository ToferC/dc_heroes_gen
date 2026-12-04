//! One-time codes sent by email: a short code to verify an address, and a link token to reset
//! a password. Each address has at most one of each; both expire after 30 minutes.

use chrono::{Duration, NaiveDateTime, Utc};
use diesel::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::database;
use crate::errors::CustomError;
use crate::generate_unique_code;
use crate::schema::{email_verification_code, password_reset_token};

const LIFETIME_MINUTES: i64 = 30;
/// Wrong verification codes allowed before the code is withdrawn and a new one must be sent.
pub const MAX_CODE_ATTEMPTS: i32 = 5;

fn expiry() -> NaiveDateTime {
    Utc::now().naive_utc() + Duration::minutes(LIFETIME_MINUTES)
}

#[derive(Serialize, Deserialize, Queryable, Debug, Clone)]
#[diesel(table_name = email_verification_code)]
pub struct EmailVerification {
    pub id: Uuid,
    pub email_address: String,
    pub activation_code: String,
    pub expires_on: NaiveDateTime,
    pub attempts: i32,
}

#[derive(Debug, Insertable)]
#[diesel(table_name = email_verification_code)]
pub struct InsertableVerification {
    pub email_address: String,
    pub activation_code: String,
    pub expires_on: NaiveDateTime,
}

impl InsertableVerification {
    /// A new code: five upper-case letters and digits, easy to type.
    pub fn new(email_address: &str) -> Self {
        InsertableVerification {
            email_address: email_address.to_owned(),
            activation_code: generate_unique_code(5, false).to_uppercase(),
            expires_on: expiry(),
        }
    }
}

impl EmailVerification {
    /// Creates the address's code, replacing any earlier one.
    pub fn create(e: &InsertableVerification) -> Result<Self, CustomError> {
        let mut conn = database::connection()?;
        Ok(diesel::insert_into(email_verification_code::table)
            .values(e)
            .on_conflict(email_verification_code::email_address)
            .do_update()
            .set((
                email_verification_code::activation_code.eq(&e.activation_code),
                email_verification_code::expires_on.eq(&e.expires_on),
                email_verification_code::attempts.eq(0),
            ))
            .get_result(&mut conn)?)
    }

    pub fn find_by_email(email: &str) -> Result<Self, CustomError> {
        let mut conn = database::connection()?;
        Ok(email_verification_code::table
            .filter(email_verification_code::email_address.eq(email))
            .first(&mut conn)?)
    }

    /// Checks a code typed for an address, ignoring case. The right code is used up; a wrong
    /// one counts as an attempt, and too many withdraw the code.
    pub fn check(email: &str, code: &str) -> Result<bool, CustomError> {
        let mut conn = database::connection()?;
        let Some(v) = email_verification_code::table
            .filter(email_verification_code::email_address.eq(email))
            .filter(email_verification_code::expires_on.gt(Utc::now().naive_utc()))
            .first::<Self>(&mut conn)
            .optional()?
        else {
            return Ok(false);
        };
        let target = email_verification_code::table.find(v.id);
        if v.activation_code.eq_ignore_ascii_case(code.trim()) {
            diesel::delete(target).execute(&mut conn)?;
            return Ok(true);
        }
        if v.attempts + 1 >= MAX_CODE_ATTEMPTS {
            diesel::delete(target).execute(&mut conn)?;
        } else {
            diesel::update(target).set(email_verification_code::attempts.eq(v.attempts + 1)).execute(&mut conn)?;
        }
        Ok(false)
    }
}

#[derive(Serialize, Deserialize, Queryable, Debug, Clone)]
#[diesel(table_name = password_reset_token)]
pub struct PasswordResetToken {
    pub id: Uuid,
    pub email_address: String,
    pub reset_token: String,
    pub expires_on: NaiveDateTime,
}

#[derive(Debug, Insertable)]
#[diesel(table_name = password_reset_token)]
pub struct InsertablePasswordResetToken {
    pub email_address: String,
    pub reset_token: String,
    pub expires_on: NaiveDateTime,
}

impl InsertablePasswordResetToken {
    pub fn new(email_address: &str) -> Self {
        InsertablePasswordResetToken {
            email_address: email_address.to_owned(),
            reset_token: generate_unique_code(36, false),
            expires_on: expiry(),
        }
    }
}

impl PasswordResetToken {
    /// Creates the address's token, replacing any earlier one.
    pub fn create(e: &InsertablePasswordResetToken) -> Result<Self, CustomError> {
        let mut conn = database::connection()?;
        Ok(diesel::insert_into(password_reset_token::table)
            .values(e)
            .on_conflict(password_reset_token::email_address)
            .do_update()
            .set((
                password_reset_token::reset_token.eq(&e.reset_token),
                password_reset_token::expires_on.eq(&e.expires_on),
            ))
            .get_result(&mut conn)?)
    }

    pub fn find_by_email(email: &str) -> Result<Self, CustomError> {
        let mut conn = database::connection()?;
        Ok(password_reset_token::table
            .filter(password_reset_token::email_address.eq(email))
            .first(&mut conn)?)
    }

    /// The token, if it exists and has not expired.
    pub fn find_valid(token: &str) -> Result<Option<Self>, CustomError> {
        let mut conn = database::connection()?;
        Ok(password_reset_token::table
            .filter(password_reset_token::reset_token.eq(token))
            .filter(password_reset_token::expires_on.gt(Utc::now().naive_utc()))
            .first(&mut conn)
            .optional()?)
    }

    pub fn delete(id: Uuid) -> Result<usize, CustomError> {
        let mut conn = database::connection()?;
        Ok(diesel::delete(password_reset_token::table.find(id)).execute(&mut conn)?)
    }
}
