//! Dates : Celcat donne des heures locales (Europe/Paris) sans fuseau.

use jiff::civil::{Date, DateTime, Time};
use jiff::tz::{AmbiguousOffset, TimeZone};
use jiff::{Timestamp, ToSpan};
use std::time::{SystemTime, UNIX_EPOCH};

pub const PARIS: TimeZone = jiff::tz::get!("Europe/Paris");

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn today() -> Date {
    Timestamp::now().to_zoned_datetime(PARIS).date()
}

/// `date + n` jours, borné au calendrier représentable.
pub fn add_days(date: Date, n: i64) -> Date {
    date.saturating_add(n.clamp(-1_000_000, 1_000_000).days())
}

pub fn days_between(from: Date, to: Date) -> i64 {
    from.until(to).map(|s| i64::from(s.get_days())).unwrap_or(0)
}

pub fn parse_date(s: &str) -> Option<Date> {
    let b = s.as_bytes();
    let shaped = b.len() == 10
        && b.iter().enumerate().all(|(i, c)| match i {
            4 | 7 => *c == b'-',
            _ => c.is_ascii_digit(),
        });
    if shaped { s.parse().ok() } else { None }
}

/// `AAAA-MM-JJTHH:MM:SS` ou `AAAA-MM-JJ` (minuit).
pub fn parse_local(raw: &str) -> Option<DateTime> {
    let s = raw.trim().trim_end_matches('Z');
    let date = parse_date(s.get(..10)?)?;
    if s.len() == 10 {
        return Some(date.to_datetime(Time::midnight()));
    }
    let time = s.get(10..)?.strip_prefix('T')?;
    let mut parts = time.split(':').map(|p| p.parse::<i8>().ok());
    let (h, m, sec) = (parts.next()??, parts.next()??, parts.next()??);
    if parts.next().is_some() {
        return None;
    }
    Some(date.to_datetime(Time::new(h, m, sec, 0).ok()?))
}

/// `None` si l'heure n'existe pas (passage à l'heure d'été). Au repli d'octobre, première occurrence.
pub fn paris_to_utc(dt: DateTime) -> Option<Timestamp> {
    let offset = match PARIS.to_ambiguous_timestamp(dt).offset() {
        AmbiguousOffset::Unambiguous { offset } => offset,
        AmbiguousOffset::Fold { before, .. } => before,
        AmbiguousOffset::Gap { .. } => return None,
    };
    offset.to_timestamp(dt).ok()
}

pub fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_parsing() {
        assert!(parse_local("2026-12-02T14:00:00").is_some());
        assert!(parse_local("2026-12-02T14:00:00Z").is_some());
        assert_eq!(parse_local("2026-12-02").unwrap().time(), Time::midnight());
        for bad in [
            "",
            "2026-13-02",
            "2026-12-02T25:00:00",
            "2026-12-02 14:00:00",
            "é026-12-02",
            "20261202",
        ] {
            assert!(parse_local(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn dst_fold_and_gap() {
        let d = |s| parse_local(s).unwrap();
        // 02:30 existe deux fois le 25 octobre : première occurrence (CEST, UTC+2).
        assert_eq!(
            paris_to_utc(d("2026-10-25T02:30:00")).unwrap().to_string(),
            "2026-10-25T00:30:00Z"
        );
        // 02:30 n'existe pas le 28 mars.
        assert!(paris_to_utc(d("2027-03-28T02:30:00")).is_none());
    }

    #[test]
    fn day_arithmetic() {
        let d = parse_date("2026-12-28").unwrap();
        assert_eq!(add_days(d, 5).to_string(), "2027-01-02");
        assert_eq!(days_between(d, add_days(d, 400)), 400);
        assert_eq!(days_between(d, add_days(d, -3)), -3);
    }
}
