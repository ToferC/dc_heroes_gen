//! Email through SendGrid. SendGrid only accepts mail from a sender verified in the account
//! (Settings → Sender Authentication), so the sender comes from `EMAIL_FROM`.

use sendgrid::{Destination, Mail, SGClient};

use crate::errors::CustomError;
use crate::APP_NAME;

#[derive(Debug, Clone)]
pub struct Mailer {
    client: SGClient,
    from: String,
    /// The app's public address, for links in emails, without a trailing slash.
    pub app_url: String,
}

impl Mailer {
    pub fn new(api_key: String, from: String, app_url: &str) -> Self {
        Mailer { client: SGClient::new(api_key), from, app_url: app_url.trim_end_matches('/').to_owned() }
    }

    /// `SENDGRID_API_KEY` and `EMAIL_FROM` (required), and `APP_URL` (default
    /// `http://localhost:8080`).
    pub fn from_env() -> Self {
        let var = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("{name} must be set to send email"));
        let app_url = std::env::var("APP_URL").unwrap_or_else(|_| "http://localhost:8080".to_owned());
        Mailer::new(var("SENDGRID_API_KEY"), var("EMAIL_FROM"), &app_url)
    }

    pub async fn send(&self, to: &str, subject: &str, html: &str) -> Result<(), CustomError> {
        let mail = Mail::new()
            .add_to(Destination { address: to, name: "" })
            .add_from(&self.from)
            .add_from_name(APP_NAME)
            .add_subject(subject)
            .add_html(html)
            .add_header("x-system-generated".to_owned(), "confirmed");
        self.client.send(mail).await.map(|_| ()).map_err(|err| CustomError::new(502, err.to_string()))
    }
}
