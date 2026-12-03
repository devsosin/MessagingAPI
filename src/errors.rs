//! The crate's error: every provider's error behind one type, so a caller handles refusals,
//! configuration and transport problems with a single `?`.

use thiserror::Error;

/// Why a call failed, coarse enough to act on without reading provider messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ErrorKind {
    /// The account has no balance or points left.
    LowBalance,
    /// The credentials were refused.
    AuthFailed,
    /// The calling IP is not on the provider's allow list.
    IpNotAllowed,
    /// The receiver number was refused (SMS, alimtalk).
    InvalidNumber,
    /// The receiver email address is wrong: it failed the local check, or the SMTP server
    /// rejected the recipient (550, 551, 553). The email counterpart of [`InvalidNumber`](Self::InvalidNumber).
    InvalidAddress,
    /// The provider or the network had a problem; nothing points at the request itself.
    Upstream,
    /// A required setting is missing; nothing was sent.
    Config,
    /// The input was rejected before anything was sent.
    InvalidInput,
}

impl ErrorKind {
    /// Classifies a provider error message (Korean or English). Only a fallback for refusals that
    /// carry no code the crate knows. A bare "번호" is not enough: "발신번호" and "템플릿 번호"
    /// are not the receiver.
    #[cfg(any(feature = "aligo", feature = "solapi"))]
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
        } else if m.contains("수신번호")
            || m.contains("수신자")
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

    /// A pure classification: true for [`Upstream`](Self::Upstream) (the provider or the network
    /// had a moment), false for everything the caller has to fix first.
    ///
    /// The crate never retries and sets no retry policy (count, delay, give-up): it attempts the
    /// send once and returns the classified error. Whether and how to retry is the caller's
    /// decision. A send whose outcome is unknown is `Ok(Outcome::Unknown)`, never an error, so
    /// retrying an `Err` cannot double-send; never retry an `Unknown` automatically.
    pub fn is_transient(self) -> bool {
        self == Self::Upstream
    }
}

/// True when `word` (lowercase ASCII) is not glued to other ASCII letters ("tip", "recipient" don't count).
#[cfg(any(feature = "aligo", feature = "solapi"))]
fn has_word(lowercase: &str, word: &str) -> bool {
    lowercase.match_indices(word).any(|(i, _)| {
        let before = lowercase[..i].chars().next_back();
        let after = lowercase[i + word.len()..].chars().next();
        !before.is_some_and(|c| c.is_ascii_alphabetic())
            && !after.is_some_and(|c| c.is_ascii_alphabetic())
    })
}

/// The message names an IP address problem ("IP", not "recipient").
#[cfg(any(feature = "aligo", feature = "solapi"))]
pub(crate) fn mentions_ip(message: &str) -> bool {
    has_word(&message.to_lowercase(), "ip")
}

/// Any error of the enabled providers. Match the variant to reach the provider's own error, or
/// use [`kind`](Self::kind) and [`is_transient`](Self::is_transient) to stay provider-neutral.
#[derive(Error, Debug)]
#[non_exhaustive]
pub enum Error {
    /// A Solapi call failed.
    #[cfg(feature = "solapi")]
    #[error(transparent)]
    Solapi(#[from] crate::solapi::Error),
    /// An Aligo call failed.
    #[cfg(feature = "aligo")]
    #[error(transparent)]
    Aligo(#[from] crate::aligo::Error),
    /// An email call failed.
    #[cfg(feature = "email")]
    #[error(transparent)]
    Email(#[from] crate::email::Error),
}

impl Error {
    /// What kind of failure this is.
    pub fn kind(&self) -> ErrorKind {
        match *self {
            #[cfg(feature = "solapi")]
            Self::Solapi(ref e) => e.kind(),
            #[cfg(feature = "aligo")]
            Self::Aligo(ref e) => e.kind(),
            #[cfg(feature = "email")]
            Self::Email(ref e) => e.kind(),
        }
    }

    /// Whether the failure is a provider or network problem (see [`ErrorKind::is_transient`]);
    /// never a config or input error. Retry policy is the caller's.
    pub fn is_transient(&self) -> bool {
        match *self {
            #[cfg(feature = "solapi")]
            Self::Solapi(ref e) => e.is_transient(),
            #[cfg(feature = "aligo")]
            Self::Aligo(ref e) => e.is_transient(),
            #[cfg(feature = "email")]
            Self::Email(ref e) => e.is_transient(),
        }
    }
}

#[cfg(all(test, any(feature = "aligo", feature = "solapi")))]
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
            assert_eq!(ErrorKind::from_message(m), ErrorKind::Upstream, "{m}");
        }
        assert_eq!(
            ErrorKind::from_message("IP not allowed"),
            ErrorKind::IpNotAllowed
        );
        assert_eq!(
            ErrorKind::from_message("invalid api key"),
            ErrorKind::AuthFailed
        );
    }

    #[test]
    fn specific_causes_win_over_ip() {
        assert_eq!(
            ErrorKind::from_message("IP 확인 후 잔액이 부족합니다"),
            ErrorKind::LowBalance
        );
    }

    #[test]
    fn provider_messages_map_to_error_kinds() {
        assert_eq!(
            ErrorKind::from_message("등록되지 않은 IP 입니다"),
            ErrorKind::IpNotAllowed
        );
        assert_eq!(
            ErrorKind::from_message("인증오류입니다.-API Key"),
            ErrorKind::AuthFailed
        );
        assert_eq!(
            ErrorKind::from_message("잔액이 부족합니다"),
            ErrorKind::LowBalance
        );
        assert_eq!(
            ErrorKind::from_message("수신번호 오류"),
            ErrorKind::InvalidNumber
        );
        assert_eq!(
            ErrorKind::from_message("알 수 없는 오류"),
            ErrorKind::Upstream
        );
        assert!(ErrorKind::Upstream.is_transient());
        assert!(!ErrorKind::AuthFailed.is_transient());
        assert!(!ErrorKind::Config.is_transient());
    }

    #[test]
    fn only_the_receiver_is_invalid_number() {
        for m in [
            "등록되지 않은 발신번호입니다.",
            "템플릿 번호가 올바르지 않습니다",
            "invalid sender number",
        ] {
            assert_eq!(ErrorKind::from_message(m), ErrorKind::Upstream, "{m}");
        }
        for m in [
            "수신자 번호가 올바르지 않습니다",
            "Invalid To",
            "invalid receiver",
        ] {
            assert_eq!(ErrorKind::from_message(m), ErrorKind::InvalidNumber, "{m}");
        }
    }

    #[test]
    fn transient_is_upstream_only() {
        assert!(ErrorKind::Upstream.is_transient());
        for kind in [
            ErrorKind::InvalidAddress,
            ErrorKind::InvalidNumber,
            ErrorKind::LowBalance,
            ErrorKind::IpNotAllowed,
            ErrorKind::InvalidInput,
        ] {
            assert!(!kind.is_transient(), "{kind:?}");
        }
    }
}
