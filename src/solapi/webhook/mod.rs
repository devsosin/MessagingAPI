//! Receiving Solapi webhooks (feature `solapi-webhook`): signature check and parsing of the
//! message report (`SINGLE-REPORT`), plus helpers to apply reports idempotently.
//!
//! This crate opens no route. Your server hands over the raw body bytes and the headers; this
//! module checks them and returns typed reports. See the README for the wiring and the Solapi
//! console settings.

/// [`WebhookError`]: why a request was rejected.
pub mod errors;
/// Reports, headers and the merge/resolve helpers.
pub mod types;

use std::{
    fmt,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use hmac::{Hmac, KeyInit, Mac};
use sha1::{Digest, Sha1};
use sha2::Sha256;

use crate::{Result, env, solapi::Error};

pub use errors::WebhookError;
pub use types::{
    FallbackPolicy, Merge, ReportState, Resolution, SingleReport, WebhookHeaders, merge, resolve,
};

const EVENT: &str = "SINGLE-REPORT";
const MAX_BODY: usize = 1024 * 1024;
const TOLERANCE: Duration = Duration::from_secs(300);

/// Verifies and parses Solapi webhook requests for one secret (the one set in the Solapi console).
///
/// For several accounts pick the secret per request (e.g. from the URL path) and build the
/// verifier with it, or try candidates with [`verify_any`](Self::verify_any).
#[derive(Clone)]
pub struct SolapiWebhook {
    /// `hex(SHA1(secret))`: the HMAC key and the `X-Solapi-Secret` value.
    key: String,
    tolerance: Duration,
    max_body: usize,
    legacy_secret_header: bool,
}

impl SolapiWebhook {
    /// Uses `secret` (plain text). Defaults: 300 s time tolerance, 1 MB body limit, the legacy
    /// `X-Solapi-Secret` header refused.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidInput`] when the secret is empty.
    pub fn new(secret: &str) -> Result<Self> {
        if secret.is_empty() {
            return Err(Error::InvalidInput {
                field: "secret",
                reason: "empty",
            }
            .into());
        }
        Ok(Self {
            key: secret_id(secret),
            tolerance: TOLERANCE,
            max_body: MAX_BODY,
            legacy_secret_header: false,
        })
    }

    /// Reads the secret from `SOLAPI_WEBHOOK_SECRET`.
    ///
    /// # Errors
    ///
    /// [`Error::Config`] when it is missing or empty.
    pub fn from_env() -> Result<Self> {
        let name = "SOLAPI_WEBHOOK_SECRET";
        Self::new(&env::required(name).map_err(Error::Config)?)
    }

    /// How far the signed time may be from now (default 300 s, Solapi's own rule).
    pub fn with_tolerance(mut self, tolerance: Duration) -> Self {
        self.tolerance = tolerance;
        self
    }

    /// The longest body accepted, checked before anything is parsed (default 1 MB). Keep your
    /// server's own limit at or above Solapi's "Maximum Size" setting.
    pub fn with_max_body(mut self, bytes: usize) -> Self {
        self.max_body = bytes;
        self
    }

    /// Accepts a request with only the legacy `X-Solapi-Secret` header (no signature). That value
    /// is the same on every request, so it cannot stop tampering or replays: use it only while the
    /// console cannot send signatures.
    pub fn allow_legacy_secret_header(mut self, allow: bool) -> Self {
        self.legacy_secret_header = allow;
        self
    }

    /// Checks the request, then parses it, using the system clock.
    ///
    /// # Errors
    ///
    /// [`Error::Webhook`] with the reason; answer with [`WebhookError::http_status`].
    pub fn verify_and_parse(
        &self,
        body: &[u8],
        headers: &WebhookHeaders<'_>,
    ) -> Result<Vec<SingleReport>> {
        self.verify_and_parse_at(body, headers, unix_now())
    }

    /// Like [`verify_and_parse`](Self::verify_and_parse) with the clock (Unix seconds) given.
    ///
    /// # Errors
    ///
    /// [`Error::Webhook`] with the reason.
    pub fn verify_and_parse_at(
        &self,
        body: &[u8],
        headers: &WebhookHeaders<'_>,
        now_unix: i64,
    ) -> Result<Vec<SingleReport>> {
        self.verify_at(body, headers, now_unix)
            .map_err(Error::Webhook)?;
        Ok(parse(body, headers)?)
    }

    /// Tries each verifier in turn (candidate secrets) and returns the position of the one that
    /// accepts the request together with its reports. Rejects when none does; the error is the
    /// first candidate's.
    ///
    /// # Errors
    ///
    /// [`Error::Webhook`] when no candidate accepts; [`Error::InvalidInput`] for an empty list.
    pub fn verify_any(
        hooks: &[Self],
        body: &[u8],
        headers: &WebhookHeaders<'_>,
    ) -> Result<(usize, Vec<SingleReport>)> {
        Self::verify_any_at(hooks, body, headers, unix_now())
    }

    /// Like [`verify_any`](Self::verify_any) with the clock (Unix seconds) given.
    ///
    /// # Errors
    ///
    /// See [`verify_any`](Self::verify_any).
    pub fn verify_any_at(
        hooks: &[Self],
        body: &[u8],
        headers: &WebhookHeaders<'_>,
        now_unix: i64,
    ) -> Result<(usize, Vec<SingleReport>)> {
        let mut first = None;
        for (i, hook) in hooks.iter().enumerate() {
            match hook.verify_at(body, headers, now_unix) {
                Ok(()) => return Ok((i, parse(body, headers)?)),
                Err(e) => {
                    first.get_or_insert(e);
                }
            }
        }
        Err(first
            .map(Error::Webhook)
            .unwrap_or(Error::InvalidInput {
                field: "secrets",
                reason: "empty",
            })
            .into())
    }

    /// Checks size and authenticity only, without parsing.
    ///
    /// # Errors
    ///
    /// The [`WebhookError`] naming the reason.
    pub fn verify_at(
        &self,
        body: &[u8],
        headers: &WebhookHeaders<'_>,
        now_unix: i64,
    ) -> std::result::Result<(), WebhookError> {
        if body.len() > self.max_body {
            return Err(WebhookError::TooLarge);
        }
        if let Some(header) = headers.signature() {
            return self.check_signature(header, body, now_unix);
        }
        match headers.secret_id() {
            Some(given) if self.legacy_secret_header => {
                if constant_time_eq(given.as_bytes(), self.key.as_bytes()) {
                    Ok(())
                } else {
                    Err(WebhookError::SignatureMismatch)
                }
            }
            _ => Err(WebhookError::MissingSignature),
        }
    }

    fn check_signature(
        &self,
        header: &str,
        body: &[u8],
        now_unix: i64,
    ) -> std::result::Result<(), WebhookError> {
        let mut time = None;
        let mut candidates = Vec::new();
        for part in header.split(',') {
            match part.trim().split_once('=') {
                Some(("t", t)) => time = t.parse::<i64>().ok(),
                Some(("v1", v)) => candidates.push(v),
                _ => {}
            }
        }
        let (Some(time), false) = (time, candidates.is_empty()) else {
            return Err(WebhookError::MalformedSignature);
        };
        let Ok(mac) = Hmac::<Sha256>::new_from_slice(self.key.as_bytes()) else {
            return Err(WebhookError::SignatureMismatch);
        };
        let mac = mac.chain_update(format!("{time}.")).chain_update(body);
        // `verify_slice` compares in constant time.
        if !candidates
            .iter()
            .filter_map(|v| from_hex(v))
            .any(|sig| mac.clone().verify_slice(&sig).is_ok())
        {
            return Err(WebhookError::SignatureMismatch);
        }
        if now_unix.abs_diff(time) > self.tolerance.as_secs() {
            return Err(WebhookError::TimestampOutOfRange);
        }
        Ok(())
    }
}

impl fmt::Debug for SolapiWebhook {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SolapiWebhook")
            .field("tolerance", &self.tolerance)
            .field("max_body", &self.max_body)
            .field("legacy_secret_header", &self.legacy_secret_header)
            .finish_non_exhaustive()
    }
}

/// `hex(SHA1(secret))`: the value Solapi sends as `X-Solapi-Secret` and the signing key. Use it to
/// index candidate secrets by [`WebhookHeaders::secret_id`]; never log or store it with the body.
pub fn secret_id(secret: &str) -> String {
    Sha1::digest(secret.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn parse(
    body: &[u8],
    headers: &WebhookHeaders<'_>,
) -> std::result::Result<Vec<SingleReport>, Error> {
    if headers.event().is_some_and(|e| e != EVENT) {
        return Err(WebhookError::UnsupportedEvent.into());
    }
    serde_json::from_slice(body).map_err(|_| WebhookError::InvalidBody.into())
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

fn from_hex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) || !text.is_ascii() {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok())
        .collect()
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |acc, (x, y)| acc | (x ^ y)) == 0
}
