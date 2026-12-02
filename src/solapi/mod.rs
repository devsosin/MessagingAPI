pub mod client;
pub mod config;
pub mod constants;
pub mod errors;
mod provider;
pub mod types;

use reqwest::Client;

use crate::{Result, http};
use config::SolapiConfig;
use constants::BASE_URL;

pub use errors::Error;

pub struct Solapi {
    config: SolapiConfig,
    client: Client,
    base_url: String,
}

impl Solapi {
    /// Uses the crate's default HTTP client (with timeouts).
    pub fn new(config: SolapiConfig) -> Result<Self> {
        Ok(Self::with_client(
            config,
            http::default_client().map_err(Error::Transport)?,
        ))
    }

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
