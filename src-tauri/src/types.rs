use std::sync::LazyLock;

use chrono::{DateTime, Utc};
use regex::Regex;
use serde::{Deserialize, Serialize};

/// Where a deadline came from. Order is trust order: Odyssey, then LEARN, and the
/// outline last.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Source {
    /// The university's own exam schedule.
    Odyssey,
    LearnDropbox,
    LearnQuiz,
    /// Dated items in a course's content.
    LearnContent,
    LearnCalendar,
    LearnFeed,
    Crowdmark,
    Outline,
}

impl Source {
    /// The site, as the student knows it.
    pub fn site(self) -> &'static str {
        match self {
            Source::Odyssey => "Odyssey",
            Source::Crowdmark => "Crowdmark",
            Source::Outline => "Outline",
            _ => "LEARN",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Deadline {
    pub source: Source,
    /// Stable ID from the source.
    pub source_id: String,
    /// For example "CS 136".
    pub course: String,
    pub title: String,
    /// `None` means "date needed". Never fill this with a guess.
    pub due_at: Option<DateTime<Utc>>,
    /// If true, `due_at` is midnight in Toronto at the start of the day.
    pub all_day: bool,
    /// When it stops accepting work. Never shown as the due date.
    pub closes_at: Option<DateTime<Utc>>,
    /// The outline's own wording, for example "20%".
    pub weight: Option<String>,
    /// What the outline says about the date, when `due_at` leaves some of it out.
    pub date_text: Option<String>,
    /// Where to go, for an assessment written in person.
    pub sitting: Option<Sitting>,
}

/// Whatever is not known yet is empty. Seats are given out a few days before.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sitting {
    pub ends_at: Option<DateTime<Utc>>,
    pub room: Option<String>,
    pub seat: Option<String>,
    /// The number of the paper, such as "Xy12".
    pub sequence: Option<String>,
    /// How to find the seat, when it is not only a room and a seat.
    pub directions: Vec<String>,
}

/// Finds the first "CS 136" or "CS136L" and writes it with one space.
pub fn course_code(text: &str) -> Option<String> {
    course_codes(text).into_iter().next()
}

/// Every course code in the text, in order.
pub fn course_codes(text: &str) -> Vec<String> {
    static CODE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\b([A-Z]{2,8}) ?(\d{3}[A-Z]?)\b").unwrap());
    CODE.captures_iter(text).map(|c| format!("{} {}", &c[1], &c[2])).collect()
}

/// What a calendar entry's time means.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EntryKind {
    Due,
    Closes,
    Opens,
    /// Made by hand, for example an exam or a lecture.
    Other,
}

/// Splits "Quiz 1 - Availability Ends" into its title and what the time means.
pub fn entry_kind(title: &str) -> (&str, EntryKind) {
    for (ending, kind) in [
        (" - Due", EntryKind::Due),
        (" - Availability Ends", EntryKind::Closes),
        (" - Available", EntryKind::Opens),
        (" - Availability Starts", EntryKind::Opens),
    ] {
        if let Some(rest) = title.strip_suffix(ending) {
            return (rest, kind);
        }
    }
    (title, EntryKind::Other)
}
