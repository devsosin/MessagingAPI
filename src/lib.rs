#[cfg(feature = "aligo")]
pub mod aligo;

#[cfg(feature = "email")]
pub mod email;

#[cfg(feature = "solapi")]
pub mod solapi;

// 라이브러리 설계 시 폴더를 feature로 구분하고
// lib에서 해당 feature mod에 #[cfg(feature = "name")]을 설정

// rust-analyzer가 cfg 설정된 코드는 inactive 처리하기 때문에
// vscode에서 User Settings에서 rust-analyzer.cargo.features에 활성화할 feature 추가

pub mod errors;

#[cfg(any(feature = "aligo", feature = "solapi"))]
pub mod types;

#[cfg(any(feature = "aligo", feature = "solapi", feature = "email"))]
mod env;

#[cfg(any(feature = "aligo", feature = "solapi"))]
mod http;

use crate::errors::ClientError;

#[cfg(feature = "aligo")]
pub use aligo::AligoAPI;
#[cfg(feature = "email")]
pub use email::EmailSender;
#[cfg(feature = "solapi")]
pub use solapi::Solapi;

pub type ClientResult<T> = Result<T, ClientError>;
