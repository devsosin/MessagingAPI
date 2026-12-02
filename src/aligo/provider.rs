use reqwest::{RequestBuilder, multipart};

use super::{
    AligoAPI,
    types::{AligoResponse, SendReceipt},
};
use crate::{ClientResult, http, types::Outcome};

impl AligoAPI {
    pub(super) fn post(&self, uri: &str) -> RequestBuilder {
        self.client.post(format!("{}/{uri}", self.base_url))
    }

    pub(super) fn fields(&self, fields: Vec<(String, String)>) -> Vec<(String, String)> {
        let mut all = self.config.auth_fields();
        all.extend(fields);
        all
    }

    /// A form-encoded send (`send_mass/`).
    pub(super) async fn send_form(
        &self,
        uri: &str,
        fields: Vec<(String, String)>,
    ) -> Outcome<SendReceipt> {
        send(self.post(uri).form(&self.fields(fields))).await
    }

    /// A multipart send with one JPEG image (`send/`).
    pub(super) async fn send_with_image(
        &self,
        uri: &str,
        fields: Vec<(String, String)>,
        jpeg: Vec<u8>,
    ) -> ClientResult<Outcome<SendReceipt>> {
        let image = multipart::Part::bytes(jpeg)
            .file_name("image.jpg")
            .mime_str("image/jpeg")?;
        let form = self
            .fields(fields)
            .into_iter()
            .fold(multipart::Form::new(), |form, (k, v)| form.text(k, v))
            .part("image", image);
        Ok(send(self.post(uri).multipart(form)).await)
    }
}

async fn send(request: RequestBuilder) -> Outcome<SendReceipt> {
    match request.send().await {
        // Aligo answers refusals with HTTP 200 and a negative `result_code`. An answer that cannot be
        // read says nothing about whether the message went out.
        Ok(res) => match http::send_answer::<AligoResponse>(res).await {
            Ok(body) => body.into_send_outcome(),
            Err(reason) => Outcome::Unknown(reason),
        },
        Err(err) => http::send_error(&err),
    }
}
