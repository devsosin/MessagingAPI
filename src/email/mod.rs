pub mod client;
pub mod config;
pub mod constants;
pub mod errors;
mod provider;
pub mod types;

use lettre::{AsyncSmtpTransport, Tokio1Executor, message::Mailbox, transport::smtp::PoolConfig};

use crate::Result;
use config::EmailConfig;
use constants::{POOL_IDLE, POOL_SIZE, TIMEOUT};

pub use errors::Error;

pub struct EmailSender {
    sender: Mailbox,
    mailer: AsyncSmtpTransport<Tokio1Executor>,
}

impl EmailSender {
    /// Prepares a pooled STARTTLS connection to the account's SMTP server; nothing is sent yet.
    pub fn new(config: EmailConfig) -> Result<Self> {
        let mailer = AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(config.server().host())
            .map_err(Error::Smtp)?
            .credentials(config.credentials())
            .timeout(Some(TIMEOUT))
            .pool_config(
                PoolConfig::new()
                    .max_size(POOL_SIZE)
                    .idle_timeout(POOL_IDLE),
            )
            .build();
        Ok(Self {
            sender: config.sender()?,
            mailer,
        })
    }
}
