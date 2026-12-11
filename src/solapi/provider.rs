use reqwest::{RequestBuilder, Response, header::AUTHORIZATION};
use serde::{Serialize, de::DeserializeOwned};

use super::{
    Error, Solapi,
    errors::ErrorResponse,
    types::{NewWebhook, SendManyBody, SendManyResponse, SendReceipt, Webhook},
};
use crate::{
    http,
    types::{Outcome, UnknownReason},
};

impl Solapi {
    fn request(&self, method: reqwest::Method, uri: &str) -> RequestBuilder {
        self.client
            .request(method, format!("{}/{uri}", self.base_url))
            .header(AUTHORIZATION, self.config.authorization())
    }

    /// `messages/v4/send-many/detail`. A refusal comes back as an HTTP error with `errorCode`.
    pub(super) async fn post_send_many(
        &self,
        body: &SendManyBody<'_>,
    ) -> Result<Outcome<SendReceipt>, Error> {
        let res = match self
            .request(reqwest::Method::POST, "messages/v4/send-many/detail")
            .json(body)
            .send()
            .await
        {
            Ok(res) => res,
            Err(err) => return http::send_error(err).map_err(Error::Transport),
        };
        let status = res.status();
        // A 5xx may come after the provider accepted the request, so a retry could send twice.
        if status.is_server_error() {
            return Ok(Outcome::Unknown(UnknownReason::Transport(format!(
                "HTTP {status}"
            ))));
        }
        if !status.is_success() {
            return Err(refusal(res).await);
        }
        match http::send_answer::<SendManyResponse>(res).await {
            Ok(body) => body.into_outcome(),
            Err(reason) => Ok(Outcome::Unknown(reason)),
        }
    }

    /// A GET without side effects.
    pub(super) async fn get<T: DeserializeOwned>(&self, uri: &str) -> Result<T, Error> {
        let res = self
            .request(reqwest::Method::GET, uri)
            .send()
            .await
            .map_err(Error::Transport)?;
        if !res.status().is_success() {
            return Err(refusal(res).await);
        }
        res.json().await.map_err(Error::Transport)
    }
}

impl Solapi {
    /// `POST webhook/v1/outgoing`. Like a send, a failure after the request may have left means
    /// the webhook may exist: that is `Unknown`, never an automatic retry.
    pub(super) async fn post_webhook(
        &self,
        body: &NewWebhook<'_>,
    ) -> Result<Outcome<Webhook>, Error> {
        let res = match self
            .request(reqwest::Method::POST, "webhook/v1/outgoing")
            .json(body)
            .send()
            .await
        {
            Ok(res) => res,
            Err(err) => return http::send_error(err).map_err(Error::Transport),
        };
        let status = res.status();
        if status.is_server_error() {
            return Ok(Outcome::Unknown(UnknownReason::Transport(format!(
                "HTTP {status}"
            ))));
        }
        if !status.is_success() {
            return Err(refusal(res).await);
        }
        match http::send_answer::<Webhook>(res).await {
            Ok(webhook) => Ok(Outcome::Sent(webhook)),
            Err(reason) => Ok(Outcome::Unknown(reason)),
        }
    }

    /// A PUT or DELETE (idempotent, so a transport failure is an error the caller may retry).
    /// Returns the answer body, which may be empty.
    pub(super) async fn send_idempotent(
        &self,
        method: reqwest::Method,
        uri: &str,
        body: Option<&impl Serialize>,
    ) -> Result<Vec<u8>, Error> {
        let mut req = self.request(method, uri);
        if let Some(body) = body {
            req = req.json(body);
        }
        let res = req.send().await.map_err(Error::Transport)?;
        if !res.status().is_success() {
            return Err(refusal(res).await);
        }
        Ok(res.bytes().await.map_err(Error::Transport)?.to_vec())
    }
}

async fn refusal(res: Response) -> Error {
    let status = res.status().as_u16();
    // An error page that is not JSON still carries the status.
    let body = res.json::<ErrorResponse>().await.unwrap_or_default();
    body.into_error(status)
}
