use thiserror::Error;

/// Why a webhook request was rejected. Variants carry no request data, so the message is safe to
/// log: it never holds the secret, the signature, the body or a phone number. `?` lifts it into
/// [`crate::Error`] through [`solapi::Error::Webhook`](crate::solapi::Error::Webhook).
#[derive(Error, Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum WebhookError {
    /// The body is longer than the configured limit; nothing was read.
    #[error("webhook body too large")]
    TooLarge,
    /// No `X-Solapi-Signature` header. Solapi sends it only when the webhook has a secret.
    #[error("webhook signature header missing")]
    MissingSignature,
    /// The signature header is not `t=<unix seconds>,v1=<hex>`.
    #[error("webhook signature header malformed")]
    MalformedSignature,
    /// The signature does not match the body and secret.
    #[error("webhook signature mismatch")]
    SignatureMismatch,
    /// The signed time is further from now than the tolerance (clock skew or a replay).
    #[error("webhook timestamp outside tolerance")]
    TimestampOutOfRange,
    /// The request is authentic but is not a `SINGLE-REPORT` event.
    #[error("webhook event not supported")]
    UnsupportedEvent,
    /// The request is authentic but its body is not a JSON array of message reports.
    #[error("webhook body is not a message report list")]
    InvalidBody,
}

impl WebhookError {
    /// The HTTP status to answer with: `401` when the request cannot be trusted, `413` for an
    /// oversized body, `200` when it is authentic but unusable (log it; a retry cannot help).
    pub fn http_status(&self) -> u16 {
        match self {
            Self::TooLarge => 413,
            Self::UnsupportedEvent | Self::InvalidBody => 200,
            _ => 401,
        }
    }
}
