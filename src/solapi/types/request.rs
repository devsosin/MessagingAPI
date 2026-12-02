use std::collections::BTreeMap;

use serde::Serialize;

/// Most messages one [`send_alimtalks`](crate::solapi::Solapi::send_alimtalks) call accepts.
pub const MAX_MESSAGES: usize = 10_000;

/// One Kakao alimtalk. Variables are template names (`회원명`) or already wrapped (`#{회원명}`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alimtalk {
    to: String,
    template_id: String,
    variables: BTreeMap<String, String>,
    custom_fields: BTreeMap<String, String>,
}

impl Alimtalk {
    /// Builds an alimtalk for `to` from template `template_id`; `variables` are `(name, value)` pairs (`회원명` and `#{회원명}` both work).
    pub fn new<K, V>(
        to: impl Into<String>,
        template_id: impl Into<String>,
        variables: impl IntoIterator<Item = (K, V)>,
    ) -> Self
    where
        K: Into<String>,
        V: Into<String>,
    {
        Self {
            to: to.into(),
            template_id: template_id.into(),
            variables: variables
                .into_iter()
                .map(|(k, v)| (template_variable(k.into()), v.into()))
                .collect(),
            custom_fields: BTreeMap::new(),
        }
    }

    /// Adds `customFields` that Solapi returns in the delivery report (e.g. an order id), so a webhook can be matched without a lookup.
    pub fn with_custom_fields<K, V>(mut self, fields: impl IntoIterator<Item = (K, V)>) -> Self
    where
        K: Into<String>,
        V: Into<String>,
    {
        self.custom_fields = fields
            .into_iter()
            .map(|(k, v)| (k.into(), v.into()))
            .collect();
        self
    }
}

fn template_variable(name: String) -> String {
    if name.starts_with("#{") && name.ends_with('}') {
        name
    } else {
        format!("#{{{name}}}")
    }
}

/// `messages/v4/send-many/detail` body.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(in crate::solapi) struct SendManyBody<'a> {
    allow_duplicates: bool,
    messages: Vec<WireMessage<'a>>,
}

impl<'a> SendManyBody<'a> {
    pub(in crate::solapi) fn new(messages: &'a [Alimtalk], from: &'a str, pf_id: &'a str) -> Self {
        Self {
            allow_duplicates: true,
            messages: messages
                .iter()
                .map(|m| WireMessage {
                    to: m.to.as_str(),
                    from,
                    kakao_options: KakaoOptions {
                        pf_id,
                        template_id: m.template_id.as_str(),
                        variables: &m.variables,
                    },
                    custom_fields: &m.custom_fields,
                })
                .collect(),
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct WireMessage<'a> {
    to: &'a str,
    from: &'a str,
    kakao_options: KakaoOptions<'a>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    custom_fields: &'a BTreeMap<String, String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct KakaoOptions<'a> {
    pf_id: &'a str,
    template_id: &'a str,
    variables: &'a BTreeMap<String, String>,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn body_wraps_variables_and_fills_sender() {
        let talks = [Alimtalk::new(
            "01000000000",
            "TPL",
            [("회원명", "홍길동"), ("#{코드}", "A-1")],
        )];
        let body = serde_json::to_value(SendManyBody::new(&talks, "0200000000", "PF")).unwrap();
        // No custom fields: the key is left out.
        assert!(body["messages"][0].get("customFields").is_none());
        assert_eq!(
            body,
            json!({
                "allowDuplicates": true,
                "messages": [{
                    "to": "01000000000",
                    "from": "0200000000",
                    "kakaoOptions": {
                        "pfId": "PF",
                        "templateId": "TPL",
                        "variables": { "#{회원명}": "홍길동", "#{코드}": "A-1" }
                    }
                }]
            })
        );
    }

    #[test]
    fn custom_fields_are_sent_when_set() {
        let talks =
            [Alimtalk::new("01000000000", "TPL", [("a", "b")])
                .with_custom_fields([("order", "42")])];
        let body = serde_json::to_value(SendManyBody::new(&talks, "0200000000", "PF")).unwrap();
        assert_eq!(
            body["messages"][0]["customFields"],
            json!({ "order": "42" })
        );
    }
}
