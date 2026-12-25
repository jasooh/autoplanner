//! LEARN's calendar feed. It works without logging in, because the link itself
//! is the secret. Never put the link in an error, a log or a saved item.

use std::time::Duration;

use anyhow::{anyhow, ensure, Result};
use chrono::{DateTime, NaiveTime, Utc};
use chrono_tz::America::Toronto;
use icalendar::{Calendar, Component, DatePerhapsTime, Event, EventLike};

use crate::types::{course_code, entry_kind, Deadline, EntryKind, Source};

pub async fn feed_deadlines(url: &str) -> Result<Vec<Deadline>> {
    // Subscribe links are often written webcal://, which is just https.
    let url = match url.trim().strip_prefix("webcal://") {
        Some(rest) => format!("https://{rest}"),
        None => url.trim().to_owned(),
    };
    parse(&download(&url).await.map_err(|e| {
        // The full error text would include the link.
        let reason = match e.status() {
            Some(status) => format!("LEARN answered {status}"),
            None if e.is_timeout() => "timed out".into(),
            None if e.is_connect() => "could not connect".into(),
            None if e.is_builder() => "the saved link is not valid".into(),
            None => "download failed".into(),
        };
        anyhow!("calendar feed: {reason}")
    })?)
}

async fn download(url: &str) -> reqwest::Result<String> {
    reqwest::Client::builder()
        .referer(false) // a redirect would otherwise pass the link on
        .timeout(Duration::from_secs(30))
        .build()?
        .get(url)
        .send()
        .await?
        .error_for_status()?
        .text()
        .await
}

fn parse(text: &str) -> Result<Vec<Deadline>> {
    // The parser stops quietly at the first thing it cannot read, so check
    // that it reached the end.
    let started = text.lines().filter(|l| l.trim_end() == "BEGIN:VEVENT").count();
    let calendar: Option<Calendar> = text.parse().ok();
    let events: Vec<&Event> =
        calendar.iter().flat_map(|c| &c.components).filter_map(|c| c.as_event()).collect();
    ensure!(
        text.trim_start().starts_with("BEGIN:VCALENDAR")
            && text.trim_end().ends_with("END:VCALENDAR")
            && events.len() == started,
        "calendar feed: the reply was not a complete calendar"
    );
    Ok(events.into_iter().filter_map(deadline).collect())
}

/// `None` for the time something opens, which is not a deadline.
fn deadline(event: &Event) -> Option<Deadline> {
    let summary = event.get_summary().unwrap_or("Untitled").trim();
    let location = event.get_location().unwrap_or("").trim();
    let (title, kind) = entry_kind(summary);
    let (at, all_day) = match event.get_start() {
        Some(DatePerhapsTime::Date(day)) => {
            let start = day.and_time(NaiveTime::MIN).and_local_timezone(Toronto).single();
            (start.map(|t| t.with_timezone(&Utc)), start.is_some())
        }
        // None for a time with no known time zone. That is "date needed".
        Some(DatePerhapsTime::DateTime(t)) => (t.try_into_utc(), false),
        None => (None::<DateTime<Utc>>, false),
    };
    let (due_at, closes_at) = match kind {
        EntryKind::Opens => return None,
        EntryKind::Closes => (None, at),
        EntryKind::Due | EntryKind::Other => (at, None),
    };
    Some(Deadline {
        source: Source::LearnFeed,
        source_id: event.get_uid().unwrap_or(summary).to_owned(),
        course: course_code(location)
            .or_else(|| course_code(summary))
            .unwrap_or_else(|| {
                if location.is_empty() { "Unknown course" } else { location }.to_owned()
            }),
        title: title.to_owned(),
        due_at,
        all_day: all_day && due_at.is_some(),
        closes_at,
        weight: None,
        date_text: None,
        sitting: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::merge::{merge, testing::*};
    use crate::test_server::{response, TestServer};
    use crate::types::Source;

    /// Wraps made-up events in a calendar with real line endings.
    fn calendar(events: &str) -> String {
        format!("BEGIN:VCALENDAR\nVERSION:2.0\nPRODID:-//Made up//EN\n{events}END:VCALENDAR\n")
            .replace('\n', "\r\n")
    }

    fn event(lines: &str) -> String {
        format!("BEGIN:VEVENT\nUID:made-up-1\nDTSTAMP:20270101T000000Z\n{lines}\nEND:VEVENT\n")
    }

    fn one(lines: &str) -> Deadline {
        let mut found = parse(&calendar(&event(lines))).unwrap();
        assert_eq!(found.len(), 1);
        found.remove(0)
    }

    #[test]
    fn timed_event_converts_to_utc() {
        let d = one(
            "SUMMARY:A3 - Due\nLOCATION:CS 136 - Winter 2027\n\
             DTSTART;TZID=America/Toronto:20270203T235900",
        );
        assert_eq!(
            d,
            Deadline {
                source: Source::LearnFeed,
                source_id: "made-up-1".into(),
                course: "CS 136".into(),
                title: "A3".into(),
                due_at: at(FEB3_LATE),
                all_day: false,
                closes_at: None,
                weight: None,
                date_text: None,
                sitting: None,
            }
        );
        assert_eq!(one("SUMMARY:A3\nDTSTART:20270204T045900Z").due_at, at(FEB3_LATE));
    }

    #[test]
    fn all_day_event_keeps_its_date() {
        // DTEND is the day after, as calendars require.
        let d = one("SUMMARY:Essay\nDTSTART;VALUE=DATE:20270203\nDTEND;VALUE=DATE:20270204");
        assert!(d.all_day);
        let shown = d.due_at.unwrap().with_timezone(&chrono_tz::America::Toronto);
        assert_eq!(shown.to_string(), "2027-02-03 00:00:00 EST");
    }

    #[test]
    fn unclear_time_is_date_needed() {
        for start in [
            "DTSTART:20270203T235900",
            "DTSTART;TZID=Nowhere/Special:20270203T235900",
            "DTSTART:soon",
            "DESCRIPTION:no start at all",
        ] {
            let d = one(&format!("SUMMARY:A3\n{start}"));
            assert_eq!((d.due_at, d.all_day), (None, false), "{start}");
        }
    }

    #[test]
    fn course_and_title_are_cleaned_up() {
        for (location, course) in [
            ("MATH 138 (Section 001) - Winter 2027", "MATH 138"),
            ("cs136_smith_1271 CS136L", "CS 136L"),
            ("Co-op Community", "Co-op Community"),
        ] {
            assert_eq!(one(&format!("SUMMARY:A3\nLOCATION:{location}")).course, course);
        }
        assert_eq!(one("SUMMARY:A3").course, "Unknown course");
        assert_eq!(one("SUMMARY:Read\\, reflect\\; submit").title, "Read, reflect; submit");
        assert_eq!(one("SUMMARY:A long\n  title").title, "A long title");
    }

    #[test]
    fn opening_and_closing_times_are_not_due_dates() {
        let closes = one("SUMMARY:Quiz 1 - Availability Ends\nDTSTART:20270204T045900Z");
        assert_eq!((closes.title.as_str(), closes.due_at), ("Quiz 1", None));
        assert_eq!(closes.closes_at, at(FEB3_LATE));
        let opens = event("SUMMARY:Quiz 1 - Available\nDTSTART:20270204T045900Z");
        assert_eq!(parse(&calendar(&opens)).unwrap(), []);
    }

    #[test]
    fn broken_feed_is_an_error_not_empty() {
        assert_eq!(parse(&calendar("")).unwrap(), []);

        let good = event("SUMMARY:A3");
        let cut_off = calendar(&good).replace("END:VCALENDAR\r\n", "");
        let bad_middle = calendar(&format!("{good}BEGIN:VEVENT\n!!!\nEND:VEVENT\n{good}"));
        for text in ["", "<!doctype html><title>Log in</title>", &cut_off, &bad_middle] {
            assert!(parse(text).is_err(), "{text}");
        }
    }

    #[test]
    fn feed_and_outline_copies_appear_once() {
        let feed = one("SUMMARY:A3 - Due\nLOCATION:CS 136\nDTSTART:20270204T045900Z");
        let m = merge(vec![learn("1", "A3", FEB3_LATE), feed], vec![outline("o1", "A3", None)]);
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].sources.len(), 3);
    }

    #[tokio::test]
    async fn downloads_the_feed() {
        let body = calendar(&event("SUMMARY:A3"));
        let server = TestServer::start(move |_| response("200 OK", "", &body));
        let found = feed_deadlines(&format!("{}/feed.ics", server.url)).await.unwrap();
        assert_eq!(found[0].title, "A3");
    }

    #[tokio::test]
    async fn error_message_hides_the_link() {
        let server = TestServer::start(|path| match path {
            p if p.starts_with("/html") => response("200 OK", "", "<html>Log in</html>"),
            p if p.starts_with("/loop") => {
                response("302 Found", "Location: /loop?token=SECRET\r\n", "")
            }
            _ => response("403 Forbidden", "", ""),
        });
        for url in [
            format!("{}/feed.ics?token=SECRET", server.url),
            format!("{}/html?token=SECRET", server.url),
            format!("{}/loop?token=SECRET", server.url),
            "http://127.0.0.1:1/feed.ics?token=SECRET".into(),
            "not a link SECRET".into(),
            "ftp://127.0.0.1/SECRET".into(),
        ] {
            let e = feed_deadlines(&url).await.unwrap_err();
            for text in [format!("{e}"), format!("{e:#}"), format!("{e:?}")] {
                assert!(!text.contains("SECRET") && !text.contains("127.0.0.1"), "{text}");
            }
        }
    }

    #[tokio::test]
    async fn redirect_does_not_pass_the_link_on() {
        let other = TestServer::start(|_| response("403 Forbidden", "", ""));
        let to = format!("Location: {}/elsewhere\r\n", other.url);
        let server = TestServer::start(move |_| response("302 Found", &to, ""));
        let _ = feed_deadlines(&format!("{}/feed.ics?token=SECRET", server.url)).await;
        assert!(!other.next_request().contains("secret"));
    }
}
