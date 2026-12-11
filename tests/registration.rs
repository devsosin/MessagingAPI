//! Webhook registration management against a local server (no provider network). The answers are
//! shaped after the Solapi doc's registration example; list, update and delete answers are not in
//! the doc, so those tests also cover the lenient shapes.
#![cfg(feature = "solapi")]

use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::mpsc,
    thread,
    time::Duration,
};

use messaging::{
    ErrorKind,
    solapi::{
        Error, Solapi,
        config::SolapiConfig,
        types::{WebhookEvent, WebhookStatus, WebhookUpdate, generate_webhook_secret},
    },
    types::Outcome,
};

const HOOK: &str = r#"{"webhookId":"WH01WH250321AB","eventId":"SINGLE-REPORT","url":"https://example.com/hook","status":"ACTIVE","dateCreated":"2026-03-21T05:00:00.000Z"}"#;
const INACTIVE: &str = r#"{"webhookId":"WH02","eventId":"GROUP-REPORT","url":"https://example.com/g","status":"INACTIVE"}"#;

/// Answers one request with `status` and `body`; hands over the whole raw request (head + body).
fn server(status: &'static str, body: &'static str) -> (Solapi, mpsc::Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let url = format!("http://{}", listener.local_addr().expect("addr"));
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept");
        stream
            .set_read_timeout(Some(Duration::from_millis(200)))
            .ok();
        let mut request = Vec::new();
        let mut buf = [0u8; 4096];
        while let Ok(n) = stream.read(&mut buf) {
            if n == 0 {
                break;
            }
            request.extend_from_slice(&buf[..n]);
        }
        tx.send(String::from_utf8_lossy(&request).into_owned()).ok();
        let res = format!(
            "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(res.as_bytes()).ok();
    });
    let solapi = SolapiConfig::new("KEY", "SECRET", "0200000000", "PF")
        .to_sender()
        .expect("client")
        .with_base_url(url);
    (solapi, rx)
}

/// A client pointed at a port nothing listens on.
fn closed() -> Solapi {
    let port = TcpListener::bind("127.0.0.1:0")
        .expect("bind")
        .local_addr()
        .expect("addr")
        .port();
    SolapiConfig::new("KEY", "SECRET", "0200000000", "PF")
        .to_sender()
        .expect("client")
        .with_base_url(format!("http://127.0.0.1:{port}"))
}

#[tokio::test]
async fn register_posts_event_url_and_secret_with_hmac_auth() {
    let (solapi, rx) = server("200 OK", HOOK);
    let out = solapi
        .register_webhook(
            &WebhookEvent::SingleReport,
            "https://example.com/hook",
            "s3cret",
        )
        .await
        .unwrap();
    let Outcome::Sent(hook) = out else {
        panic!("expected Sent");
    };
    assert_eq!(hook.webhook_id(), "WH01WH250321AB");
    assert_eq!(hook.event(), &WebhookEvent::SingleReport);
    assert_eq!(hook.url(), "https://example.com/hook");
    assert_eq!(hook.status(), &WebhookStatus::Active);
    assert_eq!(hook.date_created(), Some("2026-03-21T05:00:00.000Z"));

    let request = rx.recv().unwrap();
    assert!(request.starts_with("POST /webhook/v1/outgoing HTTP/1.1"));
    assert!(
        request
            .to_lowercase()
            .contains("authorization: hmac-sha256 apikey=key")
    );
    assert!(request.contains(r#""eventId":"SINGLE-REPORT""#));
    assert!(request.contains(r#""url":"https://example.com/hook""#));
    assert!(request.contains(r#""secret":"s3cret""#));
}

#[tokio::test]
async fn register_validates_before_sending() {
    // Nothing listens: an input error must come back without touching the network.
    let solapi = closed();
    for (url, secret, field) in [
        ("ftp://x", "s", "url"),
        ("example.com/hook", "s", "url"),
        ("https://example.com", "", "secret"),
    ] {
        let err = solapi
            .register_webhook(&WebhookEvent::SingleReport, url, secret)
            .await
            .unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidInput);
        assert!(err.to_string().contains(field), "{err}");
    }
}

#[tokio::test]
async fn register_refusal_is_an_error_and_5xx_is_unknown() {
    let (solapi, _rx) = server(
        "400 Bad Request",
        r#"{"errorCode":"ValidationError","errorMessage":"웹훅 등록 한도를 초과했습니다"}"#,
    );
    let err = solapi
        .register_webhook(&WebhookEvent::SingleReport, "https://e.com/h", "s")
        .await
        .unwrap_err();
    assert!(matches!(
        err,
        messaging::Error::Solapi(Error::Refused { .. })
    ));

    let (solapi, _rx) = server("502 Bad Gateway", "");
    let out = solapi
        .register_webhook(&WebhookEvent::SingleReport, "https://e.com/h", "s")
        .await
        .unwrap();
    assert!(matches!(out, Outcome::Unknown(_)), "may have been created");
}

#[tokio::test]
async fn register_with_an_unreadable_answer_is_unknown() {
    let (solapi, _rx) = server("200 OK", "{}");
    let out = solapi
        .register_webhook(&WebhookEvent::SingleReport, "https://e.com/h", "s")
        .await
        .unwrap();
    assert!(matches!(out, Outcome::Unknown(_)));
}

#[tokio::test]
async fn list_reads_a_bare_array_and_wrapped_arrays() {
    let bare: &'static str = Box::leak(format!("[{HOOK},{INACTIVE}]").into_boxed_str());
    let (solapi, rx) = server("200 OK", bare);
    let list = solapi.list_webhooks().await.unwrap();
    assert!(
        rx.recv()
            .unwrap()
            .starts_with("GET /webhook/v1/outgoing HTTP/1.1")
    );
    assert_eq!(list.len(), 2);
    assert_eq!(list[1].status(), &WebhookStatus::Inactive);
    assert_eq!(list[1].event(), &WebhookEvent::GroupReport);
    assert_eq!(list[1].date_created(), None);

    for key in ["webhooks", "webhookList", "list", "data"] {
        let wrapped: &'static str =
            Box::leak(format!(r#"{{"{key}":[{HOOK}],"total":1}}"#).into_boxed_str());
        let (solapi, _rx) = server("200 OK", wrapped);
        assert_eq!(solapi.list_webhooks().await.unwrap().len(), 1, "{key}");
    }
    let (solapi, _rx) = server("200 OK", r#"{"webhooks":[]}"#);
    assert!(solapi.list_webhooks().await.unwrap().is_empty());
}

#[tokio::test]
async fn list_of_an_unknown_shape_is_an_error_not_an_empty_list() {
    for body in [r#"{}"#, r#"{"something":[]}"#, r#""nope""#] {
        let (solapi, _rx) = server("200 OK", body);
        let err = solapi.list_webhooks().await.unwrap_err();
        assert!(
            matches!(err, messaging::Error::Solapi(Error::Transport(_))),
            "{body}"
        );
    }
}

#[tokio::test]
async fn update_sends_only_what_is_set_and_reads_an_optional_answer() {
    let (solapi, rx) = server("200 OK", HOOK);
    let hook = solapi
        .update_webhook(
            "WH01WH250321AB",
            &WebhookUpdate::new().status(WebhookStatus::Active),
        )
        .await
        .unwrap();
    assert_eq!(hook.unwrap().webhook_id(), "WH01WH250321AB");
    let request = rx.recv().unwrap();
    assert!(request.starts_with("PUT /webhook/v1/outgoing/WH01WH250321AB HTTP/1.1"));
    assert!(request.contains(r#""status":"ACTIVE""#));
    assert!(!request.contains("url"), "unset fields are not sent");

    let (solapi, rx) = server("200 OK", "");
    let update = WebhookUpdate::new().url("https://new.example.com/h");
    assert_eq!(solapi.update_webhook("WH1", &update).await.unwrap(), None);
    let request = rx.recv().unwrap();
    assert!(request.contains(r#""url":"https://new.example.com/h""#));
    assert!(!request.contains("status"));
}

#[tokio::test]
async fn update_and_delete_validate_input() {
    let solapi = closed();
    let nothing = solapi
        .update_webhook("WH1", &WebhookUpdate::new())
        .await
        .unwrap_err();
    assert_eq!(nothing.kind(), ErrorKind::InvalidInput);
    let bad_url = solapi
        .update_webhook("WH1", &WebhookUpdate::new().url("javascript:x"))
        .await
        .unwrap_err();
    assert_eq!(bad_url.kind(), ErrorKind::InvalidInput);
    for id in ["", "../outgoing", "WH1/x", "a b"] {
        let status = WebhookUpdate::new().status(WebhookStatus::Active);
        assert_eq!(
            solapi.update_webhook(id, &status).await.unwrap_err().kind(),
            ErrorKind::InvalidInput,
            "{id:?}"
        );
        assert_eq!(
            solapi.delete_webhook(id).await.unwrap_err().kind(),
            ErrorKind::InvalidInput,
            "{id:?}"
        );
    }
}

#[tokio::test]
async fn delete_accepts_any_2xx_and_reports_refusals() {
    for (status, body) in [("200 OK", r#"{"ok":true}"#), ("204 No Content", "")] {
        let (solapi, rx) = server(status, body);
        solapi.delete_webhook("WH1").await.unwrap();
        assert!(
            rx.recv()
                .unwrap()
                .starts_with("DELETE /webhook/v1/outgoing/WH1 HTTP/1.1")
        );
    }
    let (solapi, _rx) = server(
        "404 Not Found",
        r#"{"errorCode":"NotFound","errorMessage":"웹훅을 찾을 수 없습니다"}"#,
    );
    assert!(matches!(
        solapi.delete_webhook("WH9").await.unwrap_err(),
        messaging::Error::Solapi(Error::Refused { .. })
    ));
}

#[test]
fn unknown_events_and_statuses_are_kept() {
    let hook: messaging::solapi::types::Webhook = serde_json::from_str(
        r#"{"webhookId":"W","eventId":"NEW-EVENT","url":"https://e.com","status":"PAUSED"}"#,
    )
    .unwrap();
    assert_eq!(hook.event(), &WebhookEvent::Other("NEW-EVENT".into()));
    assert_eq!(hook.event().as_str(), "NEW-EVENT");
    assert_eq!(hook.status(), &WebhookStatus::Other("PAUSED".into()));
    assert_eq!(WebhookEvent::FaxReceive.as_str(), "FAX-RECEIVE");
}

#[test]
fn generated_secrets_are_64_hex_chars_and_differ() {
    let (a, b) = (generate_webhook_secret(), generate_webhook_secret());
    assert_eq!(a.len(), 64);
    assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
    assert_ne!(a, b);
}
