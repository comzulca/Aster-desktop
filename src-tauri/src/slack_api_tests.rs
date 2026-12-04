use super::*;

const TEAM: &str = "TEXAMPLE1";
const CHAN: &str = "CEXAMPLE1";

fn example_token() -> BotToken {
    // Synthetic opaque input assembled without a full credential in source.
    BotToken::new(Zeroizing::new(
        ["xoxb-", "fixture", "-", "not-a-secret"].concat(),
    ))
    .unwrap()
}

fn channel_fixture() -> serde_json::Value {
    serde_json::json!({
        "id": CHAN,
        "name": "engineering-fixture",
        "context_team_id": TEAM,
        "shared_team_ids": [TEAM],
        "is_channel": true,
        "is_private": false,
        "is_archived": false,
        "is_shared": false,
        "is_org_shared": false,
        "is_ext_shared": false,
        "is_pending_ext_shared": false
    })
}

#[test]
fn only_exact_bot_scopes_and_bound_identity_are_accepted() {
    for (header, write) in [
        ("channels:read, channels:history", false),
        ("chat:write,channels:history,channels:read", true),
    ] {
        assert_eq!(
            scopes(Some(&HeaderValue::from_static(header))),
            Ok(Scopes { can_post: write })
        );
    }
    for header in [
        "channels:read",
        "channels:history,channels:read,chat:write.public",
        "channels:history,channels:read,groups:history",
        "channels:history,channels:read,channels:read",
        "channels:history,channels:read,",
    ] {
        assert_eq!(
            scopes(Some(&HeaderValue::from_static(header))),
            Err(ApiError::Permissions)
        );
    }
    assert_eq!(scopes(None), Err(ApiError::Permissions));
    let bytes = br#"{"ok":true,"team_id":"TEXAMPLE1","bot_id":"BEXAMPLE1","team":"Synthetic"}"#;
    let matching = response::<AuthWire>(bytes).unwrap();
    assert_eq!(identity(matching, TEAM).unwrap(), "BEXAMPLE1");
    let different = response::<AuthWire>(bytes).unwrap();
    assert_eq!(identity(different, "TOTHER"), Err(ApiError::Workspace));
    let grid = response::<AuthWire>(
        br#"{"ok":true,"team_id":"TEXAMPLE1","bot_id":"BEXAMPLE1","is_enterprise_install":true}"#,
    )
    .unwrap();
    assert_eq!(identity(grid, TEAM), Err(ApiError::Workspace));
    assert!(
        response::<AuthWire>(br#"{"ok":true,"team_id":"TEXAMPLE1","user_id":"UOWNER1"}"#).is_err()
    );
    assert!(BotToken::new(Zeroizing::new(["xoxp-", "fixture-operator"].concat())).is_err());
    assert!(BotToken::new(Zeroizing::new(
        ["xoxb-", "fixture-contains-newline\n"].concat()
    ))
    .is_err());
}

#[test]
fn channel_classification_denies_changed_private_shared_archived_or_ambiguous_metadata() {
    let fixture = channel_fixture();
    let expected: ChannelWire = serde_json::from_value(fixture.clone()).unwrap();
    assert_eq!(
        channel(expected, TEAM, CHAN).unwrap().name,
        "engineering-fixture"
    );
    for (field, value) in [
        ("is_channel", serde_json::json!(false)),
        ("is_private", serde_json::json!(true)),
        ("is_archived", serde_json::json!(true)),
        ("is_shared", serde_json::json!(true)),
        ("is_org_shared", serde_json::json!(true)),
        ("is_ext_shared", serde_json::json!(true)),
        ("is_pending_ext_shared", serde_json::json!(true)),
        ("is_frozen", serde_json::json!(true)),
        ("is_member", serde_json::json!(false)),
        ("id", serde_json::json!("COTHER")),
        ("name", serde_json::json!("bad\u{202e}name")),
        ("context_team_id", serde_json::json!("TOTHER")),
        ("shared_team_ids", serde_json::json!([TEAM, "TOTHER"])),
    ] {
        let mut changed = fixture.clone();
        changed[field] = value;
        assert_eq!(
            channel(serde_json::from_value(changed).unwrap(), TEAM, CHAN),
            Err(ApiError::Channel),
            "{field}"
        );
    }
    let mut incomplete = fixture;
    incomplete.as_object_mut().unwrap().remove("is_ext_shared");
    assert!(serde_json::from_value::<ChannelWire>(incomplete).is_err());
}

#[test]
fn all_requests_stay_at_fixed_methods_with_sensitive_transport_and_exact_post_bytes() {
    let api = SlackApi::new().unwrap();
    let token = example_token();
    let body = PostBody::new(CHAN, "R&D update\nExample").unwrap();
    let calls = [
        (Call::Authorise, Method::POST, AUTH_URL.to_owned()),
        (
            Call::Channel(CHAN),
            Method::GET,
            format!("{CHANNEL_URL}?channel={CHAN}"),
        ),
        (
            Call::History(CHAN),
            Method::GET,
            format!("{HISTORY_URL}?channel={CHAN}&limit={HISTORY_LIMIT}"),
        ),
        (Call::Post(&body), Method::POST, POST_URL.to_owned()),
    ];
    for (call, method, url) in calls {
        let request = api.request(&token, call).unwrap();
        assert_eq!(request.method(), method);
        assert_eq!(request.url().as_str(), url);
        assert!(request.headers()[AUTHORIZATION].is_sensitive());
        assert!(!request.url().as_str().contains(token.0.as_str()));
        if url == POST_URL {
            assert_eq!(
                request.body().and_then(reqwest::Body::as_bytes),
                Some(body.payload().as_bytes())
            );
            let wire: serde_json::Value = serde_json::from_str(body.payload()).unwrap();
            assert_eq!(
                wire,
                serde_json::json!({
                    "channel": CHAN, "text": "R&amp;D update\nExample", "mrkdwn": false,
                    "parse": "none", "unfurl_links": false, "unfurl_media": false,
                })
            );
        }
    }
    assert!(api
        .request(&token, Call::Channel("C1&channel=COTHER"))
        .is_err());
    assert!(api
        .request(&token, Call::History("https://example.test/"))
        .is_err());
    for input in ["", "   ", "<!channel>", "A\u{202e}B", "A\0B"] {
        assert!(PostBody::new(CHAN, input).is_err());
    }
    assert!(PostBody::new(CHAN, &"é".repeat(1000)).is_ok());
    assert!(PostBody::new(CHAN, &"é".repeat(1001)).is_err());
}

#[test]
fn only_bundled_local_origin_and_public_slack_address_sets_are_admitted() {
    for url in [
        "http://tauri.localhost/",
        "https://tauri.localhost/index.html",
    ] {
        assert!(bundled_origin(&Url::parse(url).unwrap()));
    }
    for url in [
        "http://localhost:5173/",
        "https://tauri.localhost.example.test/",
        "https://fake@tauri.localhost/",
        "https://tauri.localhost:8443/",
        "https://tauri.localhost/?some=data",
        "https://tauri.localhost/fixture",
        "file:///index.html",
    ] {
        assert!(!bundled_origin(&Url::parse(url).unwrap()));
    }
    let external = "8.8.8.8:443".parse::<SocketAddr>().unwrap();
    assert!(validated_addresses(vec![external]).is_ok());
    assert!(validated_addresses(vec!["[2600::1]:443".parse().unwrap()]).is_ok());
    assert!(validated_addresses(Vec::new()).is_err());
    assert!(validated_addresses(vec![external; DNS_LIMIT + 1]).is_err());
    for address in [
        "10.1.2.3:443",
        "127.0.0.1:443",
        "100.64.0.1:443",
        "169.254.169.254:443",
        "172.31.0.1:443",
        "192.168.1.1:443",
        "192.0.2.1:443",
        "198.18.0.1:443",
        "224.0.0.1:443",
        "[::]:443",
        "[::1]:443",
        "[::ffff:8.8.8.8]:443",
        "[fc00::1]:443",
        "[fe80::1]:443",
        "[2001:db8::1]:443",
        "[3fff::1]:443",
        "8.8.8.8:80",
    ] {
        let rejected = address.parse().unwrap();
        assert!(
            validated_addresses(vec![external, rejected]).is_err(),
            "{address}"
        );
    }
}

#[test]
fn history_is_bounded_text_only_and_exact_credential_echo_is_redacted() {
    let token = example_token();
    let text = format!(
        "<img src=https://example.test/> {} {}",
        token.0.as_str(),
        "é".repeat(1300)
    );
    let wire = HistoryReply {
        messages: vec![
            MessageWire {
                ts: "100.000001".to_owned(),
                text: Some(text),
            },
            MessageWire {
                ts: "100.000002".to_owned(),
                text: None,
            },
        ],
    };
    let result = history(wire, &token).unwrap();
    assert_eq!(result.len(), 1);
    assert!(result[0]
        .text
        .starts_with("<img src=https://example.test/> [redacted]"));
    assert!(!result[0].text.contains(token.0.as_str()));
    assert!(result[0].text.len() <= DISPLAY_BYTES);
    assert!(result[0].truncated);
    for timestamps in [
        vec!["bad"],
        vec!["100.000001", "100.000001"],
        vec!["100.000001"; HISTORY_LIMIT + 1],
    ] {
        let messages = timestamps
            .iter()
            .map(|ts| MessageWire {
                ts: (*ts).to_owned(),
                text: Some("fixture".to_owned()),
            })
            .collect();
        assert!(history(HistoryReply { messages }, &token).is_err());
    }
}

#[test]
fn posted_receipt_is_bound_to_channel_and_remote_error_is_redacted() {
    let valid =
        br#"{"ok":true,"channel":"CEXAMPLE1","ts":"100.000001","message":{"text":"unused"}}"#;
    assert_eq!(
        posted(response(valid).unwrap(), CHAN).unwrap(),
        "100.000001"
    );
    assert!(posted(response(valid).unwrap(), "COTHER").is_err());
    for (wire, expected) in [
        (
            br#"{"ok":false,"error":"anything else"}"#.as_slice(),
            ApiError::Rejected,
        ),
        (
            br#"{"ok":false,"error":"invalid_auth"}"#.as_slice(),
            ApiError::Credentials,
        ),
        (
            br#"{"ok":false,"error":"not_in_channel"}"#.as_slice(),
            ApiError::Channel,
        ),
        (
            br#"{"ok":false,"error":"missing_scope"}"#.as_slice(),
            ApiError::Permissions,
        ),
        (
            br#"{"ok":true,"ok":false}"#.as_slice(),
            ApiError::Unavailable,
        ),
        (b"<!doctype html>".as_slice(), ApiError::Unavailable),
    ] {
        assert_eq!(response::<PostReply>(wire).err(), Some(expected));
    }
}

#[tokio::test]
async fn credentials_without_write_scope_stop_before_any_post_request() {
    let api = SlackApi::new().unwrap();
    let token = example_token();
    let body = PostBody::new(CHAN, "Synthetic").unwrap();
    assert_eq!(
        api.post(&token, Scopes { can_post: false }, &body).await,
        Err(ApiError::Permissions)
    );
}
