# 변경 이력

버전 규칙과 마이그레이션 상세는 `README.md` 의 "버전" 절과 `## x.y.z 마이그레이션` 절에 있다.

## 0.7.0

Breaking:
- 웹훅 수신에서 구형 `X-Solapi-Secret` 헤더 지원 삭제: `WebhookHeaders::secret_id()`, `SolapiWebhook::allow_legacy_secret_header()`. 서명 헤더가 없는 요청은 항상 `WebhookError::MissingSignature`.
- 자유 함수 `secret_id` 는 유지(서명 키 `hex(SHA1(secret))`), 문서만 고침.

추가:
- Solapi 웹훅 등록 관리(feature `solapi`): `Solapi::{register_webhook, list_webhooks, update_webhook, delete_webhook}`, `solapi::types::{Webhook, WebhookEvent, WebhookStatus, WebhookUpdate, generate_webhook_secret}`.
- 인증은 기존 Solapi 호출과 같은 HMAC-SHA256. 문서 예시는 Bearer 라 실계정 검증 전이다. 목록·수정·삭제 응답 모양은 문서에 없어 느슨하게 읽는다.

## 0.6.1

오류 분류 수정(`ErrorKind` 에 `InvalidAddress`·`InvalidSender`·`InvalidTemplate`·`Rejected` 추가). 동작 변경, 컴파일은 그대로.

## 0.6.0

Solapi 웹훅 수신(feature `solapi-webhook`), `Alimtalk::with_custom_fields`. 추가만.
