//! Événements Celcat : lecture tolérante du JSON, puis découpage de la description.
//!
//! Seuls les champs utiles sont gardés. La réponse vient d'une instance choisie par l'appelant :
//! le nombre d'éléments est borné pour qu'un JSON piégé ne puisse pas saturer la mémoire.

use crate::time::{hex, parse_local};
use jiff::civil::Date;
use serde::de::{Deserializer, Error, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fmt;

/// Au-delà, la réponse n'est pas l'emploi du temps d'une ressource sur quatre semaines.
const MAX_EVENTS: usize = 5_000;
const MAX_LIST: usize = 200;

/// Mêmes noms de champs que Celcat : les blocs déjà sur disque restent lisibles.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Event {
    #[serde(deserialize_with = "text", skip_serializing_if = "String::is_empty")]
    pub id: String,
    #[serde(deserialize_with = "text")]
    pub start: String,
    #[serde(deserialize_with = "text", skip_serializing_if = "String::is_empty")]
    pub end: String,
    #[serde(rename = "allDay", deserialize_with = "flag")]
    pub all_day: bool,
    #[serde(deserialize_with = "text")]
    pub description: String,
    #[serde(deserialize_with = "text", skip_serializing_if = "String::is_empty")]
    pub notes: String,
    #[serde(
        rename = "eventCategory",
        deserialize_with = "text",
        skip_serializing_if = "String::is_empty"
    )]
    pub category: String,
    #[serde(deserialize_with = "list", skip_serializing_if = "Vec::is_empty")]
    pub modules: Vec<String>,
    #[serde(deserialize_with = "list", skip_serializing_if = "Vec::is_empty")]
    pub sites: Vec<String>,
    #[serde(deserialize_with = "list", skip_serializing_if = "Vec::is_empty")]
    pub department: Vec<String>,
}

/// Valeur JSON dont le type varie d'une instance à l'autre (texte, nombre, liste, `null`…).
enum Loose {
    Nothing,
    Flag(bool),
    Text(String),
    List(Vec<String>),
}

impl<'de> Deserialize<'de> for Loose {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Loose;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("une valeur JSON")
            }
            fn visit_unit<E>(self) -> Result<Loose, E> {
                Ok(Loose::Nothing)
            }
            fn visit_bool<E>(self, v: bool) -> Result<Loose, E> {
                Ok(Loose::Flag(v))
            }
            fn visit_i64<E>(self, v: i64) -> Result<Loose, E> {
                Ok(Loose::Text(v.to_string()))
            }
            fn visit_u64<E>(self, v: u64) -> Result<Loose, E> {
                Ok(Loose::Text(v.to_string()))
            }
            fn visit_f64<E>(self, v: f64) -> Result<Loose, E> {
                Ok(Loose::Text(v.to_string()))
            }
            fn visit_str<E>(self, v: &str) -> Result<Loose, E> {
                Ok(Loose::Text(v.to_string()))
            }
            fn visit_string<E>(self, v: String) -> Result<Loose, E> {
                Ok(Loose::Text(v))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Loose, A::Error> {
                let mut out = Vec::new();
                while let Some(item) = seq.next_element::<Loose>()? {
                    if let Loose::Text(s) = item
                        && !s.trim().is_empty()
                        && out.len() < MAX_LIST
                    {
                        out.push(s.trim().to_string());
                    }
                }
                Ok(Loose::List(out))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Loose, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(Loose::Nothing)
            }
        }
        d.deserialize_any(V)
    }
}

pub fn text<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(match Loose::deserialize(d)? {
        Loose::Text(s) => s,
        _ => String::new(),
    })
}

fn flag<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    Ok(matches!(Loose::deserialize(d)?, Loose::Flag(true)))
}

fn list<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    Ok(match Loose::deserialize(d)? {
        Loose::List(l) => l,
        Loose::Text(s) if !s.trim().is_empty() => vec![s.trim().to_string()],
        _ => Vec::new(),
    })
}

/// Liste d'événements bornée.
pub struct Events(pub Vec<Event>);

impl<'de> Deserialize<'de> for Events {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Events;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("une liste d'événements")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Events, A::Error> {
                let mut out: Vec<Event> = Vec::new();
                while let Some(ev) = seq.next_element()? {
                    if out.len() >= MAX_EVENTS {
                        return Err(A::Error::custom("trop d'événements"));
                    }
                    out.push(ev);
                }
                Ok(Events(out))
            }
            // Certaines versions de Celcat enveloppent la liste : `{"events": [...]}`.
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Events, A::Error> {
                let mut found = None;
                while let Some(key) = map.next_key::<String>()? {
                    if key == "events" {
                        found = Some(map.next_value::<Events>()?);
                    } else {
                        map.next_value::<IgnoredAny>()?;
                    }
                }
                found.ok_or_else(|| A::Error::custom("pas d'événements"))
            }
        }
        d.deserialize_any(V)
    }
}

/// Lit une réponse Celcat. Refuse ce qui n'y ressemble pas (rien ne doit alors aller en cache).
pub fn parse_events(body: &[u8]) -> Option<Vec<Event>> {
    let Events(mut events) = serde_json::from_slice(body).ok()?;
    let received = events.len();
    events.retain(|e| parse_local(&e.start).is_some());
    (received == 0 || !events.is_empty()).then_some(events)
}

impl Event {
    /// Clé stable (sert aussi d'UID). Sans identifiant exploitable, on la dérive du contenu pour
    /// que des événements différents ne soient pas fusionnés.
    pub fn key(&self) -> String {
        let id = self.id.trim();
        let usable = !id.is_empty()
            && id.len() <= 100
            && id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_.:".contains(c));
        if usable {
            return id.to_string();
        }
        let raw = format!("{id}|{}|{}|{}", self.start, self.end, self.description);
        format!("h{}", &hex(&Sha256::digest(raw.as_bytes()))[..24])
    }
}

/// Nombre de vrais cours (hors événements « journée » type vacances, renvoyés pour toute ressource).
pub fn course_count(events: &[Event]) -> usize {
    events.iter().filter(|e| !e.all_day).count()
}

/// Fusionne les blocs (qui débordent de la période demandée) : dédoublonne par clé, filtre sur la
/// date locale de début, et trie de façon déterministe.
pub fn merge<'a>(
    blocks: impl IntoIterator<Item = &'a [Event]>,
    start: Date,
    end: Date,
) -> Vec<(String, &'a Event)> {
    let mut all: HashMap<String, &'a Event> = HashMap::new();
    for ev in blocks.into_iter().flatten() {
        if parse_local(&ev.start).is_some_and(|dt| dt.date() >= start && dt.date() <= end) {
            all.insert(ev.key(), ev);
        }
    }
    let mut events: Vec<_> = all.into_iter().collect();
    events.sort_by(|a, b| (&a.1.start, &a.0).cmp(&(&b.1.start, &b.0)));
    events
}

#[derive(Debug, Default, PartialEq)]
pub struct Details {
    pub category: Option<String>,
    pub title: Option<String>,
    pub groups: Option<String>,
    pub teachers: Option<String>,
    pub room: Option<String>,
    pub weeks: Option<String>,
    pub notes: Option<String>,
}

/// Balise `<br>` (toutes variantes) au début de `s` : sa longueur.
fn br_len(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    if b.len() < 4 || !b[..3].eq_ignore_ascii_case(b"<br") {
        return None;
    }
    let mut i = 3;
    while b.get(i).is_some_and(u8::is_ascii_whitespace) {
        i += 1;
    }
    if b.get(i) == Some(&b'/') {
        i += 1;
    }
    (b.get(i) == Some(&b'>')).then_some(i + 1)
}

/// Découpe la description en blocs, eux-mêmes découpés en éléments. Un `<br>` seul sur sa ligne
/// sépare deux blocs ; un `<br>` dans une ligne sépare deux éléments d'un même bloc.
fn split_blocks(text: &str) -> Vec<Vec<&str>> {
    fn push<'a>(blocks: &mut Vec<Vec<&'a str>>, piece: &'a str, ends_block: bool) {
        let mut current = blocks.pop().unwrap_or_default();
        if !piece.trim().is_empty() {
            current.push(piece.trim());
        }
        blocks.push(current);
        if ends_block {
            blocks.push(vec![]);
        }
    }
    let mut blocks: Vec<Vec<&str>> = vec![];
    let (mut from, mut i) = (0, 0);
    while let Some(p) = text[i..].find('<') {
        let at = i + p;
        let Some(len) = br_len(&text[at..]) else {
            i = at + 1;
            continue;
        };
        let before = &text[from..at];
        let after = &text[at + len..];
        let own_line = before[before.trim_end().len()..].contains('\n')
            && after[..after.len() - after.trim_start().len()].contains('\n');
        push(&mut blocks, before, own_line);
        from = at + len;
        i = from;
    }
    push(&mut blocks, &text[from..], false);
    blocks.retain(|b| !b.is_empty());
    blocks
}

/// Bloc « semaines », ex. « 38-43,47-48 ».
fn is_weeks(s: &str) -> bool {
    s.split(['-', ',']).all(|p| {
        let p = p.trim();
        !p.is_empty() && p.bytes().all(|c| c.is_ascii_digit())
    })
}

/// Lit la description Celcat (`Type <br/> Matière <br/> Groupes <br/> Enseignants <br/> Salles <br/>
/// Semaines <br/> Remarques`). Celcat omet les blocs vides, donc on ne peut pas se fier aux
/// positions : on s'appuie sur les champs structurés (catégorie, matières, sites) et sur le bloc
/// « semaines ».
pub fn details(ev: &Event) -> Details {
    let raw = if ev.description.trim().is_empty() {
        &ev.notes
    } else {
        &ev.description
    };
    let text = html_escape::decode_html_entities(raw).replace('\r', "");
    let mut blocks = split_blocks(&text);
    let join = |b: &[&str]| b.join(", ");
    let mut out = Details::default();

    let category = ev.category.trim();
    if !category.is_empty() {
        out.category = Some(category.to_string());
        if blocks.first().is_some_and(|b| b == &[category]) {
            blocks.remove(0);
        }
    }

    // La matière : le premier bloc commence par le code de la première matière (ex. « 4TMS710U »).
    if let (Some(module), Some(first)) = (ev.modules.first(), blocks.first()) {
        let code = module.split_whitespace().next().unwrap_or(module);
        if first[0].starts_with(code) {
            out.title = Some(join(&blocks.remove(0)));
        }
    }

    // Tout ce qui suit le bloc « semaines » est une remarque.
    if let Some(i) = blocks.iter().position(|b| b.len() == 1 && is_weeks(b[0])) {
        let notes: Vec<&str> = blocks[i + 1..]
            .iter()
            .flatten()
            .flat_map(|b| b.lines())
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect();
        if !notes.is_empty() {
            out.notes = Some(notes.join(" | "));
        }
        out.weeks = Some(blocks[i][0].to_string());
        blocks.truncate(i);
    }

    // Entre les deux : groupes, puis enseignants, puis salles (présentes ssi `sites`).
    if !ev.sites.is_empty() {
        out.room = blocks.pop().map(|b| join(&b));
    }
    if !blocks.is_empty() {
        out.groups = Some(join(&blocks.remove(0)));
    }
    if !blocks.is_empty() {
        out.teachers = Some(join(&blocks.concat()));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time::parse_date;
    use serde_json::json;

    fn ev(v: serde_json::Value) -> Event {
        serde_json::from_value(v).unwrap()
    }

    fn blob(parts: &[&str]) -> String {
        parts.join("\r\n\r\n<br />\r\n\r\n")
    }

    #[test]
    fn full_event() {
        let p = details(&ev(json!({
            "description": blob(&["TP", "4TMS717U outils informatiques pour le traitement des donn&#233;es ", "4TIO701S M1 IOSD<br />M1 CMI OSIA", "BLASI Philippe", "CREMI - B&#226;t. A28 Salle 008", "38-43,47-48", "groupe 3"]),
            "eventCategory": "TP",
            "modules": ["4TMS717U outils informatiques pour le traitement des données "],
            "sites": ["Bâtiment A28"],
        })));
        assert_eq!(
            p,
            Details {
                category: Some("TP".into()),
                title: Some("4TMS717U outils informatiques pour le traitement des données".into()),
                groups: Some("4TIO701S M1 IOSD, M1 CMI OSIA".into()),
                teachers: Some("BLASI Philippe".into()),
                room: Some("CREMI - Bât. A28 Salle 008".into()),
                weeks: Some("38-43,47-48".into()),
                notes: Some("groupe 3".into()),
            }
        );
    }

    #[test]
    fn no_raw_br_in_any_field() {
        // Plusieurs matières, et une remarque sur plusieurs lignes : `<br>` ne doit jamais rester.
        let p = details(&ev(json!({
            "description": blob(&["Cours", "4TA Algo<br />4TB Graphes", "M1", "DUPONT", "Salle 1<BR>Salle 2", "38", "ligne 1<br/>ligne 2"]),
            "eventCategory": "Cours", "modules": ["4TA Algo", "4TB Graphes"], "sites": ["A"],
        })));
        assert_eq!(p.title.as_deref(), Some("4TA Algo, 4TB Graphes"));
        assert_eq!(p.room.as_deref(), Some("Salle 1, Salle 2"));
        assert_eq!(p.notes.as_deref(), Some("ligne 1 | ligne 2"));
        assert_eq!(split_blocks("a < b <br x> c"), [["a < b <br x> c"]]);
    }

    #[test]
    fn missing_blocks() {
        let p = details(&ev(json!({
            "description": blob(&["TD Machine", "4TTVA35U Méthodes", "CMI OSIA301A<br />IN301A", "CREMI - Bât. A28 Salle 101", "36"]),
            "eventCategory": "TD Machine", "modules": ["4TTVA35U Méthodes"], "sites": ["Bâtiment A28"],
        })));
        assert_eq!(p.teachers, None);
        assert_eq!(p.room.as_deref(), Some("CREMI - Bât. A28 Salle 101"));
        assert_eq!(p.groups.as_deref(), Some("CMI OSIA301A, IN301A"));

        let p = details(&ev(json!({
            "description": blob(&["Visioconférence", "4TTV707U Projet", "M1 CMI OSIA", "K'NEVEZ Sandra", "47", "Alain NGUYEN"]),
            "eventCategory": "Visioconférence", "modules": ["4TTV707U Projet "], "sites": null,
        })));
        assert_eq!(p.room, None);
        assert_eq!(p.teachers.as_deref(), Some("K'NEVEZ Sandra"));
        assert_eq!(p.notes.as_deref(), Some("Alain NGUYEN"));

        let p = details(&ev(json!({
            "description": blob(&["JEMI", "M1 CMI OSIA<br />M2 CMI OSIA", "49", "Salle Badiane"]),
            "eventCategory": null, "modules": ["JEMI"], "sites": null,
        })));
        assert_eq!(p.category, None);
        assert_eq!(p.title.as_deref(), Some("JEMI"));
        assert_eq!(p.groups.as_deref(), Some("M1 CMI OSIA, M2 CMI OSIA"));

        let p = details(&ev(
            json!({ "description": blob(&["Vacances", "44"]), "eventCategory": "Vacances" }),
        ));
        assert_eq!((p.title, p.weeks.as_deref()), (None, Some("44")));
    }

    #[test]
    fn tolerant_types_but_only_celcat_shapes() {
        let e = &parse_events(br#"[{"id":12,"start":"2026-12-02","end":null,"allDay":"x","modules":"Algo","sites":[" ",null,"A"],"x":{"y":[1]}}]"#).unwrap()[0];
        assert_eq!((e.id.as_str(), e.all_day), ("12", false));
        assert_eq!(
            (&e.modules[..], &e.sites[..]),
            (&["Algo".to_string()][..], &["A".to_string()][..])
        );
        assert_eq!(parse_events(br#"{"events":[]}"#), Some(vec![]));
        assert_eq!(parse_events(b"[]"), Some(vec![]));
        for bad in ["{}", "[1,2]", r#"[{"a":1}]"#, r#""x""#, "<html>", "null"] {
            assert!(parse_events(bad.as_bytes()).is_none(), "{bad}");
        }
    }

    #[test]
    fn hostile_json_is_bounded() {
        let many = format!("[{}{{}}]", "{},".repeat(MAX_EVENTS + 5));
        assert!(parse_events(many.as_bytes()).is_none());
        let deep = "[".repeat(200_000);
        assert!(parse_events(deep.as_bytes()).is_none());
        let wide = format!(
            r#"[{{"start":"2026-12-02","modules":[{}"a"]}}]"#,
            "\"a\",".repeat(10_000)
        );
        assert_eq!(
            parse_events(wide.as_bytes()).unwrap()[0].modules.len(),
            MAX_LIST
        );
    }

    #[test]
    fn merge_dedups_filters_and_sorts() {
        let list = [
            ev(json!({ "id": "b", "start": "2026-10-28T08:00:00" })),
            ev(json!({ "id": "a", "start": "2026-10-26T08:00:00" })),
            ev(json!({ "id": "c", "start": "2026-12-26T08:00:00" })),
            ev(json!({ "id": null, "start": "2026-10-29T08:00:00", "description": "A" })),
            ev(json!({ "start": "2026-10-29T08:00:00", "description": "B" })),
        ];
        let d = |s| parse_date(s).unwrap();
        let merged = merge([&list[..], &list[..]], d("2026-10-01"), d("2026-10-31"));
        assert_eq!(merged.len(), 4);
        assert_eq!((merged[0].0.as_str(), merged[1].0.as_str()), ("a", "b"));
    }
}
