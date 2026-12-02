use serde::Deserialize;

use crate::types::{Failure, FailureKind};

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
    pub(super) fn into_failure(self, status: u16) -> Failure {
        let detail = format!("{} {}", self.error_code, self.error_message)
            .trim()
            .to_owned();
        let kind = match status {
            401 | 403 if crate::types::mentions_ip(&detail) => FailureKind::IpNotAllowed,
            401 | 403 => FailureKind::AuthFailed,
            _ => FailureKind::from_message(&detail),
        };
        Failure::new(kind, detail)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn forbidden_is_ip_only_for_the_ip_word() {
        let failure = |msg: &str| {
            ErrorResponse {
                error_code: "X".into(),
                error_message: msg.into(),
            }
            .into_failure(403)
            .kind()
        };
        assert_eq!(
            failure("invalid recipient description"),
            FailureKind::AuthFailed
        );
        assert_eq!(failure("IP is not allowed"), FailureKind::IpNotAllowed);
    }

    #[test]
    fn error_answers_map_to_failures() {
        let error = |status, body: serde_json::Value| {
            serde_json::from_value::<ErrorResponse>(body)
                .unwrap()
                .into_failure(status)
        };
        let ip = error(
            403,
            json!({ "errorCode": "Forbidden", "errorMessage": "허용되지 않은 IP" }),
        );
        assert_eq!(ip.kind(), FailureKind::IpNotAllowed);
        let auth = error(
            401,
            json!({ "errorCode": "InvalidApiKey", "errorMessage": "" }),
        );
        assert_eq!(auth.kind(), FailureKind::AuthFailed);
        let money = error(
            400,
            json!({ "errorCode": "NotEnoughBalance", "errorMessage": "잔액이 부족합니다" }),
        );
        assert_eq!(money.kind(), FailureKind::LowBalance);
    }
}
