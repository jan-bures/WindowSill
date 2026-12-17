use super::http::{self, Error::*, HttpClient, Result};
use serde_json::Value;
pub const MAIL: &str =
    "https://graph.microsoft.com/v1.0/me/mailFolders/inbox?$select=unreadItemCount";
const VIEW: &str = "https://graph.microsoft.com/v1.0/me/calendarView?";
const FIELDS: &str = "start,end,isAllDay,isCancelled,responseStatus,sensitivity";
pub fn unread(client: &dyn HttpClient, token: &str) -> Result<u32> {
    let raw = http::json(client, MAIL, Some(token))?;
    raw["unreadItemCount"]
        .as_u64()
        .and_then(|n| n.try_into().ok())
        .ok_or(Failed)
}

#[derive(Clone, Debug, PartialEq)]
pub struct MailMessage {
    pub sender: String,
    pub subject: String,
    pub received: Option<u64>,
}
pub fn messages(client: &dyn HttpClient, token: &str) -> Result<Vec<MailMessage>> {
    // Graph requires ordered properties first in the filter.
    let doc = http::json(
        client,
        "https://graph.microsoft.com/v1.0/me/mailFolders/inbox/messages?$filter=receivedDateTime%20ge%201900-01-01T00:00:00Z%20and%20isRead%20eq%20false&$select=subject,from,receivedDateTime&$orderby=receivedDateTime%20desc&$top=3",
        Some(token),
    )?;
    let clean = |v: &Value| {
        v.as_str()
            .unwrap_or_default()
            .chars()
            .filter(|c| !c.is_control())
            .take(120)
            .collect::<String>()
            .trim()
            .to_owned()
    };
    Ok(doc["value"]
        .as_array()
        .ok_or(Failed)?
        .iter()
        .take(3)
        .map(|m| {
            let sender = clean(&m["from"]["emailAddress"]["name"]);
            MailMessage {
                sender: if sender.is_empty() {
                    "Unknown sender".into()
                } else {
                    sender
                },
                subject: clean(&m["subject"]),
                received: m["receivedDateTime"].as_str().and_then(http::timestamp),
            }
        })
        .collect())
}
#[test]
fn mail_sender_time_and_missing_fields() {
    let f = http::tests::Fake::new(&[(
        200,
        r#"{"value":[{"from":{"emailAddress":{"name":" Kim\n Lee "}},"subject":"Hi\r!","receivedDateTime":"2026-12-07T06:50:00Z"},{"subject":"Minimal"}]}"#,
    )]);
    let v = messages(&f, "").unwrap();
    assert_eq!(
        v[0],
        MailMessage {
            sender: "Kim Lee".into(),
            subject: "Hi!".into(),
            received: http::timestamp("2026-12-07T06:50:00Z")
        }
    );
    assert_eq!(v[1].sender, "Unknown sender");
    assert_eq!(v[1].received, None);
}
pub fn summary(n: u32, mode: crate::board::BadgeMode) -> String {
    match (n, mode) {
        (0, _) => "No unread items".into(),
        (_, crate::board::BadgeMode::Count) => format!("{n} unread"),
        _ => "Unread items".into(),
    }
}
#[derive(Clone)]
pub struct Event {
    pub start: u64,
    pub end: u64,
    pub all_day: bool,
    pub title: Option<String>,
}
fn instant(v: &Value) -> Result<u64> {
    if !v["timeZone"].is_null() && !matches!(v["timeZone"].as_str(), Some("UTC" | "Etc/UTC")) {
        return Err(Failed);
    }
    http::timestamp(v["dateTime"].as_str().ok_or(Failed)?).ok_or(Failed)
}
#[cfg(test)]
fn event(v: &Value, now: u64, titles: bool) -> Result<Option<Event>> {
    event_between(v, now, now + 86400, titles)
}
fn event_between(v: &Value, now: u64, until: u64, titles: bool) -> Result<Option<Event>> {
    if v["isCancelled"].as_bool().unwrap_or(false)
        || v["responseStatus"]["response"]
            .as_str()
            .is_some_and(|s| s.eq_ignore_ascii_case("declined"))
    {
        return Ok(None);
    }
    let start = instant(&v["start"])?;
    let end = instant(&v["end"])?;
    if end <= start || end <= now || start >= until {
        return Ok(None);
    }
    let title = if titles && (v["sensitivity"].is_null() || v["sensitivity"] == "normal") {
        v["subject"]
            .as_str()
            .map(|s| s.chars().filter(|c| !c.is_control()).take(100).collect())
    } else {
        None
    };
    Ok(Some(Event {
        start,
        end,
        all_day: v["isAllDay"].as_bool().unwrap_or(false),
        title,
    }))
}
#[cfg(test)]
fn window(now: u64, titles: bool) -> String {
    window_between(now, now + 86400, titles)
}
fn window_between(now: u64, until: u64, titles: bool) -> String {
    format!(
        "{VIEW}startDateTime={}&endDateTime={}&$select={FIELDS}{}",
        http::utc(now),
        http::utc(until),
        if titles { ",subject" } else { "" }
    )
}
fn continuation(link: &str, titles: bool, now: u64, until: u64) -> bool {
    let Some(query) = link.strip_prefix(VIEW) else {
        return false;
    };
    if query.is_empty()
        || query.contains(['#', '\\'])
        || !query.bytes().all(|b| b.is_ascii_graphic())
    {
        return false;
    }
    query.split('&').all(|part| {
        let Some((key, value)) = part.split_once('=') else {
            return false;
        };
        match http::decode(key).as_deref() {
            Some("$select") => http::decode(value)
                .is_some_and(|s| s == format!("{FIELDS}{}", if titles { ",subject" } else { "" })),
            Some("startDateTime") => http::decode(value).is_some_and(|s| s == http::utc(now)),
            Some("endDateTime") => http::decode(value).is_some_and(|s| s == http::utc(until)),
            Some("$skip" | "$skiptoken" | "$skipToken" | "$top") => !value.is_empty(),
            _ => false,
        }
    })
}
pub fn calendar(
    client: &dyn HttpClient,
    token: &str,
    now: u64,
    titles: bool,
) -> Result<Vec<Event>> {
    calendar_between(client, token, now, now + 86400, titles)
}
pub(super) fn calendar_between(
    client: &dyn HttpClient,
    token: &str,
    now: u64,
    until: u64,
    titles: bool,
) -> Result<Vec<Event>> {
    let mut url = window_between(now, until, titles);
    if until - now > 86400 {
        url.push_str("&$top=100");
    }
    let mut events = vec![];
    for _ in 0..5 {
        let raw = http::json(client, &url, Some(token))?;
        for row in raw["value"].as_array().ok_or(Failed)? {
            if let Some(item) = event_between(row, now, until, titles)? {
                events.push(item)
            }
        }
        if raw["@odata.nextLink"].is_null() {
            events.sort_by_key(|e| (e.start, e.end));
            return Ok(events);
        }
        url = raw["@odata.nextLink"]
            .as_str()
            .filter(|s| continuation(s, titles, now, until))
            .ok_or(Failed)?
            .to_owned();
    }
    Err(Failed)
}
pub fn next_boundary(events: &[Event], now: u64) -> u64 {
    events
        .iter()
        .flat_map(|e| [e.start, e.end])
        .filter(|t| *t > now)
        .min()
        .unwrap_or(now + 600)
}
// Align redraws to the displayed relative minutes, not wall-clock minute ticks.
pub fn next_display(events: &[Event], now: u64) -> Option<u64> {
    events
        .iter()
        .filter(|e| e.end > now)
        .take(3)
        .map(|e| {
            let boundary = if e.start > now { e.start } else { e.end };
            if e.all_day {
                boundary
            } else {
                now + 1 + (boundary - now - 1) % 60
            }
        })
        .min()
}
pub fn local_clock(epoch: u64) -> String {
    let [_, _, _, _, h, m, _, _] = http::time(epoch, true);
    format!("{h:02}:{m:02}")
}
impl Event {
    pub fn countdown(&self, now: u64) -> String {
        if self.all_day {
            return "All day".into();
        }
        let (verb, when) = if self.start > now {
            ("Starts", self.start)
        } else {
            ("Ends", self.end)
        };
        let minutes = when.saturating_sub(now).div_ceil(60);
        if minutes >= 60 {
            format!("{verb} in {}h {:02}m", minutes / 60, minutes % 60)
        } else {
            format!("{verb} in {minutes}m")
        }
    }
    pub fn range(&self, now: u64) -> String {
        self.range_with(now, |t| http::time(t, true))
    }
    fn range_with(&self, now: u64, local: impl Fn(u64) -> [u16; 8]) -> String {
        let day = |t| {
            let [y, m, _, d, ..] = local(t);
            (y, m, d)
        };
        let date = |t| {
            let (_, m, d) = day(t);
            format!("{d:02}/{m:02}")
        };
        let clock = |t| {
            let [_, _, _, _, h, m, ..] = local(t);
            format!("{h:02}:{m:02}")
        };
        if self.all_day {
            return if self.start <= now {
                "Today".into()
            } else {
                date(self.start)
            };
        }
        let prefix = if day(now) == day(self.start) {
            "Today".into()
        } else {
            date(self.start)
        };
        let end = if day(self.start) == day(self.end) {
            String::new()
        } else {
            format!("{} ", date(self.end))
        };
        format!("{prefix} {}–{end}{}", clock(self.start), clock(self.end))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use http::tests::Fake;
    use serde_json::json;
    #[test]
    fn count_only() {
        assert_eq!(
            super::super::oauth::scope("Mail", false).unwrap(),
            "openid Mail.ReadBasic"
        );
        assert_eq!(
            MAIL,
            "https://graph.microsoft.com/v1.0/me/mailFolders/inbox?$select=unreadItemCount"
        );
        let f = Fake::new(&[
            (200, r#"{"unreadItemCount":0,"subject":"ignored"}"#),
            (200, "{}"),
            (429, ""),
            (401, ""),
            (403, ""),
        ]);
        for expected in [
            Ok(0),
            Err(Failed),
            Err(Throttle(Some(47))),
            Err(Reauth),
            Err(Reauth),
        ] {
            assert_eq!(unread(&f, "fake"), expected)
        }
        for mode in [
            crate::board::BadgeMode::Hidden,
            crate::board::BadgeMode::Dot,
        ] {
            assert_eq!(summary(812, mode), "Unread items")
        }
    }
    #[test]
    fn browsed_month_uses_selected_range_and_restricts_pagination() {
        let end = 44 * 86400;
        let row = json!({"start":{"dateTime":http::utc(32*86400)},"end":{"dateTime":http::utc(32*86400+60)},"subject":"Hidden"});
        let page = json!({"value":[row]}).to_string();
        let data = calendar_between(&Fake::new(&[(200, &page)]), "", 0, end, false).unwrap();
        assert_eq!(data.len(), 1);
        assert!(data[0].title.is_none());
        assert!(!continuation(&window(0, false), false, 0, end));
        assert!(continuation(&window_between(0, end, false), false, 0, end));
    }
    #[test]
    fn projection_paging() {
        assert_eq!(
            super::super::oauth::scope("Calendar", false).unwrap(),
            "openid Calendars.Read"
        );
        assert_eq!(
            super::super::oauth::scope("Calendar", true).unwrap(),
            "openid Calendars.Read offline_access"
        );
        assert_eq!(
            window(0, false),
            "https://graph.microsoft.com/v1.0/me/calendarView?startDateTime=1970-01-01T00:00:00Z&endDateTime=1970-01-02T00:00:00Z&$select=start,end,isAllDay,isCancelled,responseStatus,sensitivity"
        );
        assert!(window(0, true).ends_with(",subject"));
        for url in [
            "https://graph.microsoft.com.evil.test/",
            "https://graph.microsoft.com@evil.test/",
            "https://graph.microsoft.com/v1.0/me/calendarView?%24select=subject",
        ] {
            let page = json!({"value":[],"@odata.nextLink":url}).to_string();
            assert!(calendar(&Fake::new(&[(200, &page)]), "", 0, false).is_err())
        }
        let page = json!({"value":[],"@odata.nextLink":format!("{VIEW}$skiptoken=a")}).to_string();
        assert!(calendar(&Fake::new(&[(200, page.as_str()); 5]), "", 0, false).is_err());
        assert!(
            calendar(
                &Fake::new(&[(200, &page), (200, r#"{"value":[]}"#)]),
                "",
                0,
                false
            )
            .unwrap()
            .is_empty()
        )
    }
    #[test]
    fn personal_calendar_optional_fields_and_privacy() {
        let now = http::timestamp("2026-12-16T13:00:00Z").unwrap();
        let mut rows = vec![];
        for mut row in [
            json!({"subject":"Review"}),
            json!({"subject":"Lunch","responseStatus":null,"isCancelled":null,"isAllDay":null,"sensitivity":null}),
            json!({"subject":"Call","responseStatus":{"response":null}}),
            json!({"subject":"Secret","sensitivity":"private"}),
            json!({"subject":"Cancelled","isCancelled":true}),
            json!({"subject":"Declined","responseStatus":{"response":"DeCLined"}}),
        ] {
            row["start"] = json!({"dateTime":"2026-12-16T14:00:00.0000000"});
            row["end"] = json!({"dateTime":"2026-12-16T15:00:00.1234567","timeZone":"Etc/UTC"});
            rows.push(row);
        }
        let page = json!({"value":rows}).to_string();
        for enabled in [true, false] {
            let events = calendar(&Fake::new(&[(200, &page)]), "", now, enabled).unwrap();
            assert_eq!(events.len(), 4);
            for (event, title) in
                events
                    .iter()
                    .zip([Some("Review"), Some("Lunch"), Some("Call"), None])
            {
                assert_eq!(
                    (event.start, event.end, event.all_day),
                    (now + 3600, now + 7200, false)
                );
                assert_eq!(event.title.as_deref(), title.filter(|_| enabled));
            }
        }
        assert!(
            instant(&json!({"dateTime":"2026-12-16T14:00:00","timeZone":"Europe/Prague"})).is_err()
        );
        assert!(instant(&json!({"dateTime":"2026-12-16T14:00:00.bad"})).is_err());
    }
    #[test]
    fn privacy_and_time() {
        let mut row = json!({"start":{"dateTime":http::utc(80000),"timeZone":"UTC"},"end":{"dateTime":http::utc(91000),"timeZone":"UTC"},"responseStatus":{"response":"accepted"},"isCancelled":false,"isAllDay":false,"subject":"fixture"});
        for sensitivity in ["private", "personal", "confidential", "unknown", "normal"] {
            row["sensitivity"] = json!(sensitivity);
            for enabled in [false, true] {
                assert_eq!(
                    event(&row, 81000, enabled)
                        .unwrap()
                        .unwrap()
                        .title
                        .is_some(),
                    enabled && sensitivity == "normal"
                )
            }
        }
        let e = event(&row, 81000, true).unwrap().unwrap();
        assert!(e.countdown(81000).starts_with("Ends in"));
        assert!(e.countdown(79000).starts_with("Starts in"));
        assert_eq!(
            e.range_with(81000, |t| http::time(
                t + if t >= 86400 { 3600 } else { 0 },
                false
            )),
            "Today 22:13–02/01 02:16"
        );
        let overlap = Event {
            start: 82000,
            end: 83000,
            ..e.clone()
        };
        assert_eq!(next_boundary(&[e, overlap], 81000), 82000);
        row["isAllDay"] = json!(true);
        assert_eq!(
            event(&row, 81000, true).unwrap().unwrap().countdown(81000),
            "All day"
        );
        row["isCancelled"] = json!(true);
        assert!(event(&row, 81000, true).unwrap().is_none());
        row["isCancelled"] = json!(false);
        row["responseStatus"]["response"] = json!("declined");
        assert!(event(&row, 81000, true).unwrap().is_none())
    }
}
