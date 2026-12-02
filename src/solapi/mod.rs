/// HTTP client with the Solapi-specific request/response plumbing.
pub mod client;
/// [`SolapiConfig`]: account values and `from_env`.
pub mod config;
/// Fixed values: base URL and request limits.
pub mod constants;
/// Solapi [`Error`] type and [`errors::DeliveryCode`].
pub mod errors;
mod provider;
/// Request/response types: [`types::Alimtalk`], [`types::Delivery`], [`types::Template`], …
pub mod types;
#[cfg(feature = "solapi-webhook")]
/// Webhook receiving (feature `solapi-webhook`).
pub mod webhook;

use reqwest::Client;

use crate::{Result, http};
use config::SolapiConfig;
use constants::BASE_URL;

pub use errors::Error;

/// Solapi Kakao alimtalk client. Build it with [`SolapiConfig::to_sender`](config::SolapiConfig::to_sender).
///
/// A send returns `Ok(`[`Outcome::Sent`](crate::types::Outcome::Sent)`)` once Solapi *accepted* it, which says nothing about delivery: look the group up with [`group_messages`](Self::group_messages) and read it with [`Delivery::evaluate`](types::Delivery::evaluate). `Ok(`[`Outcome::Unknown`](crate::types::Outcome::Unknown)`)` means it may have gone out; never retry that automatically.
///
/// ```no_run
/// # async fn run() -> messaging::Result<()> {
/// use messaging::{solapi::{config::SolapiConfig, types::{Alimtalk, Delivery}}, types::Outcome};
///
/// let solapi = SolapiConfig::new("key", "secret", "01000000000", "PF_ID").to_sender()?;
/// let talks = [Alimtalk::new("01012345678", "TEMPLATE_ID", [("회원명", "홍길동")])];
/// if let Outcome::Sent(receipt) = solapi.send_alimtalks(&talks).await? {
///     let messages = solapi.group_messages(receipt.group_id()).await?;
///     let _delivery = Delivery::evaluate(&messages);
/// }
/// # Ok(()) }
/// ```
pub struct Solapi {
    config: SolapiConfig,
    client: Client,
    base_url: String,
}

impl Solapi {
    /// Uses the crate's default HTTP client (with timeouts).
    ///
    /// # Errors
    ///
    /// [`Error::Transport`] when the HTTP client cannot be built.
    pub fn new(config: SolapiConfig) -> Result<Self> {
        Ok(Self::with_client(
            config,
            http::default_client().map_err(Error::Transport)?,
        ))
    }

    /// Uses your own [`reqwest::Client`]; its `reqwest` major version must match this crate's.
    pub fn with_client(config: SolapiConfig, client: Client) -> Self {
        Self {
            config,
            client,
            base_url: BASE_URL.into(),
        }
    }

    /// Points the API at another host, e.g. a mock server in tests.
    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into().trim_end_matches('/').into();
        self
    }
}
