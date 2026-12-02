//! Results shared by all providers.

use std::fmt;

/// Outcome of a send that was not refused. A refusal is an `Err`, so `?` can never swallow an
/// `Unknown`. The enum stays exhaustive on purpose: a third state must break every `match`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome<T> {
    /// The provider accepted the request.
    Sent(T),
    /// The request may have reached the provider, but nothing tells what went out; never retry it
    /// automatically, or the receiver may get the message twice.
    Unknown(UnknownReason),
}

/// Why a send's outcome is unknown. The message may have gone out in every case.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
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
