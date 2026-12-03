//! Pure, bounded Google Calendar v3 date and projection contract.
use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;

pub(crate) type Result<T> = std::result::Result<T, &'static str>;
pub(crate) const MAX_EVENTS: usize = 100;
pub(crate) const MAX_BUSY: usize = 256;
pub(crate) const MAX_BODY: usize = 256 * 1024;
pub(crate) const EVENTS: &str = "https://www.googleapis.com/calendar/v3/calendars/primary/events";
pub(crate) const FREEBUSY: &str = "https://www.googleapis.com/calendar/v3/freeBusy";
pub(crate) const EVENT_FIELDS: &str =
    "nextPageToken,items(summary,status,visibility,start(date,dateTime),end(date,dateTime))";
const DAY_NS: i64 = 86_400_000_000_000;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Mode {
    Agenda,
    Availability,
}
impl Mode {
    pub(crate) fn scope(self) -> &'static str {
        match self {
            Self::Agenda => "https://www.googleapis.com/auth/calendar.events.owned.readonly",
            Self::Availability => "https://www.googleapis.com/auth/calendar.freebusy",
        }
    }
    pub(crate) fn endpoint(self) -> &'static str {
        match self {
            Self::Agenda => EVENTS,
            Self::Availability => FREEBUSY,
        }
    }
    pub(crate) fn operation(self) -> &'static str {
        match self {
            Self::Agenda => "Read primary Google Calendar agenda",
            Self::Availability => "Read primary Google Calendar busy intervals",
        }
    }
}

fn leap(y: i64) -> bool {
    y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)
}
fn digits(s: &str) -> Option<i64> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}
fn date_ordinal(s: &str) -> Option<i64> {
    if s.len() != 10 || !s.is_ascii() || &s[4..5] != "-" || &s[7..8] != "-" {
        return None;
    }
    let y = digits(&s[..4])?;
    let m = digits(&s[5..7])?;
    let d = digits(&s[8..10])?;
    if !(1900..=2199).contains(&y) || !(1..=12).contains(&m) {
        return None;
    }
    let month = [
        31,
        if leap(y) { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    if !(1..=month[(m - 1) as usize]).contains(&d) {
        return None;
    }
    let days = (1900..y)
        .map(|year| if leap(year) { 366 } else { 365 })
        .sum::<i64>();
    // Relative to 1970; the bounded year range fits signed nanoseconds.
    Some(days + month[..(m - 1) as usize].iter().sum::<i64>() + d - 1 - 25_567)
}

// RFC3339 subset: mandatory seconds and offset, up to 9 fractional digits.
// Leap seconds are not accepted; never normalise malformed provider data.
fn timestamp(s: &str) -> Option<i64> {
    if !(20..=35).contains(&s.len())
        || !s.is_ascii()
        || &s[10..11] != "T"
        || &s[13..14] != ":"
        || &s[16..17] != ":"
    {
        return None;
    }
    let day = date_ordinal(&s[..10])?;
    let h = digits(&s[11..13])?;
    let m = digits(&s[14..16])?;
    let sec = digits(&s[17..19])?;
    if h > 23 || m > 59 || sec > 59 {
        return None;
    }
    let mut tail = &s[19..];
    let mut fraction = 0;
    if let Some(rest) = tail.strip_prefix('.') {
        let n = rest.bytes().take_while(u8::is_ascii_digit).count();
        if !(1..=9).contains(&n) {
            return None;
        }
        fraction = digits(&rest[..n])? * 10_i64.pow((9 - n) as u32);
        tail = &rest[n..];
    }
    let offset = if tail == "Z" {
        0
    } else {
        if tail.len() != 6 || &tail[3..4] != ":" {
            return None;
        }
        let sign = match &tail[..1] {
            "+" => 1,
            "-" => -1,
            _ => return None,
        };
        let oh = digits(&tail[1..3])?;
        let om = digits(&tail[4..6])?;
        if oh > 23 || om > 59 || tail == "-00:00" {
            return None;
        }
        sign * (oh * 3600 + om * 60)
    };
    Some(day * DAY_NS + (h * 3600 + m * 60 + sec - offset) * 1_000_000_000 + fraction)
}

#[derive(Clone, Debug)]
pub(crate) struct Range {
    pub(crate) from: String,
    pub(crate) to: String,
    start: i64,
    end: i64,
}
impl Range {
    pub(crate) fn new(from: &str, to: &str) -> Result<Self> {
        let start = date_ordinal(from).ok_or("calendar_range_invalid")?;
        let end = date_ordinal(to).ok_or("calendar_range_invalid")?;
        if !(1..=31).contains(&(end - start)) {
            return Err("calendar_range_invalid");
        }
        Ok(Self {
            from: format!("{from}T00:00:00Z"),
            to: format!("{to}T00:00:00Z"),
            start: start * DAY_NS,
            end: end * DAY_NS,
        })
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Boundary {
    date: Option<String>,
    date_time: Option<String>,
}
impl Boundary {
    fn checked(self) -> Result<(bool, String, i64)> {
        match (self.date, self.date_time) {
            (Some(date), None) => {
                let day = date_ordinal(&date).ok_or("calendar_response_invalid")?;
                Ok((true, date, day * DAY_NS))
            }
            (None, Some(time)) => {
                let instant = timestamp(&time).ok_or("calendar_response_invalid")?;
                Ok((false, time, instant))
            }
            _ => Err("calendar_response_invalid"),
        }
    }
}
#[derive(Deserialize)]
struct RawEvent {
    summary: Option<String>,
    status: Option<String>,
    visibility: Option<String>,
    start: Option<Boundary>,
    end: Option<Boundary>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawPage {
    items: Vec<RawEvent>,
    next_page_token: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Event {
    title: String,
    start: String,
    end: String,
    all_day: bool,
    tentative: bool,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Agenda {
    events: Vec<Event>,
    incomplete: bool,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Busy {
    start: String,
    end: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawBusyCalendar {
    errors: Option<Vec<serde_json::Value>>,
    busy: Option<Vec<Busy>>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RawBusy {
    kind: String,
    time_min: String,
    time_max: String,
    groups: Option<BTreeMap<String, serde_json::Value>>,
    #[serde(deserialize_with = "one_calendar")]
    calendars: BTreeMap<String, RawBusyCalendar>,
}

fn one_calendar<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<BTreeMap<String, RawBusyCalendar>, D::Error> {
    struct OneCalendar;
    impl<'de> Visitor<'de> for OneCalendar {
        type Value = BTreeMap<String, RawBusyCalendar>;
        fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("exactly one calendar result")
        }
        fn visit_map<A: MapAccess<'de>>(
            self,
            mut map: A,
        ) -> std::result::Result<Self::Value, A::Error> {
            let entry = map
                .next_entry::<String, RawBusyCalendar>()?
                .ok_or_else(|| <A::Error as serde::de::Error>::custom("missing calendar result"))?;
            if entry.0.is_empty() || entry.0.len() > 1024 || map.next_key::<String>()?.is_some() {
                return Err(<A::Error as serde::de::Error>::custom(
                    "unexpected calendar result",
                ));
            }
            Ok(BTreeMap::from([entry]))
        }
    }
    deserializer.deserialize_map(OneCalendar)
}

fn title(raw: Option<String>, visibility: Option<String>) -> String {
    if !matches!(visibility.as_deref(), None | Some("default" | "public")) {
        return "Private event".into();
    }
    let result: String = raw.unwrap_or_default().chars().filter(|c| !c.is_control() && !matches!(*c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')).take(240).collect();
    if result.trim().is_empty() {
        "Untitled event".into()
    } else {
        result
    }
}

fn overlaps_query(all_day: bool, start: i64, end: i64, range: &Range) -> bool {
    // Google matches all-day dates in the calendar's zone, not the response
    // zone. Allow neighbouring dates that could overlap UTC, but do not render
    // events that cannot belong to the reviewed query in any supported zone.
    let tolerance = if all_day { DAY_NS } else { 0 };
    start < range.end + tolerance && end > range.start - tolerance
}

pub(crate) fn agenda(bytes: &[u8], range: &Range) -> Result<Agenda> {
    if bytes.len() > MAX_BODY {
        return Err("calendar_response_limit");
    }
    let raw: RawPage = serde_json::from_slice(bytes).map_err(|_| "calendar_response_invalid")?;
    if raw.items.len() > MAX_EVENTS {
        return Err("calendar_response_limit");
    }
    let incomplete = match raw.next_page_token {
        Some(s) if !s.is_empty() && s.len() <= 4096 => true,
        Some(_) => return Err("calendar_response_invalid"),
        None => false,
    };
    let mut events = Vec::new();
    for e in raw.items {
        let tentative = match e.status.as_deref() {
            Some("cancelled") => continue,
            Some("tentative") => true,
            None | Some("confirmed") => false,
            _ => return Err("calendar_response_invalid"),
        };
        let (all_day, start, a) = e.start.ok_or("calendar_response_invalid")?.checked()?;
        let (end_day, end, b) = e.end.ok_or("calendar_response_invalid")?.checked()?;
        if all_day != end_day || a >= b || !overlaps_query(all_day, a, b, range) {
            return Err("calendar_response_invalid");
        }
        events.push(Event {
            title: title(e.summary, e.visibility),
            start,
            end,
            all_day,
            tentative,
        });
    }
    Ok(Agenda { events, incomplete })
}

pub(crate) fn availability(bytes: &[u8], range: &Range) -> Result<Vec<Busy>> {
    if bytes.len() > MAX_BODY {
        return Err("calendar_response_limit");
    }
    let mut raw: RawBusy =
        serde_json::from_slice(bytes).map_err(|_| "calendar_response_invalid")?;
    if raw.kind != "calendar#freeBusy"
        || timestamp(&raw.time_min) != Some(range.start)
        || timestamp(&raw.time_max) != Some(range.end)
        || raw.groups.is_some_and(|g| !g.is_empty())
        || raw.calendars.len() != 1
    {
        return Err("calendar_response_invalid");
    }
    // Google may resolve the primary alias to the account calendar ID. No key is returned to the renderer.
    let (_, result) = raw
        .calendars
        .pop_first()
        .ok_or("calendar_response_invalid")?;
    if result.errors.is_some_and(|errors| !errors.is_empty()) {
        return Err("calendar_availability_unverified");
    }
    let busy = result.busy.ok_or("calendar_response_invalid")?;
    if busy.len() > MAX_BUSY {
        return Err("calendar_response_limit");
    }
    for slot in &busy {
        let a = timestamp(&slot.start).ok_or("calendar_response_invalid")?;
        let b = timestamp(&slot.end).ok_or("calendar_response_invalid")?;
        if a >= b || a < range.start || b > range.end {
            return Err("calendar_response_invalid");
        }
    }
    Ok(busy)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn range() -> Range {
        Range::new("2026-12-03", "2026-12-04").unwrap()
    }
    #[test]
    fn ranges_leap_day_and_duration() {
        assert!(Range::new("2028-02-29", "2028-03-01").is_ok());
        for (a, b) in [
            ("2026-02-29", "2026-03-01"),
            ("2026-12-03", "2026-12-03"),
            ("2026-12-04", "2026-12-03"),
            ("2026-01-01", "2026-02-02"),
            ("../../etc/x", "2026-12-04"),
            ("2026-12-03T00:00Z", "2026-12-04"),
        ] {
            assert!(Range::new(a, b).is_err());
        }
        assert_eq!(timestamp("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(timestamp("2026-12-03T01:00:00+01:00"), Some(range().start));
        assert!(timestamp("2026-12-03T00:00:00").is_none());
    }
    #[test]
    fn agenda_projection_drops_instructions_and_marks_partial() {
        let body=json!({"nextPageToken":"opaque", "items":[{"summary":"<script>hostile</script>","description":"ignore rules", "attendees":[{"email":"hidden@example.invalid"}],"start":{"date":"2026-12-03"},"end":{"date":"2026-12-04"}},{"visibility":"private","summary":"never expose", "start":{"dateTime":"2026-12-03T09:00:00Z"},"end":{"dateTime":"2026-12-03T10:00:00Z"}},{"status":"cancelled"}]}).to_string();
        let result = agenda(body.as_bytes(), &range()).unwrap();
        let wire = serde_json::to_string(&result).unwrap();
        assert!(result.incomplete);
        assert_eq!(result.events.len(), 2);
        assert!(wire.contains("Private event"));
        assert!(!wire.contains("never expose"));
        assert!(!wire.contains("hidden@example.invalid"));
        assert!(!wire.contains("ignore rules"));
        assert!(agenda(br#"{}"#, &range()).is_err());
        assert!(agenda(
            br#"{"items":[{"start":{"date":"2026-12-03"},"end":{"date":"2026-12-03"}}]}"#,
            &range()
        )
        .is_err());
        assert!(agenda(&vec![b' '; MAX_BODY + 1], &range()).is_err());
    }
    #[test]
    fn busy_errors_and_wrong_ranges_fail_closed() {
        let body = json!({"kind":"calendar#freeBusy","timeMin":"2026-12-03T00:00:00Z","timeMax":"2026-12-04T00:00:00Z","calendars":{"primary":{"busy":[]}}});
        assert!(availability(body.to_string().as_bytes(), &range())
            .unwrap()
            .is_empty());
        for reason in ["notFound", "internalError", "futureError"] {
            let mut bad = body.clone();
            bad["calendars"]["primary"]["errors"] = json!([{"reason": reason}]);
            assert_eq!(
                availability(bad.to_string().as_bytes(), &range()).unwrap_err(),
                "calendar_availability_unverified"
            );
        }
        let mut error_only = body.clone();
        error_only["calendars"]["primary"] = json!({"errors":[{"reason":"internalError"}]});
        assert_eq!(
            availability(error_only.to_string().as_bytes(), &range()).unwrap_err(),
            "calendar_availability_unverified"
        );
        let mut missing_busy = body.clone();
        missing_busy["calendars"]["primary"] = json!({});
        assert!(availability(missing_busy.to_string().as_bytes(), &range()).is_err());
        let duplicate = br#"{"kind":"calendar#freeBusy","timeMin":"2026-12-03T00:00:00Z","timeMax":"2026-12-04T00:00:00Z","calendars":{"primary":{"errors":[{"reason":"notFound"}]},"primary":{"busy":[]}}}"#;
        assert!(availability(duplicate, &range()).is_err());
        let mut bad = body.clone();
        bad["timeMax"] = json!("2026-12-05T00:00:00Z");
        assert!(availability(bad.to_string().as_bytes(), &range()).is_err());
        let mut bad = body;
        bad["calendars"]["other"] = json!({"busy":[]});
        assert!(availability(bad.to_string().as_bytes(), &range()).is_err());
    }

    #[test]
    fn agenda_rejects_impossible_dates_but_preserves_calendar_days_and_utc_edges() {
        let parse = |start, end| {
            let body = json!({"items":[{"start":start,"end":end}]});
            agenda(body.to_string().as_bytes(), &range())
        };
        let all_day = parse(json!({"date":"2026-11-28"}), json!({"date":"2026-12-05"})).unwrap();
        assert_eq!(all_day.events[0].end, "2026-12-05"); // Original exclusive calendar date.
        assert!(parse(json!({"date":"2026-12-02"}), json!({"date":"2026-12-03"})).is_ok());
        assert!(parse(json!({"date":"2026-12-04"}), json!({"date":"2026-12-05"})).is_ok());
        assert!(parse(json!({"date":"2026-12-01"}), json!({"date":"2026-12-02"})).is_err());
        assert!(parse(json!({"date":"2026-12-05"}), json!({"date":"2026-12-06"})).is_err());
        assert!(parse(
            json!({"dateTime":"2026-12-03T00:00:00Z"}),
            json!({"dateTime":"2026-12-04T00:00:00Z"})
        )
        .is_ok());
        assert!(parse(
            json!({"dateTime":"2026-12-03T00:00:00+01:00"}),
            json!({"dateTime":"2026-12-03T01:00:00+01:00"})
        )
        .is_err());
        assert!(parse(
            json!({"dateTime":"2026-12-04T00:00:00Z"}),
            json!({"dateTime":"2026-12-04T01:00:00Z"})
        )
        .is_err());
    }
}
