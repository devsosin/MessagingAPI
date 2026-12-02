use thiserror::Error;

use crate::errors::ErrorKind;

/// Why an email call failed. `?` lifts it into [`crate::Error`].
#[derive(Error, Debug)]
#[non_exhaustive]
pub enum Error {
    /// A required environment variable is missing or empty; holds its name.
    #[error("configuration missing: {0}")]
    Config(&'static str),
    /// The input was rejected before anything was sent.
    #[error("invalid {field}: {reason}")]
    InvalidInput {
        /// The input at fault, e.g. `receiver`.
        field: &'static str,
        /// What is wrong with it.
        reason: &'static str,
    },
    /// The SMTP server refused (4xx/5xx reply) or the setup failed; the message did not go out.
    #[error("SMTP error: {0}")]
    Smtp(#[from] lettre::transport::smtp::Error),
    /// The message could not be built.
    #[error("email message error: {0}")]
    Message(#[from] lettre::error::Error),
}

impl Error {
    /// What kind of failure this is; an SMTP error is [`ErrorKind::Upstream`].
    pub fn kind(&self) -> ErrorKind {
        match self {
            Self::Config(_) => ErrorKind::Config,
            Self::InvalidInput { .. } | Self::Message(_) => ErrorKind::InvalidInput,
            Self::Smtp(_) => ErrorKind::Upstream,
        }
    }

    /// Worth retrying automatically: only a 4xx SMTP reply (the server asks to try later). A 5xx
    /// reply, a TLS failure or a bad message will fail again.
    pub fn is_transient(&self) -> bool {
        matches!(self, Self::Smtp(e) if e.is_transient())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_and_input_errors_are_not_transient() {
        let input = Error::InvalidInput {
            field: "receiver",
            reason: "not an email address",
        };
        assert_eq!(input.to_string(), "invalid receiver: not an email address");
        assert_eq!(input.kind(), ErrorKind::InvalidInput);
        assert!(!input.is_transient());
        assert_eq!(Error::Config("EMAIL_SERVER").kind(), ErrorKind::Config);
        assert!(!crate::Error::from(input).is_transient());
    }
}
