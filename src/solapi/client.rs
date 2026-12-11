use super::{
    Error, Solapi,
    types::{
        Alimtalk, Balance, MAX_MESSAGES, MessageListResponse, MessageStatus, NewWebhook,
        SendManyBody, SendReceipt, SendableTemplateQuery, Template, Webhook, WebhookEvent,
        WebhookList, WebhookUpdate,
    },
};
use crate::{Result, types::Outcome};

impl Solapi {
    /// Sends alimtalks in one group (`messages/v4/send-many/detail`). `Sent` means accepted: Kakao delivery
    /// (or Solapi's text fallback) is known only later from the group's message list.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidInput`] for an empty or oversized batch, [`Error::Refused`] when Solapi
    /// refuses the request (or every message at registration), [`Error::Transport`] when the
    /// connection never opened. Anything that may have gone out is `Ok(Outcome::Unknown)`.
    pub async fn send_alimtalks(&self, messages: &[Alimtalk]) -> Result<Outcome<SendReceipt>> {
        if messages.is_empty() {
            return Err(Error::InvalidInput {
                field: "messages",
                reason: "nothing to send",
            }
            .into());
        }
        if messages.len() > MAX_MESSAGES {
            return Err(Error::InvalidInput {
                field: "messages",
                reason: "send-many takes at most 10,000 messages",
            }
            .into());
        }
        let body = SendManyBody::new(messages, self.config.sender(), self.config.pf_id());
        Ok(self.post_send_many(&body).await?)
    }

    /// Messages of a send group with their status codes (`messages/v4/list`), Solapi's fallback
    /// texts included. Read them with [`Delivery::evaluate`](super::types::Delivery::evaluate).
    ///
    /// # Errors
    ///
    /// [`Error::Refused`] or [`Error::Transport`].
    pub async fn group_messages(&self, group_id: &str) -> Result<Vec<MessageStatus>> {
        // Group ids are alphanumeric; anything else must not reach the query string.
        let group_id: String = group_id
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .collect();
        let list: MessageListResponse = self
            .get(&format!("messages/v4/list?groupId={group_id}"))
            .await?;
        Ok(list.into_messages())
    }

    /// Account balance (`cash/v1/balance`). No side effect, so it also serves as a connection test.
    ///
    /// # Errors
    ///
    /// [`Error::Refused`] or [`Error::Transport`].
    pub async fn balance(&self) -> Result<Balance> {
        Ok(self.get("cash/v1/balance").await?)
    }

    /// Templates that can be sent now (`kakao/v2/templates/sendable`): approved, not hidden or
    /// deleted. No pagination. Use it to see a template's variables before sending.
    ///
    /// # Errors
    ///
    /// [`Error::Refused`] or [`Error::Transport`].
    pub async fn sendable_templates(&self, query: &SendableTemplateQuery) -> Result<Vec<Template>> {
        Ok(self
            .get(&format!(
                "kakao/v2/templates/sendable{}",
                query.to_query_string()
            ))
            .await?)
    }

    /// One template (`kakao/v2/templates/:templateId`). Returns that template's current status.
    ///
    /// # Errors
    ///
    /// [`Error::Refused`] or [`Error::Transport`].
    pub async fn template(&self, template_id: &str) -> Result<Template> {
        // Template ids are alphanumeric (with `-` and `_`); anything else must not reach the path.
        let template_id: String = template_id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
            .collect();
        Ok(self
            .get(&format!("kakao/v2/templates/{template_id}"))
            .await?)
    }
}

impl Solapi {
    /// Registers a webhook (`POST webhook/v1/outgoing`). Solapi then posts `event` reports to
    /// `url`, signed with `secret` (see [`SolapiWebhook`](super::webhook::SolapiWebhook), feature
    /// `solapi-webhook`). The secret is required here, although Solapi treats it as optional: an
    /// unsigned webhook cannot be verified. Make one with [`generate_webhook_secret`](super::types::generate_webhook_secret).
    ///
    /// An account holds a few webhooks (2 by default): [`list_webhooks`](Self::list_webhooks)
    /// first, and replace an existing one instead of adding a third. `Ok(Outcome::Unknown)` means
    /// the webhook may exist: list before registering again.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidInput`] for a `url` that is not `http(s)://` or an empty `secret`,
    /// [`Error::Refused`] when Solapi refuses (limit reached, bad URL, credentials),
    /// [`Error::Transport`] when the connection never opened.
    pub async fn register_webhook(
        &self,
        event: &WebhookEvent,
        url: &str,
        secret: &str,
    ) -> Result<Outcome<Webhook>> {
        check_url(url)?;
        if secret.is_empty() {
            return Err(Error::InvalidInput {
                field: "secret",
                reason: "empty",
            }
            .into());
        }
        Ok(self
            .post_webhook(&NewWebhook::new(event, url, secret))
            .await?)
    }

    /// The webhooks of the account (`GET webhook/v1/outgoing`).
    ///
    /// The Solapi doc shows no example of this answer. A bare array and an object holding the
    /// array under `webhooks`, `webhookList`, `list` or `data` are read; anything else is an
    /// error, never an empty list.
    ///
    /// # Errors
    ///
    /// [`Error::Refused`] or [`Error::Transport`] (also for an answer of an unknown shape).
    pub async fn list_webhooks(&self) -> Result<Vec<Webhook>> {
        let list: WebhookList = self.get("webhook/v1/outgoing").await?;
        Ok(list.into_webhooks())
    }

    /// Changes a webhook's URL and/or status (`PUT webhook/v1/outgoing/:webhookId`), e.g.
    /// reactivates an `INACTIVE` one. Returns the updated webhook when Solapi's answer carries
    /// it (the doc shows no response), otherwise `None`: list again to see it. Safe to retry.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidInput`] for a malformed id, a `url` that is not `http(s)://` or an update
    /// that sets nothing; [`Error::Refused`] or [`Error::Transport`].
    pub async fn update_webhook(
        &self,
        webhook_id: &str,
        update: &WebhookUpdate,
    ) -> Result<Option<Webhook>> {
        check_webhook_id(webhook_id)?;
        if update.is_empty() {
            return Err(Error::InvalidInput {
                field: "update",
                reason: "nothing to change",
            }
            .into());
        }
        if let Some(url) = update.url_ref() {
            check_url(url)?;
        }
        let answer = self
            .send_idempotent(
                reqwest::Method::PUT,
                &format!("webhook/v1/outgoing/{webhook_id}"),
                Some(update),
            )
            .await?;
        // An answer that is not a webhook (or empty) is not an error: the 2xx says it was applied.
        Ok(serde_json::from_slice(&answer).ok())
    }

    /// Deletes a webhook (`DELETE webhook/v1/outgoing/:webhookId`); any 2xx is success. Safe to retry.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidInput`] for a malformed id; [`Error::Refused`] or [`Error::Transport`].
    pub async fn delete_webhook(&self, webhook_id: &str) -> Result<()> {
        check_webhook_id(webhook_id)?;
        self.send_idempotent(
            reqwest::Method::DELETE,
            &format!("webhook/v1/outgoing/{webhook_id}"),
            None::<&()>,
        )
        .await?;
        Ok(())
    }
}

/// Webhook ids are alphanumeric (`WH…`); anything else must not reach the path.
fn check_webhook_id(id: &str) -> std::result::Result<(), Error> {
    if id.is_empty()
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
    {
        return Err(Error::InvalidInput {
            field: "webhook_id",
            reason: "empty or not alphanumeric",
        });
    }
    Ok(())
}

fn check_url(url: &str) -> std::result::Result<(), Error> {
    if url.starts_with("https://") || url.starts_with("http://") {
        Ok(())
    } else {
        Err(Error::InvalidInput {
            field: "url",
            reason: "must start with https:// (or http://)",
        })
    }
}
