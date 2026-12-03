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
    /// What kind of failure this is:
    ///
    /// - [`ErrorKind::InvalidAddress`]: the local receiver check (`InvalidInput { field: "receiver" }`)
    ///   and an SMTP 550, 551 or 553 reply.
    /// - [`ErrorKind::InvalidSender`]: a 5xx reply whose text names the sender ("Sender address rejected").
    /// - [`ErrorKind::AuthFailed`]: SMTP 530, 534, 535 or 538 (login refused or required).
    /// - [`ErrorKind::Upstream`]: a 4xx reply (the server asks to try later).
    /// - [`ErrorKind::Rejected`]: any other SMTP error (other 5xx, TLS or setup failure).
    pub fn kind(&self) -> ErrorKind {
        match self {
            Self::Config(_) => ErrorKind::Config,
            Self::InvalidInput {
                field: "receiver", ..
            } => ErrorKind::InvalidAddress,
            Self::InvalidInput { .. } | Self::Message(_) => ErrorKind::InvalidInput,
            Self::Smtp(e) => smtp_kind(e.status().map(u16::from), &e.to_string()),
        }
    }

    /// Whether [`kind`](Self::kind) is [`ErrorKind::Upstream`]: only a 4xx SMTP reply (the server
    /// asks to try later). A 5xx reply, a TLS failure or a bad message will fail again. Retry
    /// policy is the caller's.
    pub fn is_transient(&self) -> bool {
        self.kind().is_transient()
    }
}

/// Classifies an SMTP reply. The error does not say which command was refused, so the text
/// separates a rejected sender (`MAIL FROM`) from a rejected recipient: 550 mailbox unavailable,
/// 551 user not local and 553 mailbox name not allowed are the recipient's unless the text names the sender.
fn smtp_kind(status: Option<u16>, text: &str) -> ErrorKind {
    let sender = text.to_lowercase().contains("sender");
    match status {
        Some(530 | 534 | 535 | 538) => ErrorKind::AuthFailed,
        Some(s @ 500..=599) if sender && s != 535 => ErrorKind::InvalidSender,
        Some(550 | 551 | 553) => ErrorKind::InvalidAddress,
        Some(400..=499) => ErrorKind::Upstream,
        _ => ErrorKind::Rejected,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smtp_recipient_rejections_are_invalid_address() {
        for code in [550, 551, 553] {
            assert_eq!(
                smtp_kind(Some(code), "no such user"),
                ErrorKind::InvalidAddress,
                "{code}"
            );
        }
        for code in [421, 450, 451, 452] {
            assert_eq!(
                smtp_kind(Some(code), "later"),
                ErrorKind::Upstream,
                "{code}"
            );
        }
        for code in [500, 502, 552, 554] {
            assert_eq!(smtp_kind(Some(code), "x"), ErrorKind::Rejected, "{code}");
        }
        for code in [530, 534, 535, 538] {
            assert_eq!(
                smtp_kind(Some(code), "auth"),
                ErrorKind::AuthFailed,
                "{code}"
            );
        }
        assert_eq!(smtp_kind(None, "tls"), ErrorKind::Rejected);
        assert!(!ErrorKind::InvalidAddress.is_transient());
    }

    #[test]
    fn a_rejected_sender_is_not_a_bad_recipient() {
        for code in [550, 553, 554] {
            assert_eq!(
                smtp_kind(
                    Some(code),
                    "5.7.1 Sender address rejected: not owned by user"
                ),
                ErrorKind::InvalidSender,
                "{code}"
            );
        }
        // A sender text on a 4xx stays transient; a 535 stays an auth failure.
        assert_eq!(smtp_kind(Some(451), "Sender busy"), ErrorKind::Upstream);
        assert_eq!(
            smtp_kind(Some(535), "sender login failed"),
            ErrorKind::AuthFailed
        );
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
