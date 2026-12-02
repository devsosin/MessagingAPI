/// SMTP transport helpers.
pub mod client;
/// [`EmailConfig`] and [`config::EmailServer`].
pub mod config;
/// Fixed values: timeout and pool sizes.
pub mod constants;
/// Email [`Error`] type.
pub mod errors;
mod provider;
/// [`types::Email`] and [`types::BodyType`].
pub mod types;

use lettre::{AsyncSmtpTransport, Tokio1Executor, message::Mailbox, transport::smtp::PoolConfig};

use crate::Result;
use config::EmailConfig;
use constants::{POOL_IDLE, POOL_SIZE, TIMEOUT};

pub use errors::Error;

/// SMTP email sender (STARTTLS, port 587, pooled connections). Build it with [`EmailConfig::to_sender`](config::EmailConfig::to_sender).
///
/// [`send_email`](Self::send_email) returns `Ok(`[`Outcome::Unknown`](crate::types::Outcome::Unknown)`)` when the mail may have gone out; never retry that automatically.
///
/// ```no_run
/// # async fn run() -> messaging::Result<()> {
/// use messaging::email::{config::{EmailConfig, EmailServer}, types::{BodyType, Email}};
///
/// let mailer = EmailConfig::new(EmailServer::Naver, "me@naver.com", "Sender", "password").to_sender()?;
/// let email = Email::new("to@example.com", "제목", "<b>본문</b>", BodyType::Html);
/// let outcome = mailer.send_email(&email).await?;
/// # Ok(()) }
/// ```
pub struct EmailSender {
    sender: Mailbox,
    mailer: AsyncSmtpTransport<Tokio1Executor>,
}

impl EmailSender {
    /// Prepares a pooled STARTTLS connection to the account's SMTP server; nothing is sent yet.
    ///
    /// # Errors
    ///
    /// [`Error::Smtp`] when the SMTP relay cannot be set up, [`Error::InvalidInput`] when the username is not an email address.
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
