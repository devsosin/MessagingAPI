//! Solapi request and answer types, split by what they model.

mod delivery;
mod registration;
mod request;
mod response;
mod template;

pub(in crate::solapi) use delivery::MessageListResponse;
pub use delivery::{Delivery, MessageStatus, StatusClass};
pub(in crate::solapi) use registration::{NewWebhook, WebhookList};
pub use registration::{
    Webhook, WebhookEvent, WebhookStatus, WebhookUpdate, generate_webhook_secret,
};
pub(in crate::solapi) use request::SendManyBody;
pub use request::{Alimtalk, MAX_MESSAGES};
pub(in crate::solapi) use response::SendManyResponse;
pub use response::{Balance, SendReceipt};
pub use template::{SendableTemplateQuery, Template, TemplateButton, TemplateStatus};
