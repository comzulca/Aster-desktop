//! Closed Slack Web API adapter. The caller supplies no endpoints or HTTP options.

use futures_util::StreamExt;
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use reqwest::header::{HeaderValue, AUTHORIZATION, CONTENT_TYPE};
use reqwest::{Client, Method, Request, RequestBuilder, Url};
use serde::{Deserialize, Serialize};
use std::io;
use std::net::{IpAddr, SocketAddr, ToSocketAddrs};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::Duration;
use zeroize::Zeroizing;

const HOST: &str = "slack.com";
pub(crate) const AUTH_URL: &str = "https://slack.com/api/auth.test";
pub(crate) const CHANNEL_URL: &str = "https://slack.com/api/conversations.info";
pub(crate) const HISTORY_URL: &str = "https://slack.com/api/conversations.history";
pub(crate) const POST_URL: &str = "https://slack.com/api/chat.postMessage";
pub(crate) const HISTORY_LIMIT: usize = 10;
const DISPLAY_BYTES: usize = 2048;
const POST_BYTES: usize = 2000;
const RESPONSE_BYTES: usize = 256 * 1024;
const DNS_LIMIT: usize = 32;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ApiError {
    InvalidInput,
    Unavailable,
    Credentials,
    Permissions,
    Workspace,
    Channel,
    RateLimited,
    Rejected,
}

impl ApiError {
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::InvalidInput => "slack_invalid_input",
            Self::Unavailable => "slack_unavailable",
            Self::Credentials => "slack_credentials",
            Self::Permissions => "slack_permissions",
            Self::Workspace => "slack_workspace",
            Self::Channel => "slack_channel",
            Self::RateLimited => "slack_rate_limited",
            Self::Rejected => "slack_rejected",
        }
    }
}

pub(crate) fn valid_id(value: &str, prefix: u8) -> bool {
    (2..=32).contains(&value.len())
        && value.as_bytes()[0] == prefix
        && value.as_bytes()[1..]
            .iter()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit())
}

pub(crate) fn valid_timestamp(value: &str) -> bool {
    value.split_once('.').is_some_and(|(seconds, micros)| {
        (1..=16).contains(&seconds.len())
            && micros.len() == 6
            && seconds
                .bytes()
                .chain(micros.bytes())
                .all(|b| b.is_ascii_digit())
    })
}

pub(crate) fn bundled_origin(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https")
        && url.host_str() == Some("tauri.localhost")
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && matches!(url.path(), "/" | "/index.html")
        && url.query().is_none()
}

pub(crate) struct BotToken(Zeroizing<String>);

impl BotToken {
    pub(crate) fn new(token: Zeroizing<String>) -> Result<Self, ApiError> {
        let suffix = token.strip_prefix("xoxb-").ok_or(ApiError::Credentials)?;
        if !(12..=251).contains(&suffix.len())
            || !suffix
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return Err(ApiError::Credentials);
        }
        Ok(Self(token))
    }

    pub(crate) fn appears_in(&self, text: &str) -> bool {
        text.contains(self.0.as_str())
    }

    fn authorization(&self) -> Result<HeaderValue, ApiError> {
        let value = Zeroizing::new(format!("Bearer {}", self.0.as_str()));
        let mut header = HeaderValue::from_str(&value).map_err(|_| ApiError::Credentials)?;
        header.set_sensitive(true);
        Ok(header)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Scopes {
    pub(crate) can_post: bool,
}

fn scopes(header: Option<&HeaderValue>) -> Result<Scopes, ApiError> {
    let raw = header
        .and_then(|value| value.to_str().ok())
        .ok_or(ApiError::Permissions)?;
    let mut read = false;
    let mut history = false;
    let mut post = false;
    for scope in raw.split(',').map(str::trim) {
        let found = match scope {
            "channels:read" => &mut read,
            "channels:history" => &mut history,
            "chat:write" => &mut post,
            _ => return Err(ApiError::Permissions),
        };
        if std::mem::replace(found, true) {
            return Err(ApiError::Permissions);
        }
    }
    if !read || !history {
        return Err(ApiError::Permissions);
    }
    Ok(Scopes { can_post: post })
}

#[derive(Deserialize)]
struct AuthWire {
    team_id: String,
    bot_id: String,
    #[serde(default)]
    is_enterprise_install: bool,
}

fn identity(wire: AuthWire, expected: &str) -> Result<String, ApiError> {
    if !valid_id(expected, b'T') || wire.team_id != expected || wire.is_enterprise_install {
        return Err(ApiError::Workspace);
    }
    if !valid_id(&wire.bot_id, b'B') {
        return Err(ApiError::Credentials);
    }
    Ok(wire.bot_id)
}

#[derive(Deserialize)]
struct ChannelReply {
    channel: ChannelWire,
}

#[derive(Deserialize)]
struct ChannelWire {
    id: String,
    name: String,
    context_team_id: String,
    shared_team_ids: Vec<String>,
    is_channel: bool,
    is_private: bool,
    is_archived: bool,
    is_shared: bool,
    is_org_shared: bool,
    is_ext_shared: bool,
    is_pending_ext_shared: bool,
    #[serde(default)]
    is_member: Option<bool>,
    #[serde(default)]
    is_frozen: bool,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Channel {
    pub(crate) id: String,
    pub(crate) name: String,
}

fn channel(wire: ChannelWire, team: &str, selected: &str) -> Result<Channel, ApiError> {
    if wire.id != selected
        || !valid_id(selected, b'C')
        || wire.context_team_id != team
        || wire.shared_team_ids.as_slice() != [team]
        || !wire.is_channel
        || wire.is_private
        || wire.is_archived
        || wire.is_shared
        || wire.is_org_shared
        || wire.is_ext_shared
        || wire.is_pending_ext_shared
        || wire.is_member == Some(false)
        || wire.is_frozen
        || !(1..=80).contains(&wire.name.len())
        || !wire
            .name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_'))
    {
        return Err(ApiError::Channel);
    }
    Ok(Channel {
        id: wire.id,
        name: wire.name,
    })
}

#[derive(Deserialize)]
struct HistoryReply {
    messages: Vec<MessageWire>,
}

#[derive(Deserialize)]
struct MessageWire {
    ts: String,
    #[serde(default)]
    text: Option<String>,
}

#[derive(Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Message {
    pub(crate) ts: String,
    pub(crate) text: String,
    pub(crate) truncated: bool,
}

fn history(wire: HistoryReply, token: &BotToken) -> Result<Vec<Message>, ApiError> {
    if wire.messages.len() > HISTORY_LIMIT {
        return Err(ApiError::Unavailable);
    }
    let mut display = Vec::with_capacity(wire.messages.len());
    for entry in wire.messages {
        if !valid_timestamp(&entry.ts) || display.iter().any(|row: &Message| row.ts == entry.ts) {
            return Err(ApiError::Unavailable);
        }
        if let Some(text) = entry.text.filter(|value| !value.is_empty()) {
            // Even a provider echo of the exact authorisation secret stays in Rust.
            let mut text = Zeroizing::new(text);
            if token.appears_in(&text) {
                text = Zeroizing::new(text.replace(token.0.as_str(), "[redacted]"));
            }
            let end = text.floor_char_boundary(DISPLAY_BYTES);
            display.push(Message {
                ts: entry.ts,
                text: text[..end].to_owned(),
                truncated: end < text.len(),
            });
        }
    }
    Ok(display)
}

pub(crate) struct PostBody {
    channel: String,
    payload: String,
}

#[derive(Serialize)]
struct PostContent<'a> {
    channel: &'a str,
    text: String,
    mrkdwn: bool,
    parse: &'static str,
    unfurl_links: bool,
    unfurl_media: bool,
}

impl PostBody {
    pub(crate) fn payload(&self) -> &str {
        &self.payload
    }

    pub(crate) fn new(channel: &str, text: &str) -> Result<Self, ApiError> {
        if !valid_id(channel, b'C')
            || text.trim().is_empty()
            || text.len() > POST_BYTES
            || text.chars().any(|ch| {
                (ch.is_control() && ch != '\n')
                    || matches!(ch, '<' | '>' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
            })
        {
            return Err(ApiError::InvalidInput);
        }
        let payload = serde_json::to_string(&PostContent {
            channel,
            text: text.replace('&', "&amp;"),
            mrkdwn: false,
            parse: "none",
            unfurl_links: false,
            unfurl_media: false,
        })
        .map_err(|_| ApiError::InvalidInput)?;
        Ok(Self {
            channel: channel.to_owned(),
            payload,
        })
    }
}

#[derive(Deserialize)]
struct PostReply {
    channel: String,
    ts: String,
}

fn posted(wire: PostReply, expected: &str) -> Result<String, ApiError> {
    if wire.channel != expected || !valid_timestamp(&wire.ts) {
        return Err(ApiError::Unavailable);
    }
    Ok(wire.ts)
}

#[derive(Deserialize)]
struct Envelope {
    ok: bool,
    #[serde(default)]
    error: Option<String>,
}

fn response<T: serde::de::DeserializeOwned>(body: &[u8]) -> Result<T, ApiError> {
    let outcome: Envelope = serde_json::from_slice(body).map_err(|_| ApiError::Unavailable)?;
    if !outcome.ok {
        return Err(match outcome.error.as_deref() {
            Some("invalid_auth" | "token_revoked" | "token_expired" | "account_inactive") => {
                ApiError::Credentials
            }
            Some("missing_scope" | "not_allowed_token_type") => ApiError::Permissions,
            Some("channel_not_found" | "not_in_channel" | "is_archived") => ApiError::Channel,
            Some("ratelimited" | "rate_limited") => ApiError::RateLimited,
            _ => ApiError::Rejected,
        });
    }
    serde_json::from_slice(body).map_err(|_| ApiError::Unavailable)
}

fn public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => !matches!(
            ip.octets(),
            [0 | 10 | 127 | 224..=255, ..]
                | [100, 64..=127, ..]
                | [169, 254, ..]
                | [172, 16..=31, ..]
                | [192, 0, 0 | 2, _]
                | [192, 88, 99, _]
                | [192, 168, ..]
                | [198, 18 | 19, ..]
                | [198, 51, 100, _]
                | [203, 0, 113, _]
        ),
        IpAddr::V6(ip) => {
            let [a, b, ..] = ip.segments();
            (0x2000..0x4000).contains(&a)
                && !(a == 0x2001 && (b <= 0x01ff || b == 0x0db8))
                && !matches!(a, 0x2002 | 0x3fff)
        }
    }
}

fn validated_addresses(addresses: Vec<SocketAddr>) -> io::Result<Addrs> {
    if !(1..=DNS_LIMIT).contains(&addresses.len())
        || addresses
            .iter()
            .any(|addr| addr.port() != 443 || !public_ip(addr.ip()))
    {
        return Err(io::Error::other("Slack DNS destination denied"));
    }
    Ok(Box::new(addresses.into_iter()))
}

struct SlackDns;

static RESOLVING: AtomicBool = AtomicBool::new(false);

struct DnsLease;

impl DnsLease {
    fn acquire() -> io::Result<Self> {
        RESOLVING
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map(|_| Self)
            .map_err(|_| io::Error::other("Slack DNS already resolving"))
    }
}

impl Drop for DnsLease {
    fn drop(&mut self) {
        RESOLVING.store(false, Ordering::Release);
    }
}

impl Resolve for SlackDns {
    fn resolve(&self, name: Name) -> Resolving {
        Box::pin(async move {
            if name.as_str() != HOST {
                return Err(io::Error::other("Slack DNS name denied").into());
            }
            let lease = DnsLease::acquire()?;
            let addresses = tokio::task::spawn_blocking(move || {
                let _lease = lease;
                (HOST, 443)
                    .to_socket_addrs()
                    .map(|addresses| addresses.take(DNS_LIMIT + 1).collect())
            })
            .await??;
            Ok(validated_addresses(addresses)?)
        })
    }
}

fn channel_url(endpoint: &str, id: &str, limit: Option<usize>) -> Result<Url, ApiError> {
    if !valid_id(id, b'C') {
        return Err(ApiError::InvalidInput);
    }
    let mut url = Url::parse(endpoint).map_err(|_| ApiError::Unavailable)?;
    {
        let mut pairs = url.query_pairs_mut();
        pairs.append_pair("channel", id);
        if let Some(limit) = limit {
            pairs.append_pair("limit", &limit.to_string());
        }
    }
    Ok(url)
}

enum Call<'a> {
    Authorise,
    Channel(&'a str),
    History(&'a str),
    Post(&'a PostBody),
}

pub(crate) struct SlackApi(Client);

impl SlackApi {
    pub(crate) fn new() -> Result<Self, ApiError> {
        Client::builder()
            .https_only(true)
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .dns_resolver(Arc::new(SlackDns))
            .connect_timeout(Duration::from_secs(6))
            .timeout(Duration::from_secs(12))
            .build()
            .map(Self)
            .map_err(|_| ApiError::Unavailable)
    }

    fn request(&self, token: &BotToken, call: Call<'_>) -> Result<Request, ApiError> {
        let builder: RequestBuilder = match call {
            Call::Authorise => self
                .0
                .request(Method::POST, AUTH_URL)
                .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(""),
            Call::Channel(id) => self.0.get(channel_url(CHANNEL_URL, id, None)?),
            Call::History(id) => self
                .0
                .get(channel_url(HISTORY_URL, id, Some(HISTORY_LIMIT))?),
            Call::Post(body) => self
                .0
                .post(POST_URL)
                .header(CONTENT_TYPE, "application/json; charset=utf-8")
                .body(body.payload.clone()),
        };
        builder
            .header(AUTHORIZATION, token.authorization()?)
            .build()
            .map_err(|_| ApiError::InvalidInput)
    }

    async fn execute<T: serde::de::DeserializeOwned>(
        &self,
        token: &BotToken,
        call: Call<'_>,
        expected: Option<Scopes>,
    ) -> Result<(T, Scopes), ApiError> {
        let request = self.request(token, call)?;
        let reply = self
            .0
            .execute(request)
            .await
            .map_err(|_| ApiError::Unavailable)?;
        if reply.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
            return Err(ApiError::RateLimited);
        }
        if !reply.status().is_success()
            || !reply
                .headers()
                .get(CONTENT_TYPE)
                .and_then(|value| value.to_str().ok())
                .is_some_and(|value| value.split(';').next() == Some("application/json"))
            || reply
                .content_length()
                .is_some_and(|length| length > RESPONSE_BYTES as u64)
        {
            return Err(ApiError::Unavailable);
        }
        let mut scope_headers = reply.headers().get_all("x-oauth-scopes").iter();
        let allowed = scopes(scope_headers.next());
        let scopes_unambiguous = scope_headers.next().is_none();
        let mut stream = reply.bytes_stream();
        let mut bytes = Zeroizing::new(Vec::new());
        while let Some(next) = stream.next().await {
            let chunk = next.map_err(|_| ApiError::Unavailable)?;
            if chunk.len() > RESPONSE_BYTES - bytes.len() {
                return Err(ApiError::Unavailable);
            }
            bytes.extend_from_slice(&chunk);
        }
        let value = response(&bytes)?;
        let allowed = allowed?;
        if !scopes_unambiguous || expected.is_some_and(|scope| scope != allowed) {
            return Err(ApiError::Permissions);
        }
        Ok((value, allowed))
    }

    pub(crate) async fn authorise(
        &self,
        token: &BotToken,
        expected_team: &str,
    ) -> Result<(String, Scopes), ApiError> {
        let (wire, scope) = self.execute(token, Call::Authorise, None).await?;
        Ok((identity(wire, expected_team)?, scope))
    }

    pub(crate) async fn channel(
        &self,
        token: &BotToken,
        scope: Scopes,
        team: &str,
        selected: &str,
    ) -> Result<Channel, ApiError> {
        let (wire, _): (ChannelReply, _) = self
            .execute(token, Call::Channel(selected), Some(scope))
            .await?;
        channel(wire.channel, team, selected)
    }

    pub(crate) async fn history(
        &self,
        token: &BotToken,
        scope: Scopes,
        selected: &str,
    ) -> Result<Vec<Message>, ApiError> {
        let (wire, _) = self
            .execute(token, Call::History(selected), Some(scope))
            .await?;
        history(wire, token)
    }

    pub(crate) async fn post(
        &self,
        token: &BotToken,
        scope: Scopes,
        body: &PostBody,
    ) -> Result<String, ApiError> {
        if !scope.can_post {
            return Err(ApiError::Permissions);
        }
        let (wire, _) = self.execute(token, Call::Post(body), Some(scope)).await?;
        posted(wire, &body.channel)
    }
}

#[cfg(test)]
#[path = "slack_api_tests.rs"]
mod tests;
