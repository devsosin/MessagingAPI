use std::fmt;

use serde::Deserialize;
use thiserror::Error;

use super::types::StatusClass;
use crate::errors::{ErrorKind, mentions_ip};

/// Why a Solapi call failed. `?` lifts it into [`crate::Error`].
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
    /// Solapi refused the request, or every message of a send at registration.
    #[error("refused ({kind:?}): {message}")]
    Refused {
        /// What the refusal is about, classified from Solapi's message.
        kind: ErrorKind,
        /// The status code of the refused message, when the refusal came with one.
        code: Option<DeliveryCode>,
        /// Solapi's own error code and message.
        message: String,
    },
    /// A webhook request was rejected (feature `solapi-webhook`).
    #[cfg(feature = "solapi-webhook")]
    #[error(transparent)]
    Webhook(#[from] super::webhook::WebhookError),
}

impl Error {
    /// What kind of failure this is.
    pub fn kind(&self) -> ErrorKind {
        match self {
            Self::Config(_) => ErrorKind::Config,
            Self::InvalidInput { .. } => ErrorKind::InvalidInput,
            Self::Transport(_) => ErrorKind::Upstream,
            Self::Refused { kind, .. } => *kind,
            #[cfg(feature = "solapi-webhook")]
            Self::Webhook(e) => match e {
                super::webhook::WebhookError::TooLarge
                | super::webhook::WebhookError::UnsupportedEvent
                | super::webhook::WebhookError::InvalidBody => ErrorKind::InvalidInput,
                _ => ErrorKind::AuthFailed,
            },
        }
    }

    /// Worth retrying automatically (only [`ErrorKind::Upstream`]).
    pub fn is_transient(&self) -> bool {
        self.kind().is_transient()
    }
}

/// A Solapi message status code. Only codes confirmed by Solapi's documentation get a variant; the
/// rest keep their text and are never counted as success. Decisions should use [`class`](Self::class):
/// the fine-grained codes are not consistent enough to rely on.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum DeliveryCode {
    /// `2000`: accepted by Solapi.
    Accepted,
    /// `3000`: handed to the carrier, waiting for its report.
    CarrierAccepted,
    /// `4000`: received.
    Received,
    /// `3104`: the receiver does not use KakaoTalk.
    KakaoNotUser,
    /// `3107`: no KakaoTalk use within 72 hours, or alimtalk blocked.
    KakaoNotUserWithin72h,
    /// Any other code, as Solapi wrote it.
    Unknown(String),
}

impl DeliveryCode {
    /// The code as text, e.g. `"3107"`.
    pub fn code(&self) -> &str {
        match self {
            Self::Accepted => "2000",
            Self::CarrierAccepted => "3000",
            Self::Received => "4000",
            Self::KakaoNotUser => "3104",
            Self::KakaoNotUserWithin72h => "3107",
            Self::Unknown(code) => code,
        }
    }

    /// The class decisions use; same as [`StatusClass::of`].
    pub fn class(&self) -> StatusClass {
        StatusClass::of(self.code())
    }

    /// No further report will follow (not in progress).
    pub fn is_final(&self) -> bool {
        self.class() != StatusClass::InProgress
    }

    /// Received (`4000`) only; an unknown code is not a success.
    pub fn is_success(&self) -> bool {
        self.class() == StatusClass::Received
    }

    /// The reason is on the receiver's side (no KakaoTalk, alimtalk blocked).
    pub fn is_receiver_side(&self) -> bool {
        matches!(self, Self::KakaoNotUser | Self::KakaoNotUserWithin72h)
    }

    /// A failed alimtalk (`message_type` `"ATA"`) may be followed by Solapi's fallback text.
    pub fn may_fallback(&self, message_type: &str) -> bool {
        message_type == "ATA" && self.class() == StatusClass::Failed
    }
}

impl From<&str> for DeliveryCode {
    fn from(code: &str) -> Self {
        match code.trim() {
            "2000" => Self::Accepted,
            "3000" => Self::CarrierAccepted,
            "4000" => Self::Received,
            "3104" => Self::KakaoNotUser,
            "3107" => Self::KakaoNotUserWithin72h,
            other => Self::Unknown(other.to_owned()),
        }
    }
}

impl fmt::Display for DeliveryCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

/// Error body: `{ "errorCode": "…", "errorMessage": "…" }`.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ErrorResponse {
    #[serde(default)]
    error_code: String,
    #[serde(default)]
    error_message: String,
}

impl ErrorResponse {
    pub(super) fn into_error(self, status: u16) -> Error {
        let message = format!("{} {}", self.error_code, self.error_message)
            .trim()
            .to_owned();
        let kind = match status {
            401 | 403 if mentions_ip(&message) => ErrorKind::IpNotAllowed,
            401 | 403 => ErrorKind::AuthFailed,
            _ => ErrorKind::from_message(&message),
        };
        Error::Refused {
            kind,
            code: None,
            message,
        }
    }
}

/// The refusal's kind. A message status code the Solapi status table ties to the receiver number
/// decides first (`3010` 수신번호 형식 오류, `3032` 미가입자); only without one, Solapi's wording
/// does ([`ErrorKind::from_message`]).
pub(super) fn refusal_kind(code: Option<&DeliveryCode>, message: &str) -> ErrorKind {
    match code.map(DeliveryCode::code) {
        Some("3010" | "3032") => ErrorKind::InvalidNumber,
        _ => ErrorKind::from_message(message),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn forbidden_is_ip_only_for_the_ip_word() {
        let kind = |msg: &str| {
            ErrorResponse {
                error_code: "X".into(),
                error_message: msg.into(),
            }
            .into_error(403)
            .kind()
        };
        assert_eq!(kind("invalid recipient description"), ErrorKind::AuthFailed);
        assert_eq!(kind("IP is not allowed"), ErrorKind::IpNotAllowed);
    }

    #[test]
    fn error_answers_map_to_refusals() {
        let error = |status, body: serde_json::Value| {
            serde_json::from_value::<ErrorResponse>(body)
                .unwrap()
                .into_error(status)
        };
        let ip = error(
            403,
            json!({ "errorCode": "Forbidden", "errorMessage": "허용되지 않은 IP" }),
        );
        assert_eq!(ip.kind(), ErrorKind::IpNotAllowed);
        let auth = error(
            401,
            json!({ "errorCode": "InvalidApiKey", "errorMessage": "" }),
        );
        assert_eq!(auth.kind(), ErrorKind::AuthFailed);
        let money = error(
            400,
            json!({ "errorCode": "NotEnoughBalance", "errorMessage": "잔액이 부족합니다" }),
        );
        assert_eq!(money.kind(), ErrorKind::LowBalance);
        assert!(!money.is_transient());
    }

    #[test]
    fn receiver_codes_decide_before_wording() {
        for (code, text) in [("3032", "미가입자"), ("3010", "수신번호 형식 오류")] {
            let code = DeliveryCode::from(code);
            // The code wins even when the wording says something else.
            assert_eq!(
                refusal_kind(Some(&code), "알 수 없는 오류"),
                ErrorKind::InvalidNumber,
                "{text}"
            );
        }
        let other = DeliveryCode::from("3059");
        assert_eq!(refusal_kind(Some(&other), "x"), ErrorKind::Upstream);
        // No code, or an unrelated one: the wording is the fallback.
        assert_eq!(
            refusal_kind(None, "수신번호 오류"),
            ErrorKind::InvalidNumber
        );
        assert_eq!(
            refusal_kind(Some(&other), "등록되지 않은 발신번호입니다."),
            ErrorKind::Upstream
        );
    }

    #[test]
    fn known_codes_unknown_codes_and_display() {
        assert_eq!(
            DeliveryCode::from("3107"),
            DeliveryCode::KakaoNotUserWithin72h
        );
        assert_eq!(DeliveryCode::from(" 4000 "), DeliveryCode::Received);
        assert_eq!(DeliveryCode::KakaoNotUserWithin72h.to_string(), "3107");
        let odd = DeliveryCode::from("9999");
        assert_eq!(odd, DeliveryCode::Unknown("9999".into()));
        assert_eq!(odd.to_string(), "9999");
        // An unknown code is final but never a success.
        assert!(odd.is_final() && !odd.is_success());
        assert_eq!(odd.class(), StatusClass::Failed);
    }

    #[test]
    fn code_helpers() {
        assert!(!DeliveryCode::Accepted.is_final());
        assert!(!DeliveryCode::CarrierAccepted.is_final());
        assert!(DeliveryCode::Received.is_success() && DeliveryCode::Received.is_final());
        assert!(DeliveryCode::KakaoNotUser.is_receiver_side());
        assert!(!DeliveryCode::Received.is_receiver_side());
        assert!(DeliveryCode::KakaoNotUserWithin72h.may_fallback("ATA"));
        assert!(!DeliveryCode::KakaoNotUserWithin72h.may_fallback("LMS"));
        assert!(!DeliveryCode::Received.may_fallback("ATA"));
    }

    #[test]
    fn display_hides_nothing_secret_and_names_the_input() {
        let e = Error::InvalidInput {
            field: "messages",
            reason: "empty",
        };
        assert_eq!(e.to_string(), "invalid messages: empty");
        assert_eq!(e.kind(), ErrorKind::InvalidInput);
        assert_eq!(Error::Config("SOLAPI_API_KEY").kind(), ErrorKind::Config);
    }
}
