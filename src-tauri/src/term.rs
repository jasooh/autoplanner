//! A Waterloo semester, such as Winter 2027.

use std::sync::LazyLock;

use chrono::{DateTime, Datelike, Days, Months, NaiveDate, Utc};
use chrono_tz::America::Toronto;
use regex::Regex;
use serde::{de::Error, Deserialize, Deserializer, Serialize, Serializer};

/// Waterloo's own number for it: 1271 is Winter 2027. Later ones are larger.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Term(u16);

impl Term {
    pub fn from_code(code: &str) -> Option<Term> {
        static CODE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^1\d\d[159]$").unwrap());
        CODE.is_match(code).then(|| code.parse().ok().map(Term))?
    }

    /// Finds "Winter 2027", or the number at the end of "CS136_1271". `None`
    /// if the text names more than one.
    pub fn find(text: &str) -> Option<Term> {
        static NAMED: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"(?i)\b(winter|spring|fall) 20(\d\d)\b|_(1\d\d[159])(?:_|$)").unwrap());
        let mut found = NAMED.captures_iter(text).filter_map(|c| match c.get(3) {
            Some(code) => Term::from_code(code.as_str()),
            None => {
                let start = match c[1].to_lowercase().as_str() {
                    "winter" => 1,
                    "spring" => 5,
                    _ => 9,
                };
                Term::from_code(&format!("1{}{start}", &c[2]))
            }
        });
        let first = found.next()?;
        found.all(|t| t == first).then_some(first)
    }

    pub fn at(time: DateTime<Utc>) -> Term {
        let day = time.with_timezone(&Toronto);
        let start = (day.month0() / 4 * 4 + 1) as u16;
        Term((day.year() - 1900) as u16 * 10 + start)
    }

    pub fn code(self) -> String {
        self.0.to_string()
    }

    pub fn year(self) -> i32 {
        1900 + i32::from(self.0 / 10)
    }

    /// The first and last month, counted from 1.
    pub fn months(self) -> std::ops::RangeInclusive<u32> {
        let start = u32::from(self.0 % 10);
        start..=start + 3
    }

    pub fn first(self) -> NaiveDate {
        NaiveDate::from_ymd_opt(self.year(), *self.months().start(), 1).expect("a semester starts on a real day")
    }

    pub fn last(self) -> NaiveDate {
        self.first() + Months::new(4) - Days::new(1)
    }

    /// Nothing can be dated outside the semester.
    pub fn contains(self, day: NaiveDate) -> bool {
        (self.first()..=self.last()).contains(&day)
    }

    pub fn name(self) -> String {
        let season = match self.0 % 10 {
            1 => "Winter",
            5 => "Spring",
            _ => "Fall",
        };
        format!("{season} {}", self.year())
    }
}

impl<'de> Deserialize<'de> for Term {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Saved {
            code: String,
        }
        let code = Saved::deserialize(d)?.code;
        Term::from_code(&code).ok_or_else(|| D::Error::custom("not a semester"))
    }
}

/// For the main window: the number and the name.
impl Serialize for Term {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct Shown {
            code: String,
            name: String,
        }
        Shown {
            code: self.code(),
            name: self.name(),
        }
        .serialize(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terms_are_found_in_course_names() {
        for (text, code) in [
            ("SYDE 114 - Spring 2026", Some("1265")),
            ("CS 136 - WINTER 2027", Some("1271")),
            ("CS136_beta_1269", Some("1269")),
            ("Fall 2099", Some("1999")),
            ("Co-op Community", None),
            ("CS 1271", None),
            ("Fall 2026 and Winter 2027", None),
            ("Summer 2027", None),
        ] {
            assert_eq!(Term::find(text).map(Term::code).as_deref(), code, "{text}");
        }
    }

    #[test]
    fn terms_have_names_and_an_order() {
        let term = |c| Term::from_code(c).unwrap();
        assert_eq!(term("1271").name(), "Winter 2027");
        assert_eq!(term("1265").name(), "Spring 2026");
        assert!(term("1271") > term("1269"));
        assert_eq!((Term::from_code("1272"), Term::from_code("x")), (None, None));
    }

    #[test]
    fn a_term_starts_in_toronto() {
        // Still Dec 31 in Toronto.
        assert_eq!(Term::at("2027-01-01T03:00:00Z".parse().unwrap()).name(), "Fall 2026");
        assert_eq!(Term::at("2027-01-01T06:00:00Z".parse().unwrap()).name(), "Winter 2027");
        assert_eq!(Term::at("2027-05-02T12:00:00Z".parse().unwrap()).name(), "Spring 2027");
    }
}
