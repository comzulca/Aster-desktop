//! Microsoft Graph's closed, delegated Outlook mail contract.
use futures_util::StreamExt;
use reqwest::{header, Client, RequestBuilder, StatusCode, Url};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::HashSet;
use std::future::Future;
use std::time::Duration;
use tokio::sync::watch;
use zeroize::Zeroizing;

pub(crate) const DEVICE_ENDPOINT: &str =
    "https://login.microsoftonline.com/common/oauth2/v2.0/devicecode";
pub(crate) const TOKEN_ENDPOINT: &str =
    "https://login.microsoftonline.com/common/oauth2/v2.0/token";
pub(crate) const GRAPH_SCOPE: &str = "https://graph.microsoft.com/Mail.Read";
pub(crate) const GRAPH_ROOT: &str = "https://graph.microsoft.com/v1.0/me";
pub(crate) const PAGE_SIZE: usize = 20;
const METADATA: &str = "id,subject,from,receivedDateTime,bodyPreview";
const MAX_AUTH_RESPONSE: usize = 32 * 1024;
const MAX_LIST_RESPONSE: usize = 256 * 1024;
const MAX_BODY_RESPONSE: usize = 1024 * 1024;

pub(crate) type Result<T> = std::result::Result<T, &'static str>;

#[derive(Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub(crate) enum Intent {
    Connect { client_id: String },
    CheckSignIn {},
    Inbox {},
    Search { query: String },
    Read { list_id: String, index: usize },
    Disconnect {},
}

#[derive(Serialize)]
#[serde(
    tag = "state",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub(crate) enum Status {
    Disconnected,
    AwaitingSignIn {
        user_code: String,
        verification_uri: String,
        expires_in: u64,
        check_in: u64,
    },
    Connected {
        expires_in: u64,
    },
}

#[derive(Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub(crate) enum Reply {
    Status {
        status: Status,
    },
    Messages {
        list_id: String,
        messages: Vec<Summary>,
        more_available: bool,
    },
    Message {
        message: Message,
    },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Summary {
    pub(crate) subject: String,
    pub(crate) sender: String,
    pub(crate) received_at: String,
    pub(crate) preview: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Message {
    pub(crate) subject: String,
    pub(crate) sender: String,
    pub(crate) received_at: String,
    pub(crate) body: String,
    pub(crate) truncated: bool,
}

pub(crate) fn client_id(value: String) -> Result<String> {
    if value.len() != 36
        || !value.bytes().enumerate().all(|(index, byte)| match index {
            8 | 13 | 18 | 23 => byte == b'-',
            _ => byte.is_ascii_hexdigit(),
        })
        || value == "00000000-0000-0000-0000-000000000000"
    {
        return Err("outlook_client_id_invalid");
    }
    Ok(value.to_ascii_lowercase())
}

pub(crate) fn search_phrase(query: &str) -> Result<&str> {
    // Graph uses KQL. Keep a single quoted phrase with no escape or field syntax.
    if query.len() > 480
        || query.chars().count() > 120
        || query
            .chars()
            .any(|c| hidden_control(c) || matches!(c, '"' | '\\' | ':'))
    {
        return Err("outlook_query_invalid");
    }
    let query = query.trim();
    if query.is_empty() {
        return Err("outlook_query_invalid");
    }
    Ok(query)
}

fn valid_message_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 512
        && id.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'+' | b'/' | b'=')
        })
}

fn endpoint(value: &str) -> Result<Url> {
    Url::parse(value).map_err(|_| "outlook_contract_rejected")
}

pub(crate) fn list_url(query: Option<&str>) -> Result<Url> {
    let path = match query {
        Some(_) => "messages",
        None => "mailFolders/inbox/messages",
    };
    let mut url = endpoint(&format!("{GRAPH_ROOT}/{path}"))?;
    url.query_pairs_mut()
        .append_pair("$top", &PAGE_SIZE.to_string())
        .append_pair("$select", METADATA);
    if let Some(query) = query {
        url.query_pairs_mut()
            .append_pair("$search", &format!("\"{}\"", search_phrase(query)?));
    } else {
        url.query_pairs_mut()
            .append_pair("$orderby", "receivedDateTime desc");
    }
    Ok(url)
}

pub(crate) fn message_url(id: &str) -> Result<Url> {
    if !valid_message_id(id) {
        return Err("outlook_contract_rejected");
    }
    let mut url = endpoint(&format!("{GRAPH_ROOT}/messages"))?;
    url.path_segments_mut()
        .map_err(|_| "outlook_contract_rejected")?
        .push(id);
    url.query_pairs_mut()
        .append_pair("$select", "id,subject,from,receivedDateTime,body");
    Ok(url)
}

fn hidden_control(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

fn display_text(input: String, limit: usize, multiline: bool) -> (String, bool) {
    let mut text = String::new();
    let mut characters = input.chars().filter_map(|c| match c {
        '\n' | '\t' if multiline => Some(c),
        '\n' | '\r' | '\t' => {
            if multiline {
                None
            } else {
                Some(' ')
            }
        }
        c if hidden_control(c) => None,
        _ => Some(c),
    });
    text.extend(characters.by_ref().take(limit));
    (text, characters.next().is_some())
}

fn deserialize_secret<'de, D: Deserializer<'de>>(
    input: D,
) -> std::result::Result<Zeroizing<String>, D::Error> {
    String::deserialize(input).map(Zeroizing::new)
}

fn decode<T: serde::de::DeserializeOwned>(body: &[u8]) -> Result<T> {
    serde_json::from_slice(body).map_err(|_| "outlook_response_invalid")
}

#[derive(Deserialize)]
pub(crate) struct Device {
    #[serde(deserialize_with = "deserialize_secret")]
    device_code: Zeroizing<String>,
    pub(crate) user_code: String,
    pub(crate) verification_uri: String,
    pub(crate) expires_in: u64,
    pub(crate) interval: u64,
}

fn parse_device(body: &[u8]) -> Result<Device> {
    let device: Device = decode(body)?;
    if device.device_code.is_empty()
        || device.device_code.len() > 4096
        || !device.device_code.bytes().all(|b| b.is_ascii_graphic())
        || !(4..=32).contains(&device.user_code.len())
        || !device
            .user_code
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        || !matches!(
            device.verification_uri.as_str(),
            "https://microsoft.com/devicelogin" | "https://www.microsoft.com/devicelogin"
        )
        || !(1..=900).contains(&device.expires_in)
        || !(1..=60).contains(&device.interval)
    {
        return Err("outlook_response_invalid");
    }
    Ok(device)
}

#[derive(Deserialize)]
pub(crate) struct Token {
    #[serde(deserialize_with = "deserialize_secret")]
    pub(crate) access_token: Zeroizing<String>,
    token_type: String,
    scope: String,
    pub(crate) expires_in: u64,
}

pub(crate) enum Poll {
    Pending,
    SlowDown,
    Declined,
    Expired,
    Granted(Token),
}

fn parse_poll(status: StatusCode, body: &[u8]) -> Result<Poll> {
    if status == StatusCode::OK {
        let mut token: Token = decode(body)?;
        if !token.token_type.eq_ignore_ascii_case("bearer")
            || !matches!(token.scope.trim(), "Mail.Read" | GRAPH_SCOPE)
            || token.access_token.is_empty()
            || token.access_token.len() > 16 * 1024
            || !token.access_token.bytes().all(|b| b.is_ascii_graphic())
            || token.expires_in == 0
        {
            return Err("outlook_authorisation_invalid");
        }
        token.expires_in = token.expires_in.min(3600);
        return Ok(Poll::Granted(token));
    }
    if status != StatusCode::BAD_REQUEST {
        return Err(service_error(status));
    }
    #[derive(Deserialize)]
    struct OAuthFailure {
        error: String,
    }
    match decode::<OAuthFailure>(body)?.error.as_str() {
        "authorization_pending" => Ok(Poll::Pending),
        "slow_down" => Ok(Poll::SlowDown),
        "authorization_declined" | "access_denied" => Ok(Poll::Declined),
        "expired_token" => Ok(Poll::Expired),
        _ => Err("outlook_sign_in_failed"),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GraphMessage {
    id: String,
    subject: Option<String>,
    from: Option<Recipient>,
    received_date_time: Option<String>,
    body_preview: Option<String>,
    body: Option<Body>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Recipient {
    email_address: Option<Address>,
}

#[derive(Deserialize)]
struct Address {
    name: Option<String>,
    address: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Body {
    content_type: String,
    content: String,
}

impl GraphMessage {
    fn summary(&mut self) -> Summary {
        let sender = self
            .from
            .take()
            .and_then(|from| from.email_address)
            .map(|email| match (email.name, email.address) {
                (Some(name), Some(address))
                    if !name.is_empty() && !address.is_empty() && name != address =>
                {
                    format!("{name} <{address}>")
                }
                (name, address) => address.or(name).unwrap_or_default(),
            })
            .unwrap_or_default();
        Summary {
            subject: display_text(self.subject.take().unwrap_or_default(), 320, false).0,
            sender: display_text(sender, 320, false).0,
            received_at: display_text(
                self.received_date_time.take().unwrap_or_default(),
                64,
                false,
            )
            .0,
            preview: display_text(self.body_preview.take().unwrap_or_default(), 256, false).0,
        }
    }
}

pub(crate) struct Page {
    pub(crate) entries: Vec<(String, Summary)>,
    pub(crate) more_available: bool,
}

fn parse_list(body: &[u8]) -> Result<Page> {
    #[derive(Deserialize)]
    struct Wire {
        value: Vec<GraphMessage>,
        #[serde(rename = "@odata.nextLink")]
        next_link: Option<serde::de::IgnoredAny>,
    }
    let Wire { value, next_link } = decode(body)?;
    if value.len() > PAGE_SIZE {
        return Err("outlook_response_invalid");
    }
    let mut seen = HashSet::with_capacity(value.len());
    let mut entries = Vec::with_capacity(value.len());
    for mut message in value {
        if !valid_message_id(&message.id) || !seen.insert(message.id.clone()) {
            return Err("outlook_response_invalid");
        }
        let summary = message.summary();
        entries.push((message.id, summary));
    }
    Ok(Page {
        entries,
        more_available: next_link.is_some(),
    })
}

fn parse_message(body: &[u8], expected_id: &str) -> Result<Message> {
    let mut wire: GraphMessage = decode(body)?;
    if wire.id != expected_id {
        return Err("outlook_response_invalid");
    }
    let body = wire.body.take().ok_or("outlook_response_invalid")?;
    if !body.content_type.eq_ignore_ascii_case("text") {
        return Err("outlook_plain_text_unavailable");
    }
    let Summary {
        subject,
        sender,
        received_at,
        ..
    } = wire.summary();
    let (body, truncated) = display_text(body.content, 32_000, true);
    Ok(Message {
        subject,
        sender,
        received_at,
        body,
        truncated,
    })
}

fn service_error(status: StatusCode) -> &'static str {
    match status {
        StatusCode::TOO_MANY_REQUESTS => "outlook_rate_limited",
        StatusCode::UNAUTHORIZED => "outlook_reconnect_required",
        StatusCode::FORBIDDEN => "outlook_permission_unavailable",
        StatusCode::NOT_FOUND => "outlook_resource_unavailable",
        _ => "outlook_service_unavailable",
    }
}

fn append_response(bytes: &mut Vec<u8>, chunk: &[u8], limit: usize) -> Result<()> {
    if chunk.len() > limit.saturating_sub(bytes.len()) {
        return Err("outlook_response_limit");
    }
    bytes.extend_from_slice(chunk);
    Ok(())
}

async fn response(
    request: RequestBuilder,
    limit: usize,
    allow_oauth_error: bool,
) -> Result<(StatusCode, Zeroizing<Vec<u8>>)> {
    let response = request
        .send()
        .await
        .map_err(|_| "outlook_service_unavailable")?;
    let status = response.status();
    if status != StatusCode::OK && !(allow_oauth_error && status == StatusCode::BAD_REQUEST) {
        return Err(service_error(status));
    }
    if response
        .content_length()
        .is_some_and(|length| length > limit as u64)
    {
        return Err("outlook_response_limit");
    }
    let mut stream = response.bytes_stream();
    let mut bytes = Zeroizing::new(Vec::new());
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|_| "outlook_service_unavailable")?;
        append_response(&mut bytes, &chunk, limit)?;
    }
    Ok((status, bytes))
}

fn form_url(client_id: &str, device_code: Option<&str>) -> Result<Url> {
    let mut form = endpoint(DEVICE_ENDPOINT)?;
    form.query_pairs_mut().append_pair("client_id", client_id);
    if let Some(device_code) = device_code {
        form.query_pairs_mut()
            .append_pair("grant_type", "urn:ietf:params:oauth:grant-type:device_code")
            .append_pair("device_code", device_code);
    } else {
        form.query_pairs_mut().append_pair("scope", GRAPH_SCOPE);
    }
    Ok(form)
}

pub(crate) struct Graph(Client);

impl Graph {
    pub(crate) fn new() -> Result<Self> {
        Client::builder()
            .https_only(true)
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(15))
            .user_agent("Aster-Desktop-Outlook")
            .build()
            .map(Self)
            .map_err(|_| "outlook_service_unavailable")
    }

    fn oauth(&self, client_id: &str, device_code: Option<&str>) -> Result<RequestBuilder> {
        let encoded = form_url(client_id, device_code)?;
        let destination = if device_code.is_some() {
            TOKEN_ENDPOINT
        } else {
            DEVICE_ENDPOINT
        };
        let body = encoded
            .query()
            .ok_or("outlook_contract_rejected")?
            .to_owned();
        Ok(self
            .0
            .post(destination)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(body))
    }

    pub(crate) async fn device(&self, client_id: &str) -> Result<Device> {
        let (_, body) = response(self.oauth(client_id, None)?, MAX_AUTH_RESPONSE, false).await?;
        parse_device(&body)
    }

    pub(crate) async fn poll(&self, client_id: &str, device: &Device) -> Result<Poll> {
        let (status, body) = response(
            self.oauth(client_id, Some(&device.device_code))?,
            MAX_AUTH_RESPONSE,
            true,
        )
        .await?;
        parse_poll(status, &body)
    }

    fn get(&self, url: Url, token: &str) -> RequestBuilder {
        self.0
            .get(url)
            .bearer_auth(token)
            .header(header::ACCEPT, "application/json")
    }

    pub(crate) async fn list(&self, query: Option<&str>, token: &str) -> Result<Page> {
        let (_, body) =
            response(self.get(list_url(query)?, token), MAX_LIST_RESPONSE, false).await?;
        parse_list(&body)
    }

    pub(crate) async fn message(&self, id: &str, token: &str) -> Result<Message> {
        let request = self
            .get(message_url(id)?, token)
            .header("Prefer", "outlook.body-content-type=\"text\"");
        let (_, body) = response(request, MAX_BODY_RESPONSE, false).await?;
        parse_message(&body, id)
    }
}

pub(crate) async fn cancellable<T>(
    cancellation: &watch::Receiver<bool>,
    work: impl Future<Output = Result<T>>,
) -> Result<T> {
    if *cancellation.borrow() {
        return Err("outlook_cancelled");
    }
    let mut cancellation = cancellation.clone();
    tokio::select! {
        biased;
        _ = cancellation.changed() => Err("outlook_cancelled"),
        result = work => result,
    }
}

#[cfg(test)]
pub(crate) mod fixtures {
    use super::*;
    use serde_json::json;

    pub(crate) const CLIENT_ID: &str = "01234567-89ab-cdef-0123-456789abcdef";

    fn device_wire() -> serde_json::Value {
        json!({
            "device_code": "fixture-device=abc&scope=other",
            "user_code": "QA67-ASTER",
            "verification_uri": "https://microsoft.com/devicelogin",
            "interval": 5,
            "expires_in": 900
        })
    }

    fn token_wire() -> serde_json::Value {
        json!({
            "access_token": "fixture-access-token",
            "token_type": "Bearer",
            "scope": "Mail.Read",
            "expires_in": 7200
        })
    }

    pub(crate) fn device_fixture() -> Device {
        parse_device(device_wire().to_string().as_bytes()).unwrap()
    }

    pub(crate) fn granted_fixture() -> Poll {
        parse_poll(StatusCode::OK, token_wire().to_string().as_bytes()).unwrap()
    }

    #[test]
    fn outlook_oauth_routes_and_form_are_fixed() {
        let api = Graph::new().unwrap();
        let begin = api.oauth(CLIENT_ID, None).unwrap().build().unwrap();
        assert_eq!(begin.method(), reqwest::Method::POST);
        assert_eq!(begin.url().as_str(), DEVICE_ENDPOINT);
        assert!(!begin.headers().contains_key(header::AUTHORIZATION));
        assert_eq!(
            begin.headers()[header::CONTENT_TYPE],
            "application/x-www-form-urlencoded"
        );
        let form = form_url(CLIENT_ID, None).unwrap();
        assert_eq!(
            begin.body().unwrap().as_bytes().unwrap(),
            form.query().unwrap().as_bytes()
        );
        assert_eq!(
            form.query_pairs().collect::<Vec<_>>(),
            [
                ("client_id".into(), CLIENT_ID.into()),
                ("scope".into(), GRAPH_SCOPE.into()),
            ]
        );
        let device = device_fixture();
        let poll = api
            .oauth(CLIENT_ID, Some(&device.device_code))
            .unwrap()
            .build()
            .unwrap();
        assert_eq!(poll.url().as_str(), TOKEN_ENDPOINT);
        assert!(!poll.headers().contains_key(header::AUTHORIZATION));
        let form = form_url(CLIENT_ID, Some(&device.device_code)).unwrap();
        assert_eq!(
            poll.body().unwrap().as_bytes().unwrap(),
            form.query().unwrap().as_bytes()
        );
        assert_eq!(
            form.query_pairs().collect::<Vec<_>>(),
            [
                ("client_id".into(), CLIENT_ID.into()),
                (
                    "grant_type".into(),
                    "urn:ietf:params:oauth:grant-type:device_code".into()
                ),
                ("device_code".into(), device.device_code.as_str().into()),
            ]
        );
    }

    #[test]
    fn outlook_id_and_intents_deny_fields_for_expanded_authority() {
        assert_eq!(
            client_id(CLIENT_ID.to_ascii_uppercase()).unwrap(),
            CLIENT_ID
        );
        assert_eq!(client_id("0".repeat(36)), Err("outlook_client_id_invalid"));
        assert!(client_id("00000000-0000-0000-0000-000000000000".into()).is_err());
        assert!(client_id("01234567-89ab-cdef-0123-456789abcdeg".into()).is_err());
        assert!(serde_json::from_value::<Intent>(json!({ "kind": "send" })).is_err());
        for kind in ["inbox", "checkSignIn", "disconnect"] {
            assert!(serde_json::from_value::<Intent>(json!({ "kind": kind })).is_ok());
            assert!(serde_json::from_value::<Intent>(
                json!({ "kind": kind, "url": "https://example.test" })
            )
            .is_err());
        }
        assert!(serde_json::from_value::<Intent>(
            json!({ "kind": "inbox", "mailbox": "someone-else" })
        )
        .is_err());
        assert!(serde_json::from_value::<Intent>(
            json!({ "kind": "read", "listId": "1", "index": 0, "id": "AQA" })
        )
        .is_err());
        assert!(serde_json::from_value::<Intent>(
            json!({ "kind": "search", "query": "hello", "cursor": "https://example.test" })
        )
        .is_err());
        assert!(matches!(
            serde_json::from_value::<Intent>(json!({ "kind": "read", "listId": "1", "index": 0 }))
                .unwrap(),
            Intent::Read { index: 0, .. }
        ));
    }

    #[test]
    fn outlook_device_rejects_altered_origin_path_token_and_interval() {
        for (field, invalid) in [
            (
                "verification_uri",
                json!("https://microsoft.com.example.test/devicelogin"),
            ),
            (
                "verification_uri",
                json!("https://microsoft.com/devicelogin?user_code=OTHER"),
            ),
            (
                "verification_uri",
                json!("https://microsoft.com@evil.example/devicelogin"),
            ),
            (
                "verification_uri",
                json!("http://microsoft.com/devicelogin"),
            ),
            ("interval", json!(0)),
            ("expires_in", json!(901)),
            ("user_code", json!("ABC DEF")),
            ("device_code", json!("device\nline")),
        ] {
            let mut wire = device_wire();
            wire[field] = invalid;
            assert!(
                parse_device(wire.to_string().as_bytes()).is_err(),
                "{field}"
            );
        }
    }

    #[test]
    fn outlook_token_rejects_extra_scopes_and_non_bearer_credentials() {
        let Poll::Granted(token) = granted_fixture() else {
            panic!("fixture grant refused");
        };
        assert_eq!(token.expires_in, 3600);
        for (field, invalid) in [
            ("scope", json!("Mail.Read Mail.Send")),
            ("scope", json!("Mail.ReadBasic")),
            ("scope", json!("Mail.ReadWrite")),
            ("scope", json!("")),
            ("token_type", json!("Basic")),
            ("access_token", json!("header\r\ninjected=true")),
            ("expires_in", json!(0)),
        ] {
            let mut wire = token_wire();
            wire[field] = invalid;
            assert!(
                matches!(
                    parse_poll(StatusCode::OK, wire.to_string().as_bytes()),
                    Err("outlook_authorisation_invalid")
                ),
                "{field}"
            );
        }
    }

    #[test]
    fn outlook_poll_treats_provider_errors_as_fixed_codes() {
        let poll = |error| {
            parse_poll(
                StatusCode::BAD_REQUEST,
                json!({
                    "error": error, "error_description": "Synthetic internal data"
                })
                .to_string()
                .as_bytes(),
            )
        };
        assert!(matches!(poll("authorization_pending"), Ok(Poll::Pending)));
        assert!(matches!(poll("slow_down"), Ok(Poll::SlowDown)));
        assert!(matches!(poll("authorization_declined"), Ok(Poll::Declined)));
        assert!(matches!(poll("expired_token"), Ok(Poll::Expired)));
        assert!(matches!(
            poll("invalid_grant"),
            Err("outlook_sign_in_failed")
        ));
        assert!(matches!(
            parse_poll(StatusCode::TOO_MANY_REQUESTS, b"fixture"),
            Err("outlook_rate_limited")
        ));
    }

    #[test]
    fn outlook_graph_requests_are_bounded_read_only_and_cannot_change_destination() {
        let api = Graph::new().unwrap();
        let inbox = list_url(None).unwrap();
        assert_eq!(inbox.scheme(), "https");
        assert_eq!(inbox.host_str(), Some("graph.microsoft.com"));
        assert_eq!(inbox.path(), "/v1.0/me/mailFolders/inbox/messages");
        assert!(inbox
            .query_pairs()
            .any(|(name, value)| name == "$top" && value == "20"));
        assert!(inbox
            .query_pairs()
            .any(|(name, value)| name == "$orderby" && value == "receivedDateTime desc"));
        let phrase = "  réunion & next=x + Q4  ";
        let search = list_url(Some(phrase)).unwrap();
        assert_eq!(search.path(), "/v1.0/me/messages");
        let parameters = search.query_pairs().collect::<Vec<_>>();
        assert_eq!(parameters.len(), 3);
        assert_eq!(parameters[2].1, "\"réunion & next=x + Q4\"");
        for query in [
            "",
            "\" OR body",
            "from:me",
            "line\nhere",
            "back\\slash",
            "text\u{202e}test",
        ] {
            assert!(list_url(Some(query)).is_err(), "{query:?}");
        }
        assert!(list_url(Some(&"🧪".repeat(121))).is_err());
        let id = "AAA/BBB+h=";
        let detail_url = message_url(id).unwrap();
        assert_eq!(detail_url.path_segments().unwrap().count(), 4);
        assert!(detail_url.path().ends_with("/AAA%2FBBB+h="));
        for invalid in ["../messages", "A?B", "A%2FB", "https://example.test", ""] {
            assert!(message_url(invalid).is_err(), "{invalid:?}");
        }
        let request = api
            .get(detail_url, "fixture-access-token")
            .header("Prefer", "outlook.body-content-type=\"text\"")
            .build()
            .unwrap();
        assert_eq!(request.method(), reqwest::Method::GET);
        assert_eq!(request.url().host_str(), Some("graph.microsoft.com"));
        assert!(request.headers()[header::AUTHORIZATION].is_sensitive());
        assert_eq!(
            request.headers()["prefer"],
            "outlook.body-content-type=\"text\""
        );
        assert!(request.body().is_none());
    }

    #[test]
    fn outlook_graph_only_exposes_bounded_metadata_for_current_results() {
        let wire = json!({
            "value": [{
                "id": "AQA/X", "subject": "Quarterly\u{202e} results",
                "receivedDateTime": "2026-11-29T00:00:00Z",
                "from": {"emailAddress": {"name": "QA", "address": "qa@example.test"}},
                "bodyPreview": "<img src='https://example.test'>",
                "body": {"contentType": "text", "content": "Not sent to the result list."}
            }],
            "@odata.nextLink": "https://example.test/synthetic-next"
        });
        let page = parse_list(wire.to_string().as_bytes()).unwrap();
        assert!(page.more_available);
        assert_eq!(page.entries[0].0, "AQA/X");
        let metadata = serde_json::to_value(&page.entries[0].1).unwrap();
        assert_eq!(metadata["subject"], "Quarterly results");
        assert_eq!(metadata["sender"], "QA <qa@example.test>");
        assert!(metadata.get("id").is_none());
        assert!(metadata.get("body").is_none());
        let duplicates = json!({ "value": [{"id": "AQAX"}, {"id": "AQAX"}] });
        assert!(parse_list(duplicates.to_string().as_bytes()).is_err());
        let too_many = json!({ "value": (0..=PAGE_SIZE).map(|i| json!({"id": i.to_string()})).collect::<Vec<_>>() });
        assert!(parse_list(too_many.to_string().as_bytes()).is_err());
    }

    #[test]
    fn outlook_graph_checks_body_type_identity_size_and_unicode() {
        let source = "🧪".repeat(32_001);
        let mut wire = json!({ "id": "AQAX", "body": {"contentType": "text", "content": source} });
        let message = parse_message(wire.to_string().as_bytes(), "AQAX").unwrap();
        assert!(message.truncated);
        assert_eq!(message.body.chars().count(), 32_000);
        assert!(parse_message(wire.to_string().as_bytes(), "AQAZ").is_err());
        wire["body"]["contentType"] = json!("html");
        assert!(matches!(
            parse_message(wire.to_string().as_bytes(), "AQAX"),
            Err("outlook_plain_text_unavailable")
        ));
        let mut response = b"ab".to_vec();
        append_response(&mut response, b"cd", 4).unwrap();
        assert_eq!(
            append_response(&mut response, b"e", 4),
            Err("outlook_response_limit")
        );
        assert_eq!(&response, b"abcd");
    }

    #[tokio::test]
    async fn outlook_cancelled_flow_does_not_poll_network_future() {
        let (sender, cancellation) = watch::channel(false);
        sender.send_replace(true);
        let result = cancellable(&cancellation, async {
            panic!("a cancelled flow dispatched network work");
            #[allow(unreachable_code)]
            Ok(())
        })
        .await;
        assert_eq!(result, Err("outlook_cancelled"));
    }

    #[tokio::test]
    async fn outlook_cancellation_drops_pending_response() {
        let (sender, cancellation) = watch::channel(false);
        let operation = cancellable(&cancellation, std::future::pending::<Result<()>>());
        let (result, _) = tokio::join!(operation, async {
            tokio::task::yield_now().await;
            sender.send_replace(true);
        });
        assert_eq!(result, Err("outlook_cancelled"));
    }
}
