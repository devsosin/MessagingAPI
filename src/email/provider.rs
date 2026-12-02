use lettre::{AsyncTransport, Message, message::Mailbox};

use super::{EmailSender, Error, types::Email};
use crate::types::{Outcome, UnknownReason};

impl EmailSender {
    pub(super) fn build(&self, email: &Email) -> Result<Message, Error> {
        let (name, address) = email.receiver();
        let address = address.parse().map_err(|_| Error::InvalidInput {
            field: "receiver",
            reason: "not an email address",
        })?;
        Ok(Message::builder()
            .from(self.sender.clone())
            .to(Mailbox::new(name.map(str::to_owned), address))
            .subject(email.subject())
            .header(email.body_type().content_type())
            .body(email.body().to_owned())?)
    }

    /// An SMTP answer (4xx/5xx) or a TLS failure means the server did not take the message. Any
    /// other failure (a timeout above all) may come after `DATA`, so the outcome is unknown.
    pub(super) async fn deliver(&self, message: Message) -> Result<Outcome<()>, Error> {
        match self.mailer.send(message).await {
            Ok(_) => Ok(Outcome::Sent(())),
            Err(e) if e.is_transient() || e.is_permanent() || e.is_tls() => Err(Error::Smtp(e)),
            Err(e) => Ok(Outcome::Unknown(UnknownReason::Transport(e.to_string()))),
        }
    }
}
