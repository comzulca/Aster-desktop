//! The Gmail REST contract. IDs, URLs, scopes and wire sizes are bounded.
pub(crate) use crate::google_oauth::Token;
use crate::google_oauth::{self, DesktopClient, Exchange};
use base64::{
    engine::general_purpose::{URL_SAFE, URL_SAFE_NO_PAD},
    Engine,
};
use futures_util::{stream, StreamExt, TryStreamExt};
use reqwest::{header, Client, RequestBuilder, StatusCode, Url};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use zeroize::Zeroizing;

pub(crate) const SCOPE: &str = "https://www.googleapis.com/auth/gmail.readonly";
pub(crate) const MESSAGES: &str = "https://gmail.googleapis.com/gmail/v1/users/me/messages";
pub(crate) const PAGE_SIZE: usize = 10;
const MAX_METADATA: usize = 32 * 1024;
const MAX_MESSAGE: usize = 1024 * 1024;
pub(crate) type Result<T> = std::result::Result<T, &'static str>;

pub(crate) fn oauth_error(error: &str) -> &'static str {
    match error {
        "google_cancelled" => "gmail_cancelled",
        "google_host_unavailable" => "gmail_host_unavailable",
        "google_oauth_unavailable" => "gmail_oauth_unavailable",
        "google_client_file_invalid" => "gmail_client_file_invalid",
        "google_callback_limit" => "gmail_callback_limit",
        "google_browser_unavailable" => "gmail_browser_unavailable",
        "google_sign_in_expired" => "gmail_sign_in_expired",
        "google_sign_in_declined" => "gmail_sign_in_declined",
        "google_sign_in_rejected" => "gmail_sign_in_rejected",
        "google_authorisation_invalid" => "gmail_authorisation_invalid",
        "google_rate_limited" => "gmail_rate_limited",
        "google_response_limit" => "gmail_response_limit",
        "google_response_invalid" => "gmail_response_invalid",
        _ => "gmail_unavailable",
    }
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

pub(crate) struct Page {
    pub(crate) entries: Vec<(String, Summary)>,
    pub(crate) more_available: bool,
}

fn unsafe_control(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

pub(crate) fn search_query(query: &str) -> Result<&str> {
    if query.len() > 800
        || query.chars().count() > 200
        || query.chars().any(unsafe_control)
        || query.trim().is_empty()
    {
        return Err("gmail_query_invalid");
    }
    Ok(query.trim())
}

fn view_text(input: &str, limit: usize, multiline: bool) -> (String, bool) {
    let mut chars = input.chars().filter_map(|c| match c {
        '\n' | '\t' if multiline => Some(c),
        '\r' if multiline => None,
        '\n' | '\r' | '\t' => Some(' '),
        c if unsafe_control(c) => None,
        _ => Some(c),
    });
    let output = chars.by_ref().take(limit).collect();
    (output, chars.next().is_some())
}

pub(crate) fn endpoint(url: &str) -> Result<Url> {
    Url::parse(url).map_err(|_| "gmail_contract_invalid")
}

fn valid_id(id: &str) -> bool {
    (1..=128).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

fn list_url(query: Option<&str>) -> Result<Url> {
    let mut url = endpoint(MESSAGES)?;
    {
        let mut pairs = url.query_pairs_mut();
        pairs
            .append_pair("maxResults", &PAGE_SIZE.to_string())
            .append_pair("includeSpamTrash", "false")
            .append_pair("fields", "messages(id),nextPageToken");
        if let Some(query) = query {
            pairs.append_pair("q", search_query(query)?);
        } else {
            pairs.append_pair("labelIds", "INBOX");
        }
    }
    Ok(url)
}

enum Format {
    Metadata,
    Full,
}

fn message_url(id: &str, format: Format) -> Result<Url> {
    if !valid_id(id) {
        return Err("gmail_contract_invalid");
    }
    let mut url = endpoint(MESSAGES)?;
    url.path_segments_mut()
        .map_err(|_| "gmail_contract_invalid")?
        .push(id);
    {
        let mut pairs = url.query_pairs_mut();
        match format {
            Format::Metadata => {
                pairs
                    .append_pair("format", "metadata")
                    .append_pair("fields", "id,snippet,payload(headers)");
                for name in ["Subject", "From", "Date"] {
                    pairs.append_pair("metadataHeaders", name);
                }
            }
            Format::Full => {
                pairs
                    .append_pair("format", "full")
                    .append_pair("fields", "id,payload");
            }
        }
    }
    Ok(url)
}

fn decode<'a, T: Deserialize<'a>>(bytes: &'a [u8]) -> Result<T> {
    serde_json::from_slice(bytes).map_err(|_| "gmail_response_invalid")
}

fn list_ids(bytes: &[u8]) -> Result<(Vec<String>, bool)> {
    #[derive(Deserialize)]
    struct Row {
        id: String,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Wire {
        #[serde(default)]
        messages: Vec<Row>,
        next_page_token: Option<serde::de::IgnoredAny>,
    }
    let wire: Wire = decode(bytes)?;
    let mut seen = HashSet::new();
    if wire.messages.len() > PAGE_SIZE
        || !wire
            .messages
            .iter()
            .all(|row| valid_id(&row.id) && seen.insert(&row.id))
    {
        return Err("gmail_response_invalid");
    }
    Ok((
        wire.messages.into_iter().map(|row| row.id).collect(),
        wire.next_page_token.is_some(),
    ))
}

#[derive(Deserialize)]
struct WireMessage {
    id: String,
    #[serde(default)]
    snippet: String,
    payload: Option<Part>,
}

#[derive(Deserialize)]
struct Header {
    name: String,
    value: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Part {
    #[serde(default)]
    mime_type: String,
    #[serde(default)]
    filename: String,
    #[serde(default)]
    headers: Vec<Header>,
    #[serde(default)]
    parts: Vec<Part>,
    body: Option<PartBody>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PartBody {
    data: Option<String>,
    attachment_id: Option<serde::de::IgnoredAny>,
    size: Option<u64>,
}

impl Part {
    fn header(&self, key: &str) -> &str {
        self.headers
            .iter()
            .find(|h| h.name.eq_ignore_ascii_case(key))
            .map_or("", |header| header.value.as_str())
    }

    fn plain_part(&self, depth: usize) -> Option<&str> {
        let disposition = self.header("Content-Disposition").split(';').next()?.trim();
        if depth == 0 || !self.filename.is_empty() || disposition.eq_ignore_ascii_case("attachment")
        {
            return None;
        }
        if self.mime_type.eq_ignore_ascii_case("text/plain") {
            let body = self.body.as_ref().filter(|b| b.attachment_id.is_none())?;
            return body
                .data
                .as_deref()
                .or((body.size == Some(0)).then_some(""));
        }
        if self
            .mime_type
            .split_once('/')
            .is_some_and(|(kind, _)| kind.eq_ignore_ascii_case("multipart"))
        {
            return self
                .parts
                .iter()
                .find_map(|part| part.plain_part(depth - 1));
        }
        None
    }
}

fn wire_message(bytes: &[u8], id: &str) -> Result<WireMessage> {
    let wire: WireMessage = decode(bytes)?;
    if wire.id != id {
        return Err("gmail_response_invalid");
    }
    Ok(wire)
}

fn summarise(wire: &WireMessage) -> Summary {
    let header = |name| wire.payload.as_ref().map_or("", |part| part.header(name));
    Summary {
        subject: view_text(header("Subject"), 320, false).0,
        sender: view_text(header("From"), 320, false).0,
        received_at: view_text(header("Date"), 96, false).0,
        preview: view_text(&wire.snippet, 256, false).0,
    }
}

fn parse_message(bytes: &[u8], id: &str) -> Result<Message> {
    let wire = wire_message(bytes, id)?;
    let data = wire
        .payload
        .as_ref()
        .and_then(|part| part.plain_part(8))
        .ok_or("gmail_text_unavailable")?;
    let decoded = URL_SAFE_NO_PAD
        .decode(data)
        .or_else(|_| URL_SAFE.decode(data))
        .map_err(|_| "gmail_response_invalid")?;
    let text = std::str::from_utf8(&decoded).map_err(|_| "gmail_text_unavailable")?;
    let (body, truncated) = view_text(text, 32_000, true);
    let Summary {
        subject,
        sender,
        received_at,
        ..
    } = summarise(&wire);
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
        StatusCode::UNAUTHORIZED => "gmail_reconnect_required",
        StatusCode::FORBIDDEN => "gmail_permission_unavailable",
        StatusCode::NOT_FOUND => "gmail_resource_unavailable",
        StatusCode::TOO_MANY_REQUESTS => "gmail_rate_limited",
        _ => "gmail_unavailable",
    }
}

fn append_chunk(target: &mut Vec<u8>, chunk: &[u8], max: usize) -> Result<()> {
    if chunk.len() > max.saturating_sub(target.len()) {
        return Err("gmail_response_limit");
    }
    target.extend_from_slice(chunk);
    Ok(())
}

async fn response(request: RequestBuilder, max: usize) -> Result<Zeroizing<Vec<u8>>> {
    let response = request.send().await.map_err(|_| "gmail_unavailable")?;
    let status = response.status();
    if status != StatusCode::OK {
        return Err(service_error(status));
    }
    if response
        .content_length()
        .is_some_and(|length| length > max as u64)
    {
        return Err("gmail_response_limit");
    }
    let mut body = Zeroizing::new(Vec::new());
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        append_chunk(&mut body, &chunk.map_err(|_| "gmail_unavailable")?, max)?;
    }
    Ok(body)
}

pub(crate) struct Api(Client);

impl Api {
    pub(crate) fn new() -> Result<Self> {
        google_oauth::client("Aster-Desktop-Gmail")
            .map(Self)
            .map_err(oauth_error)
    }

    pub(crate) async fn exchange(&self, client: &DesktopClient, proof: &Exchange) -> Result<Token> {
        google_oauth::exchange(&self.0, client, proof, SCOPE)
            .await
            .map_err(oauth_error)
    }

    fn get(&self, url: Url, token: &Token) -> RequestBuilder {
        self.0
            .get(url)
            .bearer_auth(token.access_token.as_str())
            .header(header::ACCEPT, "application/json")
    }

    pub(crate) async fn list(&self, query: Option<&str>, token: &Token) -> Result<Page> {
        let body = response(self.get(list_url(query)?, token), MAX_METADATA).await?;
        let (ids, more_available) = list_ids(&body)?;
        let entries = stream::iter(ids)
            .map(|id| async move {
                let request = self.get(message_url(&id, Format::Metadata)?, token);
                // A message can be deleted between listing and loading metadata.
                let body = match response(request, MAX_METADATA).await {
                    Err("gmail_resource_unavailable") => return Ok(None),
                    other => other?,
                };
                let summary = summarise(&wire_message(&body, &id)?);
                Ok::<_, &'static str>(Some((id, summary)))
            })
            .buffered(4)
            .try_filter_map(|entry| async { Ok(entry) })
            .try_collect()
            .await?;
        Ok(Page {
            entries,
            more_available,
        })
    }

    pub(crate) async fn read(&self, id: &str, token: &Token) -> Result<Message> {
        let body = response(self.get(message_url(id, Format::Full)?, token), MAX_MESSAGE).await?;
        parse_message(&body, id)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::google_oauth::{parse_client, MAX_CLIENT_FILE, TOKEN_ENDPOINT};
    use serde_json::json;

    fn parse_token(bytes: &[u8]) -> Result<Token> {
        google_oauth::parse_token(bytes, SCOPE).map_err(oauth_error)
    }

    pub(crate) const CLIENT_ID: &str = "1234-synthetic.apps.googleusercontent.com";

    fn token_wire() -> serde_json::Value {
        json!({
            "access_token": "synthetic-gmail-access", "scope": SCOPE,
            "token_type": "Bearer", "expires_in": 7_200
        })
    }

    pub(crate) fn token_fixture() -> Token {
        parse_token(token_wire().to_string().as_bytes()).unwrap()
    }

    #[test]
    fn gmail_client_file_accepts_only_bounded_desktop_registration() {
        let export = json!({"installed": {
            "client_id": CLIENT_ID, "client_secret": "test&scope=other",
            "token_uri": "https://untrusted.example/token", "redirect_uris": ["https://untrusted.example"]
        }});
        let config = parse_client(export.to_string().as_bytes()).unwrap();
        assert_eq!(config.client_id, CLIENT_ID);
        for invalid in [
            json!({"web": {"client_id": CLIENT_ID}}),
            json!({"installed": {"client_id": "evil.apps.googleusercontent.com.example"}}),
            json!({"installed": {"client_id": CLIENT_ID, "client_secret": "split\nheader"}}),
            json!({"installed": {"client_id": CLIENT_ID}, "unrelated": true}),
        ] {
            assert!(parse_client(invalid.to_string().as_bytes()).is_err());
        }
        assert!(parse_client(&vec![b' '; MAX_CLIENT_FILE + 1]).is_err());
    }

    #[test]
    fn gmail_token_parser_requires_exact_scope_without_refresh_credentials() {
        assert_eq!(token_fixture().expires_in, 3600);
        for (key, value) in [
            (
                "scope",
                json!(format!(
                    "{SCOPE} https://www.googleapis.com/auth/gmail.send"
                )),
            ),
            (
                "scope",
                json!("https://www.googleapis.com/auth/gmail.metadata"),
            ),
            ("scope", json!("")),
            ("access_token", json!("synthetic\nheader")),
            ("token_type", json!("Basic")),
            ("expires_in", json!(0)),
            ("refresh_token", json!("unrequested synthetic refresh")),
        ] {
            let mut wire = token_wire();
            wire[key] = value;
            assert!(
                matches!(
                    parse_token(wire.to_string().as_bytes()),
                    Err("gmail_authorisation_invalid")
                ),
                "{key}"
            );
        }
    }

    #[test]
    fn gmail_token_request_has_a_fixed_origin_and_form_only_credentials() {
        let client = parse_client(json!({
            "installed": {"client_id": CLIENT_ID, "client_secret": "check&scope=synthetic", "token_uri": "https://untrusted.example"}
        }).to_string().as_bytes()).unwrap();
        let api = Api::new().unwrap();
        let redirect = "http://127.0.0.1:43210/";
        let request = google_oauth::token_request(
            &api.0,
            &client,
            redirect,
            "test+value/&",
            "synthetic-verifier",
        )
        .unwrap()
        .build()
        .unwrap();
        assert_eq!(request.method(), reqwest::Method::POST);
        assert_eq!(request.url().as_str(), TOKEN_ENDPOINT);
        assert_eq!(
            request.headers()[header::CONTENT_TYPE],
            "application/x-www-form-urlencoded"
        );
        assert!(!request.headers().contains_key(header::AUTHORIZATION));
        let wire = std::str::from_utf8(request.body().unwrap().as_bytes().unwrap()).unwrap();
        let parsed = endpoint(&format!("{TOKEN_ENDPOINT}?{wire}")).unwrap();
        let pairs = parsed.query_pairs().collect::<Vec<_>>();
        assert_eq!(pairs.len(), 6);
        for expected in [
            ("grant_type", "authorization_code"),
            ("client_id", CLIENT_ID),
            ("redirect_uri", redirect),
            ("code", "test+value/&"),
            ("code_verifier", "synthetic-verifier"),
            ("client_secret", "check&scope=synthetic"),
        ] {
            assert!(pairs
                .iter()
                .any(|(key, value)| key == expected.0 && value == expected.1));
        }
    }

    #[test]
    fn gmail_queries_encode_exact_native_terms_in_a_single_parameter() {
        let query = "from:qa@example.test subject:\"Q4 & figures\" + q=one";
        let url = list_url(Some(query)).unwrap();
        assert_eq!(url.host_str(), Some("gmail.googleapis.com"));
        assert_eq!(url.path(), "/gmail/v1/users/me/messages");
        let parameters = url.query_pairs().collect::<Vec<_>>();
        assert_eq!(parameters.len(), 4);
        assert!(parameters
            .iter()
            .any(|(key, value)| key == "q" && value == query));
        assert!(parameters
            .iter()
            .any(|(key, value)| key == "maxResults" && value == "10"));
        assert!(list_url(None)
            .unwrap()
            .query_pairs()
            .any(|(key, value)| key == "labelIds" && value == "INBOX"));
        for invalid in ["", "   ", "foo\nbar", "foo\u{202e}bar", &"🧪".repeat(201)] {
            assert!(list_url(Some(invalid)).is_err());
        }
        for invalid in ["..", "a/b", "a%2fb", "http://untrusted.example", ""] {
            assert!(message_url(invalid, Format::Full).is_err());
        }
        let api = Api::new().unwrap();
        let request = api
            .get(
                message_url("a_123", Format::Metadata).unwrap(),
                &token_fixture(),
            )
            .build()
            .unwrap();
        assert_eq!(request.method(), reqwest::Method::GET);
        assert_eq!(request.url().path(), "/gmail/v1/users/me/messages/a_123");
        assert!(request.headers()[header::AUTHORIZATION].is_sensitive());
        assert!(request.body().is_none());
    }

    #[test]
    fn gmail_list_deduplicates_by_rejection_and_discards_pagination_authority() {
        assert_eq!(list_ids(b"{}").unwrap(), (Vec::new(), false));
        let wire =
            json!({"messages":[{"id":"a1"},{"id":"b2"}],"nextPageToken":"synthetic page token"});
        assert_eq!(
            list_ids(wire.to_string().as_bytes()).unwrap(),
            (vec!["a1".into(), "b2".into()], true)
        );
        for invalid in [
            json!({"messages":[{"id":"a1"},{"id":"a1"}]}),
            json!({"messages":[{"id":"a1/children"}]}),
            json!({"messages":(0..=PAGE_SIZE).map(|i| json!({"id":i.to_string()})).collect::<Vec<_>>()}),
        ] {
            assert!(list_ids(invalid.to_string().as_bytes()).is_err());
        }
    }

    #[test]
    fn gmail_message_selects_inline_plain_text_from_a_multipart_body() {
        let source = "Q4\r\n<img src=\"https://example.test/pixel\">\nKeep as plain text.";
        let body = URL_SAFE_NO_PAD.encode(source);
        let wire = json!({
            "id":"a123", "payload": {
                "mimeType":"multipart/mixed",
                "headers":[{"name":"sUbJeCt","value":"Test\u{202e} mail"}, {"name":"From","value":"Example <synthetic@example.test>"}],
                "parts":[
                    {"mimeType":"text/plain", "filename":"f.txt", "body":{"data":"YmFk"}},
                    {"mimeType":"text/plain", "headers":[{"name":"Content-Disposition","value":"attachment; name=f"}], "body":{"data":"YmFk"}},
                    {"mimeType":"text/plain", "body":{"data":"YmFk","attachmentId":"synthetic-offline-attachment"}},
                    {"mimeType":"MULTIPART/alternative", "parts":[
                        {"mimeType":"text/html", "body":{"data":"YmFk"}},
                        {"mimeType":"text/plain", "body":{"data":body}}
                    ]}
                ]
            }
        });
        let bytes = wire.to_string();
        let message = parse_message(bytes.as_bytes(), "a123").unwrap();
        assert_eq!(message.body, source.replace('\r', ""));
        assert_eq!(message.subject, "Test mail");
        assert!(!message.truncated);
        assert!(parse_message(bytes.as_bytes(), "b999").is_err());
    }

    #[test]
    fn gmail_message_refuses_html_external_body_invalid_encoding_and_truncates_unicode() {
        let source = URL_SAFE.encode("🧪".repeat(32_001));
        let wire = |kind, data, size| json!({"id":"a1", "payload":{"mimeType":kind,"body":{"data":data,"size":size}}});
        let message = parse_message(
            wire("text/plain", Some(source), None)
                .to_string()
                .as_bytes(),
            "a1",
        )
        .unwrap();
        assert!(message.truncated);
        assert_eq!(message.body.chars().count(), 32_000);
        let empty = parse_message(
            wire("text/plain", None, Some(0)).to_string().as_bytes(),
            "a1",
        )
        .unwrap();
        assert!(empty.body.is_empty());
        for (kind, data) in [("text/html", "YQ"), ("text/plain", "_w")] {
            assert!(matches!(
                parse_message(
                    wire(kind, Some(data.into()), None).to_string().as_bytes(),
                    "a1"
                ),
                Err("gmail_text_unavailable")
            ));
        }
        let mut bytes = vec![1, 2];
        assert!(append_chunk(&mut bytes, &[3, 4], 4).is_ok());
        assert_eq!(
            append_chunk(&mut bytes, &[5], 4),
            Err("gmail_response_limit")
        );
        assert_eq!(bytes, [1, 2, 3, 4]);
    }
}
