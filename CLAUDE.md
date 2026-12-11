# MessagingAPI — `messaging` crate

Used by: TreadyServer, SosinCommerce-BE (both pin this crate by git rev) *(workspace)*.

Rust library (crate `messaging`, edition 2024) that sends messages through Korean providers (Aligo SMS/MMS, Solapi Kakao 알림톡, SMTP email). Each provider is a Cargo feature (`aligo`, `solapi`, `email`), so consumers enable only what they need (`solapi` also manages webhook registration: `register_webhook`, `list_webhooks`, …); `solapi-webhook` (off by default, adds `sha1`) receives Solapi webhooks (`src/solapi/webhook`, `SOLAPI_WEBHOOK_SECRET`). GitHub: `devsosin/MessagingAPI`. Usage and code examples live in `README.md` (Korean); link to it, do not copy examples here.

## Public API

- Entry points: `messaging::{Solapi, AligoAPI, EmailSender}` (also at `messaging::solapi::Solapi` etc.), each built from its `config::*Config` (`new` / `from_env`). Shared result types: `messaging::types` (`Outcome`, `UnknownReason`), `messaging::{Result, Error, ErrorKind}` (crate error wrapping `solapi::Error` / `aligo::Error` / `email::Error`; Solapi status codes are `solapi::errors::DeliveryCode`).
- Contract: never auto-retry an `Unknown` outcome — the request may have gone through (double send). Keep it. `Err` means "known not sent or refused"; `Ok(Outcome::Unknown)` means "may have gone out" (email included), so `?` can never swallow it.
- A breaking change bumps the version (pre-1.0: minor), gets a `v<x.y.z>` tag and lists what each consumer must update.

## Code rules

Follow the harness guides `/opt/harness/plugins/harness/docs/rust/CODE_STYLE.md` and `/opt/harness/plugins/harness/docs/rust/CLEAN_ARCHITECTURE.md` (rule text is not copied here). Find fixed names (`config`, `types`, `errors`, `constants`) with `grep`/`rg`, not a folder map.

Exceptions for this crate: provider modules sit directly under `src/` (`src/aligo`, `src/solapi`, `src/email`), each with `config` / `client` / `provider` / `types` (+ `errors` / `constants`) and its own helpers; only code shared by providers goes in `src/{types,errors,http,env}.rs`. Layer-check is not used.

- Every public item has a doc comment (`# Errors` / `# Panics` where they apply).
- A public enum that may grow is `#[non_exhaustive]`.
- Renaming or removing a public item is breaking: check the consumers' references first.
- Live tests are `#[ignore]`.

## Branches

One branch: `master`. Work on `<type>/<id>-<summary>`, open a PR to `master`, merge with a merge commit. No `develop` / `deploy`: this is a library, CI is the only gate and runs on PRs to `master`.

## Checks

Run all of these locally before opening a PR (`verify` in `.claude/github-issue.yml` lists them; `cargo test --all-features` is the test line):

| Command | Notes |
|---|---|
| `cargo fmt --check` | |
| `cargo clippy --workspace --all-targets -- -D warnings` | also run with `--features aligo`, `--features solapi`, `--features email`, `--features solapi-webhook` and `--all-features` (CI runs all six) |
| `cargo test --all-features` | = `verify`; live tests show as ignored |
| `node /opt/harness/plugins/harness/skills/code-order/scripts/rust.mjs src tests` | item order; if it fails run it with `--write`, then `cargo fmt` |

CI (`.github/workflows/rust.yml`, PRs to `master`) runs the same commands. `missing_docs`, `clippy::missing_errors_doc` and `clippy::missing_panics_doc` are on (warn, so `-D warnings` fails CI): every public item needs a doc comment. `cargo doc --all-features --no-deps` is warning-free (CI runs it) (`RUSTDOCFLAGS="-D warnings"`); the reference for consumers is rustdoc plus `README.md`.

## Tests

- `tests/outcome.rs`: unit-style tests against a mock server (no provider network).
- `tests/webhook.rs`: webhook verification/parsing with fixed vectors (feature `solapi-webhook`, no network).
- `tests/registration.rs`: webhook registration API against a local mock server (feature `solapi`, no provider network).
- `tests/tester.rs`: live tests, all `#[ignore]`; run with `--ignored` (e.g. `cargo test --features solapi -- --ignored test_template`). They load `.env` (git-ignored; never print or commit values). Key names:
  - Solapi: `SOLAPI_API_KEY`, `SOLAPI_API_SECRET`, `SOLAPI_PF_ID`, `SOLAPI_SENDER_NUMBER`; the delivery test also needs `SOLAPI_TEST_RECEIVER`, `SOLAPI_TEST_TEMPLATE_ID`, `SOLAPI_TEST_VARIABLES`.
  - Aligo: `ALIGO_API_KEY`, `ALIGO_USER_ID`, `ALIGO_SENDER_NUMBER`, optional `ALIGO_TEST`.
  - Email: `EMAIL_SERVER`, `EMAIL_USERNAME`, `EMAIL_SENDER_NAME`, `EMAIL_PASSWORD`.
- Confirm with the user before running any `--ignored` test: they hit real provider APIs, send real messages and are billed.
- rust-analyzer shows feature-gated code as inactive unless `rust-analyzer.cargo.features` lists the features.

## Refactoring

`cargo clippy` → rust-analyzer find-references (grep when features are inactive) → `ponytail:ponytail-audit` → graphify if installed; write tool output to `/tmp`, never commit it.

## Keep this file current

A PR that changes structure, commands, public API rules, features or env var names fixes this file in the same PR (part of done). Check paths and commands with `node /opt/harness/plugins/harness/skills/workspace-claude-md/scripts/workspace-map.mjs --check CLAUDE.md`. A public API change also updates doc comments, the README examples and the version/migration note.

## Versioning and git

- Issue ids are `MSG-NNN`; issue title format `[MSG-NNN] summary`. Labels: `provider:aligo|solapi|email` plus type labels.
- Commits: Conventional Commits with the issue id in parentheses at the end, e.g. `feat(solapi): send through messages/v4/send-many/detail (MSG-002)`. Breaking API changes use `feat!:`.
- Releases are a separate `chore: release X.Y.Z …` commit that bumps `version` in `Cargo.toml` (currently 0.7.0; pre-1.0, breaking changes bump the minor) and updates README.
- `Cargo.lock` is git-ignored (library).
