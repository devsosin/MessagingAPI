# `messaging` — public API

Consumer reference for the `messaging` crate (Kakao 알림톡 and SMS through Solapi/Aligo, email through SMTP). Everything here is `pub` and importable from another crate. Usage examples are in Rust and need an async runtime (tokio). Account values are never shown; only the environment variable **names** are listed.

Maintainers: update this file in the same change as any public API change.

- [Features](#features)
- [Results and errors](#results-and-errors)
- [Solapi](#solapi) · [Aligo](#aligo) · [Email](#email)
- [Versioning](#versioning-and-compatibility)

## Features

Every provider is behind a Cargo feature. Nothing is enabled by default.

```toml
messaging = { git = "https://github.com/devsosin/MessagingAPI", features = ["solapi"] }
# or a local checkout: messaging = { path = "../MessagingAPI", features = ["aligo", "solapi", "email"] }
```

| feature | module | provider | what it does |
|---|---|---|---|
| `solapi` | `messaging::solapi` | Solapi | Kakao 알림톡 send, delivery lookup, balance |
| `aligo` | `messaging::aligo` | Aligo | SMS/LMS, MMS (image), remaining counts |
| `email` | `messaging::email` | SMTP (naver, gmail) | email |

Always available: `messaging::errors` (`Error`, `ErrorKind`), `messaging::{Error, ErrorKind}` and `messaging::Result<T>`. `messaging::types` (`Outcome`, `UnknownReason`) exists when any provider is enabled. The top level also re-exports the entry points `messaging::{Solapi, AligoAPI, EmailSender}` (each behind its feature). TLS is rustls. All calls are `async`.

## Results and errors

```rust
pub type Result<T> = std::result::Result<T, messaging::Error>;   // messaging::Result
```

Know which shape a method returns:

| returned | meaning |
|---|---|
| `Err(Error)` | the call failed and it is **known**: missing config, invalid input, a provider refusal, a connection that never opened, an SMTP refusal. Nothing went out |
| `Ok(Outcome::Sent(..))` / `Ok(Outcome::Unknown(..))` (sends) | the request was not refused; what is known about it — see below |
| `Ok(T)` (lookups) | read-only calls: the answer |

### `Error` and `ErrorKind` (`messaging::errors`)

```rust
#[non_exhaustive]
pub enum Error { Solapi(solapi::Error), Aligo(aligo::Error), Email(email::Error) }   // variants exist per enabled feature; each has From
impl Error {
    pub fn kind(&self) -> ErrorKind;
    pub fn is_transient(&self) -> bool;     // provider/network trouble; never config or input
}   // std::error::Error, Display, Debug: `?` works in any function returning messaging::Result

#[non_exhaustive]
pub enum ErrorKind { LowBalance, AuthFailed, IpNotAllowed, InvalidNumber, Upstream, Config, InvalidInput }
impl ErrorKind { pub fn is_transient(self) -> bool }   // true only for Upstream
```

For refusals, `kind` is derived from the provider message text. `Upstream` is the catch-all (provider/network trouble, or an unrecognised message). Retrying an `Err` with `is_transient()` is the caller's decision and cannot double-send; `Ok(Outcome::Unknown)` is never safe to retry blindly.

### Provider errors (`solapi::Error`, `aligo::Error`, `email::Error`)

Each is `pub`, `#[non_exhaustive]`, implements `std::error::Error`, and has `kind()` / `is_transient()`. Also at `messaging::<provider>::errors::Error`.

| variant | when | providers |
|---|---|---|
| `Config(&'static str)` | a required env var is missing or empty (carries its name) | all |
| `InvalidInput { field, reason }` | input rejected before sending: empty batch, batch over the limit, unknown `EMAIL_SERVER`, `EMAIL_USERNAME` not an address, invalid email address | all |
| `Transport(reqwest::Error)` | HTTP client could not be built; on a send, a connection that never opened (transient); on lookups, any transport failure | solapi, aligo |
| `Refused { kind, code, message }` | the provider refused the request. Solapi: `code: Option<DeliveryCode>`; Aligo: `code: i64` (`result_code`) | solapi, aligo |
| `Smtp(lettre::transport::smtp::Error)` | the server answered 4xx/5xx, or TLS/setup failed; transient only for 4xx | email |
| `Message(lettre::error::Error)` | the email could not be built | email |

### `Outcome<T>` (`messaging::types`)

```rust
pub enum Outcome<T> { Sent(T), Unknown(UnknownReason) }   // exhaustive on purpose: a third state must break every match
```

- `Sent(receipt)`: the provider **accepted** the request. For Solapi this is acceptance only, not delivery.
- `Unknown(reason)`: the request may have reached the provider but the result is unknown. **Never retry automatically** — the receiver may get the message twice. Reconcile first (Solapi: look the group up when you have a group id; otherwise check with the provider/your own records), then decide.
- A refusal is `Err(Error)`, so `?` can never swallow an `Unknown`.

`UnknownReason` (`#[non_exhaustive]`, implements `Display`; add a `_` arm):

| variant | meaning |
|---|---|
| `Transport(String)` | failure after the request may have been sent (timeout above all; Solapi: any HTTP 5xx on a send) |
| `UnreadableAnswer(String)` | success response whose body could not be read |
| `NoGroupId` | Solapi answered but gave no group id to look up (Solapi only) |

## Solapi

Feature `solapi`. Module `messaging::solapi`.

**Env vars** for `SolapiConfig::from_env()`: `SOLAPI_API_KEY`, `SOLAPI_API_SECRET`, `SOLAPI_SENDER_NUMBER`, `SOLAPI_PF_ID`. Missing/empty → `solapi::Error::Config(name)`. The sender number must be registered with Solapi; `pf_id` is the Kakao channel id.

### Construction

```rust
// messaging::solapi::config
impl SolapiConfig {
    pub fn new(api_key: impl Into<String>, api_secret: impl Into<String>,
               sender: impl Into<String>, pf_id: impl Into<String>) -> Self;
    pub fn from_env() -> Result<Self>;
    pub fn to_sender(self) -> Result<Solapi>;      // = Solapi::new(self)
}   // Debug hides key and secret

// messaging::solapi
impl Solapi {
    pub fn new(config: SolapiConfig) -> Result<Self>;                 // default client: 20 s timeout, 5 s connect
    pub fn with_client(config: SolapiConfig, client: reqwest::Client) -> Self;
    pub fn with_base_url(self, base_url: impl Into<String>) -> Self;        // e.g. a mock server
}
```

`with_client` exposes the `reqwest::Client` type: the crate's `reqwest` major (0.13) must match yours.

### Methods on `Solapi`

| method | does |
|---|---|
| `async fn send_alimtalks(&self, messages: &[Alimtalk]) -> Result<Outcome<solapi::types::SendReceipt>>` | Sends alimtalks as one group. `Err(InvalidInput)` if empty or more than `MAX_MESSAGES` (10,000); all messages refused → `Err(Refused)`. |
| `async fn group_messages(&self, group_id: &str) -> Result<Vec<MessageStatus>>` | Status of every message in a group, Solapi's fallback texts included. Non-alphanumeric characters of `group_id` are dropped. |
| `async fn balance(&self) -> Result<Balance>` | Account balance; no side effect, usable as a connection/credential check. |
| `async fn sendable_templates(&self, query: &SendableTemplateQuery) -> Result<Vec<Template>>` | Templates that can be sent now (`GET kakao/v2/templates/sendable`): approved, not hidden/deleted. No pagination. Read-only. |
| `async fn template(&self, template_id: &str) -> Result<Template>` | One template (`GET kakao/v2/templates/:templateId`). Characters of `template_id` other than ASCII alphanumerics, `-`, `_` are dropped. Read-only. |

All items below are in `messaging::solapi::types`.

```rust
pub const MAX_MESSAGES: usize = 10_000;

impl Alimtalk {
    pub fn new<K, V>(to: impl Into<String>, template_id: impl Into<String>,
                     variables: impl IntoIterator<Item = (K, V)>) -> Self
    where K: Into<String>, V: Into<String>;
}   // variable names: `회원명` or `#{회원명}` both work

impl SendReceipt {                       // what Solapi accepted
    pub fn group_id(&self) -> &str;                // keep it: needed for group_messages
    pub fn registered(&self) -> i64;               // messages registered in the group
    pub fn refused(&self) -> &[MessageStatus];     // refused at registration
}

impl MessageStatus {                     // one message's status
    pub fn message_id(&self) -> Option<&str>;
    pub fn to(&self) -> Option<&str>;
    pub fn message_type(&self) -> Option<&str>;    // "ATA" (alimtalk), "SMS", "LMS", …
    pub fn status_code(&self) -> &str;             // raw text
    pub fn code(&self) -> DeliveryCode;            // typed
    pub fn status_message(&self) -> &str;
    pub fn is_replacement(&self) -> bool;          // true = Solapi's fallback text for a failed Kakao message
    pub fn describe(&self) -> String;              // "3107 <message>"
    pub fn class(&self) -> StatusClass;
}

#[non_exhaustive]
pub enum StatusClass { InProgress, Received, Failed }
impl StatusClass { pub fn of(code: &str) -> Self }   // 2000/3000 InProgress, 4000 Received, anything else Failed

#[non_exhaustive]
pub enum Delivery {
    InProgress,                                                        // something still pending
    Delivered,                                                         // every Kakao message received
    DeliveredByFallback { failed: Vec<MessageStatus>, fallback: Vec<MessageStatus> },
    FailedWithoutFallback { failed: Vec<MessageStatus> },              // may be temporary: fallback can appear a moment later
    Failed { failed: Vec<MessageStatus>, fallback_failed: Vec<MessageStatus> },
}
impl Delivery { pub fn evaluate(messages: &[MessageStatus]) -> Self }

impl Balance {
    pub fn balance(&self) -> f64;
    pub fn point(&self) -> f64;
}

// Kakao templates (read-only lookups; all fields optional on the wire)
#[non_exhaustive]
pub enum TemplateStatus { Pending, Inspecting, Approved, Rejected, Other(String) }
// `Other` keeps any value this crate does not know (case-sensitive original text).

impl Template {
    pub fn template_id(&self) -> &str;
    pub fn code(&self) -> Option<&str>;
    pub fn name(&self) -> &str;
    pub fn status(&self) -> &TemplateStatus;
    pub fn is_approved(&self) -> bool;
    pub fn content(&self) -> &str;                 // original text with `#{변수}` placeholders, for previews
    pub fn variable_names(&self) -> Vec<&str>;     // without `#{ }`; usable as Alimtalk::new variable keys
    pub fn buttons(&self) -> &[TemplateButton];
    pub fn channel_id(&self) -> Option<&str>;      // same value as `pf_id`
    pub fn category_code(&self) -> Option<&str>;
    pub fn message_type(&self) -> Option<&str>;
    pub fn is_hidden(&self) -> bool;
    pub fn is_deleted(&self) -> bool;
    pub fn date_created(&self) -> Option<&str>;
    pub fn date_updated(&self) -> Option<&str>;
}

impl TemplateButton {
    pub fn button_type(&self) -> Option<&str>;     // plain string, values not fully documented
    pub fn name(&self) -> Option<&str>;
    pub fn link_mobile(&self) -> Option<&str>;
    pub fn link_pc(&self) -> Option<&str>;
    pub fn link_android(&self) -> Option<&str>;
    pub fn link_ios(&self) -> Option<&str>;
    pub fn chat_extra(&self) -> Option<&str>;
    pub fn opens_outside_kakao(&self) -> Option<bool>;
}

#[derive(Default)]
pub struct SendableTemplateQuery { /* private */ }   // filters; unset/empty ones are not sent, values are URL-encoded
impl SendableTemplateQuery {
    pub fn new() -> Self;
    pub fn channel_id(self, v: impl Into<String>) -> Self;     // = pf_id
    pub fn template_id(self, v: impl Into<String>) -> Self;
    pub fn sender_key(self, v: impl Into<String>) -> Self;
    pub fn template_code(self, v: impl Into<String>) -> Self;
}
```

Template lookups need only the API key and secret. They return `Result<T>` (no `Outcome`), like the other reads. Sending does not validate variables against the template: compare `variable_names()` with your variables yourself.

```rust
let templates = solapi.sendable_templates(&SendableTemplateQuery::new().channel_id(pf_id)).await?;
for t in &templates { println!("{} {:?} {}", t.name(), t.variable_names(), t.content()); }
```

`DeliveryCode` (`messaging::solapi::errors`, `#[non_exhaustive]`, `Display`) is a message's status code as an enum:

```rust
pub enum DeliveryCode { Accepted /*2000*/, CarrierAccepted /*3000*/, Received /*4000*/,
                        KakaoNotUser /*3104*/, KakaoNotUserWithin72h /*3107*/, Unknown(String) }
impl DeliveryCode {
    pub fn code(&self) -> &str;                       // "3107"
    pub fn class(&self) -> StatusClass;               // same as StatusClass::of(code)
    pub fn is_final(&self) -> bool;                   // not in progress
    pub fn is_success(&self) -> bool;                 // Received only; an unknown code is never success
    pub fn is_receiver_side(&self) -> bool;           // no KakaoTalk / alimtalk blocked
    pub fn may_fallback(&self, message_type: &str) -> bool;   // failed "ATA": a fallback text may follow
}   // From<&str>; Refused { code } carries it when a refusal came with a status
```

Decisions use the status **class** only; the fine-grained status codes are not reliable, so use `describe()` for display/logs, not for branching. `DeliveryCode` is the typed form (see below).

### Example

```rust
use messaging::{solapi::{config::SolapiConfig, types::{Alimtalk, Delivery}}, types::Outcome};

let solapi = SolapiConfig::from_env()?.to_sender()?;
let talks = [Alimtalk::new("01012345678", "TEMPLATE_ID", [("회원명", "홍길동")])];

match solapi.send_alimtalks(&talks).await {
    Ok(Outcome::Sent(receipt)) => {
        // accepted only; check delivery later (poll until it is not InProgress)
        let messages = solapi.group_messages(receipt.group_id()).await?;
        match Delivery::evaluate(&messages) {
            Delivery::InProgress => { /* ask again later */ }
            Delivery::Delivered | Delivery::DeliveredByFallback { .. } => {}
            Delivery::FailedWithoutFallback { .. } | Delivery::Failed { .. } => { /* report */ }
            _ => {}
        }
    }
    Ok(Outcome::Unknown(reason)) => eprintln!("unknown, do not resend automatically: {reason}"),
    Err(e) if e.is_transient() => { /* known not sent: safe to retry later */ }
    Err(e) => eprintln!("{:?}: {e}", e.kind()),
}
```

Other behaviour: if all messages are refused at registration the call is `Err(Refused)`; if only some are, it is `Sent` and the refusals are in `receipt.refused()`. Send history is kept 6 months by Solapi.

## Aligo

Feature `aligo`. Module `messaging::aligo`.

**Env vars** for `AligoConfig::from_env()`: `ALIGO_USER_ID`, `ALIGO_API_KEY`, `ALIGO_SENDER_NUMBER`; optional `ALIGO_TEST` (`Y` / `y` = test mode). Aligo also requires the calling IP to be allow-listed (otherwise `Err` with `ErrorKind::IpNotAllowed`).

### Construction

```rust
// messaging::aligo::config
impl AligoConfig {
    pub fn new(user_id: impl Into<String>, api_key: impl Into<String>, sender: impl Into<String>) -> Self;
    pub fn test_mode(self, enabled: bool) -> Self;       // requests are checked, nothing sent or charged
    pub fn from_env() -> Result<Self>;
    pub fn to_sender(self) -> Result<AligoAPI>;    // = AligoAPI::new(self)
}   // Debug hides the API key

// messaging::aligo
impl AligoAPI {
    pub fn new(config: AligoConfig) -> Result<Self>;        // 20 s timeout, 5 s connect
    pub fn with_client(config: AligoConfig, client: reqwest::Client) -> Self;
    pub fn with_base_url(self, base_url: impl Into<String>) -> Self;
}
```

### Methods on `AligoAPI`

| method | does |
|---|---|
| `async fn send_mass(&self, messages: &[TextMessage], text_type: TextType) -> Result<Outcome<aligo::types::SendReceipt>>` | Up to 500 texts in one request. `Err(InvalidInput)` if empty or over 500. |
| `async fn send_image(&self, receiver: &str, message: &str, jpeg: Vec<u8>) -> Result<Outcome<SendReceipt>>` | One MMS with a JPEG attached. You supply the bytes; the crate does not download images. |
| `async fn remain(&self) -> Result<Remain>` | Remaining sendable counts; no side effect. |

Types in `messaging::aligo::types`:

```rust
pub const MAX_MASS_MESSAGES: usize = 500;
#[non_exhaustive]
pub enum TextType { Sms /* 90 bytes */, Lms /* 2,000 bytes */ }
impl TextMessage { pub fn new(receiver: impl Into<String>, body: impl Into<String>) -> Self }
impl SendReceipt {
    pub fn msg_id(&self) -> Option<&str>;
    pub fn success_count(&self) -> i64;
    pub fn error_count(&self) -> i64;
}
impl Remain { pub fn sms(&self) -> i64; pub fn lms(&self) -> i64; pub fn mms(&self) -> i64 }
```

Aligo's `SendReceipt` is a different type from Solapi's (same name, different module).

### Example

```rust
use messaging::{aligo::{config::AligoConfig, types::{TextMessage, TextType}}, types::Outcome};

let aligo = AligoConfig::from_env()?.to_sender()?;
let texts = [TextMessage::new("01012345678", "안녕하세요")];
match aligo.send_mass(&texts, TextType::Lms).await {
    Ok(Outcome::Sent(r)) => println!("ok {} / err {}", r.success_count(), r.error_count()),
    Ok(Outcome::Unknown(r)) => eprintln!("unknown, do not resend automatically: {r}"),
    Err(e) => eprintln!("{:?}: {e}", e.kind()),
}
```

## Email

Feature `email`. Module `messaging::email`. `send_email` returns `Result<Outcome<()>>`: `Err` is a known failure, `Unknown` means the mail may have gone out.

**Env vars** for `EmailConfig::from_env()`: `EMAIL_SERVER` (`naver` or `gmail`, any case), `EMAIL_USERNAME` (must be an email address; it is also the From address), `EMAIL_SENDER_NAME`, `EMAIL_PASSWORD`. Uses STARTTLS on port 587 with a pool of 5 connections and a 20 s timeout.

```rust
// messaging::email::config
#[non_exhaustive]
pub enum EmailServer { Naver, Gmail }            // implements FromStr ("naver" | "gmail"), else `email::Error::InvalidInput`
impl EmailConfig {
    pub fn new(server: EmailServer, username: impl Into<String>,
               sender_name: impl Into<String>, password: impl Into<String>) -> Self;
    pub fn from_env() -> Result<Self>;
    pub fn to_sender(self) -> Result<EmailSender>;      // = EmailSender::new(self); nothing is sent yet
}   // Debug hides the password

// messaging::email
impl EmailSender {
    pub fn new(config: EmailConfig) -> Result<Self>;
    pub async fn send_email(&self, email: &Email) -> Result<()>;   // invalid address → Err before connecting
}

// messaging::email::types
#[non_exhaustive]
pub enum BodyType { Text, Html }
impl Email {
    pub fn new(receiver_email: impl Into<String>, subject: impl Into<String>,
               body: impl Into<String>, body_type: BodyType) -> Self;
    pub fn receiver_name(self, name: impl Into<String>) -> Self;   // display name
}
```

```rust
use messaging::{email::{config::{EmailConfig, EmailServer}, types::{BodyType, Email}}, types::Outcome};

let mailer = EmailConfig::new(EmailServer::Naver, username, "Sender", password).to_sender()?;
let email = Email::new("to@example.com", "제목", "<b>본문</b>", BodyType::Html).receiver_name("홍길동");
match mailer.send_email(&email).await {
    Ok(Outcome::Sent(())) => {}
    Ok(Outcome::Unknown(r)) => eprintln!("may have been sent, do not resend automatically: {r}"),
    Err(e) => eprintln!("{:?}: {e}", e.kind()),
}
```

`Unknown` is a failure after the message was handed to the server (DATA), e.g. a timeout: it may have gone out, so the same no-blind-retry caution applies. `Err(Smtp)` is a 4xx/5xx answer or a TLS failure; only 4xx is transient.

## Versioning and compatibility

- Semver, pre-1.0 (`0.x`): a breaking change to the public API bumps the **minor** version. Breaking commits are marked `feat!:`; releases are `chore: release X.Y.Z …` commits. Pin an exact minor (`0.5`) and read the release commits before upgrading.
- Changes that break callers include: new variants on the exhaustive public enums (`Outcome`), signature changes, and removed items. The growing enums (`UnknownReason`, `ErrorKind`, `Error` and the provider errors, `DeliveryCode`, `StatusClass`, `Delivery`, `TextType`, `BodyType`, `EmailServer`) are `#[non_exhaustive]`: callers need a `_` arm, and new variants are not breaking.
- Current version: see `version` in `Cargo.toml`. 0.5.0 unified errors into `messaging::Result`/`Error` (see the migration table); 0.4.0 added template lookups (`sendable_templates`, `template`); 0.3.0 made "outcome unknown" explicit (`Outcome::Unknown(UnknownReason)`); 0.2.0 introduced the current API.
- The README (Korean) is a shorter usage guide; this file is the complete reference.

### 0.5.0 migration

| 0.4.x (before) | 0.5.0 (after) |
|---|---|
| `ClientResult<T>` | `messaging::Result<T>` |
| `Outcome::Failed(f)` | `Err(e)`; use `e.kind()` / `e.is_transient()` |
| `ClientError::Configuration(name)` | `<provider>::Error::Config(name)` |
| `ClientError::InvalidData(..)` | `<provider>::Error::InvalidInput { field, reason }` |
| `FailureKind` | `ErrorKind` (adds `Config`, `InvalidInput`) |
| `Failure` | `Error` (`Failure::kind()` → `Error::kind()`; `detail()` → `Display`) |
| `Result<T, Failure>` (lookups) | `Result<T>` |
| `send_email -> ClientResult<()>` | `Result<Outcome<()>>`; `Unknown` = may have been sent |
| `status_code()` / `StatusClass` | kept; also `MessageStatus::code() -> DeliveryCode` |
| exhaustive `match` on `UnknownReason`, `StatusClass`, `Delivery`, `TextType`, `BodyType`, `EmailServer` | add a `_` arm |
