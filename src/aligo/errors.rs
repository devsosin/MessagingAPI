use thiserror::Error;

use crate::errors::ErrorKind;

/// Why an Aligo call failed. `?` lifts it into [`crate::Error`].
#[derive(Error, Debug)]
#[non_exhaustive]
pub enum Error {
    /// A required environment variable is missing or empty; holds its name.
    #[error("configuration missing: {0}")]
    Config(&'static str),
    /// The input was rejected before anything was sent.
    #[error("invalid {field}: {reason}")]
    InvalidInput {
        /// The input at fault, e.g. `messages`.
        field: &'static str,
        /// What is wrong with it.
        reason: &'static str,
    },
    /// The request failed in transport. For a send, only a connection that never opened ends up
    /// here, so nothing went out; any other transport failure is an unknown outcome.
    #[error("transport error: {0}")]
    Transport(#[source] reqwest::Error),
    /// Aligo refused the request: it answered with a `result_code` other than `1`.
    #[error("refused ({kind:?}, result_code {code}): {message}")]
    Refused {
        /// What the refusal is about, classified from Aligo's message.
        kind: ErrorKind,
        /// Aligo's `result_code`.
        code: i64,
        /// Aligo's message.
        message: String,
    },
}

impl Error {
    /// What kind of failure this is.
    pub fn kind(&self) -> ErrorKind {
        match self {
            Self::Config(_) => ErrorKind::Config,
            Self::InvalidInput { .. } => ErrorKind::InvalidInput,
            Self::Transport(_) => ErrorKind::Upstream,
            Self::Refused { kind, .. } => *kind,
        }
    }

    /// Worth retrying automatically (only [`ErrorKind::Upstream`]).
    pub fn is_transient(&self) -> bool {
        self.kind().is_transient()
    }
}
