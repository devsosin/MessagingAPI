use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use uuid::Uuid;

/// The event a webhook subscribes to. Solapi names it `eventId`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum WebhookEvent {
    /// `SINGLE-REPORT`: the result of one message. The only event [`SolapiWebhook`] parses.
    ///
    /// [`SolapiWebhook`]: crate::solapi::webhook::SolapiWebhook
    SingleReport,
    /// `GROUP-REPORT`: a send group has finished.
    GroupReport,
    /// `FAX-RECEIVE`: a fax arrived.
    FaxReceive,
    /// An event id this crate does not know, kept as Solapi wrote it.
    Other(String),
}

impl WebhookEvent {
    /// The wire name, e.g. `SINGLE-REPORT`.
    pub fn as_str(&self) -> &str {
        match self {
            Self::SingleReport => "SINGLE-REPORT",
            Self::GroupReport => "GROUP-REPORT",
            Self::FaxReceive => "FAX-RECEIVE",
            Self::Other(name) => name,
        }
    }
}

impl From<&str> for WebhookEvent {
    fn from(name: &str) -> Self {
        match name {
            "SINGLE-REPORT" => Self::SingleReport,
            "GROUP-REPORT" => Self::GroupReport,
            "FAX-RECEIVE" => Self::FaxReceive,
            other => Self::Other(other.into()),
        }
    }
}

impl Serialize for WebhookEvent {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for WebhookEvent {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(Self::from(String::deserialize(deserializer)?.as_str()))
    }
}

/// Whether Solapi delivers to a webhook. Eight failed deliveries in a row make it `Inactive`;
/// [`Solapi::update_webhook`](crate::solapi::Solapi::update_webhook) with
/// [`WebhookUpdate::status`] reactivates it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum WebhookStatus {
    /// Deliveries are sent.
    Active,
    /// Deliveries are stopped (after repeated failures, or by hand).
    Inactive,
    /// A status this crate does not know, kept as Solapi wrote it.
    Other(String),
}

impl WebhookStatus {
    /// The wire name, e.g. `ACTIVE`.
    pub fn as_str(&self) -> &str {
        match self {
            Self::Active => "ACTIVE",
            Self::Inactive => "INACTIVE",
            Self::Other(name) => name,
        }
    }
}

impl From<&str> for WebhookStatus {
    fn from(name: &str) -> Self {
        match name {
            "ACTIVE" => Self::Active,
            "INACTIVE" => Self::Inactive,
            other => Self::Other(other.into()),
        }
    }
}

impl Serialize for WebhookStatus {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for WebhookStatus {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(Self::from(String::deserialize(deserializer)?.as_str()))
    }
}

/// A webhook registered at Solapi. The secret is never returned by Solapi, so keep your own copy.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Webhook {
    webhook_id: String,
    event_id: WebhookEvent,
    url: String,
    status: WebhookStatus,
    #[serde(default)]
    date_created: Option<String>,
}

impl Webhook {
    /// Solapi's id for it (`WH…`), the key for update and delete.
    pub fn webhook_id(&self) -> &str {
        &self.webhook_id
    }

    /// The event it receives.
    pub fn event(&self) -> &WebhookEvent {
        &self.event_id
    }

    /// Where Solapi posts.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// Whether Solapi currently delivers to it.
    pub fn status(&self) -> &WebhookStatus {
        &self.status
    }

    /// When it was registered (ISO 8601).
    pub fn date_created(&self) -> Option<&str> {
        self.date_created.as_deref()
    }
}

/// What [`Solapi::update_webhook`](crate::solapi::Solapi::update_webhook) changes. Fields left
/// unset are not sent. Whether the secret can be changed is not documented, so there is no
/// setter for it: delete the webhook and register it again to rotate the secret.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct WebhookUpdate {
    #[serde(skip_serializing_if = "Option::is_none")]
    url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    status: Option<WebhookStatus>,
}

impl WebhookUpdate {
    /// An update that changes nothing yet; chain [`url`](Self::url) and [`status`](Self::status).
    pub fn new() -> Self {
        Self::default()
    }

    /// Posts to this URL from now on.
    pub fn url(mut self, url: impl Into<String>) -> Self {
        self.url = Some(url.into());
        self
    }

    /// Sets the status, e.g. [`WebhookStatus::Active`] to reactivate an `INACTIVE` webhook.
    pub fn status(mut self, status: WebhookStatus) -> Self {
        self.status = Some(status);
        self
    }

    pub(in crate::solapi) fn is_empty(&self) -> bool {
        self.url.is_none() && self.status.is_none()
    }

    pub(in crate::solapi) fn url_ref(&self) -> Option<&str> {
        self.url.as_deref()
    }
}

/// The body of a registration. `Debug` hides the secret.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(in crate::solapi) struct NewWebhook<'a> {
    event_id: &'a WebhookEvent,
    url: &'a str,
    secret: &'a str,
}

impl<'a> NewWebhook<'a> {
    pub(in crate::solapi) fn new(
        event_id: &'a WebhookEvent,
        url: &'a str,
        secret: &'a str,
    ) -> Self {
        Self {
            event_id,
            url,
            secret,
        }
    }
}

impl fmt::Debug for NewWebhook<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NewWebhook")
            .field("event_id", &self.event_id)
            .field("url", &self.url)
            .finish_non_exhaustive()
    }
}

/// The answer of `GET webhook/v1/outgoing`. The doc shows no example, so a bare array and an
/// object holding the array under `webhooks`, `webhookList`, `list` or `data` are both read; any
/// other shape is an error (never an empty list).
#[derive(Debug, Deserialize)]
#[serde(try_from = "RawList")]
pub(in crate::solapi) struct WebhookList(Vec<Webhook>);

impl WebhookList {
    pub(in crate::solapi) fn into_webhooks(self) -> Vec<Webhook> {
        self.0
    }
}

impl TryFrom<RawList> for WebhookList {
    type Error = String;

    fn try_from(raw: RawList) -> Result<Self, Self::Error> {
        match raw {
            RawList::Bare(list) => Ok(Self(list)),
            RawList::Wrapped(w) => w
                .webhooks
                .or(w.webhook_list)
                .or(w.list)
                .or(w.data)
                .map(Self)
                .ok_or_else(|| {
                    "webhook list: expected an array, or an object with a `webhooks`, \
                     `webhookList`, `list` or `data` array"
                        .into()
                }),
        }
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RawList {
    Bare(Vec<Webhook>),
    Wrapped(WrappedList),
}

#[derive(Deserialize)]
struct WrappedList {
    webhooks: Option<Vec<Webhook>>,
    #[serde(rename = "webhookList")]
    webhook_list: Option<Vec<Webhook>>,
    list: Option<Vec<Webhook>>,
    data: Option<Vec<Webhook>>,
}

/// A random secret for [`Solapi::register_webhook`](crate::solapi::Solapi::register_webhook):
/// 64 hex characters from two random UUIDs (about 244 random bits). Solapi documents no length or
/// character rule for secrets; hex text is safe in every header and config format. Store it where
/// your server can read it (the same value goes to
/// [`SolapiWebhook::new`](crate::solapi::webhook::SolapiWebhook::new)); Solapi never returns it.
pub fn generate_webhook_secret() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}
