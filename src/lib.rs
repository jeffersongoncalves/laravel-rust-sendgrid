//! SendGrid v3 API client for Laravel for Rust: send mail (plain, HTML or dynamic templates),
//! marketing contacts and campaigns, stats, bounces, spam reports and email validation.

use std::fmt;

use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;
use laravel::http::client::{self, PendingRequest};
use serde_json::{Map, Value, json};

/// Package config, read from `SENDGRID_*` env vars.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SendgridConfig {
    /// `SENDGRID_API_KEY`.
    pub api_key: String,
    /// Default sender. `SENDGRID_FROM_EMAIL`.
    pub from_email: String,
    /// `SENDGRID_FROM_NAME`.
    pub from_name: String,
    /// `SENDGRID_BASE_URL`, default `https://api.sendgrid.com/v3`.
    pub base_url: String,
}

impl Default for SendgridConfig {
    fn default() -> Self {
        Self {
            api_key: String::new(),
            from_email: String::new(),
            from_name: String::new(),
            base_url: "https://api.sendgrid.com/v3".into(),
        }
    }
}

/// A failed call: a non-2xx answer (with SendGrid's first error message and the full body) or
/// a transport failure.
#[derive(Debug)]
pub enum SendgridError {
    Api {
        status: u16,
        message: String,
        body: Value,
    },
    Http(client::Error),
}

impl fmt::Display for SendgridError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Api {
                status, message, ..
            } => write!(f, "SendGrid API error ({status}): {message}"),
            Self::Http(error) => write!(f, "SendGrid request failed: {error}"),
        }
    }
}

impl std::error::Error for SendgridError {}

pub type Result<T> = std::result::Result<T, SendgridError>;

/// An email for [`Sendgrid::send`]. `to`, `cc` and `bcc` take addresses; `from`/`from_name`
/// fall back to the configured sender. With `template_id`, `text`/`html` are ignored.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Message {
    pub to: Vec<String>,
    pub cc: Vec<String>,
    pub bcc: Vec<String>,
    pub from: Option<String>,
    pub from_name: Option<String>,
    pub subject: Option<String>,
    pub text: Option<String>,
    pub html: Option<String>,
    pub template_id: Option<String>,
    pub dynamic_template_data: Option<Value>,
    pub reply_to: Option<String>,
}

impl Message {
    /// Start a message to one or more comma-separated addresses.
    #[must_use]
    pub fn to(addresses: &str) -> Self {
        Self {
            to: split(addresses),
            ..Self::default()
        }
    }

    #[must_use]
    pub fn subject(mut self, subject: impl Into<String>) -> Self {
        self.subject = Some(subject.into());
        self
    }

    #[must_use]
    pub fn text(mut self, text: impl Into<String>) -> Self {
        self.text = Some(text.into());
        self
    }

    #[must_use]
    pub fn html(mut self, html: impl Into<String>) -> Self {
        self.html = Some(html.into());
        self
    }

    #[must_use]
    pub fn template(mut self, id: impl Into<String>, data: Value) -> Self {
        self.template_id = Some(id.into());
        self.dynamic_template_data = Some(data);
        self
    }
}

fn split(addresses: &str) -> Vec<String> {
    addresses
        .split(',')
        .map(str::trim)
        .filter(|a| !a.is_empty())
        .map(str::to_owned)
        .collect()
}

fn emails(addresses: &[String]) -> Value {
    addresses
        .iter()
        .map(|email| json!({ "email": email.trim() }))
        .collect()
}

/// SendGrid client.
#[derive(Debug, Clone, Default)]
pub struct Sendgrid {
    config: SendgridConfig,
}

impl Sendgrid {
    #[must_use]
    pub fn new(config: SendgridConfig) -> Self {
        Self { config }
    }

    fn http(&self) -> PendingRequest {
        PendingRequest::new()
            .base_url(self.config.base_url.trim_end_matches('/'))
            .token(&self.config.api_key)
            .accept_json()
    }

    async fn send_request(request: PendingRequest) -> Result<Value> {
        let response = request.send().await.map_err(SendgridError::Http)?;
        let body: Value = response.json().unwrap_or(Value::Null);
        if response.failed() {
            let status = response.status().as_u16();
            let message = body["errors"][0]["message"].as_str().map_or_else(
                || format!("SendGrid API error (HTTP {status})."),
                str::to_owned,
            );
            return Err(SendgridError::Api {
                status,
                message,
                body,
            });
        }
        Ok(if body.is_null() { json!({}) } else { body })
    }

    /// `GET`; `null` query values are dropped.
    ///
    /// # Errors
    ///
    /// See [`SendgridError`].
    pub async fn get(&self, path: &str, query: Value) -> Result<Value> {
        let query: Map<String, Value> = query
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(_, v)| !v.is_null())
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        let request = self.http().get(path);
        Self::send_request(if query.is_empty() {
            request
        } else {
            request.query(query)
        })
        .await
    }

    /// # Errors
    ///
    /// See [`SendgridError`].
    pub async fn post(&self, path: &str, body: Value) -> Result<Value> {
        Self::send_request(self.http().post(path).json(body)).await
    }

    /// # Errors
    ///
    /// See [`SendgridError`].
    pub async fn put(&self, path: &str, body: Value) -> Result<Value> {
        Self::send_request(self.http().put(path).json(body)).await
    }

    /// The `/mail/send` payload for a message.
    #[must_use]
    pub fn payload(&self, message: &Message) -> Value {
        let mut personalization = json!({ "to": emails(&message.to) });
        if !message.cc.is_empty() {
            personalization["cc"] = emails(&message.cc);
        }
        if !message.bcc.is_empty() {
            personalization["bcc"] = emails(&message.bcc);
        }
        if let Some(data) = &message.dynamic_template_data {
            personalization["dynamic_template_data"] = data.clone();
        }

        let email = message
            .from
            .clone()
            .unwrap_or_else(|| self.config.from_email.clone());
        let name = message
            .from_name
            .clone()
            .unwrap_or_else(|| self.config.from_name.clone());
        let mut from = Map::new();
        if !email.is_empty() {
            from.insert("email".into(), json!(email));
        }
        if !name.is_empty() {
            from.insert("name".into(), json!(name));
        }

        let mut payload = json!({ "personalizations": [personalization], "from": from });
        if let Some(subject) = &message.subject {
            payload["subject"] = json!(subject);
        }
        if let Some(template) = &message.template_id {
            payload["template_id"] = json!(template);
        } else {
            let content: Vec<Value> = [("text/plain", &message.text), ("text/html", &message.html)]
                .into_iter()
                .filter_map(|(kind, value)| {
                    value.as_ref().map(|v| json!({ "type": kind, "value": v }))
                })
                .collect();
            if !content.is_empty() {
                payload["content"] = json!(content);
            }
        }
        if let Some(reply_to) = &message.reply_to {
            payload["reply_to"] = json!({ "email": reply_to });
        }
        payload
    }

    /// Send an email through `/mail/send`.
    ///
    /// # Errors
    ///
    /// See [`SendgridError`].
    pub async fn send(&self, message: &Message) -> Result<Value> {
        self.post("/mail/send", self.payload(message)).await
    }

    /// # Errors
    ///
    /// See [`SendgridError`].
    pub async fn validate_email(&self, email: &str) -> Result<Value> {
        self.post("/validations/email", json!({ "email": email }))
            .await
    }

    #[must_use]
    pub fn contacts(&self) -> Contacts<'_> {
        Contacts(self)
    }

    #[must_use]
    pub fn campaigns(&self) -> Campaigns<'_> {
        Campaigns(self)
    }

    #[must_use]
    pub fn stats(&self) -> Stats<'_> {
        Stats(self)
    }

    #[must_use]
    pub fn bounces(&self) -> Suppressions<'_> {
        Suppressions(self, "/suppression/bounces")
    }

    #[must_use]
    pub fn spam_reports(&self) -> Suppressions<'_> {
        Suppressions(self, "/suppression/spam_reports")
    }
}

/// Marketing contacts.
pub struct Contacts<'a>(&'a Sendgrid);

#[allow(clippy::missing_errors_doc)]
impl Contacts<'_> {
    pub async fn list(&self) -> Result<Value> {
        self.0.get("/marketing/contacts", Value::Null).await
    }
    pub async fn add(
        &self,
        email: &str,
        first_name: Option<&str>,
        last_name: Option<&str>,
        list_ids: Option<&[&str]>,
    ) -> Result<Value> {
        let mut contact = json!({ "email": email });
        if let Some(first) = first_name {
            contact["first_name"] = json!(first);
        }
        if let Some(last) = last_name {
            contact["last_name"] = json!(last);
        }
        let mut body = json!({ "contacts": [contact] });
        if let Some(lists) = list_ids {
            body["list_ids"] = json!(lists);
        }
        self.0.put("/marketing/contacts", body).await
    }
    /// SGQL query, e.g. `email LIKE 'ada%'`.
    pub async fn search(&self, query: &str) -> Result<Value> {
        self.0
            .post("/marketing/contacts/search", json!({ "query": query }))
            .await
    }
}

/// Marketing campaigns.
pub struct Campaigns<'a>(&'a Sendgrid);

#[allow(clippy::missing_errors_doc)]
impl Campaigns<'_> {
    pub async fn list(&self, page_size: Option<u32>) -> Result<Value> {
        self.0
            .get("/marketing/campaigns", json!({ "page_size": page_size }))
            .await
    }
    pub async fn get(&self, id: &str) -> Result<Value> {
        self.0
            .get(&format!("/marketing/campaigns/{id}"), Value::Null)
            .await
    }
}

/// Global email statistics.
pub struct Stats<'a>(&'a Sendgrid);

#[allow(clippy::missing_errors_doc)]
impl Stats<'_> {
    /// Dates as `YYYY-MM-DD`.
    pub async fn get(&self, start_date: Option<&str>, end_date: Option<&str>) -> Result<Value> {
        self.0
            .get(
                "/stats",
                json!({ "start_date": start_date, "end_date": end_date }),
            )
            .await
    }
}

/// A suppression list (bounces or spam reports).
pub struct Suppressions<'a>(&'a Sendgrid, &'static str);

#[allow(clippy::missing_errors_doc)]
impl Suppressions<'_> {
    /// Times are Unix timestamps.
    pub async fn list(
        &self,
        start_time: Option<i64>,
        end_time: Option<i64>,
        limit: Option<u32>,
    ) -> Result<Value> {
        self.0
            .get(
                self.1,
                json!({ "start_time": start_time, "end_time": end_time, "limit": limit }),
            )
            .await
    }
}

/// Reads `SENDGRID_*` env vars and registers a shared [`Sendgrid`] client.
pub struct SendgridServiceProvider;

impl ServiceProvider for SendgridServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        let defaults = SendgridConfig::default();
        config.set(SendgridConfig {
            api_key: env.get("SENDGRID_API_KEY").unwrap_or_default(),
            from_email: env.get("SENDGRID_FROM_EMAIL").unwrap_or_default(),
            from_name: env.get("SENDGRID_FROM_NAME").unwrap_or_default(),
            base_url: env.get("SENDGRID_BASE_URL").unwrap_or(defaults.base_url),
        });
    }

    fn register(&self, app: &mut Registrar) {
        let config = app.config().section::<SendgridConfig>().clone();
        app.instance(Sendgrid::new(config));
    }
}
