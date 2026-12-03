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

#[cfg(test)]
mod tests {
    use std::{
        io::{BufRead, BufReader, Write},
        net::TcpListener,
        thread,
    };

    use lettre::{AsyncSmtpTransport, Tokio1Executor};

    use super::*;
    use crate::{email::types::BodyType, errors::ErrorKind};

    /// A plain SMTP server that answers the RCPT command with `rcpt` (e.g. `"550 no such user"`).
    fn smtp_server(rcpt: &'static str) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = listener.local_addr().expect("addr").port();
        thread::spawn(move || {
            let (stream, _) = listener.accept().expect("accept");
            let mut out = stream.try_clone().expect("clone");
            let mut lines = BufReader::new(stream);
            out.write_all(b"220 test\r\n").ok();
            let mut line = String::new();
            while lines.read_line(&mut line).is_ok_and(|n| n > 0) {
                let cmd = line.to_uppercase();
                let reply = if cmd.starts_with("EHLO") || cmd.starts_with("MAIL") {
                    "250 ok".to_owned()
                } else if cmd.starts_with("RCPT") {
                    rcpt.to_owned()
                } else {
                    "221 bye".to_owned()
                };
                out.write_all(format!("{reply}\r\n").as_bytes()).ok();
                line.clear();
            }
        });
        port
    }

    async fn send_to(port: u16) -> Result<Outcome<()>, Error> {
        let sender = EmailSender {
            sender: "me@example.com".parse().expect("mailbox"),
            mailer: AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous("127.0.0.1")
                .port(port)
                .build(),
        };
        let email = Email::new("to@example.com", "s", "b", BodyType::Text);
        let message = sender.build(&email)?;
        sender.deliver(message).await
    }

    #[tokio::test]
    async fn recipient_rejections_are_invalid_address_and_not_transient() {
        for reply in ["550 no such user", "551 user not local", "553 bad mailbox"] {
            let error = send_to(smtp_server(reply)).await.expect_err(reply);
            assert_eq!(error.kind(), ErrorKind::InvalidAddress, "{reply}");
            assert!(!error.is_transient(), "{reply}");
        }
    }

    #[tokio::test]
    async fn other_smtp_replies_are_upstream_and_only_4xx_is_transient() {
        let busy = send_to(smtp_server("451 try later"))
            .await
            .expect_err("451");
        assert_eq!(busy.kind(), ErrorKind::Upstream);
        assert!(busy.is_transient());
        let refused = send_to(smtp_server("554 transaction failed"))
            .await
            .expect_err("554");
        assert_eq!(refused.kind(), ErrorKind::Rejected);
        assert!(!refused.is_transient());
    }

    #[tokio::test]
    async fn a_rejected_sender_is_invalid_sender_and_not_transient() {
        let error = send_to(smtp_server("553 5.7.1 Sender address rejected"))
            .await
            .expect_err("sender");
        assert_eq!(error.kind(), ErrorKind::InvalidSender);
        assert!(!error.is_transient());
    }
}
