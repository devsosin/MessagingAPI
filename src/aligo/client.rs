use super::{
    AligoAPI, Error,
    types::{AligoResponse, Remain, SendReceipt, TextMessage, TextType, image_fields, mass_fields},
};
use crate::{Result, types::Outcome};

impl AligoAPI {
    /// Sends up to 500 texts in one request (`send_mass/`). Invalid input is an error before
    /// anything is sent; Aligo's answer is the [`Outcome`].
    ///
    /// # Errors
    ///
    /// [`Error::InvalidInput`] for an empty or oversized batch, [`Error::Refused`] when Aligo
    /// refuses, [`Error::Transport`] when the connection never opened. Anything that may have gone
    /// out is `Ok(Outcome::Unknown)`.
    pub async fn send_mass(
        &self,
        messages: &[TextMessage],
        text_type: TextType,
    ) -> Result<Outcome<SendReceipt>> {
        let fields = mass_fields(messages, text_type)?;
        Ok(self.send_form("send_mass/", fields).await?)
    }

    /// Sends one image message (`send/`, MMS) with a JPEG attached.
    ///
    /// # Errors
    ///
    /// Same as [`send_mass`](Self::send_mass), without the batch checks.
    pub async fn send_image(
        &self,
        receiver: &str,
        message: &str,
        jpeg: Vec<u8>,
    ) -> Result<Outcome<SendReceipt>> {
        Ok(self
            .send_with_image("send/", image_fields(receiver, message), jpeg)
            .await?)
    }

    /// Remaining sendable counts (`remain/`). No side effect, so it also serves as a connection test.
    ///
    /// # Errors
    ///
    /// [`Error::Refused`] or [`Error::Transport`].
    pub async fn remain(&self) -> Result<Remain> {
        let res = self
            .post("remain/")
            .form(&self.fields(Vec::new()))
            .send()
            .await
            .map_err(Error::Transport)?;
        let body: AligoResponse = res.json().await.map_err(Error::Transport)?;
        Ok(body.into_remain()?)
    }
}
