//! Webhook verification and parsing against fixed vectors (no network). The signature below was
//! computed outside this crate with Node `crypto`: key = hex(SHA1("my-secret")), message =
//! "<t>.<body>", HMAC-SHA256.
#![cfg(feature = "solapi-webhook")]

use std::time::Duration;

use messaging::{
    Error, ErrorKind,
    solapi::{
        self,
        errors::DeliveryCode,
        webhook::{
            FallbackPolicy, Merge, Resolution, SingleReport, SolapiWebhook, WebhookError,
            WebhookHeaders, merge, resolve, secret_id,
        },
    },
};

const SECRET: &str = "my-secret";
const SECRET_ID: &str = "5c5a15a8b0b3e154d77746945e563ba40100681b";
const T: i64 = 1_764_637_200;
const SIG: &str = "7db21b8f7ae1fe481154b50422e676ad04a3ae6f62ca12187440afbdea143759";
const BODY: &str = r#"[{"messageId":"M4V1","groupId":"G4V1","type":"ATA","to":"01012345678","from":"029302266","statusCode":"4000","statusMessage":"수신 완료","dateReported":"2026-12-02T01:00:05.000Z","networkCode":"90901","customFields":{"order":"42"}}]"#;

fn signed(t: i64, sig: &str) -> String {
    format!("t={t},v1={sig}")
}

fn headers<'a>(signature: Option<&'a str>, secret: Option<&'a str>) -> WebhookHeaders<'a> {
    WebhookHeaders::from_lookup(|name| match name {
        "x-solapi-signature" => signature,
        "x-solapi-secret" => secret,
        "x-solapi-event-name" => Some("SINGLE-REPORT"),
        _ => None,
    })
}

fn hook() -> SolapiWebhook {
    SolapiWebhook::new(SECRET).unwrap()
}

fn reject(hook: &SolapiWebhook, body: &str, header: &str, now: i64) -> WebhookError {
    hook.verify_at(body.as_bytes(), &headers(Some(header), None), now)
        .unwrap_err()
}

fn report(json: &str) -> SingleReport {
    serde_json::from_str(json).unwrap()
}

fn rep(id: &str, kind: &str, code: &str, date: &str) -> SingleReport {
    report(&format!(
        r#"{{"messageId":"{id}","groupId":"G","type":"{kind}","statusCode":"{code}","dateReported":"{date}"}}"#
    ))
}

#[test]
fn secret_id_is_sha1_hex() {
    assert_eq!(secret_id(SECRET), SECRET_ID);
}

#[test]
fn fixed_vector_verifies_and_parses() {
    let sig = signed(T, SIG);
    let reports = hook()
        .verify_and_parse_at(BODY.as_bytes(), &headers(Some(&sig), None), T + 10)
        .unwrap();
    assert_eq!(reports.len(), 1);
    let r = &reports[0];
    assert_eq!(r.message_id(), Some("M4V1"));
    assert_eq!(r.group_id(), Some("G4V1"));
    assert_eq!(r.message_type(), Some("ATA"));
    assert_eq!(*r.code(), DeliveryCode::Received);
    assert_eq!(r.network_code(), Some("90901"));
    assert_eq!(r.custom_fields().unwrap()["order"], "42");
}

#[test]
fn tampering_is_rejected() {
    let h = hook();
    let ok = signed(T, SIG);
    let flipped = BODY.replace("4000", "4001");
    assert_eq!(
        reject(&h, &flipped, &ok, T),
        WebhookError::SignatureMismatch
    );
    // Re-serialized (whitespace) body.
    let spaced = BODY.replace("\",\"", "\", \"");
    assert_eq!(reject(&h, &spaced, &ok, T), WebhookError::SignatureMismatch);
    // Changed time, same signature.
    assert_eq!(
        reject(&h, BODY, &signed(T + 1, SIG), T),
        WebhookError::SignatureMismatch
    );
    let other = SolapiWebhook::new("other").unwrap();
    assert_eq!(
        reject(&other, BODY, &ok, T),
        WebhookError::SignatureMismatch
    );
    // Odd-length and non-hex signatures.
    for bad in ["abc", "zz", ""] {
        assert_eq!(
            reject(&h, BODY, &signed(T, bad), T),
            WebhookError::SignatureMismatch
        );
    }
}

#[test]
fn malformed_and_missing_headers_are_rejected() {
    let h = hook();
    for header in ["", "v1=abcd", "t=1", "t=x,v1=ab", "garbage"] {
        assert_eq!(
            reject(&h, BODY, header, T),
            WebhookError::MalformedSignature,
            "{header}"
        );
    }
    let none = headers(None, None);
    assert_eq!(
        h.verify_at(BODY.as_bytes(), &none, T).unwrap_err(),
        WebhookError::MissingSignature
    );
}

#[test]
fn tolerance_boundary() {
    let h = hook();
    let sig = signed(T, SIG);
    let check = |now| h.verify_at(BODY.as_bytes(), &headers(Some(&sig), None), now);
    assert!(check(T + 300).is_ok());
    assert!(check(T - 300).is_ok());
    assert_eq!(
        check(T + 301).unwrap_err(),
        WebhookError::TimestampOutOfRange
    );
    assert_eq!(
        check(T - 301).unwrap_err(),
        WebhookError::TimestampOutOfRange
    );
    let wide = SolapiWebhook::new(SECRET)
        .unwrap()
        .with_tolerance(Duration::from_secs(600));
    assert!(
        wide.verify_at(BODY.as_bytes(), &headers(Some(&sig), None), T + 600)
            .is_ok()
    );
}

#[test]
fn legacy_secret_header_needs_the_option() {
    let h = headers(None, Some(SECRET_ID));
    assert_eq!(
        hook().verify_at(BODY.as_bytes(), &h, T).unwrap_err(),
        WebhookError::MissingSignature
    );
    let legacy = hook().allow_legacy_secret_header(true);
    assert!(legacy.verify_at(BODY.as_bytes(), &h, T).is_ok());
    assert_eq!(
        legacy
            .verify_at(BODY.as_bytes(), &headers(None, Some("00")), T)
            .unwrap_err(),
        WebhookError::SignatureMismatch
    );
    assert_eq!(headers(None, Some(SECRET_ID)).secret_id(), Some(SECRET_ID));
}

#[test]
fn size_is_checked_before_anything_else() {
    let small = hook().with_max_body(10);
    // No signature at all, yet the size is what is reported.
    assert_eq!(
        small
            .verify_at(BODY.as_bytes(), &headers(None, None), T)
            .unwrap_err(),
        WebhookError::TooLarge
    );
    assert_eq!(WebhookError::TooLarge.http_status(), 413);
}

#[test]
fn verify_any_returns_the_matching_position() {
    let hooks = [
        SolapiWebhook::new("a").unwrap(),
        hook(),
        SolapiWebhook::new("b").unwrap(),
    ];
    let sig = signed(T, SIG);
    let (idx, reports) =
        SolapiWebhook::verify_any_at(&hooks, BODY.as_bytes(), &headers(Some(&sig), None), T)
            .unwrap();
    assert_eq!((idx, reports.len()), (1, 1));
    let err =
        SolapiWebhook::verify_any_at(&hooks[..1], BODY.as_bytes(), &headers(Some(&sig), None), T)
            .unwrap_err();
    assert!(matches!(
        err,
        Error::Solapi(solapi::Error::Webhook(WebhookError::SignatureMismatch))
    ));
    assert_eq!(err.kind(), ErrorKind::AuthFailed);
}

#[test]
fn errors_and_debug_leak_nothing() {
    let h = hook();
    assert!(!format!("{h:?}").contains(SECRET_ID));
    assert!(!format!("{h:?}").contains(SECRET));
    for e in [
        WebhookError::SignatureMismatch,
        WebhookError::MalformedSignature,
        WebhookError::InvalidBody,
    ] {
        let text = e.to_string();
        assert!(!text.contains("01012345678") && !text.contains(SIG));
    }
    assert!(matches!(
        SolapiWebhook::new("").unwrap_err(),
        Error::Solapi(solapi::Error::InvalidInput { .. })
    ));
}

#[test]
fn parses_arrays_numbers_and_unknown_values() {
    let reports: Vec<SingleReport> = serde_json::from_str(
        r#"[
          {"messageId":"A","statusCode":3107,"type":"ATA","statusMessage":"x","networkCode":45005,"newField":1},
          {"messageId":"B","statusCode":"2000","type":"WEIRD"},
          {"messageId":"C","statusCode":"3000"},
          {"messageId":"D","statusCode":"9999"}
        ]"#,
    )
    .unwrap();
    assert_eq!(*reports[0].code(), DeliveryCode::KakaoNotUserWithin72h);
    assert_eq!(reports[0].network_code(), Some("45005"));
    assert_eq!(reports[1].message_type(), Some("WEIRD"));
    assert!(!reports[1].code().is_final() && !reports[2].code().is_final());
    // An unknown code is never a success.
    assert!(!reports[3].code().is_success());
}

#[test]
fn authentic_but_unusable_requests_get_200() {
    let h = hook();
    let sig = signed(T, SIG);
    let wrong_event = WebhookHeaders::from_lookup(|n| match n {
        "x-solapi-signature" => Some(sig.as_str()),
        "x-solapi-event-name" => Some("GROUP-REPORT"),
        _ => None,
    });
    let e = h
        .verify_and_parse_at(BODY.as_bytes(), &wrong_event, T)
        .unwrap_err();
    assert!(matches!(
        e,
        Error::Solapi(solapi::Error::Webhook(WebhookError::UnsupportedEvent))
    ));
    assert_eq!(WebhookError::UnsupportedEvent.http_status(), 200);
    assert_eq!(WebhookError::InvalidBody.http_status(), 200);
    assert_eq!(WebhookError::SignatureMismatch.http_status(), 401);
}

#[test]
fn merge_rules() {
    let applied = |held: Option<&SingleReport>, new: &SingleReport| {
        merge(held.map(SingleReport::state).as_ref(), new)
    };
    let progress = rep("M", "ATA", "3000", "2026-12-02T01:00:00Z");
    let failed = rep("M", "ATA", "3107", "2026-12-02T01:00:05Z");
    let received = rep("M", "ATA", "4000", "2026-12-02T01:00:09Z");
    assert_eq!(applied(None, &progress), Merge::Applied);
    assert_eq!(applied(Some(&progress), &failed), Merge::Applied);
    // Failed -> received is the fallback succeeding.
    assert_eq!(applied(Some(&failed), &received), Merge::Applied);
    // Redelivery.
    assert_eq!(applied(Some(&failed), &failed), Merge::Duplicate);
    // Out of order: never overwrite a later state.
    assert_eq!(applied(Some(&failed), &progress), Merge::Stale);
    assert_eq!(applied(Some(&received), &failed), Merge::Stale);
    assert_eq!(applied(Some(&received), &progress), Merge::Stale);
    // Same rank, different code: the newer date wins.
    let other = rep("M", "ATA", "3104", "2026-12-02T01:00:07Z");
    assert_eq!(applied(Some(&failed), &other), Merge::Applied);
    assert_eq!(applied(Some(&other), &failed), Merge::Stale);
    assert_eq!(
        failed.dedup_key(),
        (Some("M"), "3107", Some("2026-12-02T01:00:05Z"))
    );
}

#[test]
fn resolve_fallback_cases() {
    let policy = FallbackPolicy::default();
    let failed = rep("M", "ATA", "3107", "2026-12-02T01:00:00Z");
    let t0 = 1_796_173_200_i64; // 2026-12-02T01:00:00Z

    assert_eq!(resolve(&[], t0, &policy), Resolution::Pending);
    let progress = rep("M", "ATA", "3000", "2026-12-02T01:00:00Z");
    assert_eq!(resolve(&[progress], t0, &policy), Resolution::Pending);

    // Failure inside the grace time waits; after it, final.
    assert_eq!(
        resolve(std::slice::from_ref(&failed), t0 + 299, &policy),
        Resolution::Pending
    );
    assert_eq!(
        resolve(std::slice::from_ref(&failed), t0 + 300, &policy),
        Resolution::Failed
    );
    // No fallback configured: final at once.
    let none = FallbackPolicy {
        expected: false,
        ..policy
    };
    assert_eq!(
        resolve(std::slice::from_ref(&failed), t0, &none),
        Resolution::Failed
    );

    // Same messageId 3107 -> 4000 (either arrival order).
    let ok = rep("M", "ATA", "4000", "2026-12-02T01:00:03Z");
    let both = Resolution::Delivered { by_fallback: true };
    assert_eq!(resolve(&[failed.clone(), ok.clone()], t0, &policy), both);
    assert_eq!(resolve(&[ok.clone(), failed.clone()], t0, &policy), both);
    // Plain success.
    assert_eq!(
        resolve(&[ok], t0, &policy),
        Resolution::Delivered { by_fallback: false }
    );

    // A separate SMS message of the group.
    let sms_ok = rep("S", "SMS", "4000", "2026-12-02T01:00:04Z");
    assert_eq!(resolve(&[failed.clone(), sms_ok], t0, &policy), both);
    let sms_wait = rep("S", "LMS", "3000", "2026-12-02T01:00:04Z");
    assert_eq!(
        resolve(&[failed.clone(), sms_wait], t0 + 9999, &policy),
        Resolution::Pending
    );
    let sms_bad = rep("S", "SMS", "3010", "2026-12-02T01:00:04Z");
    assert_eq!(resolve(&[failed, sms_bad], t0, &policy), Resolution::Failed);
}
