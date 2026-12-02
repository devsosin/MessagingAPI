//! Sends messages through Korean providers: Aligo SMS/MMS, Solapi Kakao alimtalk and SMTP email.
//!
//! Each provider is a Cargo feature (`aligo`, `solapi`, `email`); nothing is enabled by default.
//! Every call is `async` and returns [`Result`]. A send that may have gone out comes back as
//! `Ok(`[`types::Outcome::Unknown`]`)`: never retry it automatically (the receiver may get the
//! message twice). Usage examples are in the repository README.

#[cfg(feature = "aligo")]
/// Aligo SMS/LMS/MMS (feature `aligo`).
pub mod aligo;

#[cfg(feature = "email")]
/// SMTP email (feature `email`).
pub mod email;

#[cfg(feature = "solapi")]
/// Solapi Kakao alimtalk (feature `solapi`).
pub mod solapi;

// 라이브러리 설계 시 폴더를 feature로 구분하고
// lib에서 해당 feature mod에 #[cfg(feature = "name")]을 설정

// rust-analyzer가 cfg 설정된 코드는 inactive 처리하기 때문에
// vscode에서 User Settings에서 rust-analyzer.cargo.features에 활성화할 feature 추가

/// Crate-wide [`Error`] and [`ErrorKind`].
pub mod errors;

/// Shared result types: [`Outcome`](types::Outcome) and [`UnknownReason`](types::UnknownReason).
pub mod types;

#[cfg(any(feature = "aligo", feature = "solapi", feature = "email"))]
mod env;

#[cfg(any(feature = "aligo", feature = "solapi"))]
mod http;

#[cfg(feature = "aligo")]
pub use aligo::AligoAPI;
#[cfg(feature = "email")]
pub use email::EmailSender;
pub use errors::{Error, ErrorKind};
#[cfg(feature = "solapi")]
pub use solapi::Solapi;

/// Result of every provider call: `Err` is a failure that is known (refused or never sent); a send whose
/// outcome is unknown comes back as `Ok(`[`types::Outcome::Unknown`]`)`.
pub type Result<T> = std::result::Result<T, Error>;
