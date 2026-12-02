use std::{collections::BTreeMap, time::Duration};

use serde::{Deserialize, Deserializer};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

use crate::{http::NumberOrText, solapi::errors::DeliveryCode, solapi::types::StatusClass};

/// The request headers the verifier reads. Build it from your framework's header map with
/// [`from_lookup`](Self::from_lookup).
#[derive(Clone, Copy, Default)]
pub struct WebhookHeaders<'a> {
    signature: Option<&'a str>,
    secret: Option<&'a str>,
    event: Option<&'a str>,
}

impl<'a> WebhookHeaders<'a> {
    /// Reads `X-Solapi-Signature`, `X-Solapi-Secret` and `X-Solapi-Event-Name` through `lookup`,
    /// which takes a lowercase header name, e.g. `|n| headers.get(n).and_then(|v| v.to_str().ok())`.
    pub fn from_lookup(lookup: impl Fn(&str) -> Option<&'a str>) -> Self {
        Self {
            signature: lookup("x-solapi-signature"),
            secret: lookup("x-solapi-secret"),
            event: lookup("x-solapi-event-name"),
        }
    }

    /// `X-Solapi-Signature` as received.
    pub(super) fn signature(&self) -> Option<&'a str> {
        self.signature
    }

    /// `X-Solapi-Event-Name`, when sent.
    pub(super) fn event(&self) -> Option<&'a str> {
        self.event
    }

    /// The `X-Solapi-Secret` value (`SHA1(secret)` in hex), to pick a candidate secret. It equals
    /// the signing key: never log or store it, and compare it in constant time.
    pub fn secret_id(&self) -> Option<&'a str> {
        self.secret
    }
}

/// One `SINGLE-REPORT` entry: the result of one message.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SingleReport {
    #[serde(default)]
    message_id: Option<String>,
    #[serde(default)]
    group_id: Option<String>,
    #[serde(default, rename = "type")]
    message_type: Option<String>,
    #[serde(default)]
    to: Option<String>,
    #[serde(default)]
    from: Option<String>,
    #[serde(deserialize_with = "delivery_code")]
    status_code: DeliveryCode,
    #[serde(default)]
    status_message: String,
    #[serde(default)]
    date_processed: Option<String>,
    #[serde(default)]
    date_reported: Option<String>,
    #[serde(default)]
    date_received: Option<String>,
    #[serde(default, deserialize_with = "optional_text")]
    network_code: Option<String>,
    #[serde(default)]
    custom_fields: Option<BTreeMap<String, serde_json::Value>>,
}

impl SingleReport {
    /// Solapi message id.
    pub fn message_id(&self) -> Option<&str> {
        self.message_id.as_deref()
    }

    /// The group the message belongs to (what the send receipt returned).
    pub fn group_id(&self) -> Option<&str> {
        self.group_id.as_deref()
    }

    /// `ATA` (alimtalk), `SMS`, `LMS`, …; an unknown value is kept as is.
    pub fn message_type(&self) -> Option<&str> {
        self.message_type.as_deref()
    }

    /// Receiver number. Mask it before logging.
    pub fn to(&self) -> Option<&str> {
        self.to.as_deref()
    }

    /// Sender number.
    pub fn from(&self) -> Option<&str> {
        self.from.as_deref()
    }

    /// The status code; an unknown one is [`DeliveryCode::Unknown`] and never a success.
    pub fn code(&self) -> &DeliveryCode {
        &self.status_code
    }

    /// The status class of [`code`](Self::code).
    pub fn class(&self) -> StatusClass {
        self.status_code.class()
    }

    /// Status text Solapi gave for the code.
    pub fn status_message(&self) -> &str {
        &self.status_message
    }

    /// When Solapi finished processing (ISO 8601).
    pub fn date_processed(&self) -> Option<&str> {
        self.date_processed.as_deref()
    }

    /// When the report arrived at Solapi (ISO 8601).
    pub fn date_reported(&self) -> Option<&str> {
        self.date_reported.as_deref()
    }

    /// When the handset received it (ISO 8601).
    pub fn date_received(&self) -> Option<&str> {
        self.date_received.as_deref()
    }

    /// Carrier code, e.g. `45005` (SKT).
    pub fn network_code(&self) -> Option<&str> {
        self.network_code.as_deref()
    }

    /// The `customFields` set at send time, when Solapi returned them.
    pub fn custom_fields(&self) -> Option<&BTreeMap<String, serde_json::Value>> {
        self.custom_fields.as_ref()
    }

    /// Identifies a delivery of this report: `(messageId, statusCode, dateReported)`. Equal keys
    /// are the same report received twice.
    pub fn dedup_key(&self) -> (Option<&str>, &str, Option<&str>) {
        (
            self.message_id(),
            self.status_code.code(),
            self.date_reported(),
        )
    }

    /// What a caller stores per message to feed [`merge`] later.
    pub fn state(&self) -> ReportState {
        ReportState {
            code: self.status_code.clone(),
            date_reported: self.date_reported.clone(),
        }
    }
}

/// The last applied report of one message: what [`merge`] compares a new report with. Store the
/// code text (`code.code()`) and the date, rebuild with `DeliveryCode::from`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportState {
    /// The applied status code.
    pub code: DeliveryCode,
    /// Its `dateReported`.
    pub date_reported: Option<String>,
}

/// What a report means for the state a caller already holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Merge {
    /// The report moves the message forward: store it ([`SingleReport::state`]).
    Applied,
    /// Already seen: nothing changes.
    Duplicate,
    /// Older than the held state (out of order): ignore it, a final state is never overwritten.
    Stale,
}

/// How [`resolve`] treats a failed alimtalk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FallbackPolicy {
    /// The Solapi account sends fallback text for a failed alimtalk. Solapi's account settings
    /// decide this, not the request, so the caller says it. `false` makes a failure final at once.
    pub expected: bool,
    /// How long after the failure report to wait for fallback text before the failure is final.
    pub grace: Duration,
}

impl Default for FallbackPolicy {
    /// Fallback expected, five minutes of grace.
    fn default() -> Self {
        Self {
            expected: true,
            grace: Duration::from_secs(300),
        }
    }
}

/// What the reports of one alimtalk add up to; see [`resolve`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Resolution {
    /// Not decided: in progress, or a failure still inside the fallback grace time.
    Pending,
    /// Received; `by_fallback` when it took fallback text after a failure.
    Delivered {
        /// The alimtalk failed first and the fallback text was received.
        by_fallback: bool,
    },
    /// The alimtalk failed and no fallback text will make up for it. A later `4000` can still
    /// correct this: apply it and resolve again.
    Failed,
}

/// Compares a report for one message (`messageId`) with the state held for it (`None` if none).
///
/// A message goes in progress (`2000`/`3000`) → failed → received (`4000`). Failed → received is
/// allowed because Solapi's fallback text can still succeed after the alimtalk failed; received is
/// final. Within one rank a different code wins only when its `dateReported` is newer.
pub fn merge(current: Option<&ReportState>, incoming: &SingleReport) -> Merge {
    let Some(held) = current else {
        return Merge::Applied;
    };
    if held.code == incoming.status_code {
        return Merge::Duplicate;
    }
    let (held_rank, new_rank) = (rank(&held.code), rank(&incoming.status_code));
    if new_rank != held_rank {
        return if new_rank > held_rank {
            Merge::Applied
        } else {
            Merge::Stale
        };
    }
    // shortcut: ISO 8601 strings compared as text (Solapi writes one format); parse if that ever differs.
    if incoming.date_reported > held.date_reported {
        Merge::Applied
    } else {
        Merge::Stale
    }
}

fn rank(code: &DeliveryCode) -> u8 {
    match code.class() {
        StatusClass::InProgress => 0,
        StatusClass::Failed => 1,
        StatusClass::Received => 2,
    }
}

/// Adds up the reports of one alimtalk (one `groupId` and receiver; every report received so
/// far, in any order). `now_unix` is the caller's clock in Unix seconds.
///
/// A failure is not final while fallback text may follow: the alimtalk's own `messageId` can go
/// `3107` → `4000`, or a separate SMS/LMS message of the group can arrive. With
/// `policy.expected` the failure becomes [`Resolution::Failed`] once `policy.grace` has passed
/// since its `dateReported`. Without a parseable RFC 3339 date it stays [`Resolution::Pending`]
/// and the caller's give-up timer decides.
pub fn resolve(reports: &[SingleReport], now_unix: i64, policy: &FallbackPolicy) -> Resolution {
    // The held state per message, folded with the same rules as `merge`.
    let mut latest: BTreeMap<&str, (&SingleReport, bool)> = BTreeMap::new();
    for report in reports {
        let key = report.message_id().unwrap_or_default();
        let entry = latest.entry(key).or_insert((report, false));
        let failed_seen = entry.1 || report.class() == StatusClass::Failed;
        if merge(Some(&entry.0.state()), report) == Merge::Applied {
            entry.0 = report;
        }
        entry.1 = failed_seen;
    }
    let (fallbacks, originals): (Vec<_>, Vec<_>) = latest
        .values()
        .partition(|(r, _)| r.message_type().is_some_and(|t| t != "ATA"));
    if originals.is_empty() {
        return Resolution::Pending;
    }
    let class = |r: &&(&SingleReport, bool)| r.0.class();
    if originals
        .iter()
        .any(|r| class(r) == StatusClass::InProgress)
    {
        return Resolution::Pending;
    }
    let received =
        |list: &[&(&SingleReport, bool)]| list.iter().any(|r| class(r) == StatusClass::Received);
    if originals.iter().all(|r| class(r) == StatusClass::Received) {
        return Resolution::Delivered {
            by_fallback: originals.iter().any(|r| r.1),
        };
    }
    if received(&fallbacks) {
        return Resolution::Delivered { by_fallback: true };
    }
    if !policy.expected
        || (!fallbacks.is_empty() && fallbacks.iter().all(|r| class(r) == StatusClass::Failed))
    {
        return Resolution::Failed;
    }
    if !fallbacks.is_empty() {
        return Resolution::Pending;
    }
    let failed_at = originals
        .iter()
        .filter(|r| class(r) == StatusClass::Failed)
        .filter_map(|r| r.0.date_reported())
        .filter_map(|d| OffsetDateTime::parse(d, &Rfc3339).ok())
        .map(OffsetDateTime::unix_timestamp)
        .max();
    match failed_at {
        Some(at) if now_unix >= at.saturating_add_unsigned(policy.grace.as_secs()) => {
            Resolution::Failed
        }
        _ => Resolution::Pending,
    }
}

fn delivery_code<'de, D: Deserializer<'de>>(deserializer: D) -> Result<DeliveryCode, D::Error> {
    Ok(DeliveryCode::from(
        NumberOrText::deserialize(deserializer)?
            .into_text()
            .as_str(),
    ))
}

fn optional_text<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    Ok(Option::<NumberOrText>::deserialize(deserializer)?.map(NumberOrText::into_text))
}
