//! Écriture du fichier iCalendar (RFC 5545).

use crate::event::{Event, details};
use crate::time::{add_days, paris_to_utc, parse_local};
use jiff::Timestamp;
use jiff::civil::{Date, DateTime, Time};
use jiff::tz::TimeZone;
use std::collections::HashMap;

const MAX_COLORS: usize = 50;

/// Retire les caractères de contrôle (qui permettraient d'injecter des lignes dans l'ICS).
/// Le retour à la ligne n'est conservé que si `keep_newline` ; tabulations et séparateurs de ligne
/// Unicode deviennent des espaces.
fn strip_control(s: &str, keep_newline: bool) -> String {
    s.chars()
        .filter_map(|c| match c {
            '\n' if keep_newline => Some('\n'),
            '\n' | '\t' | '\u{2028}' | '\u{2029}' => Some(' '),
            c if c.is_control() => None,
            c => Some(c),
        })
        .collect()
}

/// Nom de calendrier sûr : pas de caractère de contrôle, 100 caractères au maximum.
pub fn sanitize_calendar_name(name: &str) -> String {
    let clean = strip_control(name, false);
    let short: String = clean.trim().chars().take(100).collect();
    short.trim().to_string()
}

/// Couleur hexadécimale (`#?[0-9A-Fa-f]{3,8}`) ou nom alphabétique.
pub fn is_valid_color(color: &str) -> bool {
    let hex = color.strip_prefix('#').unwrap_or(color);
    let is_hex = (3..=8).contains(&hex.len()) && hex.bytes().all(|c| c.is_ascii_hexdigit());
    let is_name =
        !color.is_empty() && color.len() <= 30 && color.bytes().all(|c| c.is_ascii_alphabetic());
    is_hex || is_name
}

/// Lit le paramètre `colors` (`{"TP": "#1F6F9F"}`). 50 couleurs au maximum.
pub fn parse_colors(raw: &str) -> Result<HashMap<String, String>, &'static str> {
    let parsed: HashMap<String, String> =
        serde_json::from_str(raw).map_err(|_| "JSON colors invalide")?;
    let mut colors: Vec<(String, String)> = parsed
        .into_iter()
        .map(|(k, v)| (k, v.trim().to_string()))
        .collect();
    if colors.iter().any(|(_, v)| !is_valid_color(v)) {
        return Err("colors : couleur invalide (hex ou nom)");
    }
    colors.retain(|(k, _)| k.chars().count() <= 200);
    colors.sort();
    colors.truncate(MAX_COLORS);
    Ok(colors.into_iter().collect())
}

struct Writer(String);

impl Writer {
    /// Écrit une ligne, pliée à 75 octets sans couper un caractère.
    fn line(&mut self, name: &str, value: &str) {
        let mut width = 0;
        for c in name.chars().chain([':']).chain(value.chars()) {
            if width + c.len_utf8() > 75 {
                self.0.push_str("\r\n ");
                width = 1;
            }
            self.0.push(c);
            width += c.len_utf8();
        }
        self.0.push_str("\r\n");
    }

    fn text(&mut self, name: &str, value: &str) {
        let mut out = String::with_capacity(value.len() + 8);
        for c in value.chars() {
            match c {
                '\n' => out.push_str("\\n"),
                ',' | ';' | '\\' => out.extend(['\\', c]),
                c => out.push(c),
            }
        }
        self.line(name, &out);
    }
}

fn utc(t: Timestamp) -> String {
    t.to_zoned_datetime(TimeZone::UTC)
        .strftime("%Y%m%dT%H%M%SZ")
        .to_string()
}

fn ymd(d: Date) -> String {
    d.strftime("%Y%m%d").to_string()
}

/// Durée d'un événement dans l'ICS.
enum Span {
    Timed(Timestamp, Timestamp),
    /// Jours entiers : début inclus, fin exclue (convention iCalendar pour `VALUE=DATE`).
    Days(Date, Date),
}

fn event_span(start: DateTime, end: Option<DateTime>, all_day: bool) -> Span {
    let day = start.date();
    let next = add_days(day, 1);
    if all_day {
        // La fin d'un événement « journée » est exclusive ; une heure non nulle compte le jour entier.
        let end_day = end.map_or(next, |e| {
            add_days(e.date(), i64::from(e.time() != Time::midnight()))
        });
        return Span::Days(day, end_day.max(next));
    }
    match end.and_then(|e| Some((paris_to_utc(start)?, paris_to_utc(e)?))) {
        Some((s, e)) if e > s => Span::Timed(s, e),
        // Fin absente ou invalide (ou heure inexistante) : date locale, pas UTC.
        _ => Span::Days(day, next),
    }
}

/// Construit le calendrier. À contenu identique, la sortie est identique octet pour octet : l'ETag
/// reste stable et les agendas reçoivent un 304.
pub fn build(
    events: &[(String, &Event)],
    name: &str,
    colors: &HashMap<String, String>,
    note: Option<&str>,
) -> String {
    let mut w = Writer(String::with_capacity(512 + events.len() * 600));
    let name = sanitize_calendar_name(name);
    let name = if name.is_empty() { "Calendrier" } else { &name };
    w.line("BEGIN", "VCALENDAR");
    w.line("VERSION", "2.0");
    w.line("PRODID", "-//celcat-ics//FR");
    w.line("CALSCALE", "GREGORIAN");
    w.text("NAME", name);
    w.text("X-WR-CALNAME", name);
    w.line("X-WR-TIMEZONE", "Europe/Paris");
    // Suggère aux clients de rafraîchir le calendrier toutes les heures.
    w.line("REFRESH-INTERVAL;VALUE=DURATION", "PT1H");
    w.line("X-PUBLISHED-TTL", "PT1H");
    if let Some(n) = note {
        w.text("DESCRIPTION", n);
        w.text("X-WR-CALDESC", n);
    }
    for (key, ev) in events {
        write_event(&mut w, key, ev, colors);
    }
    w.line("END", "VCALENDAR");
    w.0
}

fn write_event(w: &mut Writer, key: &str, ev: &Event, colors: &HashMap<String, String>) {
    let Some(start) = parse_local(&ev.start) else {
        return;
    };
    let d = details(ev);
    let category = d.category.as_deref().unwrap_or_default();
    // Sans matière (séminaire, réunion...), la remarque est souvent la meilleure description.
    let title = match (&d.title, &d.notes) {
        (Some(t), _) => t.clone(),
        (None, Some(n)) if !category.is_empty() => format!("{category} : {n}"),
        (None, Some(n)) => n.clone(),
        (None, None) if !category.is_empty() => category.to_string(),
        _ => "Cours".to_string(),
    };

    let department = ev.department.join(", ");
    let notes = d.notes.as_deref().filter(|_| d.title.is_some());
    let description = [
        ("Type", d.category.as_deref()),
        ("Enseignant(s)", d.teachers.as_deref()),
        ("Groupe(s)", d.groups.as_deref()),
        ("Semaines", d.weeks.as_deref()),
        ("Remarques", notes),
        ("Département", Some(department.as_str())),
    ]
    .iter()
    .filter_map(|(k, v)| v.filter(|v| !v.is_empty()).map(|v| format!("{k}: {v}")))
    .collect::<Vec<_>>()
    .join("\n");

    w.line("BEGIN", "VEVENT");
    // DTSTAMP suit le début du cours, pas l'heure de récupération (sortie stable).
    let stamp = match event_span(start, parse_local(&ev.end), ev.all_day) {
        Span::Timed(s, e) => {
            w.line("DTSTART", &utc(s));
            w.line("DTEND", &utc(e));
            utc(s)
        }
        Span::Days(s, e) => {
            w.line("DTSTART;VALUE=DATE", &ymd(s));
            w.line("DTEND;VALUE=DATE", &ymd(e));
            format!("{}T000000Z", ymd(s))
        }
    };
    w.line("DTSTAMP", &stamp);
    w.line("UID", &format!("{key}@celcat-to-ics"));
    w.text("SUMMARY", &strip_control(&title, false));
    if let Some(room) = d.room.filter(|r| !r.is_empty()) {
        w.text("LOCATION", &strip_control(&room, false));
    }
    if !description.is_empty() {
        w.text("DESCRIPTION", &strip_control(&description, true));
    }
    if let Some(color) = colors.get(category).filter(|c| is_valid_color(c)) {
        w.line("COLOR", color);
        w.line("X-APPLE-CALENDAR-COLOR", color);
    }
    w.line("END", "VEVENT");
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ics(v: serde_json::Value, colors: &[(&str, &str)]) -> String {
        let ev: Event = serde_json::from_value(v).unwrap();
        let colors = colors
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        build(&[(ev.key(), &ev)], "x", &colors, None)
    }

    #[test]
    fn titles_and_times() {
        let s = ics(
            json!({ "id": "1", "start": "2026-12-02T14:00:00", "end": "2026-12-02T17:00:00",
                "description": "Séminaire\r\n\r\n<br />\r\n\r\nCMI\r\n\r\n<br />\r\n\r\n49\r\n\r\n<br />\r\n\r\nJournée emploi, Maths",
                "eventCategory": "Séminaire" }),
            &[("Séminaire", "#FF0000")],
        );
        assert!(s.contains("SUMMARY:Séminaire : Journée emploi\\, Maths\r\n"));
        assert!(s.contains("DTSTART:20261202T130000Z"));
        assert!(s.contains("DTSTAMP:20261202T130000Z"));
        assert!(s.contains("UID:1@celcat-to-ics"));
        assert!(s.contains("COLOR:#FF0000"));
    }

    #[test]
    fn all_day_and_missing_times() {
        for (start, end, all_day, from, to) in [
            ("2026-10-26T00:00:00", None, true, "20261026", "20261027"),
            ("2026-10-26T00:00:00", None, false, "20261026", "20261027"),
            (
                "2026-10-26T00:00:00",
                Some("2026-10-30T00:00:00"),
                true,
                "20261026",
                "20261030",
            ),
            (
                "2026-11-02T00:00:00",
                Some("2026-11-03T12:00:00"),
                true,
                "20261102",
                "20261104",
            ),
            // 02:30 n'existe pas à Paris ce jour-là.
            (
                "2027-03-28T02:30:00",
                Some("2027-03-28T03:30:00"),
                false,
                "20270328",
                "20270329",
            ),
        ] {
            let s = ics(
                json!({ "id": "1", "start": start, "end": end, "allDay": all_day }),
                &[],
            );
            assert!(s.contains(&format!("DTSTART;VALUE=DATE:{from}")), "{s}");
            assert!(s.contains(&format!("DTEND;VALUE=DATE:{to}")), "{s}");
        }
    }

    #[test]
    fn lines_are_folded_at_75_bytes() {
        let title = "é€".repeat(100);
        let s = ics(
            json!({ "id": "1", "start": "2026-10-26", "eventCategory": title }),
            &[],
        );
        assert!(s.split("\r\n").all(|l| l.len() <= 75));
        assert!(s.replace("\r\n ", "").contains(&format!("SUMMARY:{title}")));
    }

    #[test]
    fn no_injection() {
        let s = ics(
            json!({ "id": "1\r\nX:1", "start": "2026-12-02T14:00:00", "end": "2026-12-02T17:00:00",
                "description": "Sém\u{7}\r\n\r\n<br />\r\n\r\n49\r\n\r\n<br />\r\n\r\nremarque\u{0}\u{1b}\nEND:VEVENT",
                "eventCategory": "TP\nBEGIN:VALARM" }),
            &[("TP\nBEGIN:VALARM", "red\r\nX-EVIL:1")],
        );
        assert!(!s.contains(['\u{7}', '\u{0}', '\u{1b}']));
        assert!(!s.contains("EVIL") && !s.contains("\r\nX:1") && !s.contains("\nBEGIN:VALARM"));
        assert_eq!(s.matches("\nEND:VEVENT").count(), 1);
    }

    #[test]
    fn names_and_colors() {
        assert_eq!(
            sanitize_calendar_name("Mon\r\nBEGIN:VEVENT\tx"),
            "Mon BEGIN:VEVENT x"
        );
        assert_eq!(sanitize_calendar_name("  \r\n "), "");
        assert_eq!(
            sanitize_calendar_name(&"é".repeat(300)).chars().count(),
            100
        );
        for ok in ["#fff", "#A1b2C3", "red", "FFAA00", "#12345678"] {
            assert!(is_valid_color(ok), "{ok}");
        }
        for bad in [
            "",
            "#",
            "#12",
            "#123456789",
            "#ggg",
            "red;X",
            "a\r\nb",
            "rgb(1,2,3)",
        ] {
            assert!(!is_valid_color(bad), "{bad}");
        }
        assert!(parse_colors("[1]").is_err());
        assert!(parse_colors(r#"{"TP":"x\nEVIL"}"#).is_err());
        let many: HashMap<String, String> =
            (0..80).map(|i| (format!("c{i}"), "#fff".into())).collect();
        assert_eq!(
            parse_colors(&serde_json::to_string(&many).unwrap())
                .unwrap()
                .len(),
            MAX_COLORS
        );
    }
}
