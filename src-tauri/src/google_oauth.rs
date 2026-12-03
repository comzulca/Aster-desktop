//! Fixed Google Desktop OAuth, bounded HTTP and a single-use loopback callback.
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use futures_util::StreamExt;
use reqwest::{header, Client, RequestBuilder, Response, StatusCode, Url};
use serde::{Deserialize, Deserializer};
use sha2::{Digest, Sha256};
use std::{
    future::Future,
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::watch,
    time::{timeout, timeout_at},
};
use zeroize::Zeroizing;

pub(crate) const AUTHORISE: &str = "https://accounts.google.com/o/oauth2/v2/auth";
pub(crate) const TOKEN_ENDPOINT: &str = "https://oauth2.googleapis.com/token";
pub(crate) const MAX_CLIENT_FILE: usize = 16 * 1024;
pub(crate) type Result<T> = std::result::Result<T, &'static str>;
pub(crate) type Cancellation = watch::Receiver<bool>;

pub(crate) fn endpoint(url: &str) -> Result<Url> {
    Url::parse(url).map_err(|_| "google_contract_invalid")
}

pub(crate) fn client(user_agent: &'static str) -> Result<Client> {
    Client::builder()
        .https_only(true)
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(12))
        .user_agent(user_agent)
        .build()
        .map_err(|_| "google_unavailable")
}

pub(crate) async fn bounded_body(response: Response, limit: usize) -> Result<Zeroizing<Vec<u8>>> {
    if response
        .content_length()
        .is_some_and(|length| length > limit as u64)
    {
        return Err("google_response_limit");
    }
    let mut body = Zeroizing::new(Vec::new());
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let bytes = chunk.map_err(|_| "google_unavailable")?;
        if bytes.len() > limit.saturating_sub(body.len()) {
            return Err("google_response_limit");
        }
        body.extend_from_slice(&bytes);
    }
    Ok(body)
}

pub(crate) async fn cancellable<T>(
    cancellation: &Cancellation,
    work: impl Future<Output = Result<T>>,
) -> Result<T> {
    if *cancellation.borrow() {
        return Err("google_cancelled");
    }
    let mut receiver = cancellation.clone();
    tokio::select! {
        biased;
        _ = receiver.changed() => Err("google_cancelled"),
        outcome = work => outcome,
    }
}

fn secret<'de, D: Deserializer<'de>>(de: D) -> std::result::Result<Zeroizing<String>, D::Error> {
    String::deserialize(de).map(Zeroizing::new)
}

fn optional_secret<'de, D: Deserializer<'de>>(
    de: D,
) -> std::result::Result<Option<Zeroizing<String>>, D::Error> {
    Option::<String>::deserialize(de).map(|value| value.map(Zeroizing::new))
}

#[derive(Deserialize)]
pub(crate) struct DesktopClient {
    pub(crate) client_id: String,
    #[serde(default, deserialize_with = "optional_secret")]
    client_secret: Option<Zeroizing<String>>,
}

pub(crate) fn parse_client(bytes: &[u8]) -> Result<DesktopClient> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Export {
        installed: DesktopClient,
    }
    if bytes.len() > MAX_CLIENT_FILE {
        return Err("google_client_file_invalid");
    }
    let Export { installed } =
        serde_json::from_slice(bytes).map_err(|_| "google_client_file_invalid")?;
    let prefix = installed
        .client_id
        .strip_suffix(".apps.googleusercontent.com")
        .ok_or("google_client_file_invalid")?;
    if !(3..=128).contains(&prefix.len())
        || !prefix
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        || installed
            .client_secret
            .as_ref()
            .is_some_and(|value| !ascii_atom(value, 256))
    {
        return Err("google_client_file_invalid");
    }
    Ok(installed)
}

fn ascii_atom(value: &str, max: usize) -> bool {
    !value.is_empty() && value.len() <= max && value.bytes().all(|b| b.is_ascii_graphic())
}

#[derive(Deserialize)]
pub(crate) struct Token {
    #[serde(deserialize_with = "secret")]
    pub(crate) access_token: Zeroizing<String>,
    pub(crate) expires_in: u64,
    scope: String,
    token_type: String,
    #[serde(default, deserialize_with = "optional_secret")]
    refresh_token: Option<Zeroizing<String>>,
}

pub(crate) fn parse_token(bytes: &[u8], expected_scope: &str) -> Result<Token> {
    let mut token: Token = serde_json::from_slice(bytes).map_err(|_| "google_response_invalid")?;
    if token.scope.trim() != expected_scope
        || !token.token_type.eq_ignore_ascii_case("bearer")
        || token.expires_in == 0
        || !ascii_atom(&token.access_token, 8192)
        || token.refresh_token.is_some()
    {
        return Err("google_authorisation_invalid");
    }
    token.expires_in = token.expires_in.min(3600);
    Ok(token)
}

pub(crate) fn token_request(
    http: &Client,
    client: &DesktopClient,
    redirect: &str,
    code: &str,
    verifier: &str,
) -> Result<RequestBuilder> {
    let mut form = endpoint(TOKEN_ENDPOINT)?;
    {
        let mut pairs = form.query_pairs_mut();
        pairs
            .append_pair("grant_type", "authorization_code")
            .append_pair("client_id", &client.client_id)
            .append_pair("redirect_uri", redirect)
            .append_pair("code", code)
            .append_pair("code_verifier", verifier);
        if let Some(value) = &client.client_secret {
            pairs.append_pair("client_secret", value);
        }
    }
    let body = form.query().ok_or("google_contract_invalid")?.to_owned();
    Ok(http
        .post(TOKEN_ENDPOINT)
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .header(header::ACCEPT, "application/json")
        .body(body))
}

pub(crate) async fn exchange(
    http: &Client,
    client: &DesktopClient,
    proof: &Exchange,
    scope: &'static str,
) -> Result<Token> {
    let response = token_request(http, client, &proof.redirect, &proof.code, &proof.verifier)?
        .send()
        .await
        .map_err(|_| "google_unavailable")?;
    let status = response.status();
    if status != StatusCode::OK {
        return Err(match status {
            StatusCode::TOO_MANY_REQUESTS => "google_rate_limited",
            status if status.is_client_error() => "google_sign_in_rejected",
            _ => "google_unavailable",
        });
    }
    parse_token(&bounded_body(response, 32 * 1024).await?, scope)
}

const LIFETIME: Duration = Duration::from_secs(180);
const MAX_HEADERS: usize = 8192;
const MAX_PEERS: usize = 12;
const PEER_TIMEOUT: Duration = Duration::from_secs(1);

struct Proof {
    verifier: Zeroizing<String>,
    state: Zeroizing<String>,
}

impl Proof {
    fn new() -> Result<Self> {
        let mut random = Zeroizing::new([0u8; 64]);
        getrandom::fill(random.as_mut()).map_err(|_| "google_oauth_unavailable")?;
        Ok(Self {
            verifier: Zeroizing::new(URL_SAFE_NO_PAD.encode(&random[..32])),
            state: Zeroizing::new(URL_SAFE_NO_PAD.encode(&random[32..])),
        })
    }

    fn url(&self, client_id: &str, redirect: &str, scope: &'static str) -> Result<Url> {
        let mut url = endpoint(AUTHORISE)?;
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(self.verifier.as_bytes()));
        url.query_pairs_mut()
            .append_pair("client_id", client_id)
            .append_pair("redirect_uri", redirect)
            .append_pair("response_type", "code")
            .append_pair("scope", scope)
            .append_pair("state", &self.state)
            .append_pair("code_challenge", &challenge)
            .append_pair("code_challenge_method", "S256")
            .append_pair("access_type", "online")
            .append_pair("prompt", "select_account");
        Ok(url)
    }
}

pub(crate) struct Flow {
    listener: TcpListener,
    proof: Proof,
    authority: String,
    redirect: String,
    expires: Instant,
}

pub(crate) struct Exchange {
    pub(crate) redirect: String,
    pub(crate) verifier: Zeroizing<String>,
    pub(crate) code: Zeroizing<String>,
}

impl Flow {
    pub(crate) async fn start() -> Result<Self> {
        let proof = Proof::new()?;
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .map_err(|_| "google_oauth_unavailable")?;
        let authority = listener
            .local_addr()
            .map_err(|_| "google_oauth_unavailable")?
            .to_string();
        let redirect = format!("http://{authority}/");
        Ok(Self {
            listener,
            proof,
            authority,
            redirect,
            expires: Instant::now() + LIFETIME,
        })
    }

    pub(crate) fn url(&self, client_id: &str, scope: &'static str) -> Result<Url> {
        self.proof.url(client_id, &self.redirect, scope)
    }

    pub(crate) fn expires(&self) -> Instant {
        self.expires
    }

    pub(crate) async fn wait(self) -> Result<Exchange> {
        let code = timeout_at(self.expires.into(), async {
            for _ in 0..MAX_PEERS {
                let (mut stream, peer) = self
                    .listener
                    .accept()
                    .await
                    .map_err(|_| "google_oauth_unavailable")?;
                if !peer.ip().is_loopback() {
                    continue;
                }
                let callback = match timeout(PEER_TIMEOUT, read_headers(&mut stream)).await {
                    Ok(Ok(headers)) => parse_headers(&headers, &self.authority, &self.proof.state),
                    _ => None,
                };
                let (status, text) = match &callback {
                    Some(Ok(_)) => ("200 OK", "Return to Aster to finish Google sign-in."),
                    Some(Err(_)) => ("200 OK", "Sign-in did not complete. Return to Aster."),
                    None => (
                        "400 Bad Request",
                        "This is not an active Aster Google sign-in callback.",
                    ),
                };
                let _ = timeout(PEER_TIMEOUT, reply(&mut stream, status, text)).await;
                if let Some(callback) = callback {
                    return callback;
                }
            }
            Err("google_callback_limit")
        })
        .await
        .map_err(|_| "google_sign_in_expired")??;
        Ok(Exchange {
            redirect: self.redirect,
            verifier: self.proof.verifier,
            code,
        })
    }
}

async fn read_headers(stream: &mut TcpStream) -> Result<Zeroizing<Vec<u8>>> {
    let mut headers = Zeroizing::new(Vec::new());
    let mut chunk = Zeroizing::new([0u8; 1024]);
    loop {
        let count = stream
            .read(chunk.as_mut())
            .await
            .map_err(|_| "google_callback_invalid")?;
        if count == 0 || count > MAX_HEADERS.saturating_sub(headers.len()) {
            return Err("google_callback_invalid");
        }
        headers.extend_from_slice(&chunk[..count]);
        if headers.windows(4).any(|bytes| bytes == b"\r\n\r\n") {
            return Ok(headers);
        }
    }
}

async fn reply(stream: &mut TcpStream, status: &str, text: &str) -> std::io::Result<()> {
    let message = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\nContent-Security-Policy: default-src 'none'\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\n\r\n{text}",
        text.len()
    );
    stream.write_all(message.as_bytes()).await?;
    stream.shutdown().await
}

fn parse_headers(raw: &[u8], authority: &str, state: &str) -> Option<Result<Zeroizing<String>>> {
    if raw.len() > MAX_HEADERS {
        return None;
    }
    let (head, body) = std::str::from_utf8(raw).ok()?.split_once("\r\n\r\n")?;
    if !body.is_empty() {
        return None;
    }
    let mut lines = head.split("\r\n");
    let mut fields = lines.next()?.split(' ');
    if fields.next()? != "GET" {
        return None;
    }
    let target = fields.next()?;
    if !target.starts_with("/?")
        || !target
            .bytes()
            .all(|byte| byte.is_ascii_graphic() && byte != b'#')
        || fields.next()? != "HTTP/1.1"
        || fields.next().is_some()
    {
        return None;
    }
    let mut host_seen = false;
    for line in lines {
        let (name, value) = line.split_once(':')?;
        if name.is_empty()
            || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            || value.bytes().any(|b| b.is_ascii_control() && b != b'\t')
        {
            return None;
        }
        if name.eq_ignore_ascii_case("host") {
            if host_seen || value.trim() != authority {
                return None;
            }
            host_seen = true;
        }
        if name.eq_ignore_ascii_case("transfer-encoding")
            || (name.eq_ignore_ascii_case("content-length") && value.trim() != "0")
        {
            return None;
        }
    }
    if !host_seen {
        return None;
    }
    let url = endpoint(&format!("http://{authority}{target}")).ok()?;
    let mut returned_state = None;
    let mut code = None;
    let mut error = None;
    for (key, value) in url.query_pairs() {
        match key.as_ref() {
            "state" if returned_state.is_none() => {
                returned_state = Some(Zeroizing::new(value.into_owned()))
            }
            "code" if code.is_none() => code = Some(Zeroizing::new(value.into_owned())),
            "error" if error.is_none() => error = Some(value.into_owned()),
            "state" | "code" | "error" => return None,
            _ => {}
        }
    }
    let returned_state = returned_state?;
    let difference = returned_state
        .bytes()
        .zip(state.bytes())
        .fold(0, |result, (left, right)| result | (left ^ right));
    if returned_state.len() != state.len() || difference != 0 {
        return None;
    }
    match (code, error.as_deref()) {
        (Some(code), None)
            if (8..=2048).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_graphic()) =>
        {
            Some(Ok(code))
        }
        (None, Some("access_denied")) => Some(Err("google_sign_in_declined")),
        (None, Some(_)) => Some(Err("google_sign_in_rejected")),
        _ => None,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::drive_api::SCOPE;
    use serde_json::json;

    const CLIENT_ID: &str = "1234-synthetic.apps.googleusercontent.com";

    const AUTHORITY: &str = "127.0.0.1:43210";
    const STATE: &str = "same_state_synthetic";
    const CODE: &str = "test-auth-code";

    fn request(authority: &str, target: &str) -> String {
        format!("GET {target} HTTP/1.1\r\nHost: {authority}\r\nConnection: close\r\n\r\n")
    }

    #[test]
    fn google_pkce_uses_s256_and_advertises_only_online_read_scope() {
        let proof = Proof {
            verifier: Zeroizing::new("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk".into()),
            state: Zeroizing::new(STATE.into()),
        };
        let redirect = format!("http://{AUTHORITY}/");
        let url = proof.url(CLIENT_ID, &redirect, SCOPE).unwrap();
        assert_eq!(url.host_str(), Some("accounts.google.com"));
        assert_eq!(url.path(), "/o/oauth2/v2/auth");
        let params = url.query_pairs().collect::<Vec<_>>();
        for (key, value) in [
            ("client_id", CLIENT_ID),
            ("redirect_uri", &redirect),
            ("scope", SCOPE),
            ("state", STATE),
            ("response_type", "code"),
            ("code_challenge_method", "S256"),
            (
                "code_challenge",
                "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM",
            ),
            ("access_type", "online"),
            ("prompt", "select_account"),
        ] {
            assert!(params.iter().any(|(k, v)| k == key && v == value), "{key}");
        }
        assert_eq!(params.len(), 9);
        let random = Proof::new().unwrap();
        assert_eq!(random.verifier.len(), 43);
        assert_eq!(random.state.len(), 43);
        assert_ne!(random.state.as_str(), random.verifier.as_str());
    }

    #[test]
    fn google_callback_checks_exact_host_path_state_and_request_framing() {
        let valid = request(
            AUTHORITY,
            &format!("/?state={STATE}&code={CODE}&scope=fixture"),
        );
        assert_eq!(
            parse_headers(valid.as_bytes(), AUTHORITY, STATE)
                .unwrap()
                .unwrap()
                .as_str(),
            CODE
        );
        for altered in [
            request("localhost:43210", &format!("/?state={STATE}&code={CODE}")),
            request(AUTHORITY, &format!("/other?state={STATE}&code={CODE}")),
            request(AUTHORITY, &format!("/?state=other&code={CODE}")),
            request(
                AUTHORITY,
                &format!("/?state={STATE}&state={STATE}&code={CODE}"),
            ),
            request(
                AUTHORITY,
                &format!("/?state={STATE}&code={CODE}&code=duplicate"),
            ),
            request(
                AUTHORITY,
                &format!("/?state={STATE}&code={CODE}&error=access_denied"),
            ),
            request(
                AUTHORITY,
                &format!("/?state={STATE}&code=approval%0Ainjection"),
            ),
            valid.replace("GET ", "POST "),
            valid.replace("Connection: close", "Transfer-Encoding: chunked"),
            valid.replace("Connection: close", &format!("Host: {AUTHORITY}")),
            valid.replace("Connection: close", "Content-Length: 1"),
            format!("{valid}nonempty"),
        ] {
            assert!(parse_headers(altered.as_bytes(), AUTHORITY, STATE).is_none());
        }
        assert!(parse_headers(&vec![b'x'; MAX_HEADERS + 1], AUTHORITY, STATE).is_none());
        let denied = request(AUTHORITY, &format!("/?state={STATE}&error=access_denied"));
        assert!(matches!(
            parse_headers(denied.as_bytes(), AUTHORITY, STATE),
            Some(Err("google_sign_in_declined"))
        ));
    }

    #[tokio::test]
    async fn google_real_loopback_consumes_exactly_one_callback_and_returns_fixed_text() {
        let flow = Flow::start().await.unwrap();
        let authority = flow.authority.clone();
        assert!(authority.starts_with("127.0.0.1:"));
        let state = Zeroizing::new(flow.proof.state.to_string());
        let handler = tokio::spawn(flow.wait());
        for (target, status) in [
            (format!("/?state=wrong&code={CODE}"), "400 Bad Request"),
            (format!("/?state={}&code={CODE}", state.as_str()), "200 OK"),
        ] {
            let mut socket = TcpStream::connect(&authority).await.unwrap();
            let wire = request(&authority, &target);
            socket.write_all(wire.as_bytes()).await.unwrap();
            let mut answer = String::new();
            timeout(Duration::from_secs(3), socket.read_to_string(&mut answer))
                .await
                .unwrap()
                .unwrap();
            assert!(answer.starts_with(&format!("HTTP/1.1 {status}")));
            assert!(answer.contains("Cache-Control: no-store"));
            assert!(!answer.contains(CODE));
            assert!(!answer.contains(state.as_str()));
        }
        let credentials = handler.await.unwrap().unwrap();
        assert_eq!(credentials.code.as_str(), CODE);
        assert!(TcpStream::connect(&authority).await.is_err());
    }

    #[tokio::test]
    async fn google_deadline_and_disconnect_close_real_listener() {
        let mut expired = Flow::start().await.unwrap();
        let address = expired.authority.clone();
        expired.expires = Instant::now();
        assert!(matches!(
            expired.wait().await,
            Err("google_sign_in_expired")
        ));
        assert!(TcpStream::connect(&address).await.is_err());
        let pending = Flow::start().await.unwrap();
        let address = pending.authority.clone();
        let (sender, cancellation) = tokio::sync::watch::channel(false);
        let (result, _) = tokio::join!(cancellable(&cancellation, pending.wait()), async {
            sender.send_replace(true);
        });
        assert!(matches!(result, Err("google_cancelled")));
        assert!(TcpStream::connect(&address).await.is_err());
    }

    #[test]
    fn google_token_scope_is_exact_and_cannot_cross_between_drive_and_gmail() {
        let gmail = "https://www.googleapis.com/auth/gmail.readonly";
        let token = |scope| {
            json!({
                "access_token": "synthetic-token", "token_type": "Bearer", "expires_in": 7_200,
                "scope": scope
            })
        };
        let drive = token(SCOPE).to_string();
        let mail = token(gmail).to_string();
        assert_eq!(
            parse_token(drive.as_bytes(), SCOPE).unwrap().expires_in,
            3_600
        );
        assert!(matches!(
            parse_token(drive.as_bytes(), gmail),
            Err("google_authorisation_invalid")
        ));
        assert!(matches!(
            parse_token(mail.as_bytes(), SCOPE),
            Err("google_authorisation_invalid")
        ));
        let combined = format!("{SCOPE} {gmail}");
        assert!(matches!(
            parse_token(token(&combined).to_string().as_bytes(), SCOPE),
            Err("google_authorisation_invalid")
        ));
        let mut refresh = token(SCOPE);
        refresh["refresh_token"] = json!("synthetic-refresh");
        assert!(matches!(
            parse_token(refresh.to_string().as_bytes(), SCOPE),
            Err("google_authorisation_invalid")
        ));
    }

    #[test]
    fn google_desktop_token_request_has_fixed_destination_and_no_secret_in_the_url() {
        let config = json!({"installed": {
            "client_id": CLIENT_ID, "client_secret": "synthetic+&secret", "token_uri": "https://example.test"
        }});
        let desktop = parse_client(config.to_string().as_bytes()).unwrap();
        assert!(parse_client(
            json!({"web":{"client_id":CLIENT_ID}})
                .to_string()
                .as_bytes()
        )
        .is_err());
        assert!(parse_client(&vec![b' '; MAX_CLIENT_FILE + 1]).is_err());
        let client = client("Aster-Desktop-OAuth-fixture").unwrap();
        let request = token_request(
            &client,
            &desktop,
            "http://127.0.0.1:43210/",
            "synthetic/code",
            "synthetic-verifier",
        )
        .unwrap()
        .build()
        .unwrap();
        assert_eq!(request.method(), reqwest::Method::POST);
        assert_eq!(request.url().as_str(), TOKEN_ENDPOINT);
        assert!(!request.headers().contains_key(header::AUTHORIZATION));
        let encoded = std::str::from_utf8(request.body().unwrap().as_bytes().unwrap()).unwrap();
        let query = endpoint(&format!("{TOKEN_ENDPOINT}?{encoded}")).unwrap();
        assert!(query
            .query_pairs()
            .any(|(key, value)| key == "client_secret" && value == "synthetic+&secret"));
        assert!(query
            .query_pairs()
            .any(|(key, value)| key == "code" && value == "synthetic/code"));
        assert!(query.query_pairs().all(|(key, _)| key != "scope"));
    }
}
