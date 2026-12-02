//! HTTP transport shared by Aligo and Solapi.

use std::{error::Error, time::Duration};

use reqwest::{Client, Response};
use serde::de::DeserializeOwned;

use crate::types::{Outcome, UnknownReason};

const TIMEOUT: Duration = Duration::from_secs(20);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// The client used when the caller does not pass its own: every call is bounded by a timeout.
pub(crate) fn default_client() -> Result<Client, reqwest::Error> {
    Client::builder()
        .timeout(TIMEOUT)
        .connect_timeout(CONNECT_TIMEOUT)
        .build()
}

/// A send whose request failed in transport. A connection that never opened sent nothing, so it is
/// the error; any other error (a timeout above all) may have reached the provider, so the outcome
/// is unknown.
pub(crate) fn send_error<T>(err: reqwest::Error) -> Result<Outcome<T>, reqwest::Error> {
    if err.is_connect() {
        Err(err)
    } else {
        Ok(Outcome::Unknown(UnknownReason::Transport(describe(&err))))
    }
}

/// Reads the body of a send the provider accepted. A body that cannot be read says nothing about
/// what went out.
pub(crate) async fn send_answer<T: DeserializeOwned>(res: Response) -> Result<T, UnknownReason> {
    res.json()
        .await
        .map_err(|err| UnknownReason::UnreadableAnswer(describe(&err)))
}

/// The error with its causes: reqwest keeps the useful part (the timeout, the JSON error) in the
/// source.
fn describe(err: &reqwest::Error) -> String {
    let mut text = err.to_string();
    let mut source = err.source();
    while let Some(cause) = source {
        text.push_str(": ");
        text.push_str(&cause.to_string());
        source = cause.source();
    }
    text
}
