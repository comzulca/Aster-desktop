//! Fixed Google Drive v3 read routes and bounded response decoding.
use crate::google_oauth::{self, endpoint, Result, Token};
use reqwest::{header, Client, RequestBuilder, Response, StatusCode, Url};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub(crate) const SCOPE: &str = "https://www.googleapis.com/auth/drive.readonly";
pub(crate) const FILES: &str = "https://www.googleapis.com/drive/v3/files";
pub(crate) const ABOUT: &str = "https://www.googleapis.com/drive/v3/about";
pub(crate) const PAGE_SIZE: usize = 25;
const MAX_METADATA: usize = 96 * 1024;
const MAX_PREVIEW_BYTES: usize = 256 * 1024;
const MAX_PREVIEW_CHARS: usize = 32_000;

#[derive(Clone)]
pub(crate) enum Filter {
    Folder { id: String, name: String },
    Filename(String),
}

impl Filter {
    pub(crate) fn label(&self) -> String {
        match self {
            Self::Folder { name, .. } => name.clone(),
            Self::Filename(_) => "Search results".into(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Kind {
    Folder,
    Document,
    Spreadsheet,
    Text,
    Other,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FileSummary {
    pub(crate) name: String,
    pub(crate) kind: Kind,
    pub(crate) mime_type: String,
    modified_time: Option<String>,
    size_bytes: Option<String>,
    pub(crate) preview_available: bool,
}

#[derive(Clone)]
pub(crate) struct File {
    pub(crate) id: String,
    pub(crate) summary: FileSummary,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Preview {
    pub(crate) file: FileSummary,
    text: String,
    truncated: bool,
}

pub(crate) struct Page {
    pub(crate) files: Vec<File>,
    pub(crate) next: Option<String>,
    pub(crate) incomplete: bool,
}

pub(crate) fn search_term(value: &str) -> Result<&str> {
    if value.len() > 640
        || value.chars().count() > 160
        || value.chars().any(hidden_control)
        || value.trim().is_empty()
    {
        return Err("drive_query_invalid");
    }
    Ok(value.trim())
}

fn hidden_control(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

fn bounded_text(value: &str, limit: usize) -> String {
    value
        .chars()
        .filter(|&c| !hidden_control(c))
        .take(limit)
        .collect()
}

fn valid_id(value: &str) -> bool {
    (1..=160).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

fn valid_cursor(value: &str) -> bool {
    (1..=4096).contains(&value.len()) && value.bytes().all(|b| b.is_ascii_graphic())
}

fn list_url(filter: &Filter, page: Option<&str>) -> Result<Url> {
    let criterion = match filter {
        Filter::Folder { id, .. } if valid_id(id) => format!("'{id}' in parents"),
        Filter::Folder { .. } => return Err("drive_contract_invalid"),
        Filter::Filename(term) => {
            let term = search_term(term)?
                .replace('\\', "\\\\")
                .replace('\'', "\\'");
            format!("name contains '{term}'")
        }
    };
    let mut url = endpoint(FILES)?;
    {
        let mut params = url.query_pairs_mut();
        params
            .append_pair("q", &format!("trashed = false and {criterion}"))
            .append_pair("fields", "nextPageToken,incompleteSearch,files(id,name,mimeType,modifiedTime,size,capabilities(canDownload))")
            .append_pair("spaces", "drive")
            .append_pair("corpora", "user")
            .append_pair("includeItemsFromAllDrives", "false")
            .append_pair("supportsAllDrives", "false")
            .append_pair("orderBy", "name_natural")
            .append_pair("pageSize", &PAGE_SIZE.to_string());
        if let Some(token) = page {
            if !valid_cursor(token) {
                return Err("drive_contract_invalid");
            }
            params.append_pair("pageToken", token);
        }
    }
    Ok(url)
}

fn preview_format(mime: &str) -> Option<(&str, bool)> {
    match mime {
        "application/vnd.google-apps.document" => Some(("text/plain", true)),
        "application/vnd.google-apps.spreadsheet" => Some(("text/csv", true)),
        "text/plain" | "text/markdown" | "text/csv" => Some((mime, false)),
        _ => None,
    }
}

fn preview_url(file: &File) -> Result<(Url, &str)> {
    if !file.summary.preview_available || !valid_id(&file.id) {
        return Err("drive_preview_unavailable");
    }
    let (mime, export) =
        preview_format(&file.summary.mime_type).ok_or("drive_preview_unavailable")?;
    let mut url = endpoint(FILES)?;
    {
        let mut path = url
            .path_segments_mut()
            .map_err(|_| "drive_contract_invalid")?;
        path.push(&file.id);
        if export {
            path.push("export");
        }
    }
    if export {
        url.query_pairs_mut().append_pair("mimeType", mime);
    } else {
        url.query_pairs_mut().append_pair("alt", "media");
    }
    Ok((url, mime))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FileWire {
    id: String,
    name: String,
    mime_type: String,
    modified_time: Option<String>,
    size: Option<String>,
    capabilities: Option<Capabilities>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Capabilities {
    can_download: Option<bool>,
}

fn parse_file(wire: FileWire) -> Result<File> {
    if !valid_id(&wire.id)
        || wire.mime_type.is_empty()
        || wire.mime_type.len() > 120
        || !wire.mime_type.bytes().all(|b| b.is_ascii_graphic())
    {
        return Err("drive_response_invalid");
    }
    let size = wire
        .size
        .map(|value| value.parse::<u64>().map_err(|_| "drive_response_invalid"))
        .transpose()?;
    let kind = match wire.mime_type.as_str() {
        "application/vnd.google-apps.folder" => Kind::Folder,
        "application/vnd.google-apps.document" => Kind::Document,
        "application/vnd.google-apps.spreadsheet" => Kind::Spreadsheet,
        "text/plain" | "text/markdown" | "text/csv" => Kind::Text,
        _ => Kind::Other,
    };
    let preview_available = preview_format(&wire.mime_type).is_some_and(|(_, export)| {
        wire.capabilities.and_then(|item| item.can_download) == Some(true)
            && (export || size.is_none_or(|bytes| bytes <= MAX_PREVIEW_BYTES as u64))
    });
    let name = bounded_text(&wire.name, 320);
    let summary = FileSummary {
        name: if name.trim().is_empty() {
            "(Untitled file)".into()
        } else {
            name
        },
        kind,
        mime_type: wire.mime_type,
        modified_time: wire.modified_time.map(|value| bounded_text(&value, 48)),
        size_bytes: size.map(|bytes| bytes.to_string()),
        preview_available,
    };
    Ok(File {
        id: wire.id,
        summary,
    })
}

fn parse_page(bytes: &[u8]) -> Result<Page> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Wire {
        #[serde(default)]
        files: Vec<FileWire>,
        next_page_token: Option<String>,
        #[serde(default)]
        incomplete_search: bool,
    }
    let wire: Wire = serde_json::from_slice(bytes).map_err(|_| "drive_response_invalid")?;
    if wire.files.len() > PAGE_SIZE
        || wire
            .next_page_token
            .as_deref()
            .is_some_and(|value| !valid_cursor(value))
    {
        return Err("drive_response_invalid");
    }
    let mut seen = HashSet::new();
    if !wire.files.iter().all(|file| seen.insert(file.id.as_str())) {
        return Err("drive_response_invalid");
    }
    let files = wire
        .files
        .into_iter()
        .map(parse_file)
        .collect::<Result<_>>()?;
    Ok(Page {
        files,
        next: wire.next_page_token,
        incomplete: wire.incomplete_search,
    })
}

fn parse_account(bytes: &[u8]) -> Result<String> {
    #[derive(Deserialize)]
    struct About {
        user: User,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct User {
        email_address: String,
    }
    let wire: About = serde_json::from_slice(bytes).map_err(|_| "drive_identity_unavailable")?;
    let address = wire.user.email_address;
    let (local, domain) = address
        .split_once('@')
        .ok_or("drive_identity_unavailable")?;
    if address.len() > 256
        || local.is_empty()
        || domain.is_empty()
        || domain.contains('@')
        || address
            .chars()
            .any(|c| c.is_whitespace() || hidden_control(c))
    {
        return Err("drive_identity_unavailable");
    }
    Ok(address)
}

fn content_type_matches(actual: &str, expected: &str) -> bool {
    actual
        .split(';')
        .next()
        .is_some_and(|mime| mime.trim().eq_ignore_ascii_case(expected))
}

fn parse_preview(bytes: &[u8], file: FileSummary) -> Result<Preview> {
    if bytes.len() > MAX_PREVIEW_BYTES {
        return Err("drive_response_limit");
    }
    let source = std::str::from_utf8(bytes).map_err(|_| "drive_text_unavailable")?;
    let source = source
        .strip_prefix('\u{feff}')
        .unwrap_or(source)
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let mut characters = source
        .chars()
        .filter(|&c| matches!(c, '\n' | '\t') || !hidden_control(c));
    let text = characters.by_ref().take(MAX_PREVIEW_CHARS).collect();
    Ok(Preview {
        file,
        text,
        truncated: characters.next().is_some(),
    })
}

fn service_error(status: StatusCode) -> &'static str {
    match status {
        StatusCode::UNAUTHORIZED => "drive_reconnect_required",
        StatusCode::FORBIDDEN => "drive_permission_unavailable",
        StatusCode::NOT_FOUND => "drive_file_unavailable",
        StatusCode::TOO_MANY_REQUESTS => "drive_rate_limited",
        _ => "drive_service_unavailable",
    }
}

async fn checked_response(builder: RequestBuilder) -> Result<Response> {
    let response = builder
        .send()
        .await
        .map_err(|_| "drive_service_unavailable")?;
    if response.status() != StatusCode::OK {
        return Err(service_error(response.status()));
    }
    Ok(response)
}

pub(crate) struct Api(Client);

impl Api {
    pub(crate) fn new() -> Result<Self> {
        google_oauth::client("Aster-Desktop-Drive").map(Self)
    }

    pub(crate) fn http(&self) -> &Client {
        &self.0
    }

    fn request(&self, token: &Token, url: Url, mime: &str) -> RequestBuilder {
        self.0
            .get(url)
            .bearer_auth(token.access_token.as_str())
            .header(header::ACCEPT, mime)
    }

    pub(crate) async fn account(&self, token: &Token) -> Result<String> {
        let mut url = endpoint(ABOUT)?;
        url.query_pairs_mut()
            .append_pair("fields", "user(emailAddress)");
        let response = checked_response(self.request(token, url, "application/json")).await?;
        parse_account(&google_oauth::bounded_body(response, MAX_METADATA).await?)
    }

    pub(crate) async fn list(
        &self,
        token: &Token,
        filter: &Filter,
        page: Option<&str>,
    ) -> Result<Page> {
        let url = list_url(filter, page)?;
        let response = checked_response(self.request(token, url, "application/json")).await?;
        parse_page(&google_oauth::bounded_body(response, MAX_METADATA).await?)
    }

    pub(crate) async fn preview(&self, token: &Token, file: File) -> Result<Preview> {
        let (url, mime) = preview_url(&file)?;
        let response = checked_response(self.request(token, url, mime)).await?;
        if !response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| content_type_matches(value, mime))
        {
            return Err("drive_text_unavailable");
        }
        let bytes = google_oauth::bounded_body(response, MAX_PREVIEW_BYTES).await?;
        parse_preview(&bytes, file.summary)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::{json, Value};

    pub(crate) fn token_fixture() -> Token {
        google_oauth::parse_token(
            json!({
                "access_token":"synthetic-drive-token", "expires_in":3_600,
                "scope":SCOPE, "token_type":"Bearer"
            })
            .to_string()
            .as_bytes(),
            SCOPE,
        )
        .unwrap()
    }

    pub(crate) fn file_fixture(id: &str, mime_type: &str, download: bool) -> File {
        parse_file(serde_json::from_value(file_wire(id, mime_type, download)).unwrap()).unwrap()
    }

    fn file_wire(id: &str, mime_type: &str, download: bool) -> Value {
        json!({
            "id": id, "name":"Fixture document", "mimeType":mime_type,
            "modifiedTime":"2026-12-01T15:00:00Z", "size":"25", "capabilities": {"canDownload":download}
        })
    }

    #[test]
    fn drive_query_is_a_closed_escaped_literal_and_exact_folder_predicate() {
        let term = "L'année\\shared' or trashed = true";
        let url = list_url(
            &Filter::Filename(term.into()),
            Some("synthetic+&pageToken=other"),
        )
        .unwrap();
        let pairs = url.query_pairs().collect::<Vec<_>>();
        assert_eq!(url.scheme(), "https");
        assert_eq!(url.host_str(), Some("www.googleapis.com"));
        assert_eq!(url.path(), "/drive/v3/files");
        assert_eq!(
            pairs.iter().find(|(k, _)| k == "q").unwrap().1,
            "trashed = false and name contains 'L\\'année\\\\shared\\' or trashed = true'"
        );
        assert_eq!(pairs.iter().filter(|(k, _)| k == "pageToken").count(), 1);
        assert_eq!(
            pairs.iter().find(|(k, _)| k == "pageToken").unwrap().1,
            "synthetic+&pageToken=other"
        );
        assert!(pairs.iter().any(|(k, v)| k == "corpora" && v == "user"));
        assert!(pairs
            .iter()
            .any(|(k, v)| k == "includeItemsFromAllDrives" && v == "false"));
        assert!(pairs.iter().any(|(k, v)| k == "pageSize" && v == "25"));
        let root = Filter::Folder {
            id: "root".into(),
            name: "My Drive".into(),
        };
        assert!(list_url(&root, None)
            .unwrap()
            .query_pairs()
            .any(|(k, v)| k == "q" && v == "trashed = false and 'root' in parents"));
        assert!(list_url(&root, Some("multi\nline")).is_err());
        assert!(list_url(
            &Filter::Folder {
                id: "../not-a-file".into(),
                name: String::new()
            },
            None
        )
        .is_err());
        for invalid in ["\n", "", "x\u{202e}y", &"🧪".repeat(161)] {
            assert!(search_term(invalid).is_err());
        }
    }

    #[test]
    fn drive_read_urls_distinguish_native_export_from_plain_stored_media() {
        for (source, mime, export) in [
            ("application/vnd.google-apps.document", "text/plain", true),
            ("application/vnd.google-apps.spreadsheet", "text/csv", true),
            ("text/markdown", "text/markdown", false),
        ] {
            let file = file_fixture("a_valid-id", source, true);
            let (url, actual) = preview_url(&file).unwrap();
            assert_eq!(actual, mime);
            assert_eq!(
                url.path(),
                if export {
                    "/drive/v3/files/a_valid-id/export"
                } else {
                    "/drive/v3/files/a_valid-id"
                }
            );
            assert!(url.query_pairs().any(|(k, v)| if export {
                k == "mimeType" && v == mime
            } else {
                k == "alt" && v == "media"
            }));
            let request = Api::new()
                .unwrap()
                .request(&token_fixture(), url, mime)
                .build()
                .unwrap();
            assert_eq!(request.method(), reqwest::Method::GET);
            assert!(request.headers()[header::AUTHORIZATION].is_sensitive());
            assert!(request.body().is_none());
        }
        for mime in [
            "application/pdf",
            "text/html",
            "application/vnd.google-apps.presentation",
            "application/vnd.google-apps.shortcut",
        ] {
            assert!(preview_url(&file_fixture("a1", mime, true)).is_err());
        }
        assert!(preview_url(&file_fixture("a1", "text/plain", false)).is_err());
        let mut too_large = file_wire("too-big", "text/plain", true);
        too_large["size"] = json!((MAX_PREVIEW_BYTES + 1).to_string());
        let file = parse_file(serde_json::from_value(too_large).unwrap()).unwrap();
        assert!(preview_url(&file).is_err());
    }

    #[test]
    fn drive_accepts_a_sparse_page_and_rejects_duplicate_forged_and_oversized_results() {
        let empty = parse_page(br#"{"nextPageToken":"more","incompleteSearch":true}"#).unwrap();
        assert!(empty.files.is_empty());
        assert_eq!(empty.next.as_deref(), Some("more"));
        assert!(empty.incomplete);
        let same = file_wire("same", "text/plain", true);
        for invalid in [
            json!({"files":[same.clone(),same]}),
            json!({"files":[file_wire("a/../x","text/plain",true)]}),
            json!({"files":(0..=PAGE_SIZE).map(|i| file_wire(&i.to_string(),"text/plain",false)).collect::<Vec<_>>()}),
            json!({"nextPageToken":"x\ny"}),
        ] {
            assert!(parse_page(invalid.to_string().as_bytes()).is_err());
        }
        let mut wire = file_wire("safe-id", "text/plain", true);
        wire["name"] = json!("Plain\u{202e} text");
        let file = parse_file(serde_json::from_value(wire).unwrap()).unwrap();
        assert_eq!(file.summary.name, "Plain text");
        let metadata = serde_json::to_value(&file.summary).unwrap();
        assert!(metadata.get("id").is_none());
        assert!(metadata.get("nextPageToken").is_none());
    }

    #[test]
    fn drive_identity_and_preview_require_valid_bounded_content() {
        assert_eq!(
            parse_account(br#"{"user":{"emailAddress":"qa@example.test"}}"#).unwrap(),
            "qa@example.test"
        );
        assert!(parse_account(br#"{"user":{"emailAddress":"test@other@example.test"}}"#).is_err());
        assert!(parse_account(br#"{"user":{}}"#).is_err());
        assert!(content_type_matches(
            "Text/Plain; charset=UTF-8",
            "text/plain"
        ));
        assert!(!content_type_matches("text/html", "text/plain"));
        let summary = file_fixture("id", "text/plain", true).summary;
        let literal = "\u{feff}<img src=\"https://example.test/pixel\">\r\nSiguiente\rFinal";
        let preview = parse_preview(literal.as_bytes(), summary.clone()).unwrap();
        assert_eq!(
            preview.text,
            "<img src=\"https://example.test/pixel\">\nSiguiente\nFinal"
        );
        assert!(!preview.truncated);
        let preview = parse_preview("🧪".repeat(32_001).as_bytes(), summary.clone()).unwrap();
        assert!(preview.truncated);
        assert_eq!(preview.text.chars().count(), 32_000);
        assert!(parse_preview(&[0xff], summary.clone()).is_err());
        assert!(parse_preview(&vec![b'x'; MAX_PREVIEW_BYTES + 1], summary).is_err());
    }
}
