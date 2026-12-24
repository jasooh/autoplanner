use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Where a deadline came from. Order is trust order: LEARN before the outline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Source {
    LearnDropbox,
    LearnQuiz,
    LearnFeed,
    Outline,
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
    /// The outline's own wording, for example "20%".
    pub weight: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum CourseResult {
    Found(Vec<Deadline>),
    Empty,
    /// The reason, in words that are safe to show and log.
    Failed(String),
}
