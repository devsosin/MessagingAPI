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
    /// What kind of failure this is. A wrong receiver is [`ErrorKind::InvalidAddress`]: the local
    /// check (`InvalidInput { field: "receiver" }`) and an SMTP 550, 551 or 553 reply. Any other
    /// SMTP error is [`ErrorKind::Upstream`].
    pub fn kind(&self) -> ErrorKind {
        match self {
            Self::Config(_) => ErrorKind::Config,
            Self::InvalidInput {
                field: "receiver", ..
            } => ErrorKind::InvalidAddress,
            Self::InvalidInput { .. } | Self::Message(_) => ErrorKind::InvalidInput,
            Self::Smtp(e) => smtp_kind(e.status().map(u16::from)),
        }
    }

    /// Worth retrying automatically: only a 4xx SMTP reply (the server asks to try later). A 5xx
    /// reply, a TLS failure or a bad message will fail again.
    pub fn is_transient(&self) -> bool {
        matches!(self, Self::Smtp(e) if e.is_transient())
    }
}

/// Recipient rejections: mailbox unavailable (550), user not local (551), mailbox name not
/// allowed (553). The error does not say which command was refused, so these codes decide.
fn smtp_kind(status: Option<u16>) -> ErrorKind {
    match status {
        Some(550 | 551 | 553) => ErrorKind::InvalidAddress,
        _ => ErrorKind::Upstream,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smtp_recipient_rejections_are_invalid_address() {
        for code in [550, 551, 553] {
            assert_eq!(smtp_kind(Some(code)), ErrorKind::InvalidAddress, "{code}");
        }
        for code in [421, 450, 451, 452, 500, 530, 552, 554] {
            assert_eq!(smtp_kind(Some(code)), ErrorKind::Upstream, "{code}");
        }
        assert_eq!(smtp_kind(None), ErrorKind::Upstream);
        assert!(!ErrorKind::InvalidAddress.is_transient());
    }

    #[test]
    fn config_and_input_errors_are_not_transient() {
        let input = Error::InvalidInput {
            field: "receiver",
            reason: "not an email address",
        };
        assert_eq!(input.to_string(), "invalid receiver: not an email address");
        assert_eq!(input.kind(), ErrorKind::InvalidAddress);
        assert!(!input.is_transient());
        let other = Error::InvalidInput {
            field: "server",
            reason: "unknown email server",
        };
        assert_eq!(other.kind(), ErrorKind::InvalidInput);
        assert_eq!(Error::Config("EMAIL_SERVER").kind(), ErrorKind::Config);
        assert!(!crate::Error::from(input).is_transient());
    }
}
