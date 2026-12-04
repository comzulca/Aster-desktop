//! Closed operations the bundled UI may request. Slack data grants no authority.

use serde::Deserialize;

#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Deserialize)]
#[serde(
    tag = "action",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub(crate) enum Intent {
    Status {},
    Connect {
        workspace_id: String,
        channel_id: String,
    },
    Disconnect {
        session_id: String,
    },
    Read {
        session_id: String,
    },
    Send {
        session_id: String,
        text: String,
    },
    Acknowledge {
        operation_id: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slack_intents_accept_only_closed_actions_and_typed_fields() {
        for forged in [
            r#"{"action":"status","url":"https://example.test/"}"#,
            r#"{"action":"connect","workspaceId":"TT","channelId":"CC","token":"forged"}"#,
            r#"{"action":"send","sessionId":"session","text":"test","approved":true}"#,
            r#"{"action":"send","sessionId":"session","text":"test","channelId":"OTHER"}"#,
            r#"{"action":"read","sessionId":12}"#,
            r#"{"action":"execute","command":"mcp"}"#,
        ] {
            assert!(
                serde_json::from_str::<Intent>(forged).is_err(),
                "accepted {forged}"
            );
        }
        assert!(matches!(
            serde_json::from_str::<Intent>(
                r#"{"action":"connect","workspaceId":"TT","channelId":"CC"}"#
            ),
            Ok(Intent::Connect { .. })
        ));
        assert!(matches!(
            serde_json::from_str::<Intent>(r#"{"action":"status"}"#),
            Ok(Intent::Status {})
        ));
    }
}
