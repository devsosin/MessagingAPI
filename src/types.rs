//! Results shared by the HTTP providers (Aligo, Solapi).

use std::fmt;

/// Why a provider refused a request or could not be reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureKind {
    LowBalance,
    AuthFailed,
    IpNotAllowed,
    InvalidNumber,
    /// The provider or the network had a problem; nothing points at the request itself.
    Upstream,
}

impl FailureKind {
    /// Classifies a provider error message (Korean or English).
    pub(crate) fn from_message(message: &str) -> Self {
        let m = message.to_lowercase();
        // Specific causes first; `ip` is the weakest signal, so it goes last.
        if m.contains("인증")
            || has_word(&m, "key")
            || m.contains("signature")
            || m.contains("unauthorized")
        {
            Self::AuthFailed
        } else if m.contains("잔액")
            || m.contains("포인트")
            || m.contains("balance")
            || m.contains("충전")
        {
            Self::LowBalance
        } else if m.contains("수신")
            || m.contains("번호")
            || m.contains("receiver")
            || m.contains("invalid to")
        {
            Self::InvalidNumber
        } else if mentions_ip(message) {
            Self::IpNotAllowed
        } else {
            Self::Upstream
        }
    }

    /// Worth retrying automatically: the provider or the network had a moment.
    pub fn is_transient(self) -> bool {
        self == Self::Upstream
    }
}

/// A refusal or a failed call, with the provider's own message for diagnostics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    kind: FailureKind,
    detail: String,
}

impl Failure {
    pub(crate) fn new(kind: FailureKind, detail: impl Into<String>) -> Self {
        Self {
            kind,
            detail: detail.into(),
        }
    }

    /// Classifies the provider message with [`FailureKind::from_message`] and keeps it as the detail.
    pub(crate) fn from_message(message: &str) -> Self {
        Self::new(FailureKind::from_message(message), message)
    }

    pub(crate) fn upstream(detail: impl Into<String>) -> Self {
        Self::new(FailureKind::Upstream, detail)
    }

    pub fn kind(&self) -> FailureKind {
        self.kind
    }

    pub fn detail(&self) -> &str {
        &self.detail
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}: {}", self.kind, self.detail)
    }
}

/// Outcome of a send. `Unknown` = the request may have reached the provider, but there is no answer
/// to tell what went out; never retry it automatically, or the receiver may get the message twice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome<T> {
    Sent(T),
    Failed(Failure),
    Unknown(UnknownReason),
}

/// Why a send's outcome is unknown. The message may have gone out in every case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnknownReason {
    /// The request failed after it may have reached the provider (a timeout above all).
    Transport(String),
    /// The provider answered with success, but the answer could not be read.
    UnreadableAnswer(String),
    /// The answer was read but carried no group id to look the delivery up with (Solapi).
    NoGroupId,
}

impl fmt::Display for UnknownReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UnknownReason::Transport(detail) => write!(f, "no answer: {detail}"),
            UnknownReason::UnreadableAnswer(detail) => write!(f, "unreadable answer: {detail}"),
            UnknownReason::NoGroupId => f.write_str("answer without a group id"),
        }
    }
}

/// True when `word` (lowercase ASCII) is not glued to other ASCII letters ("tip", "recipient" don't count).
fn has_word(lowercase: &str, word: &str) -> bool {
    lowercase.match_indices(word).any(|(i, _)| {
        let before = lowercase[..i].chars().next_back();
        let after = lowercase[i + word.len()..].chars().next();
        !before.is_some_and(|c| c.is_ascii_alphabetic())
            && !after.is_some_and(|c| c.is_ascii_alphabetic())
    })
}

/// The message names an IP address problem ("IP", not "recipient").
pub(crate) fn mentions_ip(message: &str) -> bool {
    has_word(&message.to_lowercase(), "ip")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn substrings_inside_words_are_not_classified() {
        for m in [
            "Invalid recipient",
            "description required",
            "tip",
            "keyword monkey",
        ] {
            assert_eq!(FailureKind::from_message(m), FailureKind::Upstream, "{m}");
        }
        assert_eq!(
            FailureKind::from_message("IP not allowed"),
            FailureKind::IpNotAllowed
        );
        assert_eq!(
            FailureKind::from_message("invalid api key"),
            FailureKind::AuthFailed
        );
    }

    #[test]
    fn specific_causes_win_over_ip() {
        assert_eq!(
            FailureKind::from_message("IP 확인 후 잔액이 부족합니다"),
            FailureKind::LowBalance
        );
    }

    #[test]
    fn provider_messages_map_to_failure_kinds() {
        assert_eq!(
            FailureKind::from_message("등록되지 않은 IP 입니다"),
            FailureKind::IpNotAllowed
        );
        assert_eq!(
            FailureKind::from_message("인증오류입니다.-API Key"),
            FailureKind::AuthFailed
        );
        assert_eq!(
            FailureKind::from_message("잔액이 부족합니다"),
            FailureKind::LowBalance
        );
        assert_eq!(
            FailureKind::from_message("수신번호 오류"),
            FailureKind::InvalidNumber
        );
        assert_eq!(
            FailureKind::from_message("알 수 없는 오류"),
            FailureKind::Upstream
        );
        assert!(FailureKind::Upstream.is_transient());
        assert!(!FailureKind::AuthFailed.is_transient());
    }
}
