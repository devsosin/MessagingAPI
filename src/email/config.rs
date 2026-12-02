use std::str::FromStr;

use lettre::{message::Mailbox, transport::smtp::authentication::Credentials};

use super::Error;
use crate::{Result, email::EmailSender, env};

/// SMTP servers the crate knows how to reach (STARTTLS on port 587).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum EmailServer {
    /// `smtp.naver.com`.
    Naver,
    /// `smtp.gmail.com`.
    Gmail,
}

impl EmailServer {
    pub(super) fn host(self) -> &'static str {
        match self {
            Self::Naver => "smtp.naver.com",
            Self::Gmail => "smtp.gmail.com",
        }
    }
}

impl FromStr for EmailServer {
    type Err = Error;

    /// `naver` or `gmail`, any case.
    fn from_str(value: &str) -> std::result::Result<Self, Self::Err> {
        match value.trim().to_lowercase().as_str() {
            "naver" => Ok(Self::Naver),
            "gmail" => Ok(Self::Gmail),
            _ => Err(Error::InvalidInput {
                field: "server",
                reason: "unknown email server",
            }),
        }
    }
}

/// SMTP account. The username is also the sender address; the password is never shown by `Debug`.
pub struct EmailConfig {
    server: EmailServer,
    username: String,
    sender_name: String,
    password: String,
}

impl EmailConfig {
    /// Builds a config from explicit values. `username` must be an email address; it is also the From address (checked by [`EmailSender::new`]).
    pub fn new(
        server: EmailServer,
        username: impl Into<String>,
        sender_name: impl Into<String>,
        password: impl Into<String>,
    ) -> Self {
        Self {
            server,
            username: username.into(),
            sender_name: sender_name.into(),
            password: password.into(),
        }
    }

    /// `EMAIL_SERVER` (`naver` / `gmail`), `EMAIL_USERNAME`, `EMAIL_SENDER_NAME`, `EMAIL_PASSWORD`.
    ///
    /// # Errors
    ///
    /// [`Error::Config`] when a variable is missing or empty, [`Error::InvalidInput`] when `EMAIL_SERVER` is unknown.
    pub fn from_env() -> Result<Self> {
        Ok(Self::new(
            env::required("EMAIL_SERVER")
                .map_err(Error::Config)?
                .parse()?,
            env::required("EMAIL_USERNAME").map_err(Error::Config)?,
            env::required("EMAIL_SENDER_NAME").map_err(Error::Config)?,
            env::required("EMAIL_PASSWORD").map_err(Error::Config)?,
        ))
    }

    /// Builds the [`EmailSender`]; same as [`EmailSender::new`].
    ///
    /// # Errors
    ///
    /// See [`EmailSender::new`].
    pub fn to_sender(self) -> Result<EmailSender> {
        EmailSender::new(self)
    }

    pub(super) fn server(&self) -> EmailServer {
        self.server
    }

    pub(super) fn credentials(&self) -> Credentials {
        Credentials::new(self.username.clone(), self.password.clone())
    }

    /// `"Sender Name" <username>`.
    pub(super) fn sender(&self) -> std::result::Result<Mailbox, Error> {
        let address = self.username.parse().map_err(|_| Error::InvalidInput {
            field: "EMAIL_USERNAME",
            reason: "not an email address",
        })?;
        Ok(Mailbox::new(Some(self.sender_name.clone()), address))
    }
}

impl std::fmt::Debug for EmailConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EmailConfig")
            .field("server", &self.server)
            .field("username", &self.username)
            .field("sender_name", &self.sender_name)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn servers_parse_and_resolve_hosts() {
        assert_eq!("Naver".parse::<EmailServer>().unwrap(), EmailServer::Naver);
        assert_eq!(EmailServer::Gmail.host(), "smtp.gmail.com");
        assert!("daum".parse::<EmailServer>().is_err());
    }

    #[test]
    fn sender_needs_an_address_and_debug_hides_the_password() {
        let config = EmailConfig::new(EmailServer::Naver, "me@naver.com", "Tready", "secret");
        assert_eq!(
            config.sender().unwrap().to_string(),
            "Tready <me@naver.com>"
        );
        assert!(!format!("{config:?}").contains("secret"));
        let bad = EmailConfig::new(EmailServer::Naver, "me", "Tready", "secret");
        assert!(bad.sender().is_err());
    }
}
