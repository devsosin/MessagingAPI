use super::{EmailSender, types::Email};
use crate::{Result, types::Outcome};

impl EmailSender {
    /// Sends one email. `Sent` means the SMTP server took it. A failure that may come after the
    /// message was handed over (a timeout above all) is `Unknown`; never retry it automatically, or
    /// the receiver may get the mail twice.
    ///
    /// # Errors
    ///
    /// [`super::Error::InvalidInput`] for an invalid address (before connecting), [`super::Error::Smtp`] when the
    /// server answered with a refusal or TLS failed.
    pub async fn send_email(&self, email: &Email) -> Result<Outcome<()>> {
        let message = self.build(email)?;
        Ok(self.deliver(message).await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::email::{
        config::{EmailConfig, EmailServer},
        types::BodyType,
    };

    #[tokio::test]
    async fn message_carries_sender_receiver_and_body_type() {
        let sender = EmailConfig::new(EmailServer::Gmail, "me@gmail.com", "Tready", "pw")
            .to_sender()
            .expect("sender");
        let email = Email::new("you@example.com", "제목", "<b>본문</b>", BodyType::Html)
            .receiver_name("홍길동");
        let message =
            String::from_utf8(sender.build(&email).expect("message").formatted()).expect("utf-8");
        assert!(message.contains("From: Tready <me@gmail.com>"));
        assert!(message.contains("you@example.com"));
        assert!(message.contains("Content-Type: text/html"));

        let bad = Email::new("not-an-address", "s", "b", BodyType::Text);
        assert!(sender.build(&bad).is_err());
    }
}
