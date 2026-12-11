# Messaging API (Email, Kakao alimtalk, SMS)

Rust 클라이언트. 사업자마다 feature 로 나뉘고, 필요한 것만 켠다.

```toml
messaging = { path = "../MessagingAPI", features = ["aligo", "solapi", "email"] }
```

| feature | 사업자 | 용도 |
|---|---|---|
| `aligo` | Aligo | 문자(SMS·LMS), 이미지 문자(MMS), 잔여 건수 |
| `solapi` | Solapi | 카카오 알림톡, 전달 결과 조회, 템플릿 조회, 잔액, 웹훅 등록 관리 |
| `email` | SMTP (naver, gmail) | 이메일 |

TLS 는 rustls 를 쓴다(reqwest, lettre).

항목별 설명(시그니처, 오류 조건, 제한)은 rustdoc 에 있다: `cargo doc --all-features --open`. 아래는 사용법과 예제다.

## 결과와 오류

- 모든 호출은 `messaging::Result<T>` (= `Result<T, messaging::Error>`)를 돌려줘 `?` 하나로 처리한다. `Error` 는 `Solapi(solapi::Error)` · `Aligo(aligo::Error)` · `Email(email::Error)` 로 사업자 오류를 묶고(`From`), `error.kind()`(`ErrorKind`: `LowBalance`, `AuthFailed`, `IpNotAllowed`, `InvalidNumber`, `InvalidAddress`, `InvalidSender`, `InvalidTemplate`, `Upstream`, `Rejected`, `Config`, `InvalidInput`; `non_exhaustive`)와 `error.is_transient()`(분류 도우미: `Upstream` 만 true)를 제공한다. 사업자 거절은 `Err(Refused { .. })`, 설정 누락은 `Config(변수명)`, 잘못된 입력은 `InvalidInput { field, reason }`, 연결 자체가 안 열린 전송 실패는 `Transport`.
- **재시도 정책은 호출자 몫이다.** 크레이트는 발송을 한 번 시도하고 분류된 오류만 돌려준다(재시도·대기·포기 기준 없음). `is_transient()` 는 "다시 시도해 볼 만한 종류인가"만 알려 준다. `Ok(Outcome::Unknown)` 은 오류가 아니라 `is_transient()` 와 무관하며 자동 재시도 금지다.
- 오류 종류와 `is_transient()`. 재시도로 고쳐지는 것은 `Upstream` 하나뿐이다. 나머지는 받는 사람·발신자·계정·입력을 먼저 고쳐야 한다:

| `ErrorKind` | 뜻과 판정 | `is_transient()` |
|---|---|---|
| `InvalidNumber` | 수신번호 거절. Solapi 상태 코드 `3010`(수신번호 형식 오류)·`3032`(미가입자) | false |
| `InvalidAddress` | 이메일 받는 사람 문제: 주소 형식 검사 실패(`InvalidInput { field: "receiver" }`), SMTP 550·551·553 | false |
| `InvalidSender` | 발신자 거절: Solapi `1060`·`1062`·`2062`·`3013`·`3059`·`3112`·`3113`(발신번호), `1041`·`3101`·`3106`(발신 프로필·채널); 이메일은 5xx 응답 문구에 "sender" | false |
| `InvalidTemplate` | 알림톡 템플릿 문제: `1042`·`1043`·`1046`·`1047`·`1055`·`1057`·`1059`·`3103`·`3105` | false |
| `AuthFailed` | 인증 실패: Solapi 상태 `1020`, `errorCode` `InvalidApiKey`·`InactiveApiKey`, HTTP 401/403; SMTP 530·534·535·538 | false |
| `IpNotAllowed` | 허용되지 않은 IP(401/403 + IP 언급) | false |
| `LowBalance` | 잔액 부족: Solapi `1030`·`2230`, `errorCode` `NotEnoughBalance` | false |
| `Config` / `InvalidInput` | 설정 누락 / 발송 전 입력 거부 | false |
| `Rejected` | 거절됐으나 크레이트가 이유를 읽지 못함(모르는 응답, 위 외의 SMTP 5xx, TLS·설정 실패) | false |
| `Upstream` | 연결 실패, HTTP 429·5xx, Solapi `1024`·`2024`(서버 오류), SMTP 4xx | **true** |

  판정 순서: ① Solapi 상태 코드·`errorCode`(공식 [상태 코드표](https://solapi.com/developers/api/msgstatus), API Key 비활성 [공지](https://solapi.com/notices/20261104-183655)) → ② HTTP 상태(429·5xx) → ③ 오류 문구(폴백: "수신번호"·"수신자"·"receiver"·"invalid to" / "발신번호"·"sender" / "템플릿"·"template"; 단독 "번호"는 쓰지 않음). 아무것도 맞지 않으면 `Rejected`(일시적이라고 알 수 없으니 재시도 대상이 아님). Aligo 는 `result_code` 별 의미가 확인되지 않아 문구로만 분류한다.
- 문자·알림톡·이메일 발송은 `Result<Outcome<..>>` 를 돌려준다(이메일은 `Outcome<()>`). `Err` = "나가지 않았음이 확실함", `Ok(Unknown)` = "나갔을 수도 있음".
  - `Sent(receipt)`: 사업자가 받아들임
  - `Unknown(reason)`: 요청이 닿았을 수 있는데 무엇이 나갔는지 모름. **자동으로 다시 보내지 않는다** — 두 번 발송될 수 있다. `reason`(`UnknownReason`, `Display` 지원):
    - `Transport(detail)`: 연결 뒤 전송 오류(타임아웃 등)
    - `UnreadableAnswer(detail)`: 성공 응답인데 본문을 읽지 못함(JSON 오류)
    - `NoGroupId`: Solapi 응답에 조회할 group id 가 없음
- 사업자 오류(`solapi::Error`, `aligo::Error`, `email::Error`)의 variant(모두 `#[non_exhaustive]`):

| variant | 언제 | 사업자 |
|---|---|---|
| `Config(&'static str)` | 필수 환경변수 없음/빈 값(변수명) | 모두 |
| `InvalidInput { field, reason }` | 발송 전 입력 거부: 빈 배치, 한도 초과, 모르는 `EMAIL_SERVER`, 주소 형식 오류 | 모두 |
| `Transport(reqwest::Error)` | HTTP 클라이언트 생성 실패, 발송에서 연결이 안 열림(일시적), 조회의 전송 실패 | solapi, aligo |
| `Refused { kind, code, message }` | 사업자가 거절(Solapi `code: Option<DeliveryCode>`, Aligo `code: i64`) | solapi, aligo |
| `Smtp(..)` | 서버 4xx/5xx 응답, TLS·설정 실패(4xx 만 일시적) | email |
| `Message(..)` | 메일 본문을 만들지 못함 | email |

- 한도: Solapi `MAX_MESSAGES` 10,000건, Aligo `MAX_MASS_MESSAGES` 500건. 넘기면 `Err(InvalidInput)`.
- `with_client` 는 `reqwest::Client` 를 노출한다: 이 크레이트의 `reqwest` 메이저(0.13)와 맞아야 한다.
- 조회(`remain`, `balance`, `group_messages` 등)도 같은 `Result<T>`.
- 기본 HTTP 클라이언트는 타임아웃 20초(연결 5초). `with_client(config, client)` 로 직접 넘기거나 `with_base_url(url)` 로 다른 주소(목 서버)를 쓸 수 있다.

## Aligo

```rust
use messaging::aligo::{config::AligoConfig, types::{TextMessage, TextType}};

let aligo = AligoConfig::new(user_id, api_key, sender_number).to_sender()?;

let texts = [TextMessage::new("01012345678", "안녕하세요")];
let outcome = aligo.send_mass(&texts, TextType::Lms).await?; // 최대 500건
let outcome = aligo.send_image("01012345678", "쿠폰입니다", jpeg_bytes).await?;
let remain = aligo.remain().await?; // 건수: remain.sms(), lms(), mms()
```

- `result_code` 가 1 이 아니면 거절이다.
- 이미지는 JPEG 바이트를 넘긴다(크레이트가 내려받지 않는다).
- `.test_mode(true)`: Aligo 테스트 모드(실제 발송·차감 없음).

## Solapi

```rust
use messaging::solapi::{config::SolapiConfig, types::{Alimtalk, Delivery}};

let solapi = SolapiConfig::new(api_key, api_secret, sender_number, pf_id).to_sender()?;

let talks = [Alimtalk::new("01012345678", template_id, [("회원명", "홍길동")])];
let outcome = solapi.send_alimtalks(&talks).await?; // messages/v4/send-many/detail

// 나중에 전달 결과 확인
let messages = solapi.group_messages(receipt.group_id()).await?;
match Delivery::evaluate(&messages) {
    Delivery::InProgress => {}                         // 아직 진행 중
    Delivery::Delivered => {}                          // 알림톡 수신
    Delivery::DeliveredByFallback { .. } => {}         // 알림톡 실패, 대체 문자 수신
    Delivery::FailedWithoutFallback { .. } => {}       // 알림톡 실패, 대체 문자 없음(아직 없을 수 있음)
    Delivery::Failed { .. } => {}                      // 알림톡·대체 문자 모두 실패
    _ => {}                                            // Delivery 는 #[non_exhaustive]
}
```

- 변수 이름은 `회원명` 또는 `#{회원명}` 둘 다 된다.
- `Sent` 는 접수만 뜻한다. 카카오 전달과 Solapi 의 대체 문자 결과는 `group_messages` 로 확인한다.
- 메시지가 전부 접수 단계에서 거절되면 `Err(Refused)`, 일부만 거절되면 `Ok(Sent)` 이고 거절분은 `receipt.refused()`.
- 상태코드는 큰 분류로만 판정한다: `2000`·`3000` 진행 중, `4000` 수신, 그 밖은 실패. 코드와 메시지는 `MessageStatus::describe()` 로 볼 수 있다.
- `MessageStatus::code()` 는 `solapi::errors::DeliveryCode`(알려진 코드 + `Unknown(String)`)를 돌려준다. `class()`·`is_success()`·`is_final()`·`may_fallback(type)` 제공, 모르는 코드는 성공이 아니다. 원문은 `status_code()`.
- 발신번호는 사전 등록 필수, 발송 내역 보관 6개월(생성일 기준).

### 템플릿 조회

발송 전에 템플릿이 쓰는 변수와 내용을 확인한다(읽기 전용, API 키·시크릿만 필요).

```rust
use messaging::solapi::types::SendableTemplateQuery;

// 지금 발송 가능한 템플릿(승인됨, 숨김·삭제 아님). 페이지네이션 없음
let list = solapi.sendable_templates(&SendableTemplateQuery::new().channel_id(pf_id)).await?;
for t in &list {
    println!("{} {:?}\n{}", t.name(), t.variable_names(), t.content()); // 변수 이름, #{변수} 포함 원문
}

// 단건
let template = solapi.template("KA01TP...").await?;
if template.is_approved() { /* template.variable_names() 로 Alimtalk 변수 확인 */ }
```

- `status()` 는 `TemplateStatus`(`Pending`/`Inspecting`/`Approved`/`Rejected`/`Other(String)`, `#[non_exhaustive]`). 모르는 값은 `Other` 로 보존된다.
- `pf_id` 는 응답의 `channel_id()` 와 같은 값이다.
- 발송할 때 변수를 템플릿과 자동으로 맞춰 보지는 않는다. `variable_names()` 와 직접 비교한다.

### 웹훅 등록 관리 (feature `solapi`)

콘솔 대신 API 로 웹훅을 등록·조회·수정·삭제한다(`POST/GET/PUT/DELETE /webhook/v1/outgoing`). 알림톡 발송과 같은 `Solapi` 클라이언트와 같은 HMAC-SHA256 인증을 쓴다. 수신 검증은 `solapi-webhook` feature 다.

```rust
use messaging::solapi::types::{WebhookEvent, WebhookStatus, WebhookUpdate, generate_webhook_secret};
use messaging::types::Outcome;

// 계정당 웹훅은 기본 2개: 먼저 조회해서 있으면 고치거나 지우고 등록한다.
for hook in solapi.list_webhooks().await? {
    if hook.event() == &WebhookEvent::SingleReport && hook.url() == my_url {
        // INACTIVE(8회 연속 실패) 면 다시 켠다. secret 은 바꿀 수 없다고 보고(문서에 없음) 바꾸려면 delete 후 재등록.
        if hook.status() != &WebhookStatus::Active {
            solapi.update_webhook(hook.webhook_id(), &WebhookUpdate::new().status(WebhookStatus::Active)).await?;
        }
    }
}

let secret = generate_webhook_secret(); // 64자 hex. 저장해 두고 SolapiWebhook::new(&secret) 에 같은 값을 넘긴다
match solapi.register_webhook(&WebhookEvent::SingleReport, "https://example.com/webhooks/solapi", &secret).await? {
    Outcome::Sent(hook) => { /* hook.webhook_id() 저장, secret 저장 */ }
    Outcome::Unknown(_) => { /* 등록됐을 수 있다: 재등록 말고 list_webhooks 로 확인 */ }
}
solapi.delete_webhook("WH…").await?;
```

- `register_webhook` 은 `Result<Outcome<Webhook>>`: 발송과 같은 규칙이다. 연결이 안 열린 실패만 `Err`, 그 밖의 전송 실패·5xx·못 읽는 응답은 `Ok(Outcome::Unknown)`(등록됐을 수 있으니 자동 재시도 금지, `list_webhooks` 로 확인). 수정·삭제는 같은 요청을 다시 보내도 같은 결과라 `Err` 로만 알리고 재시도해도 된다.
- secret 은 Solapi 가 선택값으로 두지만 이 크레이트는 필수로 받는다(secret 이 없으면 서명 헤더가 안 와서 검증할 수 없다). Solapi 는 secret 을 돌려주지 않으니 호출자가 저장한다. `generate_webhook_secret()` 은 UUID v4 둘로 만든 64자 hex 다(길이·문자 규칙이 문서에 없어 hex 로 했다).
- `list_webhooks` 응답은 문서에 예시가 없어, 배열 그대로 또는 `webhooks`·`webhookList`·`list`·`data` 아래의 배열을 읽고 그 밖의 모양은 빈 목록이 아니라 오류다. `update_webhook` 은 응답에 웹훅이 있으면 `Some`, 없으면 `None` 이고 2xx 면 성공이다. `delete_webhook` 도 2xx 면 성공이다.
- **미검증**: 문서 예시는 `Authorization: Bearer <API_KEY>` 인데 이 크레이트는 Solapi 일반 API 와 같은 HMAC-SHA256 으로 보낸다. 실계정으로 확인하지 않았다(라이브 테스트 없음). 웹훅 API 가 HMAC 를 거절하면 `Refused`(인증 오류)로 나오니, 첫 사용 때 확인한다.
- 등록 한도는 계정당 기본 2개. 초과하면 `Err(Refused)`.
- 문서에 요청·응답 모양이 없는 `POST /webhook/v1/outgoing-test` 와 `GET /webhook/v1/events` 는 아직 없다.

## Email

```rust
use messaging::{email::{config::{EmailConfig, EmailServer}, types::{BodyType, Email}}, types::Outcome};

let mailer = EmailConfig::new(EmailServer::Naver, username, sender_name, password).to_sender()?;
let email = Email::new("to@example.com", "제목", "<b>본문</b>", BodyType::Html).receiver_name("홍길동");
match mailer.send_email(&email).await? {
    Outcome::Sent(()) => {}
    Outcome::Unknown(reason) => {} // DATA 뒤 타임아웃 등: 나갔을 수도 있으니 자동 재전송 금지
}
```

STARTTLS(587), 연결 풀 5개. SMTP 서버가 4xx/5xx 로 답하거나 TLS 가 실패하면 `Err(email::Error::Smtp)`.

## Solapi 웹훅 수신 (feature `solapi-webhook`)

기본으로 꺼져 있다: `messaging = { …, features = ["solapi", "solapi-webhook"] }`. 이 크레이트는 라우트를 열지 않는다. 서버가 받은 **원본 body 바이트 + 헤더**를 넘기면 서명 검증과 파싱을 해 준다(메시지 리포트 `SINGLE-REPORT` 만, 그룹 리포트·팩스는 `UnsupportedEvent`).

```rust
use messaging::solapi::webhook::{SolapiWebhook, WebhookError, WebhookHeaders};

// axum: async fn solapi_hook(State(hook): State<SolapiWebhook>, headers: HeaderMap, body: Bytes) -> StatusCode
let h = WebhookHeaders::from_lookup(|n| headers.get(n).and_then(|v| v.to_str().ok()));
match hook.verify_and_parse(&body, &h) {
    Ok(reports) => { /* 저장만 하고 바로 200, 처리는 비동기 */ StatusCode::OK }
    Err(messaging::Error::Solapi(messaging::solapi::Error::Webhook(e))) => {
        tracing::warn!(reason = %e); // 사유만(secret·서명·번호는 들어 있지 않다)
        StatusCode::from_u16(e.http_status()).unwrap_or(StatusCode::UNAUTHORIZED)
    }
    Err(_) => StatusCode::INTERNAL_SERVER_ERROR,
}
```

actix 도 같다: `req.headers().get(n)` 로 `from_lookup` 을 만들고 `web::Bytes` 를 넘긴다. body 는 JSON 으로 파싱한 뒤 다시 직렬화하지 말고 받은 바이트 그대로 넘긴다.

- **응답**: 서명·헤더 오류 `401`(`WebhookError::http_status()`), 너무 큼 `413`, 서명은 맞는데 본문·이벤트를 못 읽음 `200`(로그만; 재시도해도 소용없다), 정상 `200`. 5초 안에 응답한다.
- **설정**: `SolapiWebhook::new(secret)` 또는 `from_env()`(`SOLAPI_WEBHOOK_SECRET`, 평문). `with_tolerance`(기본 300초), `with_max_body`(기본 1MB, 서버 자체 body 제한도 Solapi 콘솔의 Maximum Size 이상으로). 서명이 없는 요청은 `MissingSignature`(401)다: Solapi 는 웹훅에 secret 이 있을 때만 `X-Solapi-Signature` 를 보내므로 등록할 때 secret 을 꼭 넣는다. 구형 `X-Solapi-Secret` 헤더는 매번 같은 값이라 변조·재전송을 못 막아 지원하지 않는다.
- **여러 계정**: 계정별 URL 경로(`/webhooks/solapi/<토큰>`)로 secret 을 골라 `SolapiWebhook::new(secret)` 를 쓰거나, 후보 검증기 목록으로 `SolapiWebhook::verify_any(&hooks, &body, &h)` → `(맞은 위치, reports)`. 후보마다 HMAC 를 계산하므로 후보 수만큼 비용이 든다(secret 을 헤더로 미리 고르는 방법은 없다). `secret_id(secret)` 는 서명 키(`hex(SHA1(secret))`)이고 테스트에서 서명을 직접 만들 때만 쓴다. secret 만큼 비밀이니 로그에 남기지 않는다.
- **중복·순서**: 같은 리포트가 다시 오거나 순서가 바뀔 수 있다. 메시지(`messageId`)마다 마지막으로 적용한 `report.state()` 를 저장해 두고 `merge(held.as_ref(), &report)` → `Applied`(저장) / `Duplicate` / `Stale`(무시). 진행 → 실패 → 수신(`4000`) 순으로만 나아가고 `4000` 은 덮어쓰지 않는다. 실패 → 수신은 허용한다(대체발송 성공).
- **대체발송**: 알림톡이 `3107` 로 실패해도 같은 `messageId` 의 `4000` 이나 같은 `groupId` 의 SMS/LMS 리포트가 뒤따를 수 있다. 한 알림톡의 리포트 전체를 `resolve(&reports, now_unix, &FallbackPolicy::default())` 에 넣으면 `Pending` / `Delivered { by_fallback }` / `Failed` 를 준다. `FallbackPolicy { expected, grace }`: 계정에 대체발송이 설정돼 있는지는 크레이트가 알 수 없으니 호출자가 알려 준다(기본 `true`, 유예 5분, 실패 리포트의 `dateReported` 기준). `Failed` 뒤에 늦게 온 `4000` 도 `merge` 가 `Applied` 로 돌려주니 정정할 수 있다.
- **폴링은 유지**: 1단계는 웹훅을 "결과가 도착했다"는 신호와 중복 제거로 쓰고(필요하면 `group_messages` 로 한 번 더 읽어 기존 판정 재사용), 폴링은 간격만 늘려 안전망으로 둔다. 대체발송 유예와 24시간 포기 같은 타이머, 웹훅 `INACTIVE`·서버 장애는 폴링이 메운다.
- **발송에 id 싣기**: `Alimtalk::with_custom_fields([("order", "42")])` 로 보낸 값이 리포트의 `custom_fields()` 로 돌아오면 조회 없이 매칭할 수 있다(Solapi 가 돌려주는지는 시험 발송으로 확인).

Solapi 설정(콘솔 또는 위 `register_webhook`): 웹훅 → 이벤트 "메시지 리포트", 수신 URL(HTTPS), secret(서버가 `SolapiWebhook` 에 넘기는 값과 같게), Timeout·Interval Time·Maximum Size 는 기본값에서 시작한다(Maximum Size 는 서버 body 제한 이하, 문서상 약 500KB). 시험 발송으로 실제 헤더·재시도 시각·대체발송 형태를 확인한 뒤 확정한다. 계정당 웹훅은 기본 2개.

## Environment Variables

`XxxConfig::from_env()` 가 읽는다. 없으면 사업자 오류의 `Config(변수명)`.

```
# Email
EMAIL_SERVER=naver|gmail
EMAIL_USERNAME=
EMAIL_SENDER_NAME=
EMAIL_PASSWORD=

# Solapi
SOLAPI_API_KEY=
SOLAPI_API_SECRET=
SOLAPI_PF_ID=
SOLAPI_SENDER_NUMBER=

# Solapi 웹훅 (feature solapi-webhook)
SOLAPI_WEBHOOK_SECRET=   # SolapiWebhook::from_env()

# Aligo
ALIGO_API_KEY=
ALIGO_USER_ID=
ALIGO_SENDER_NUMBER=
ALIGO_TEST=Y|N   # 선택
```

## 버전

Semver, 0.x 에서는 breaking 변경이 **minor** 를 올린다(`feat!:` 커밋, `chore: release X.Y.Z` 커밋). minor 를 고정(`0.5`)하고 릴리스 커밋을 읽고 올린다. `#[non_exhaustive]` 가 아닌 공개 enum(`Outcome`)에 variant 를 더하거나 시그니처를 바꾸거나 항목을 지우면 breaking 이다. 현재 버전은 `Cargo.toml`. 0.7.0 이 웹훅 수신의 구형 `X-Solapi-Secret` 지원을 지우고(breaking, 아래 0.7.0 마이그레이션) Solapi 웹훅 등록 API 를 더했고(`solapi` feature, 추가만), 0.6.1 이 오류 분류만 고쳤고(`ErrorKind` 에 `InvalidAddress`·`InvalidSender`·`InvalidTemplate`·`Rejected` 추가, 상태 코드·`errorCode` 기준 분류; 신기능 없음, 아래 0.6.1 마이그레이션), 0.6.0 이 웹훅 수신(`solapi-webhook`, 추가만)과 `Alimtalk::with_custom_fields` 를 더했고(마이그레이션 없음), 0.5.0 이 오류를 `messaging::Result`/`Error` 로 통합(아래 마이그레이션), 0.4.0 템플릿 조회, 0.3.0 `Outcome::Unknown`, 0.2.0 현재 API 시작.

## Tests

```sh
cargo test --all-features                                 # 단위 테스트
cargo test --features solapi -- --ignored test_solapi     # 실제 발송 (.env 필요, 비용 발생)
cargo test --features solapi -- --ignored test_template   # 템플릿 조회(읽기 전용, 발송 없음)
```

실제 사업자를 부르는 테스트(`tests/tester.rs`)는 모두 `#[ignore]` 다.

## 0.7.0 마이그레이션 (breaking)

웹훅 수신에서 구형 `X-Solapi-Secret` 헤더 지원을 지웠다. 이 값은 요청마다 같아서 유출되면 어떤 본문이든 위조할 수 있고 변조·재전송도 못 막는다(Solapi 문서도 새 연동에는 쓰지 말라고 한다). 서명 검증(`X-Solapi-Signature`)은 그대로다. 소비자는 rev(또는 `v0.7.0` 태그)를 올린다.

- 삭제: `WebhookHeaders::secret_id()`(와 내부 `secret` 필드, `x-solapi-secret` 읽기), `SolapiWebhook::allow_legacy_secret_header()`. 이 둘을 쓰지 않으면 코드 수정은 없다.
- 동작: 서명 헤더 없이 `X-Solapi-Secret` 만 오는 요청은 이제 항상 `WebhookError::MissingSignature`(401). Solapi 는 웹훅에 secret 이 있을 때만 서명 헤더를 보내므로, secret 없이 등록한 웹훅이 있으면 secret 을 넣어 다시 등록한다(아래 `register_webhook`).
- 그대로: `SolapiWebhook::new`, `verify_and_parse`, `verify_any`, `WebhookHeaders::from_lookup`, 자유 함수 `secret_id`(이름 유지, 서명 키 `hex(SHA1(secret))` 를 돌려준다. 테스트에서 서명을 만들 때 쓴다).
- 소비자 확인(SosinCommerce-BE, features `aligo`·`solapi`·`solapi-webhook`): `SolapiWebhook::new`·`verify_and_parse`·`WebhookHeaders::from_lookup`·`secret_id` 만 쓰므로 rev 만 올리면 된다. `allow_legacy_secret_header`·`h.secret_id()` 를 쓰는 코드가 있으면 지운다.
- 추가(호환): `Solapi::register_webhook`·`list_webhooks`·`update_webhook`·`delete_webhook`, `solapi::types::{Webhook, WebhookEvent, WebhookStatus, WebhookUpdate, generate_webhook_secret}`, `solapi::Error` 변경 없음. feature `solapi` 가 `serde_json` 을 함께 켠다(새 의존성 아님, 기존 선택 의존성).
- 새 흐름(등록): `generate_webhook_secret()` → `list_webhooks()` 로 같은 URL·이벤트가 있는지 보고 → 없으면 `register_webhook(&WebhookEvent::SingleReport, url, &secret)`(있고 `INACTIVE` 면 `update_webhook(.., status Active)`, secret 을 바꿔야 하면 `delete_webhook` 후 재등록) → secret 저장 → `SolapiWebhook::new(&secret)`. 자세한 예는 위 "웹훅 등록 관리".

## 0.6.1 마이그레이션 (동작 변경)

`ErrorKind` 는 `non_exhaustive` 라 컴파일은 그대로 되지만, 아래 입력은 다른 `kind()` 로 나온다. 소비자는 rev(또는 `v0.6.1` 태그)를 올리고 `match` 를 확인한다. 새 variant 4개: `InvalidAddress`, `InvalidSender`, `InvalidTemplate`, `Rejected`.

| 상황 | 0.6.0 | 0.6.1 |
|---|---|---|
| 이메일 수신자 SMTP 거절(550·551·553) | `Upstream` | `InvalidAddress` |
| 이메일 주소 형식 오류(`InvalidInput { field: "receiver" }`) | `InvalidInput` | `InvalidAddress` |
| 이메일 SMTP 5xx 응답 문구에 sender(발신자 거절) | `Upstream` | `InvalidSender` |
| 이메일 SMTP 인증 실패(530·534·535·538) | `Upstream` | `AuthFailed` |
| 이메일 그 밖의 SMTP 5xx, TLS·설정 실패 | `Upstream` | `Rejected` |
| Solapi 등록 거절 `3010`·`3032` | 문구에 따라 | `InvalidNumber` |
| Solapi 등록 거절 발신번호 코드(`1060` 등)·발신 프로필 | 문구에 따라(대개 `Upstream`) | `InvalidSender` |
| Solapi 등록 거절 템플릿 코드(`1042`·`3105` 등) | 문구에 따라(대개 `Upstream`) | `InvalidTemplate` |
| Solapi `errorCode` `InactiveApiKey` | 문구에 따라 | `AuthFailed` |
| Solapi·Aligo 거절인데 문구가 어디에도 안 맞음 | `Upstream` | `Rejected` |
| Solapi HTTP 429·5xx 오류 응답 | 문구에 따라 | `Upstream` |
| 문구에 "발신번호"만 있음 | `InvalidNumber` | `InvalidSender` |
| 문구에 "템플릿 번호"만 있음 | `InvalidNumber` | `InvalidTemplate` |
| 문구에 "수신거부" 등 "수신" 단독 | `InvalidNumber` | `Rejected` (수신번호·수신자·receiver·invalid to 만 `InvalidNumber`) |

변경 요령: ① `ErrorKind` 의 `match` 에 새 arm 을 더한다: 받는 사람 문제는 `InvalidNumber | InvalidAddress`, 계정·발신자 설정 문제는 `InvalidSender | InvalidTemplate | AuthFailed | IpNotAllowed | LowBalance | Config`(운영자가 고쳐야 함), `Rejected` 는 재시도 없이 기록. ② 재시도는 `is_transient()`(= `Upstream`)일 때만, 정책(횟수·대기)은 호출자가 정한다 — 크레이트는 재시도하지 않는다. ③ 이메일 `InvalidInput` 을 받는 사람 문제와 구분하던 곳은 `email::Error::InvalidInput { field, .. }` 로 가른다. ④ 이메일 `is_transient()` 는 이제 SMTP 4xx 만 true(`kind() == Upstream`과 항상 같다).

## 0.5.0 마이그레이션 (breaking)

소비자 저장소(TreadyServer, SosinCommerce-BE)는 rev 를 올리면서 아래대로 고친다. 컴파일러가 대부분 짚어 준다.

| 항목 | 0.4.x | 0.5.0 |
|---|---|---|
| 결과 별칭 | `messaging::ClientResult<T>` | `messaging::Result<T>` (= `Result<T, messaging::Error>`) |
| 크레이트 오류 | `errors::ClientError` (`Configuration`, `InvalidData`, `ReqwestError`, `Smtp`, `EmailMessage`) | `errors::Error` (`Solapi(..)`, `Aligo(..)`, `Email(..)`; `non_exhaustive`) |
| 거절 | `Outcome::Failed(Failure)` | `Err(e)` — `e.kind()`, `e.is_transient()` (사업자 오류는 `Refused { .. }`) |
| 분류 | `types::FailureKind` | `errors::ErrorKind` (`Config`, `InvalidInput` 추가, `non_exhaustive`) |
| `Failure` | `types::Failure { kind, detail }` | 삭제 — `Error::kind()` 와 `Refused { message, .. }` |
| 연결 자체가 안 열림 | `Outcome::Failed(Upstream)` | `Err(Transport)` (`is_transient()`) |
| 조회 | `Result<T, Failure>` | `Result<T>` (같은 `Error`) |
| 설정 누락 | `ClientError::Configuration(name)` | `solapi::Error::Config(name)` 등 (또는 `kind() == Config`) |
| 잘못된 입력 | `ClientError::InvalidData(&str)` | `InvalidInput { field, reason }` (또는 `kind() == InvalidInput`) |
| 이메일 발송 | `ClientResult<()>` | `Result<Outcome<()>>` (`Sent(())` / `Unknown`) |
| 상태 코드 | `status_code() -> &str`, `StatusClass` | 그대로 + `MessageStatus::code() -> DeliveryCode` |
| `match` | 공개 enum 대부분 exhaustive | `non_exhaustive`: `ErrorKind`, `Error`, 사업자 `Error`, `UnknownReason`, `DeliveryCode`, `StatusClass`, `Delivery`, `TextType`, `BodyType`, `EmailServer` 에 `_` arm 필요. `Outcome` 은 일부러 exhaustive(`Sent`/`Unknown`) |

변경 요령: ① `ClientResult` → `messaging::Result`. ② `Ok(Outcome::Failed(f))` → `Err(e)` 에서 `e.kind()`/`e.is_transient()`. ③ `ClientError::Configuration/InvalidData` → 사업자별 `Config`/`InvalidInput`(또는 `kind()` 만). ④ 위 enum 의 `match` 에 `_` arm. ⑤ 이메일은 `Outcome::Unknown` 도 처리(자동 재전송 금지).
- TreadyServer: `src/integrations/messaging/types.rs` 재노출을 새 경로로 한 번 고치면 대부분 해결. 그 밖 `src/errors.rs`, `src/config/sender/{service,report,delivery,purpose,tests}.rs`, `src/recovery/send/{poll,judge,tests}.rs`.
- SosinCommerce-BE: `src/sender/worker/{logs,send,finish,upkeep}.rs`, `src/integrations/failure.rs`(`FailureKind` 5개 → `ErrorKind` 7개, `_` arm), `src/sender/usecase/test_connection.rs`, `src/integrations/{solapi,aligo}/client.rs`, `src/support/http.rs`, `examples/send_test.rs`.
