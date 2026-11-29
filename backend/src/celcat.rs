use crate::store::{now_ms, CachedBlock};
use crate::AppState;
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
use tokio::sync::Semaphore;
use tracing::{info, warn};

/// Taille (en jours) des blocs récupérés et mis en cache. Des blocs alignés sur un calendrier fixe
/// permettent à des périodes différentes (ou glissantes) de partager les mêmes entrées de cache.
const BLOCK_DAYS: i64 = 28;
const MAX_PARALLEL_FETCHES: usize = 3;
/// Quand une copie de secours existe, on n'attend pas Celcat plus longtemps que ça.
const FETCH_TIMEOUT_WITH_FALLBACK: std::time::Duration = std::time::Duration::from_secs(8);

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
    /// Au moins un bloc provient du cache de secours parce que Celcat n'a pas répondu correctement.
    pub stale: bool,
    /// Aucun appel à Celcat n'a été nécessaire.
    pub from_cache: bool,
    /// Âge (ms) de la donnée la plus ancienne utilisée.
    pub oldest_ms: u64,
}

pub fn resource_type_code(res_type: &str) -> &'static str {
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

pub struct CalendarRequest<'a> {
    pub base_url: &'a str,
    pub res_type: &'a str,
    pub res_id: &'a str,
    pub start: NaiveDate,
    pub end: NaiveDate,
    pub cookie: &'a str,
    pub cal_name: &'a str,
    pub custom_colors: Option<HashMap<String, String>>,
    pub no_cache: bool,
}

pub async fn generate_calendar(state: &Arc<AppState>, req: CalendarRequest<'_>) -> Result<CalendarOutput, CelcatError> {
    let mut block_starts = Vec::new();
    let mut current = block_start_for(req.start);
    while current <= req.end {
        block_starts.push(current);
        current += Duration::days(BLOCK_DAYS);
    }

    let cookie_hash = if req.cookie.is_empty() {
        String::new()
    } else {
        hex::encode(Sha256::digest(req.cookie.as_bytes()))[..16].to_string()
    };
    let semaphore = Arc::new(Semaphore::new(MAX_PARALLEL_FETCHES));
    let mut tasks = tokio::task::JoinSet::new();

    for (i, block_start) in block_starts.iter().copied().enumerate() {
        let state = state.clone();
        let semaphore = semaphore.clone();
        let target = BlockTarget {
            base_url: req.base_url.to_string(),
            res_type: req.res_type.to_string(),
            res_id: req.res_id.to_string(),
            cookie: req.cookie.to_string(),
            start: block_start,
            key: format!("{}|{}|{}|{}|{}", req.base_url, req.res_type, req.res_id, block_start, cookie_hash),
        };
        let no_cache = req.no_cache;
        tasks.spawn(async move {
            let r = get_block(&state, &semaphore, &target, no_cache).await;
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
    let mut oldest_fetch = u64::MAX;
    let mut newest_fetch = 0;

    for (_, block_start, result) in results {
        // Pas de donnée du tout pour un bloc : mieux vaut une erreur qu'un calendrier amputé,
        // qui ferait disparaître des cours chez les clients abonnés (ils gardent leur copie sur erreur).
        let (block, source) = result?;
        match source {
            BlockSource::Fresh => {}
            BlockSource::Fetched => from_cache = false,
            BlockSource::Stale(reason) => {
                stale = true;
                from_cache = false;
                logs.push(format!(
                    "Bloc {} servi depuis le cache de secours ({} min): {}",
                    block_start,
                    block.age_ms() / 60_000,
                    reason
                ));
            }
        }
        oldest_fetch = oldest_fetch.min(block.fetched_at);
        newest_fetch = newest_fetch.max(block.fetched_at);
        for ev in block.events.iter() {
            all_events.insert(event_key(ev), ev.clone());
        }
    }

    // Les blocs débordent de la période demandée : on refiltre sur la date locale de début.
    let mut events: Vec<&Value> = all_events
        .values()
        .filter(|ev| {
            ev.get("start")
                .and_then(|v| v.as_str())
                .and_then(parse_local)
                .map(|dt| dt.date() >= req.start && dt.date() <= req.end)
                .unwrap_or(true)
        })
        .collect();
    events.sort_by_key(|ev| (ev.get("start").and_then(|v| v.as_str()).unwrap_or("").to_string(), event_key(ev)));

    info!("{} événement(s) pour {} {:?} ({} -> {})", events.len(), req.res_type, req.res_id, req.start, req.end);

    let fetched_at = DateTime::<Utc>::from_timestamp_millis(newest_fetch as i64).unwrap_or_else(Utc::now);
    let note = stale.then(|| {
        let at = DateTime::<Utc>::from_timestamp_millis(oldest_fetch as i64).unwrap_or_else(Utc::now);
        format!("Celcat injoignable : données du {}", at.with_timezone(&Paris).format("%d/%m/%Y à %H:%M"))
    });
    let (cal, build_logs) = build_ics(events, req.cal_name, req.custom_colors.as_ref(), fetched_at, note.as_deref());
    logs.extend(build_logs);

    Ok(CalendarOutput {
        ics: cal.to_string().into_bytes(),
        logs,
        stale,
        from_cache,
        oldest_ms: now_ms().saturating_sub(oldest_fetch.min(now_ms())),
    })
}

struct BlockTarget {
    base_url: String,
    res_type: String,
    res_id: String,
    cookie: String,
    start: NaiveDate,
    key: String,
}

/// Nombre de vrais cours (hors événements « journée » type vacances, renvoyés pour toute ressource).
fn course_count(events: &[Value]) -> usize {
    events.iter().filter(|e| !e.get("allDay").and_then(|v| v.as_bool()).unwrap_or(false)).count()
}

/// Renvoie un bloc frais si possible, sinon le récupère chez Celcat, sinon retombe sur le cache de secours.
async fn get_block(
    state: &Arc<AppState>,
    semaphore: &Semaphore,
    t: &BlockTarget,
    no_cache: bool,
) -> Result<(CachedBlock, BlockSource), CelcatError> {
    let ttl_ms = state.config.cache_ttl_seconds * 1000;
    let is_fresh = |b: &CachedBlock| b.age_ms() < ttl_ms;

    if !no_cache {
        if let Some(b) = state.blocks.get(&t.key).await {
            if is_fresh(&b) {
                return Ok((b, BlockSource::Fresh));
            }
        }
    }

    // Une seule requête vers Celcat par bloc, les requêtes simultanées attendent son résultat.
    let lock = state.locks.get_with(t.key.clone(), async { Arc::new(tokio::sync::Mutex::new(())) }).await;
    let waited_since = now_ms();
    let _guard = lock.lock().await;

    let cached = state.blocks.get(&t.key).await;
    if let Some(b) = &cached {
        if b.fetched_at >= waited_since || (!no_cache && is_fresh(b)) {
            return Ok((b.clone(), BlockSource::Fresh));
        }
    }

    // Disjoncteur : Celcat vient d'échouer, inutile de faire attendre le client si on a une copie.
    if let Some(old) = &cached {
        if state.celcat_down.get(&t.base_url).await.is_some() {
            return Ok((old.clone(), BlockSource::Stale("Celcat en panne (échec récent)".into())));
        }
    }

    let outcome = {
        let _permit = semaphore.acquire().await.map_err(|e| CelcatError::Upstream(e.to_string()))?;
        let block_end = t.start + Duration::days(BLOCK_DAYS - 1);
        let fetch = || fetch_range(state, &t.base_url, &t.res_type, &t.res_id, t.start, block_end, &t.cookie);
        let outcome = if cached.is_some() {
            match tokio::time::timeout(FETCH_TIMEOUT_WITH_FALLBACK, fetch()).await {
                Ok(r) => r,
                Err(_) => Err(CelcatError::Upstream("Celcat n'a pas répondu à temps".into())),
            }
        } else {
            match fetch().await {
                Err(CelcatError::Upstream(_)) => {
                    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                    fetch().await
                }
                r => r,
            }
        };
        if state.config.request_sleep_seconds > 0.0 {
            tokio::time::sleep(std::time::Duration::from_secs_f32(state.config.request_sleep_seconds)).await;
        }
        outcome
    };

    match outcome {
        Ok(events) => {
            // Garde-fou : un bloc qui passe soudainement de N cours à zéro ressemble plus à une panne
            // côté Celcat qu'à une vraie annulation. On garde l'ancienne version tant que ça n'a pas
            // été confirmé pendant `empty_confirm_seconds`.
            if let Some(old) = &cached {
                if course_count(&events) == 0 && course_count(&old.events) > 0 {
                    let since = state.empty_since.get_with(t.key.clone(), async { now_ms() }).await;
                    if now_ms().saturating_sub(since) < state.config.empty_confirm_seconds * 1000 {
                        warn!("Bloc {} de {:?} soudainement vide, ancienne version conservée", t.start, t.res_id);
                        return Ok((old.clone(), BlockSource::Stale("réponse vide suspecte".into())));
                    }
                }
            }
            state.empty_since.invalidate(&t.key).await;
            state.celcat_down.invalidate(&t.base_url).await;
            let block = CachedBlock { events: Arc::new(events), fetched_at: now_ms() };
            state.blocks.put(&t.key, block.clone()).await;
            Ok((block, BlockSource::Fetched))
        }
        Err(e) => {
            if matches!(e, CelcatError::Upstream(_)) {
                state.celcat_down.insert(t.base_url.clone(), ()).await;
            }
            match cached {
                Some(old) => {
                    warn!("Celcat indisponible ({}), utilisation du cache de secours", e);
                    Ok((old, BlockSource::Stale(e.to_string())))
                }
                None => Err(e),
            }
        }
    }
}

fn celcat_request(state: &AppState, url: &str, base_url: &str, res_type: &str, res_id: &str, cookie: &str) -> reqwest::RequestBuilder {
    let origin = base_url.split("/calendar").next().unwrap_or(base_url);
    let encoded_id = utf8_percent_encode(res_id, NON_ALPHANUMERIC).to_string();
    let referer = format!("{}/cal?vt=agendaWeek&et={}&fid0={}", base_url, res_type, encoded_id);
    let mut req = state
        .http_client
        .post(url)
        .header("User-Agent", "Mozilla/5.0 (compatible; celcat-to-ics/1.1)")
        .header("Accept", "application/json, text/javascript, */*; q=0.01")
        .header("X-Requested-With", "XMLHttpRequest")
        .header("Origin", origin)
        .header("Referer", referer);
    if !cookie.is_empty() {
        req = req.header("Cookie", cookie);
    }
    req
}

async fn read_json(resp: Result<reqwest::Response, reqwest::Error>, cookie: &str) -> Result<Value, CelcatError> {
    let resp = resp.map_err(|e| {
        if e.is_timeout() {
            CelcatError::Upstream("Celcat n'a pas répondu à temps".into())
        } else {
            CelcatError::Upstream(format!("Celcat injoignable: {}", e))
        }
    })?;

    let status = resp.status();
    if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN || status.is_redirection() {
        return Err(CelcatError::Auth(format!(
            "Accès refusé par Celcat (statut {}). Cookie expiré ou ressource protégée ?",
            status
        )));
    }
    if !status.is_success() {
        return Err(CelcatError::Upstream(format!("Erreur Celcat (statut {})", status)));
    }

    let text = resp
        .text()
        .await
        .map_err(|e| CelcatError::Upstream(format!("Lecture de la réponse impossible: {}", e)))?;
    if text.trim().is_empty() {
        // « Aucun cours » se traduit par `[]` : une réponse vraiment vide est anormale.
        return Err(if cookie.is_empty() {
            CelcatError::Upstream("Réponse vide de Celcat".into())
        } else {
            CelcatError::Auth("Réponse vide de Celcat (cookie expiré ?)".into())
        });
    }
    serde_json::from_str(&text).map_err(|_| {
        // Une page HTML (page de connexion SSO) au lieu du JSON signale une session expirée.
        if !cookie.is_empty() && text.trim_start().starts_with('<') {
            CelcatError::Auth("Celcat a renvoyé une page HTML (cookie expiré ?)".into())
        } else {
            CelcatError::Upstream("Réponse Celcat illisible (ce n'est pas du JSON)".into())
        }
    })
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

    let resp = celcat_request(state, &url, base_url, res_type, res_id, cookie).form(&form_data).send().await;
    let json = read_json(resp, cookie).await?;
    match json.get("events").cloned().unwrap_or(json) {
        Value::Array(arr) => Ok(arr),
        _ => Err(CelcatError::Upstream("Format de réponse Celcat inattendu".into())),
    }
}

/// Recherche de ressources (groupes, salles, matières) par nom.
pub async fn search_resources(
    state: &AppState,
    base_url: &str,
    res_type: &str,
    query: &str,
) -> Result<Vec<Value>, CelcatError> {
    let url = format!("{}/Home/ReadResourceListItems", base_url);
    let resp = state
        .http_client
        .get(&url)
        .header("User-Agent", "Mozilla/5.0 (compatible; celcat-to-ics/1.1)")
        .header("Accept", "application/json")
        .query(&[("searchTerm", query), ("pageSize", "30"), ("resType", resource_type_code(res_type))])
        .send()
        .await;
    let json = read_json(resp, "").await?;
    let results = json
        .get("results")
        .and_then(|r| r.as_array())
        .ok_or_else(|| CelcatError::Upstream("Format de réponse Celcat inattendu".into()))?;
    Ok(results
        .iter()
        .filter_map(|r| {
            let id = r.get("id")?.as_str()?;
            Some(serde_json::json!({
                "id": id,
                "label": id.trim(),
                "dept": r.get("dept").and_then(|d| d.as_str()).map(str::trim),
            }))
        })
        .collect())
}

// --- ICS & Parsing ---

static BLOCK_SEP_RE: OnceLock<Regex> = OnceLock::new();
static ITEM_SEP_RE: OnceLock<Regex> = OnceLock::new();
static WEEKS_RE: OnceLock<Regex> = OnceLock::new();

#[derive(Debug, Default, PartialEq)]
struct ParsedBlob {
    category: Option<String>,
    title: Option<String>,
    groups: Option<String>,
    teachers: Option<String>,
    room: Option<String>,
    weeks: Option<String>,
    notes: Option<String>,
}

fn str_list(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::Array(arr)) => arr.iter().filter_map(|x| x.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(),
        Some(Value::String(s)) if !s.trim().is_empty() => vec![s.trim().to_string()],
        _ => vec![],
    }
}

/// Découpe la description Celcat (`Type <br/> Matière <br/> Groupes <br/> Enseignants <br/> Salles <br/> Semaines <br/> Remarques`).
/// Celcat omet les blocs vides, donc on ne peut pas se fier aux positions : on s'appuie sur les
/// champs structurés de l'événement (catégorie, matières, sites) et sur le bloc « semaines ».
fn parse_celcat_blob(ev: &Value) -> ParsedBlob {
    let raw = ["description", "notes"]
        .iter()
        .find_map(|k| ev.get(*k).and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()))
        .unwrap_or("");
    let text = html_escape::decode_html_entities(raw).replace('\r', "");

    let block_re = BLOCK_SEP_RE.get_or_init(|| Regex::new(r"(?i)\n+\s*<br\s*/?>\s*\n+").unwrap());
    let item_re = ITEM_SEP_RE.get_or_init(|| Regex::new(r"(?i)\s*<br\s*/?>\s*").unwrap());
    let weeks_re = WEEKS_RE.get_or_init(|| Regex::new(r"^\d+(\s*[-,]\s*\d+)*$").unwrap());

    let mut blocks: Vec<String> = block_re.split(text.trim()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    let items = |b: &str| -> String { item_re.split(b).map(str::trim).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ") };
    let mut out = ParsedBlob::default();

    let category = ev.get("eventCategory").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty());
    if let Some(cat) = category {
        out.category = Some(cat.to_string());
        if blocks.first().map(|b| b == cat).unwrap_or(false) {
            blocks.remove(0);
        }
    }

    // La matière : le premier bloc commence par le code de la première matière (ex. « 4TMS710U »).
    let modules = str_list(ev.get("modules"));
    if let (Some(first_module), Some(first_block)) = (modules.first(), blocks.first()) {
        let code = first_module.split_whitespace().next().unwrap_or(first_module);
        if first_block.starts_with(code) {
            out.title = Some(blocks.remove(0));
        }
    }

    // Tout ce qui suit le bloc « semaines » (ex. « 38-43,47-48 ») est une remarque.
    let weeks_idx = blocks.iter().position(|b| weeks_re.is_match(b));
    let mut middle: Vec<String> = match weeks_idx {
        Some(i) => {
            out.weeks = Some(blocks[i].clone());
            let notes: Vec<String> = blocks[i + 1..]
                .iter()
                .flat_map(|b| b.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect::<Vec<_>>())
                .collect();
            if !notes.is_empty() {
                out.notes = Some(notes.join(" | "));
            }
            blocks[..i].to_vec()
        }
        None => blocks,
    };

    // Entre la matière et les semaines : groupes, puis enseignants, puis salles (présentes ssi `sites`).
    if !str_list(ev.get("sites")).is_empty() && !middle.is_empty() {
        out.room = middle.pop().map(|r| items(&r));
    }
    if !middle.is_empty() {
        out.groups = Some(items(&middle.remove(0)));
    }
    if !middle.is_empty() {
        out.teachers = Some(middle.iter().map(|b| items(b)).collect::<Vec<_>>().join(", "));
    }

    out
}

fn event_key(ev: &Value) -> String {
    if let Some(id) = ev.get("id") {
        if let Some(s) = id.as_str() {
            return s.to_string();
        }
        return id.to_string();
    }
    let raw = format!("{:?}|{:?}|{:?}", ev.get("start"), ev.get("end"), ev.get("description"));
    hex::encode(Sha256::digest(raw.as_bytes()))[..16].to_string()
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

fn build_ics(
    events: Vec<&Value>,
    cal_name: &str,
    custom_colors: Option<&HashMap<String, String>>,
    fetched_at: DateTime<Utc>,
    note: Option<&str>,
) -> (Calendar, Vec<String>) {
    let mut cal = Calendar::new();
    cal.name(cal_name);
    cal.append_property(icalendar::Property::new("X-WR-TIMEZONE", "Europe/Paris"));
    // Suggère aux clients de rafraîchir le calendrier toutes les heures.
    cal.append_property(icalendar::Property::new("REFRESH-INTERVAL;VALUE=DURATION", "PT1H"));
    cal.append_property(icalendar::Property::new("X-PUBLISHED-TTL", "PT1H"));
    if let Some(n) = note {
        cal.description(n);
    }

    let mut logs = Vec::new();

    for ev in events {
        let start_raw = ev.get("start").and_then(|v| v.as_str()).unwrap_or("");
        let end_raw = ev.get("end").and_then(|v| v.as_str());

        let Some(start_local) = parse_local(start_raw) else {
            logs.push(format!("IGNORÉ start invalide: {}", start_raw));
            continue;
        };

        let parsed = parse_celcat_blob(ev);
        let category = parsed.category.clone().unwrap_or_default();
        // Sans matière (séminaire, réunion...), la remarque est souvent la meilleure description.
        let title = match (&parsed.title, &parsed.notes) {
            (Some(t), _) => t.clone(),
            (None, Some(n)) if !category.is_empty() => format!("{} : {}", category, n),
            (None, Some(n)) => n.clone(),
            (None, None) if !category.is_empty() => category.clone(),
            _ => "Cours".to_string(),
        };
        let location = parsed.room.clone().unwrap_or_default();

        let mut desc_lines = Vec::new();
        if !category.is_empty() {
            desc_lines.push(format!("Type: {}", category));
        }
        if let Some(t) = &parsed.teachers {
            desc_lines.push(format!("Enseignant(s): {}", t));
        }
        if let Some(g) = &parsed.groups {
            desc_lines.push(format!("Groupe(s): {}", g));
        }
        if let Some(w) = &parsed.weeks {
            desc_lines.push(format!("Semaines: {}", w));
        }
        if let (Some(n), Some(_)) = (&parsed.notes, &parsed.title) {
            desc_lines.push(format!("Remarques: {}", n));
        }
        let dept = str_list(ev.get("department")).join(", ");
        if !dept.is_empty() {
            desc_lines.push(format!("Département: {}", dept));
        }

        let mut cal_ev = Event::new();
        // DTSTAMP = date de récupération : le contenu reste identique tant que Celcat ne change pas.
        cal_ev.summary(&title).uid(&format!("{}@celcat-to-ics", event_key(ev))).timestamp(fetched_at);

        let timed = end_raw.and_then(parse_local).and_then(|e| Some((local_to_utc(start_local)?, local_to_utc(e)?)));
        match timed {
            Some((s, e)) if e > s => {
                cal_ev.starts(s).ends(e);
            }
            _ => {
                // Événement sur la journée (vacances, jour férié...) : date locale, pas UTC.
                let day = start_local.date();
                cal_ev.starts(day).ends(day + Duration::days(1));
            }
        }

        if !location.is_empty() {
            cal_ev.location(&location);
        }
        if !desc_lines.is_empty() {
            cal_ev.description(&desc_lines.join("\n"));
        }

        if let Some(color) = custom_colors.and_then(|c| c.get(&category)) {
            cal_ev.append_property(icalendar::Property::new("COLOR", color));
            cal_ev.append_property(icalendar::Property::new("X-APPLE-CALENDAR-COLOR", color));
        }

        cal.push(cal_ev);
    }

    if !logs.is_empty() {
        warn!("{} événement(s) ignoré(s) lors de la génération de l'ICS.", logs.len());
    }

    (cal, logs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn blob(parts: &[&str]) -> String {
        parts.join("\r\n\r\n<br />\r\n\r\n")
    }

    #[test]
    fn full_event() {
        let ev = json!({
            "description": blob(&["TP", "4TMS717U outils informatiques pour le traitement des donn&#233;es ", "4TIO701S M1 IOSD<br />M1 CMI OSIA", "BLASI Philippe", "CREMI - B&#226;t. A28 Salle 008", "38-43,47-48", "groupe 3"]),
            "eventCategory": "TP",
            "modules": ["4TMS717U outils informatiques pour le traitement des données "],
            "sites": ["Bâtiment A28"],
        });
        let p = parse_celcat_blob(&ev);
        assert_eq!(p.category.as_deref(), Some("TP"));
        assert_eq!(p.title.as_deref(), Some("4TMS717U outils informatiques pour le traitement des données"));
        assert_eq!(p.groups.as_deref(), Some("4TIO701S M1 IOSD, M1 CMI OSIA"));
        assert_eq!(p.teachers.as_deref(), Some("BLASI Philippe"));
        assert_eq!(p.room.as_deref(), Some("CREMI - Bât. A28 Salle 008"));
        assert_eq!(p.weeks.as_deref(), Some("38-43,47-48"));
        assert_eq!(p.notes.as_deref(), Some("groupe 3"));
    }

    #[test]
    fn without_teacher() {
        let ev = json!({
            "description": blob(&["TD Machine", "4TTVA35U Méthodes", "CMI OSIA301A<br />IN301A", "CREMI - Bât. A28 Salle 101", "36"]),
            "eventCategory": "TD Machine", "modules": ["4TTVA35U Méthodes"], "sites": ["Bâtiment A28"],
        });
        let p = parse_celcat_blob(&ev);
        assert_eq!(p.teachers, None);
        assert_eq!(p.room.as_deref(), Some("CREMI - Bât. A28 Salle 101"));
        assert_eq!(p.groups.as_deref(), Some("CMI OSIA301A, IN301A"));
    }

    #[test]
    fn without_room() {
        let ev = json!({
            "description": blob(&["Visioconférence", "4TTV707U Projet", "M1 CMI OSIA", "K'NEVEZ Sandra", "47", "Alain NGUYEN"]),
            "eventCategory": "Visioconférence", "modules": ["4TTV707U Projet "], "sites": null,
        });
        let p = parse_celcat_blob(&ev);
        assert_eq!(p.room, None);
        assert_eq!(p.teachers.as_deref(), Some("K'NEVEZ Sandra"));
        assert_eq!(p.weeks.as_deref(), Some("47"));
        assert_eq!(p.notes.as_deref(), Some("Alain NGUYEN"));
    }

    #[test]
    fn without_category_nor_module_code() {
        let ev = json!({
            "description": blob(&["JEMI", "M1 CMI OSIA<br />M2 CMI OSIA", "49", "Salle Badiane"]),
            "eventCategory": null, "modules": ["JEMI"], "sites": null,
        });
        let p = parse_celcat_blob(&ev);
        assert_eq!(p.category, None);
        assert_eq!(p.title.as_deref(), Some("JEMI"));
        assert_eq!(p.groups.as_deref(), Some("M1 CMI OSIA, M2 CMI OSIA"));
        assert_eq!(p.notes.as_deref(), Some("Salle Badiane"));
    }

    #[test]
    fn holiday() {
        let ev = json!({ "description": blob(&["Vacances", "44"]), "eventCategory": "Vacances", "modules": null });
        let p = parse_celcat_blob(&ev);
        assert_eq!(p.title, None);
        assert_eq!(p.weeks.as_deref(), Some("44"));
    }

    #[test]
    fn ics_titles_and_all_day_dates() {
        let seminar = json!({
            "id": "1", "start": "2026-12-02T14:00:00", "end": "2026-12-02T17:00:00", "allDay": false,
            "description": blob(&["Séminaire", "CMI OSIA301A", "49", "Journée emploi Maths"]),
            "eventCategory": "Séminaire", "modules": null, "sites": null,
        });
        let holiday = json!({
            "id": "2", "start": "2026-10-26T00:00:00", "end": null, "allDay": true,
            "description": blob(&["Vacances", "44"]), "eventCategory": "Vacances",
        });
        let (cal, _) = build_ics(vec![&seminar, &holiday], "x", None, Utc::now(), None);
        let s = cal.to_string();
        assert!(s.contains("SUMMARY:Séminaire : Journée emploi Maths"));
        assert!(s.contains("DTSTART:20261202T130000Z"));
        assert!(s.contains("SUMMARY:Vacances"));
        assert!(s.contains("DTSTART;VALUE=DATE:20261026"));
    }

    #[test]
    fn dst_gap_does_not_panic() {
        // 2027-03-28 02:30 n'existe pas à Paris.
        let ev = json!({ "id": "1", "start": "2027-03-28T02:30:00", "end": "2027-03-28T03:30:00", "description": "" });
        let (cal, _) = build_ics(vec![&ev], "x", None, Utc::now(), None);
        assert!(cal.to_string().contains("DTSTART;VALUE=DATE:20270328"));
    }

    #[test]
    fn dst_fold_and_gap_helpers() {
        let d = |s| NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S").unwrap();
        // Repli d'octobre (02:30 existe deux fois) : on prend la première occurrence (CEST, UTC+2).
        assert_eq!(local_to_utc(d("2026-10-25T02:30:00")).unwrap().to_rfc3339(), "2026-10-25T00:30:00+00:00");
        assert!(local_to_utc(d("2027-03-28T02:30:00")).is_none());
    }

    #[test]
    fn date_only_uses_local_date() {
        let ev = json!({ "id": "3", "start": "2026-10-26T00:00:00", "end": null, "description": "" });
        let (cal, _) = build_ics(vec![&ev], "x", None, Utc::now(), None);
        let s = cal.to_string();
        assert!(s.contains("DTSTART;VALUE=DATE:20261026"));
        assert!(s.contains("DTEND;VALUE=DATE:20261027"));
    }

    #[test]
    fn blocks_are_aligned() {
        let a = block_start_for(NaiveDate::from_ymd_opt(2026, 9, 1).unwrap());
        let b = block_start_for(NaiveDate::from_ymd_opt(2026, 9, 10).unwrap());
        assert_eq!((a - NaiveDate::from_ymd_opt(1970, 1, 1).unwrap()).num_days() % BLOCK_DAYS, 0);
        assert!(b >= a && (b - a).num_days() % BLOCK_DAYS == 0);
    }
}
