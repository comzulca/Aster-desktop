//! Fixed Google Calendar transport. No user-supplied destinations, IDs or tokens.
use crate::{
    calendar_contract::{self, Agenda, Busy, Mode, Range, Result},
    google_oauth::{self, Token},
};
use reqwest::{header, Client, RequestBuilder, StatusCode};
use serde_json::json;

pub(crate) enum Data {
    Agenda(Agenda),
    Availability(Vec<Busy>),
}
pub(crate) struct Api {
    http: Client,
}
impl Api {
    pub(crate) fn new() -> Result<Self> {
        Ok(Self {
            http: google_oauth::client("Aster-Desktop-Google-Calendar/v1")?,
        })
    }
    pub(crate) fn http(&self) -> &Client {
        &self.http
    }
    fn request(&self, mode: Mode, range: &Range) -> Result<RequestBuilder> {
        let builder = match mode {
            Mode::Agenda => {
                let mut url = google_oauth::endpoint(calendar_contract::EVENTS)?;
                url.query_pairs_mut()
                    .append_pair("timeMin", &range.from)
                    .append_pair("timeMax", &range.to)
                    .append_pair("timeZone", "UTC")
                    .append_pair("singleEvents", "true")
                    .append_pair("showDeleted", "false")
                    .append_pair("orderBy", "startTime")
                    .append_pair("maxResults", "100")
                    .append_pair("fields", calendar_contract::EVENT_FIELDS);
                self.http.get(url)
            }
            Mode::Availability => self.http.post(calendar_contract::FREEBUSY)
                .header(header::CONTENT_TYPE, "application/json")
                .body(json!({"timeMin":range.from,"timeMax":range.to,"timeZone":"UTC","groupExpansionMax":1,"calendarExpansionMax":1,"items":[{"id":"primary"}]}).to_string()),
        };
        Ok(builder.header(header::ACCEPT, "application/json"))
    }
    pub(crate) async fn query(&self, mode: Mode, range: &Range, token: &Token) -> Result<Data> {
        let response = self
            .request(mode, range)?
            .bearer_auth(token.access_token.as_str())
            .send()
            .await
            .map_err(|_| "google_unavailable")?;
        match response.status() {
            StatusCode::OK => {}
            StatusCode::UNAUTHORIZED => return Err("calendar_token_rejected"),
            StatusCode::FORBIDDEN => return Err("calendar_provider_denied"),
            StatusCode::TOO_MANY_REQUESTS => return Err("google_rate_limited"),
            _ => return Err("google_unavailable"),
        }
        let bytes = google_oauth::bounded_body(response, calendar_contract::MAX_BODY).await?;
        match mode {
            Mode::Agenda => calendar_contract::agenda(&bytes, range).map(Data::Agenda),
            Mode::Availability => {
                calendar_contract::availability(&bytes, range).map(Data::Availability)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixed_methods_primary_and_scope_separation() {
        let api = Api::new().unwrap();
        let range = Range::new("2026-12-03", "2026-12-04").unwrap();
        let req = api.request(Mode::Agenda, &range).unwrap().build().unwrap();
        assert_eq!(req.method(), reqwest::Method::GET);
        assert_eq!(req.url().host_str(), Some("www.googleapis.com"));
        assert_eq!(req.url().path(), "/calendar/v3/calendars/primary/events");
        assert!(req.body().is_none());
        assert_eq!(req.url().query_pairs().count(), 8);
        assert!(req
            .url()
            .query_pairs()
            .any(|(k, v)| k == "fields" && v == calendar_contract::EVENT_FIELDS));
        assert!(!calendar_contract::EVENT_FIELDS.contains("description"));
        let req = api
            .request(Mode::Availability, &range)
            .unwrap()
            .build()
            .unwrap();
        assert_eq!(req.method(), reqwest::Method::POST);
        assert_eq!(req.url().as_str(), calendar_contract::FREEBUSY);
        let data: serde_json::Value =
            serde_json::from_slice(req.body().unwrap().as_bytes().unwrap()).unwrap();
        assert_eq!(data["items"], json!([{"id":"primary"}]));
        assert_ne!(Mode::Agenda.scope(), Mode::Availability.scope());
        for mode in [Mode::Agenda, Mode::Availability] {
            let token=json!({"access_token":"fixture-token","expires_in":3600,"token_type":"Bearer","scope":mode.scope()}).to_string();
            assert!(google_oauth::parse_token(token.as_bytes(), mode.scope()).is_ok());
            let other = if mode == Mode::Agenda {
                Mode::Availability
            } else {
                Mode::Agenda
            };
            assert!(google_oauth::parse_token(token.as_bytes(), other.scope()).is_err());
        }
    }
}
