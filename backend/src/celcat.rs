use crate::{AppState, CachedBlock};
use anyhow::Result;
use chrono::{DateTime, Duration, NaiveDate, NaiveDateTime, TimeZone, Utc};
use chrono_tz::Europe::Paris;
use icalendar::{Calendar, Component, Event, EventLike};
use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use regex::Regex;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, OnceLock};
use std::time::Instant;
use tokio::sync::Semaphore;
use tracing::{info, warn};

/// Taille (en jours) des blocs récupérés et mis en cache. Des blocs alignés sur un calendrier fixe
/// permettent à des périodes différentes (ou glissantes) de partager les mêmes entrées de cache.
const BLOCK_DAYS: i64 = 28;
const MAX_PARALLEL_FETCHES: usize = 3;

#[derive(Debug)]
pub enum CelcatError {
    /// Celcat refuse l'accès (session expirée, ressource protégée).
    Auth(String),
    /// Celcat est injoignable, lent ou répond n'importe quoi.
    Upstream(String),
}

impl fmt::Display for CelcatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CelcatError::Auth(m) | CelcatError::Upstream(m) => write!(f, "{}", m),
        }
    }
}

impl std::error::Error for CelcatError {}

pub struct CalendarOutput {
    pub ics: Vec<u8>,
    pub logs: Vec<String>,
    /// Au moins un bloc provient du cache périmé parce que Celcat n'a pas répondu.
    pub stale: bool,
    /// Aucun appel à Celcat n'a été nécessaire.
    pub from_cache: bool,
}

fn resource_type_code(res_type: &str) -> &'static str {
    match res_type {
        "group" => "103",
        "room" => "102",
        "module" => "100",
        _ => "103",
    }
}

fn block_start_for(date: NaiveDate) -> NaiveDate {
    let epoch = NaiveDate::from_ymd_opt(1970, 1, 1).unwrap();
    let idx = (date - epoch).num_days().div_euclid(BLOCK_DAYS);
    epoch + Duration::days(idx * BLOCK_DAYS)
}

enum BlockSource {
    Fresh,
    Fetched,
    Stale(String),
}

#[allow(clippy::too_many_arguments)]
pub async fn generate_calendar(
    state: &Arc<AppState>,
    base_url: &str,
    res_type: &str,
    res_id: &str,
    start: NaiveDate,
    end: NaiveDate,
    cookie: &str,
    cal_name: &str,
    custom_colors: Option<HashMap<String, String>>,
    no_cache: bool,
) -> Result<CalendarOutput, CelcatError> {
    let mut block_starts = Vec::new();
    let mut current = block_start_for(start);
    while current <= end {
        block_starts.push(current);
        current += Duration::days(BLOCK_DAYS);
    }

    let cookie_hash = if cookie.is_empty() { String::new() } else { hex::encode(Sha256::digest(cookie.as_bytes()))[..16].to_string() };
    let semaphore = Arc::new(Semaphore::new(MAX_PARALLEL_FETCHES));
    let mut tasks = tokio::task::JoinSet::new();

    for (i, block_start) in block_starts.iter().copied().enumerate() {
        let state = state.clone();
        let semaphore = semaphore.clone();
        let (base_url, res_type, res_id, cookie, cookie_hash) =
            (base_url.to_string(), res_type.to_string(), res_id.to_string(), cookie.to_string(), cookie_hash.clone());
        tasks.spawn(async move {
            let key = format!("{}|{}|{}|{}|{}", base_url, res_type, res_id, block_start, cookie_hash);
            let r = get_block(&state, &semaphore, key, &base_url, &res_type, &res_id, block_start, &cookie, no_cache).await;
            (i, block_start, r)
        });
    }

    let mut results = Vec::new();
    while let Some(joined) = tasks.join_next().await {
        results.push(joined.map_err(|e| CelcatError::Upstream(format!("Tâche interrompue: {}", e)))?);
    }
    results.sort_by_key(|(i, _, _)| *i);

    let mut all_events: HashMap<String, Value> = HashMap::new();
    let mut logs = Vec::new();
    let mut stale = false;
    let mut from_cache = true;

    for (_, block_start, result) in results {
        match result {
            Ok((block, source)) => {
                match source {
                    BlockSource::Fresh => {}
                    BlockSource::Fetched => from_cache = false,
                    BlockSource::Stale(reason) => {
                        stale = true;
                        from_cache = false;
                        let age = block.fetched_at.elapsed().as_secs() / 60;
                        logs.push(format!("Bloc {} servi depuis le cache périmé ({} min): {}", block_start, age, reason));
                    }
                }
                for ev in block.events.iter() {
                    all_events.insert(event_key(ev), ev.clone());
                }
            }
            // Pas de donnée du tout pour ce bloc : mieux vaut une erreur qu'un calendrier amputé,
            // qui ferait disparaître des cours chez les clients qui s'abonnent au lien.
            Err(e) => return Err(e),
        }
    }

    // Les blocs débordent de la période demandée : on refiltre sur la date locale de début.
    let mut events: Vec<&Value> = all_events
        .values()
        .filter(|ev| {
            ev.get("start")
                .and_then(|v| v.as_str())
                .and_then(parse_local)
                .map(|dt| dt.date() >= start && dt.date() <= end)
                .unwrap_or(true)
        })
        .collect();
    events.sort_by_key(|ev| (ev.get("start").and_then(|v| v.as_str()).unwrap_or("").to_string(), event_key(ev)));

    info!("{} événement(s) pour {} {} ({} -> {})", events.len(), res_type, res_id, start, end);

    let (cal, build_logs) = build_ics(events, cal_name, custom_colors);
    logs.extend(build_logs);

    Ok(CalendarOutput { ics: cal.to_string().into_bytes(), logs, stale, from_cache })
}

/// Renvoie un bloc frais si possible, sinon le récupère chez Celcat, sinon retombe sur le cache périmé.
#[allow(clippy::too_many_arguments)]
async fn get_block(
    state: &Arc<AppState>,
    semaphore: &Semaphore,
    key: String,
    base_url: &str,
    res_type: &str,
    res_id: &str,
    block_start: NaiveDate,
    cookie: &str,
    no_cache: bool,
) -> Result<(CachedBlock, BlockSource), CelcatError> {
    let ttl = std::time::Duration::from_secs(state.config.cache_ttl_seconds);
    let is_fresh = |b: &CachedBlock| b.fetched_at.elapsed() < ttl;

    if !no_cache {
        if let Some(b) = state.blocks.get(&key).await {
            if is_fresh(&b) {
                return Ok((b, BlockSource::Fresh));
            }
        }
    }

    // Une seule requête vers Celcat par bloc, les autres attendent son résultat.
    let lock = state.locks.get_with(key.clone(), async { Arc::new(tokio::sync::Mutex::new(())) }).await;
    let waited_since = Instant::now();
    let _guard = lock.lock().await;

    let cached = state.blocks.get(&key).await;
    if let Some(b) = &cached {
        if b.fetched_at >= waited_since || (!no_cache && is_fresh(b)) {
            return Ok((b.clone(), BlockSource::Fresh));
        }
    }

    let _permit = semaphore.acquire().await.map_err(|e| CelcatError::Upstream(e.to_string()))?;
    let block_end = block_start + Duration::days(BLOCK_DAYS - 1);
    let mut outcome = fetch_range(state, base_url, res_type, res_id, block_start, block_end, cookie).await;
    if matches!(outcome, Err(CelcatError::Upstream(_))) {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        outcome = fetch_range(state, base_url, res_type, res_id, block_start, block_end, cookie).await;
    }
    if state.config.request_sleep_seconds > 0.0 {
        tokio::time::sleep(std::time::Duration::from_secs_f32(state.config.request_sleep_seconds)).await;
    }

    match outcome {
        Ok(events) => {
            let block = CachedBlock { events: Arc::new(events), fetched_at: Instant::now() };
            state.blocks.insert(key, block.clone()).await;
            Ok((block, BlockSource::Fetched))
        }
        Err(e) => match cached {
            Some(old) => {
                warn!("Celcat indisponible ({}), utilisation du cache périmé", e);
                Ok((old, BlockSource::Stale(e.to_string())))
            }
            None => Err(e),
        },
    }
}

async fn fetch_range(
    state: &AppState,
    base_url: &str,
    res_type: &str,
    res_id: &str,
    start: NaiveDate,
    end: NaiveDate,
    cookie: &str,
) -> Result<Vec<Value>, CelcatError> {
    let url = format!("{}/Home/GetCalendarData", base_url);
    let end_exclusive = end + Duration::days(1);

    let form_data = [
        ("start", start.format("%Y-%m-%d").to_string()),
        ("end", end_exclusive.format("%Y-%m-%d").to_string()),
        ("resType", resource_type_code(res_type).to_string()),
        ("calView", "agendaWeek".to_string()),
        ("federationIds[]", res_id.to_string()),
        ("colourScheme", "3".to_string()),
    ];

    let origin = base_url.split("/calendar").next().unwrap_or(base_url);
    let encoded_id = utf8_percent_encode(res_id, NON_ALPHANUMERIC).to_string();
    let referer = format!("{}/cal?vt=agendaWeek&et={}&fid0={}", base_url, res_type, encoded_id);

    let mut req = state.http_client.post(&url)
        .header("User-Agent", "Mozilla/5.0 (compatible; celcat-to-ics/1.1)")
        .header("Accept", "application/json, text/javascript, */*; q=0.01")
        .header("X-Requested-With", "XMLHttpRequest")
        .header("Origin", origin)
        .header("Referer", referer)
        .form(&form_data);
    if !cookie.is_empty() {
        req = req.header("Cookie", cookie);
    }

    let resp = req.send().await.map_err(|e| {
        if e.is_timeout() { CelcatError::Upstream("Celcat n'a pas répondu à temps".into()) }
        else { CelcatError::Upstream(format!("Celcat injoignable: {}", e)) }
    })?;

    let status = resp.status();
    if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN || status.is_redirection() {
        return Err(CelcatError::Auth(format!("Accès refusé par Celcat (statut {}). Cookie expiré ou ressource protégée ?", status)));
    }
    if !status.is_success() {
        return Err(CelcatError::Upstream(format!("Erreur Celcat (statut {})", status)));
    }

    let text = resp.text().await.map_err(|e| CelcatError::Upstream(format!("Lecture de la réponse impossible: {}", e)))?;
    if text.trim().is_empty() {
        // Une réponse vide ne signifie pas toujours « aucun cours » : Celcat renvoie `[]` dans ce cas.
        return Err(if cookie.is_empty() {
            CelcatError::Upstream("Réponse vide de Celcat (identifiant inconnu ?)".into())
        } else {
            CelcatError::Auth("Réponse vide de Celcat (cookie expiré ?)".into())
        });
    }

    let json: Value = serde_json::from_str(&text).map_err(|_| CelcatError::Upstream("Réponse Celcat illisible (ce n'est pas du JSON)".into()))?;
    let events = json.get("events").cloned().unwrap_or(json);
    match events {
        Value::Array(arr) => Ok(arr),
        _ => Err(CelcatError::Upstream("Format de réponse Celcat inattendu".into())),
    }
}

// --- ICS & Parsing ---

static BLOCK_SEP_RE: OnceLock<Regex> = OnceLock::new();
static ITEM_SEP_RE: OnceLock<Regex> = OnceLock::new();

fn parse_celcat_blob(raw: &str) -> HashMap<&'static str, String> {
    let text = html_escape::decode_html_entities(raw).to_string();

    let block_re = BLOCK_SEP_RE.get_or_init(|| Regex::new(r"(?i)\n+\s*<br\s*/?>\s*\n+").unwrap());
    let item_re = ITEM_SEP_RE.get_or_init(|| Regex::new(r"(?i)\s*<br\s*/?>\s*").unwrap());

    let blocks: Vec<&str> = block_re.split(text.trim()).map(|s| s.trim()).collect();
    let mut result = HashMap::new();

    let split_items = |b: &str| -> String {
        item_re.split(b).map(|s| s.trim()).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ")
    };

    if !blocks.is_empty() { result.insert("category", blocks[0].to_string()); }
    if blocks.len() > 1 { result.insert("title", blocks[1].to_string()); }
    if blocks.len() > 2 { result.insert("groups", split_items(blocks[2])); }
    if blocks.len() > 3 { result.insert("teachers", split_items(blocks[3])); }
    if blocks.len() > 4 { result.insert("room", blocks[4].to_string()); }
    if blocks.len() > 5 { result.insert("weeks", blocks[5].to_string()); }

    if blocks.len() > 6 {
        let notes = blocks[6..].join("\n");
        let clean_notes = notes.lines().map(|s| s.trim()).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" | ");
        result.insert("notes", clean_notes);
    }

    result
}

fn event_key(ev: &Value) -> String {
    if let Some(id) = ev.get("id") {
        if let Some(s) = id.as_str() { return s.to_string(); }
        return id.to_string();
    }
    use sha2::{Digest, Sha256};
    let raw = format!("{:?}|{:?}|{:?}", ev.get("start"), ev.get("end"), ev.get("description"));
    let mut hasher = Sha256::new();
    hasher.update(raw.as_bytes());
    hex::encode(hasher.finalize())[..16].to_string()
}

fn parse_local(dt_str: &str) -> Option<NaiveDateTime> {
    let clean = dt_str.trim().trim_end_matches('Z');
    if let Ok(dt) = NaiveDateTime::parse_from_str(clean, "%Y-%m-%dT%H:%M:%S") {
        return Some(dt);
    }
    NaiveDate::parse_from_str(clean, "%Y-%m-%d").ok().and_then(|d| d.and_hms_opt(0, 0, 0))
}

/// Celcat renvoie des heures locales (Europe/Paris) sans fuseau. `None` si l'heure n'existe pas (passage à l'heure d'été).
fn local_to_utc(dt: NaiveDateTime) -> Option<DateTime<Utc>> {
    Paris.from_local_datetime(&dt).earliest().map(|d| d.with_timezone(&Utc))
}

fn first_present<'a>(ev: &'a Value, keys: &[&str]) -> Option<&'a str> {
    for k in keys {
        if let Some(val) = ev.get(k).and_then(|v| v.as_str()) {
            if !val.is_empty() { return Some(val); }
        }
    }
    None
}

fn build_ics(events: Vec<&Value>, cal_name: &str, custom_colors: Option<HashMap<String, String>>) -> (Calendar, Vec<String>) {
    let mut cal = Calendar::new();
    cal.name(cal_name);
    cal.append_property(icalendar::Property::new("X-WR-TIMEZONE", "Europe/Paris"));
    // Suggère aux clients de rafraîchir le calendrier toutes les heures.
    cal.append_property(icalendar::Property::new("REFRESH-INTERVAL;VALUE=DURATION", "PT1H"));
    cal.append_property(icalendar::Property::new("X-PUBLISHED-TTL", "PT1H"));

    let mut logs = Vec::new();
    let mut skipped = 0;

    for ev in events {
        let start_raw = ev.get("start").and_then(|v| v.as_str()).unwrap_or("");
        let end_raw = ev.get("end").and_then(|v| v.as_str());

        let start_local = match parse_local(start_raw) {
            Some(dt) => dt,
            None => {
                logs.push(format!("IGNORÉ start invalide: {}", start_raw));
                skipped += 1;
                continue;
            }
        };

        let raw_blob = first_present(ev, &["description", "notes", "modules"]).unwrap_or("");
        let parsed = parse_celcat_blob(raw_blob);

        let category = parsed.get("category").cloned().or_else(|| first_present(ev, &["eventCategory"]).map(|s| s.to_string())).unwrap_or_default();
        let mut title = parsed.get("title").cloned().unwrap_or_default();
        if title.is_empty() || title.chars().all(|c| c.is_ascii_digit()) { title = if category.is_empty() { "Cours".into() } else { category.clone() }; }

        let location = first_present(ev, &["sites", "rooms", "room"]).map(|s| s.to_string()).or_else(|| parsed.get("room").cloned()).unwrap_or_default();

        let mut desc_lines = Vec::new();
        if category != title && !category.is_empty() { desc_lines.push(format!("Type: {}", category)); }
        if let Some(t) = parsed.get("teachers") { if !t.is_empty() { desc_lines.push(format!("Enseignant(s): {}", t)); } }
        if let Some(g) = parsed.get("groups") { if !g.is_empty() { desc_lines.push(format!("Groupe(s): {}", g)); } }
        if let Some(r) = parsed.get("room") { if r != &location && !r.is_empty() { desc_lines.push(format!("Salle: {}", r)); } }
        if let Some(w) = parsed.get("weeks") { if !w.is_empty() { desc_lines.push(format!("Semaines: {}", w)); } }
        if let Some(n) = parsed.get("notes") { if !n.is_empty() { desc_lines.push(format!("Remarques: {}", n)); } }
        if let Some(d) = ev.get("department") {
            let dept = d.as_array().map(|arr| arr.iter().filter_map(|v| v.as_str()).collect::<Vec<_>>().join(", ")).unwrap_or_else(|| d.as_str().unwrap_or("").to_string());
            if !dept.is_empty() { desc_lines.push(format!("Département: {}", dept)); }
        }

        let mut cal_ev = Event::new();
        cal_ev.summary(&title)
              .uid(&format!("{}@celcat-to-ics", event_key(ev)))
              .timestamp(Utc::now());

        let timed = end_raw.and_then(parse_local).and_then(|e| Some((local_to_utc(start_local)?, local_to_utc(e)?)));
        match timed {
            Some((s, e)) if e > s => { cal_ev.starts(s).ends(e); }
            _ => {
                // Événement sur la journée (vacances, jour férié...) : date locale, pas UTC.
                let day = start_local.date();
                cal_ev.starts(day).ends(day + Duration::days(1));
            }
        }

        if !location.is_empty() { cal_ev.location(&location); }
        if !desc_lines.is_empty() { cal_ev.description(&desc_lines.join("\n")); }

        if let Some(colors) = &custom_colors {
            if let Some(color) = colors.get(&category) {
                cal_ev.append_property(icalendar::Property::new("COLOR", color));
                cal_ev.append_property(icalendar::Property::new("X-APPLE-CALENDAR-COLOR", color));
            }
        }

        cal.push(cal_ev);
    }

    if skipped > 0 {
        tracing::warn!("{} événement(s) ignoré(s) lors de la génération de l'ICS.", skipped);
    }

    (cal, logs)
}
