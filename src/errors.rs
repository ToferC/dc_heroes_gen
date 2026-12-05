
use actix_web::{HttpResponse, ResponseError};
use serde::Deserialize;
use std::fmt;

#[derive(Debug, Deserialize)]
pub struct CustomError {
    pub error_status_code: u16,
    pub error_message: String,
}

impl CustomError {
    pub fn new(error_status_code: u16, error_message: String) -> CustomError {
        CustomError {
            error_status_code,
            error_message,
        }
    }
}

impl fmt::Display for CustomError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&format!("{} = {}", self.error_message, self.error_status_code))
    }
}

impl From<tera::Error> for CustomError {
    fn from(error: tera::Error) -> CustomError {
        CustomError::new(500, format!("Template error: {:?}", error))
    }
}

impl From<serde_html_form::de::Error> for CustomError {
    fn from(error: serde_html_form::de::Error) -> CustomError {
        CustomError::new(400, format!("Invalid form: {}", error))
    }
}

impl From<std::io::Error> for CustomError {
    fn from(error: std::io::Error) -> CustomError {
        CustomError::new(500, format!("File error: {error}"))
    }
}

impl From<serde_json::Error> for CustomError {
    fn from(error: serde_json::Error) -> CustomError {
        CustomError::new(400, format!("Invalid character file: {error}"))
    }
}

impl ResponseError for CustomError {
    /// Bad input is reported as such; missing records and failures go to their error pages,
    /// and failures are logged.
    fn error_response(&self) -> HttpResponse {
        let page = match self.error_status_code {
            400 => return HttpResponse::BadRequest().body(self.error_message.clone()),
            404 => "/en/not_found",
            _ => {
                eprintln!("Error: {self}");
                "/en/internal_server_error"
            }
        };
        HttpResponse::Found().append_header(("Location", page)).finish()
    }
}
