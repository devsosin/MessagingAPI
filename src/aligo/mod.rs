/// HTTP client with the Aligo-specific request/response plumbing.
pub mod client;
/// [`AligoConfig`]: account values and `from_env`.
pub mod config;
/// Fixed values: base URL and request limits.
pub mod constants;
/// Aligo [`Error`] type.
pub mod errors;
mod provider;
/// Request/response types: [`types::TextMessage`], [`types::SendReceipt`], [`types::Remain`].
pub mod types;

use reqwest::Client;

use crate::{Result, http};
use config::AligoConfig;
use constants::BASE_URL;

pub use errors::Error;

/// Aligo SMS/LMS/MMS client. Build it with [`AligoConfig::to_sender`](config::AligoConfig::to_sender).
///
/// Sends return `Ok(`[`Outcome::Unknown`](crate::types::Outcome::Unknown)`)` when the request may have gone out; never retry that automatically.
///
/// ```no_run
/// # async fn run() -> messaging::Result<()> {
/// use messaging::aligo::{config::AligoConfig, types::{TextMessage, TextType}};
///
/// let aligo = AligoConfig::new("user", "key", "01000000000").to_sender()?;
/// let texts = [TextMessage::new("01012345678", "안녕하세요")];
/// let outcome = aligo.send_mass(&texts, TextType::Lms).await?;
/// # Ok(()) }
/// ```
pub struct AligoAPI {
    config: AligoConfig,
    client: Client,
    base_url: String,
}

impl AligoAPI {
    /// Uses the crate's default HTTP client (with timeouts).
    ///
    /// # Errors
    ///
    /// [`Error::Transport`] when the HTTP client cannot be built.
    pub fn new(config: AligoConfig) -> Result<Self> {
        Ok(Self::with_client(
            config,
            http::default_client().map_err(Error::Transport)?,
        ))
    }

    /// Uses your own [`reqwest::Client`]; its `reqwest` major version must match this crate's.
    pub fn with_client(config: AligoConfig, client: Client) -> Self {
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
