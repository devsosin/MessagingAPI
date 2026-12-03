use serde::Deserialize;

use super::delivery::MessageStatus;
use crate::{
    solapi::errors::{Error, refusal_kind},
    types::{Outcome, UnknownReason},
};

/// What Solapi accepted: the group to look up later and the messages refused at registration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SendReceipt {
    group_id: String,
    registered: i64,
    refused: Vec<MessageStatus>,
}

impl SendReceipt {
    /// Solapi group id; keep it to look the group up with [`group_messages`](crate::solapi::Solapi::group_messages).
    pub fn group_id(&self) -> &str {
        &self.group_id
    }

    /// Number of messages registered in the group.
    pub fn registered(&self) -> i64 {
        self.registered
    }

    /// Messages refused at registration; the others are in the group.
    pub fn refused(&self) -> &[MessageStatus] {
        &self.refused
    }
}

/// A 2xx `send-many` answer: the group at the top level, or under `groupInfo` (`send-many/detail`).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(in crate::solapi) struct SendManyResponse {
    #[serde(flatten)]
    group: GroupInfo,
    #[serde(default)]
    group_info: Option<GroupInfo>,
    #[serde(default)]
    failed_message_list: Vec<MessageStatus>,
}

impl SendManyResponse {
    /// Every message refused at registration → nothing was sent and no result will follow.
    pub(in crate::solapi) fn into_outcome(self) -> Result<Outcome<SendReceipt>, Error> {
        let group = self.group_info.unwrap_or(self.group);
        if group.count.registered_success == 0 && group.count.registered_failed > 0 {
            let first = self.failed_message_list.first();
            let message = first
                .map(MessageStatus::describe)
                .unwrap_or_else(|| "every message was refused at registration".into());
            let code = first.map(MessageStatus::code);
            return Err(Error::Refused {
                kind: refusal_kind(code.as_ref(), &message),
                code,
                message,
            });
        }
        match group.group_id.or(group.id) {
            Some(group_id) => Ok(Outcome::Sent(SendReceipt {
                group_id,
                registered: group.count.registered_success,
                refused: self.failed_message_list,
            })),
            // Accepted, but nothing to look the result up with.
            None => Ok(Outcome::Unknown(UnknownReason::NoGroupId)),
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GroupInfo {
    // Solapi sends both with the same value. An alias would reject the pair as a duplicate field.
    #[serde(default)]
    group_id: Option<String>,
    #[serde(default, rename = "_id")]
    id: Option<String>,
    #[serde(default)]
    count: Count,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Count {
    #[serde(default)]
    registered_failed: i64,
    #[serde(default)]
    registered_success: i64,
}

/// Account balance (`cash/v1/balance`).
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct Balance {
    #[serde(default)]
    balance: f64,
    #[serde(default)]
    point: f64,
}

impl Balance {
    /// Account balance (money).
    pub fn balance(&self) -> f64 {
        self.balance
    }

    /// Account points.
    pub fn point(&self) -> f64 {
        self.point
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{errors::ErrorKind, solapi::errors::DeliveryCode};

    fn answer(value: serde_json::Value) -> Result<Outcome<SendReceipt>, Error> {
        serde_json::from_value::<SendManyResponse>(value)
            .expect("send answer")
            .into_outcome()
    }

    fn send_answer(value: serde_json::Value) -> Outcome<SendReceipt> {
        answer(value).expect("accepted")
    }

    #[test]
    fn send_answer_checks_registration() {
        // `send-many`: the group at the top level.
        let Outcome::Sent(receipt) = send_answer(json!({
            "groupId": "G1", "count": { "registeredFailed": 0, "registeredSuccess": 1 }
        })) else {
            panic!("expected sent")
        };
        assert_eq!(receipt.group_id(), "G1");

        // `send-many/detail` (Solapi's example): one refused, one registered → still sent.
        let Outcome::Sent(partly) = send_answer(json!({
            "groupInfo": { "groupId": "G2", "count": { "registeredFailed": 1, "registeredSuccess": 1 } },
            "failedMessageList": [{ "to": "01099999999", "type": "SMS", "statusCode": "3040",
                                    "statusMessage": "등록되지 않은 발신번호입니다." }],
            "messageList": [{ "messageId": "M1", "statusCode": "2000", "statusMessage": "정상 접수" }]
        })) else {
            panic!("expected sent")
        };
        assert_eq!(partly.group_id(), "G2");
        assert_eq!(
            partly.refused()[0].describe(),
            "3040 등록되지 않은 발신번호입니다."
        );

        // Every message refused: failed now, nothing to wait for.
        let Err(Error::Refused {
            kind,
            code,
            message,
        }) = answer(json!({
            "groupInfo": { "groupId": "G3", "count": { "registeredFailed": 1, "registeredSuccess": 0 } },
            "failedMessageList": [{ "statusCode": "1030", "statusMessage": "잔액 부족" }]
        }))
        else {
            panic!("expected refused")
        };
        assert_eq!(kind, ErrorKind::LowBalance);
        assert_eq!(code, Some(DeliveryCode::Unknown("1030".into())));
        assert_eq!(message, "1030 잔액 부족");

        // 3032 (미가입자) is a refused receiver number by its code, whatever the wording.
        let Err(Error::Refused { kind, code, .. }) = answer(json!({
            "groupInfo": { "groupId": "G4", "count": { "registeredFailed": 1, "registeredSuccess": 0 } },
            "failedMessageList": [{ "statusCode": "3032", "statusMessage": "미가입자" }]
        })) else {
            panic!("expected refused")
        };
        assert_eq!(kind, ErrorKind::InvalidNumber);
        assert_eq!(code, Some(DeliveryCode::Unknown("3032".into())));
    }

    #[test]
    fn send_answer_reads_the_group_id_sent_with_its_id() {
        // Solapi sends `_id` and `groupId` with the same value (MSG-002).
        for answer in [
            json!({ "groupInfo": { "_id": "G9", "groupId": "G9",
                                   "count": { "registeredFailed": 0, "registeredSuccess": 2 } },
                    "failedMessageList": [] }),
            json!({ "_id": "G9", "groupId": "G9",
                    "count": { "registeredFailed": 0, "registeredSuccess": 2 } }),
            json!({ "groupInfo": { "_id": "G9",
                                   "count": { "registeredFailed": 0, "registeredSuccess": 2 } } }),
        ] {
            let Outcome::Sent(receipt) = send_answer(answer.clone()) else {
                panic!("expected sent: {answer}")
            };
            assert_eq!(receipt.group_id(), "G9");
            assert_eq!(receipt.registered(), 2);
        }
    }
}
