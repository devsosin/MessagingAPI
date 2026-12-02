use reqwest::{RequestBuilder, Response, header::AUTHORIZATION};
use serde::de::DeserializeOwned;

use super::{
    Error, Solapi,
    errors::ErrorResponse,
    types::{SendManyBody, SendManyResponse, SendReceipt},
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

async fn refusal(res: Response) -> Error {
    let status = res.status().as_u16();
    // An error page that is not JSON still carries the status.
    let body = res.json::<ErrorResponse>().await.unwrap_or_default();
    body.into_error(status)
}
