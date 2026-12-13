use crate::store::{now_ms, CachedBlock};
use crate::AppState;
use chrono::{DateTime, Duration, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Utc};
use chrono_tz::Europe::Paris;
use icalendar::{Calendar, Component, Event, EventLike};
use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use regex::Regex;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, OnceLock};
use tracing::{info, warn};

/// Taille (en jours) des blocs récupérés et mis en cache. Des blocs alignés sur un calendrier fixe
/// permettent à des périodes différentes (ou glissantes) de partager les mêmes entrées de cache.
const BLOCK_DAYS: i64 = 28;
/// Taille maximale d'une réponse de Celcat : au-delà, on la refuse plutôt que de saturer la mémoire.
const MAX_BODY_BYTES: usize = 8 * 1024 * 1024;
/// Délai total pour construire un calendrier (reste sous le délai du serveur, 45 s).
const GENERATE_DEADLINE: std::time::Duration = std::time::Duration::from_secs(35);
/// Nombre maximal de rafraîchissements en arrière-plan en même temps.
const MAX_REFRESHES: usize = 256;
const MSG_DOWN: &str = "Celcat est momentanément injoignable";
const MSG_AUTH: &str = "Celcat a refusé l'accès (session expirée ou ressource protégée). Vérifiez la ressource demandée ou le cookie.";

#[derive(Debug, Clone)]
pub enum CelcatError {
    /// Celcat refuse l'accès (session expirée, ressource protégée).
    Auth(String),
    /// Celcat répond n'importe quoi (statut d'erreur, réponse illisible ou trop grosse).
    Upstream(String),
    /// L'instance Celcat est injoignable ou trop lente (seule cause qui déclenche le disjoncteur).
    Unreachable(String),
}

impl fmt::Display for CelcatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CelcatError::Auth(m) | CelcatError::Upstream(m) | CelcatError::Unreachable(m) => {
                write!(f, "{}", m)
            }
        }
    }
}

impl std::error::Error for CelcatError {}

pub struct CalendarOutput {
    pub ics: Vec<u8>,
    pub logs: Vec<String>,
    /// Au moins un bloc est périmé et Celcat est actuellement en échec.
    pub stale: bool,
    /// Aucun appel à Celcat n'a été nécessaire pour cette réponse.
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

fn fresh_ms(state: &AppState) -> u64 {
    state.config.cache_ttl_seconds.saturating_mul(1000)
}

enum BlockSource {
    /// Servi depuis le cache (frais, ou périmé mais rafraîchi en arrière-plan).
    Fresh,
    Fetched,
    /// Périmé, et Celcat échoue actuellement (raison pour les logs).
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
}

pub async fn generate_calendar(
    state: &Arc<AppState>,
    req: CalendarRequest<'_>,
) -> Result<CalendarOutput, CelcatError> {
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

    // Chaque bloc est traité par une tâche détachée : si le client se déconnecte (ou si le délai
    // global expire), la récupération se termine quand même et réchauffe le cache.
    let handles: Vec<_> = block_starts
        .iter()
        .map(|&block_start| {
            let state = state.clone();
            let target = BlockTarget {
                base_url: req.base_url.to_string(),
                res_type: req.res_type.to_string(),
                res_id: req.res_id.to_string(),
                cookie: req.cookie.to_string(),
                start: block_start,
                key: format!(
                    "{}|{}|{}|{}|{}",
                    req.base_url, req.res_type, req.res_id, block_start, cookie_hash
                ),
            };
            tokio::spawn(async move { get_block(state, target).await })
        })
        .collect();

    // Avec le « stale-while-revalidate », un bloc déjà en cache n'attend jamais Celcat : seuls les
    // blocs absents du cache peuvent être lents, et dans ce cas il n'y a rien d'autre à servir.
    let collected = tokio::time::timeout(GENERATE_DEADLINE, async {
        let mut out = Vec::with_capacity(handles.len());
        for (handle, block_start) in handles.into_iter().zip(block_starts.iter().copied()) {
            let r = handle.await.map_err(|e| {
                warn!("Tâche de récupération interrompue: {}", e);
                CelcatError::Upstream("Erreur interne lors de la récupération".into())
            })??;
            out.push((block_start, r));
        }
        Ok::<_, CelcatError>(out)
    })
    .await
    .map_err(|_| CelcatError::Upstream("Celcat met trop de temps à répondre".into()))??;

    let mut logs = Vec::new();
    let mut stale = false;
    let mut from_cache = true;
    let mut oldest_fetch = u64::MAX;
    let mut oldest_age = 0;
    let fresh = fresh_ms(state);
    let mut block_events: Vec<Arc<Vec<Value>>> = Vec::new();

    for (block_start, (block, source)) in collected {
        match source {
            BlockSource::Fresh => {}
            BlockSource::Fetched => from_cache = false,
            BlockSource::Stale(reason) => {
                stale = true;
                from_cache = false;
                logs.push(format!(
                    "Bloc {} servi depuis le cache de secours ({} min): {}",
                    block_start,
                    block.age_ms(fresh) / 60_000,
                    reason
                ));
            }
        }
        oldest_fetch = oldest_fetch.min(block.fetched_at);
        oldest_age = oldest_age.max(block.age_ms(fresh));
        block_events.push(block.events.clone());
    }

    let slices: Vec<&[Value]> = block_events.iter().map(|b| b.as_slice()).collect();
    let events = merge_events(&slices, req.start, req.end);

    info!(
        "{} événement(s) pour {} {:?} ({} -> {})",
        events.len(),
        req.res_type,
        req.res_id,
        req.start,
        req.end
    );

    let note = stale.then(|| {
        let at =
            DateTime::<Utc>::from_timestamp_millis(oldest_fetch as i64).unwrap_or_else(Utc::now);
        format!(
            "Celcat injoignable : données du {}",
            at.with_timezone(&Paris).format("%d/%m/%Y à %H:%M")
        )
    });
    let (cal, build_logs) = build_ics(
        events,
        req.cal_name,
        req.custom_colors.as_ref(),
        note.as_deref(),
    );
    logs.extend(build_logs);

    Ok(CalendarOutput {
        ics: cal.to_string().into_bytes(),
        logs,
        stale,
        from_cache,
        oldest_ms: oldest_age,
    })
}

/// Fusionne les blocs (qui se chevauchent et débordent de la période demandée) : dédoublonne par
/// clé d'événement, refiltre sur la date locale de début, et trie de façon déterministe.
fn merge_events<'a>(blocks: &[&'a [Value]], start: NaiveDate, end: NaiveDate) -> Vec<&'a Value> {
    let mut all: HashMap<String, &'a Value> = HashMap::new();
    for block in blocks {
        for ev in block.iter() {
            all.insert(event_key(ev), ev);
        }
    }
    let mut events: Vec<(String, String, &'a Value)> = all
        .into_iter()
        .filter(|(_, ev)| {
            ev.get("start")
                .and_then(|v| v.as_str())
                .and_then(parse_local)
                .map(|dt| dt.date() >= start && dt.date() <= end)
                .unwrap_or(true)
        })
        .map(|(key, ev)| {
            (
                ev.get("start")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                key,
                ev,
            )
        })
        .collect();
    events.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
    events.into_iter().map(|(_, _, ev)| ev).collect()
}

#[derive(Clone)]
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
    events
        .iter()
        .filter(|e| !e.get("allDay").and_then(|v| v.as_bool()).unwrap_or(false))
        .count()
}

/// Échec récent (disjoncteur de l'instance ou échec mémorisé de ce bloc) : inutile de réessayer.
async fn recent_failure(state: &AppState, t: &BlockTarget) -> Option<CelcatError> {
    if let Some(e) = state.neg_cache.get(&t.key).await {
        return Some(e);
    }
    if state.celcat_down.get(&t.base_url).await.is_some() {
        return Some(CelcatError::Unreachable(MSG_DOWN.into()));
    }
    None
}

/// Renvoie le bloc depuis le cache (en le rafraîchissant en arrière-plan s'il est périmé), ou, s'il
/// n'y a rien en cache, le récupère chez Celcat.
async fn get_block(
    state: Arc<AppState>,
    t: BlockTarget,
) -> Result<(CachedBlock, BlockSource), CelcatError> {
    if let Some(b) = state.blocks.get(&t.key).await {
        return Ok(serve_cached(&state, &t, b).await);
    }
    if let Some(e) = recent_failure(&state, &t).await {
        return Err(e);
    }

    // Une seule requête vers Celcat par bloc, les requêtes simultanées attendent son résultat.
    let lock = state.locks.get(&t.key);
    let _guard = lock.lock().await;

    if let Some(b) = state.blocks.get(&t.key).await {
        return Ok(serve_cached(&state, &t, b).await);
    }
    // Si la récupération qu'on attendait a échoué, on ne réessaie pas : toute la file échoue vite.
    if let Some(e) = recent_failure(&state, &t).await {
        return Err(e);
    }
    let block = fetch_and_store(&state, &t, None).await?;
    Ok((block, BlockSource::Fetched))
}

/// Sert un bloc du cache. S'il est périmé, il est servi quand même (rafraîchi en arrière-plan) ;
/// il n'est signalé « de secours » que s'il est très ancien ET que Celcat échoue actuellement.
async fn serve_cached(
    state: &Arc<AppState>,
    t: &BlockTarget,
    b: CachedBlock,
) -> (CachedBlock, BlockSource) {
    let fresh = fresh_ms(state);
    let age = b.age_ms(fresh);
    if age < fresh {
        return (b, BlockSource::Fresh);
    }
    let down = state.celcat_down.get(&t.base_url).await.is_some();
    let failed = state.neg_cache.get(&t.key).await.is_some();
    if !down && !failed {
        spawn_refresh(state, t);
    }
    if age > fresh.saturating_mul(2) {
        let reason = match state.refresh_failed.get(&t.key).await {
            Some(r) => Some(r),
            None if down => Some(MSG_DOWN.to_string()),
            None => None,
        };
        if let Some(reason) = reason {
            return (b, BlockSource::Stale(reason));
        }
    }
    (b, BlockSource::Fresh)
}

struct RefreshGuard {
    state: Arc<AppState>,
    key: String,
}

impl Drop for RefreshGuard {
    fn drop(&mut self) {
        self.state
            .refreshing
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&self.key);
    }
}

/// Rafraîchit un bloc périmé dans une tâche détachée (dédoublonnée par clé).
fn spawn_refresh(state: &Arc<AppState>, t: &BlockTarget) {
    {
        let mut set = state.refreshing.lock().unwrap_or_else(|e| e.into_inner());
        if set.len() >= MAX_REFRESHES || !set.insert(t.key.clone()) {
            return;
        }
    }
    let state = state.clone();
    let t = t.clone();
    tokio::spawn(async move {
        let _guard = RefreshGuard {
            state: state.clone(),
            key: t.key.clone(),
        };
        let lock = state.locks.get(&t.key);
        let _lock = lock.lock().await;
        let Some(cached) = state.blocks.get(&t.key).await else {
            return;
        };
        if cached.age_ms(fresh_ms(&state)) < fresh_ms(&state)
            || recent_failure(&state, &t).await.is_some()
        {
            return; // déjà rafraîchi entre-temps, ou Celcat vient d'échouer
        }
        if let Err(e) = fetch_and_store(&state, &t, Some(&cached)).await {
            warn!(
                "Rafraîchissement du bloc {} de {:?} impossible: {}",
                t.start, t.res_id, e
            );
        }
    });
}

/// Récupère un bloc chez Celcat et met les caches à jour. Appelé avec le verrou du bloc tenu.
/// `cached` est l'ancienne version, s'il y en a une.
async fn fetch_and_store(
    state: &Arc<AppState>,
    t: &BlockTarget,
    cached: Option<&CachedBlock>,
) -> Result<CachedBlock, CelcatError> {
    let outcome = {
        let _permit = state
            .fetch_sem
            .acquire()
            .await
            .map_err(|_| CelcatError::Upstream("Service en cours d'arrêt".into()))?;
        let block_end = t.start + Duration::days(BLOCK_DAYS - 1);
        let fetch = || {
            fetch_range(
                state,
                &t.base_url,
                &t.res_type,
                &t.res_id,
                t.start,
                block_end,
                &t.cookie,
            )
        };
        let mut outcome = fetch().await;
        // Un seul nouvel essai, et seulement quand personne n'attend de réponse immédiate d'un cache.
        if cached.is_none() && matches!(outcome, Err(CelcatError::Upstream(_))) {
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            outcome = fetch().await;
        }
        if let Some(pause) = state.config.request_sleep() {
            tokio::time::sleep(pause).await;
        }
        outcome
    };

    match outcome {
        Ok(events) => {
            // Celcat a répondu correctement : plus d'échec à mémoriser.
            state.celcat_down.invalidate(&t.base_url).await;
            state.neg_cache.invalidate(&t.key).await;
            state.refresh_failed.invalidate(&t.key).await;

            // Garde-fou : un bloc qui passe soudainement de N cours à zéro ressemble plus à une panne
            // côté Celcat qu'à une vraie annulation. On garde l'ancienne version tant que ça n'a pas
            // été confirmé pendant `empty_confirm_seconds`.
            if let Some(old) = cached {
                if course_count(&events) == 0 && course_count(&old.events) > 0 {
                    let since = state
                        .empty_since
                        .get_with(t.key.clone(), async { now_ms() })
                        .await;
                    if now_ms().saturating_sub(since)
                        < state.config.empty_confirm_seconds.saturating_mul(1000)
                    {
                        warn!(
                            "Bloc {} de {:?} soudainement vide, ancienne version conservée",
                            t.start, t.res_id
                        );
                        // Celcat a répondu : on date l'ancienne version d'aujourd'hui pour ne pas
                        // le solliciter à chaque requête pendant la fenêtre de confirmation.
                        let kept = CachedBlock {
                            events: old.events.clone(),
                            fetched_at: now_ms(),
                        };
                        state.blocks.put(&t.key, kept.clone(), true).await;
                        return Ok(kept);
                    }
                }
            }
            state.empty_since.invalidate(&t.key).await;
            let had_events = cached.is_some_and(|c| !c.events.is_empty());
            let block = CachedBlock {
                events: Arc::new(events),
                fetched_at: now_ms(),
            };
            state.blocks.put(&t.key, block.clone(), had_events).await;
            Ok(block)
        }
        Err(e) => {
            // Le disjoncteur ne concerne que la santé de l'instance, pas l'échec d'une ressource.
            if matches!(e, CelcatError::Unreachable(_)) {
                state.celcat_down.insert(t.base_url.clone(), ()).await;
            }
            state.neg_cache.insert(t.key.clone(), e.clone()).await;
            if cached.is_some() {
                state
                    .refresh_failed
                    .insert(t.key.clone(), e.to_string())
                    .await;
            }
            Err(e)
        }
    }
}

fn celcat_request(
    state: &AppState,
    url: &str,
    base_url: &str,
    res_type: &str,
    res_id: &str,
    cookie: &str,
) -> reqwest::RequestBuilder {
    let origin = base_url.split("/calendar").next().unwrap_or(base_url);
    let encoded_id = utf8_percent_encode(res_id, NON_ALPHANUMERIC).to_string();
    let referer = format!(
        "{}/cal?vt=agendaWeek&et={}&fid0={}",
        base_url, res_type, encoded_id
    );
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

/// Lit le corps de la réponse en refusant de dépasser `MAX_BODY_BYTES`.
async fn read_limited(mut resp: reqwest::Response) -> Result<Vec<u8>, CelcatError> {
    let too_big = || CelcatError::Upstream("Réponse Celcat trop volumineuse".into());
    if resp
        .content_length()
        .is_some_and(|l| l > MAX_BODY_BYTES as u64)
    {
        return Err(too_big());
    }
    let mut buf = Vec::new();
    loop {
        match resp.chunk().await {
            Ok(Some(chunk)) => {
                if buf.len() + chunk.len() > MAX_BODY_BYTES {
                    return Err(too_big());
                }
                buf.extend_from_slice(&chunk);
            }
            Ok(None) => return Ok(buf),
            Err(e) => {
                warn!("Lecture de la réponse Celcat impossible: {}", e);
                return Err(if e.is_timeout() {
                    CelcatError::Unreachable("Celcat n'a pas répondu à temps".into())
                } else {
                    CelcatError::Upstream("Lecture de la réponse Celcat impossible".into())
                });
            }
        }
    }
}

async fn read_json(
    resp: Result<reqwest::Response, reqwest::Error>,
    cookie: &str,
) -> Result<Value, CelcatError> {
    let resp = resp.map_err(|e| {
        // Le détail (qui peut contenir l'URL) reste dans les logs.
        warn!("Requête Celcat échouée: {}", e);
        if e.is_timeout() {
            CelcatError::Unreachable("Celcat n'a pas répondu à temps".into())
        } else if e.is_connect() {
            CelcatError::Unreachable(MSG_DOWN.into())
        } else {
            CelcatError::Upstream("Échec de la requête vers Celcat".into())
        }
    })?;

    let status = resp.status();
    if status == reqwest::StatusCode::UNAUTHORIZED
        || status == reqwest::StatusCode::FORBIDDEN
        || status.is_redirection()
    {
        warn!("Accès refusé par Celcat (statut {})", status);
        return Err(CelcatError::Auth(MSG_AUTH.into()));
    }
    if !status.is_success() {
        return Err(CelcatError::Upstream(format!(
            "Erreur Celcat (statut {})",
            status.as_u16()
        )));
    }

    let bytes = read_limited(resp).await?;
    let body = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
    if body.iter().all(u8::is_ascii_whitespace) {
        // « Aucun cours » se traduit par `[]` : une réponse vraiment vide est anormale.
        return Err(if cookie.is_empty() {
            CelcatError::Upstream("Réponse vide de Celcat".into())
        } else {
            CelcatError::Auth(MSG_AUTH.into())
        });
    }
    serde_json::from_slice(body).map_err(|_| {
        // Une page HTML (page de connexion SSO) au lieu du JSON signale une session expirée.
        if !cookie.is_empty() && body.trim_ascii_start().starts_with(b"<") {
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

    let resp = celcat_request(state, &url, base_url, res_type, res_id, cookie)
        .form(&form_data)
        .send()
        .await;
    let json = read_json(resp, cookie).await?;
    match json.get("events").cloned().unwrap_or(json) {
        Value::Array(arr) => Ok(arr),
        _ => Err(CelcatError::Upstream(
            "Format de réponse Celcat inattendu".into(),
        )),
    }
}

/// Une page de la liste de ressources Celcat : (total, éléments bruts).
async fn fetch_resource_page(
    state: &AppState,
    base_url: &str,
    res_type: &str,
    term: &str,
    page_size: u32,
    page: u32,
) -> Result<(u64, Vec<Value>), CelcatError> {
    let url = format!("{}/Home/ReadResourceListItems", base_url);
    let _permit = state
        .fetch_sem
        .acquire()
        .await
        .map_err(|_| CelcatError::Upstream("Service en cours d'arrêt".into()))?;
    let resp = state
        .http_client
        .get(&url)
        .header("User-Agent", "Mozilla/5.0 (compatible; celcat-to-ics/1.1)")
        .header("Accept", "application/json")
        .query(&[
            ("searchTerm", term),
            ("pageSize", &page_size.to_string()),
            ("pageNumber", &page.to_string()),
            ("resType", resource_type_code(res_type)),
        ])
        .send()
        .await;
    let json = read_json(resp, "").await?;
    let results = json
        .get("results")
        .and_then(|r| r.as_array())
        .ok_or_else(|| CelcatError::Upstream("Format de réponse Celcat inattendu".into()))?
        .clone();
    let total = json
        .get("total")
        .and_then(|t| t.as_u64())
        .unwrap_or(results.len() as u64);
    Ok((total, results))
}

fn resource_item(r: &Value) -> Option<Value> {
    let id = r.get("id")?.as_str()?;
    Some(serde_json::json!({
        "id": id,
        "label": id.trim(),
        "dept": r.get("dept").and_then(|d| d.as_str()).map(str::trim),
    }))
}

/// Recherche de ressources (groupes, salles, matières) par nom.
pub async fn search_resources(
    state: &AppState,
    base_url: &str,
    res_type: &str,
    query: &str,
) -> Result<Vec<Value>, CelcatError> {
    let (_, results) = fetch_resource_page(state, base_url, res_type, query, 30, 1).await?;
    Ok(results.iter().filter_map(resource_item).collect())
}

/// Taille de page utilisée pour l'échantillonnage.
const SAMPLE_PAGE_SIZE: u32 = 50;

/// Entier aléatoire sans dépendance supplémentaire (`RandomState` est initialisé par l'OS).
pub fn random_u64() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    std::collections::hash_map::RandomState::new()
        .build_hasher()
        .finish()
}

/// Candidats pour les suggestions : une page tirée au hasard dans toute la liste Celcat
/// (le terme `_` sert de joker). Le total est mis en cache, les éléments inutilisables sont écartés.
pub async fn sample_page(
    state: &AppState,
    base_url: &str,
    res_type: &str,
) -> Result<Vec<Value>, CelcatError> {
    let key = format!("{}|{}", base_url, res_type);
    let (total, first) = match state.total_cache.get(&key).await {
        Some(t) => (t, None),
        None => {
            let (t, items) =
                fetch_resource_page(state, base_url, res_type, "_", SAMPLE_PAGE_SIZE, 1).await?;
            state.total_cache.insert(key, t).await;
            (t, Some(items))
        }
    };
    let pages = total.div_ceil(SAMPLE_PAGE_SIZE as u64).max(1);
    let page = (random_u64() % pages) as u32 + 1;
    let items = match first {
        Some(items) if page == 1 => items,
        _ => {
            fetch_resource_page(state, base_url, res_type, "_", SAMPLE_PAGE_SIZE, page)
                .await?
                .1
        }
    };
    Ok(items
        .iter()
        .filter(|r| {
            r.get("id")
                .and_then(|i| i.as_str())
                .is_some_and(|i| !i.trim().is_empty())
        })
        .filter_map(resource_item)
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
        Some(Value::Array(arr)) => arr
            .iter()
            .filter_map(|x| x.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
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
        .find_map(|k| {
            ev.get(*k)
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
        })
        .unwrap_or("");
    let text = html_escape::decode_html_entities(raw).replace('\r', "");

    let block_re = BLOCK_SEP_RE.get_or_init(|| Regex::new(r"(?i)\n+\s*<br\s*/?>\s*\n+").unwrap());
    let item_re = ITEM_SEP_RE.get_or_init(|| Regex::new(r"(?i)\s*<br\s*/?>\s*").unwrap());
    let weeks_re = WEEKS_RE.get_or_init(|| Regex::new(r"^\d+(\s*[-,]\s*\d+)*$").unwrap());

    let mut blocks: Vec<String> = block_re
        .split(text.trim())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let items = |b: &str| -> String {
        item_re
            .split(b)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut out = ParsedBlob::default();

    let category = ev
        .get("eventCategory")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if let Some(cat) = category {
        out.category = Some(cat.to_string());
        if blocks.first().map(|b| b == cat).unwrap_or(false) {
            blocks.remove(0);
        }
    }

    // La matière : le premier bloc commence par le code de la première matière (ex. « 4TMS710U »).
    let modules = str_list(ev.get("modules"));
    if let (Some(first_module), Some(first_block)) = (modules.first(), blocks.first()) {
        let code = first_module
            .split_whitespace()
            .next()
            .unwrap_or(first_module);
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
                .flat_map(|b| {
                    b.lines()
                        .map(str::trim)
                        .filter(|l| !l.is_empty())
                        .map(String::from)
                        .collect::<Vec<_>>()
                })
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
        out.teachers = Some(
            middle
                .iter()
                .map(|b| items(b))
                .collect::<Vec<_>>()
                .join(", "),
        );
    }

    out
}

/// Retire les caractères de contrôle (qui permettraient d'injecter des lignes dans l'ICS).
/// Le retour à la ligne n'est conservé que si `keep_newline` ; tabulations et séparateurs de ligne
/// Unicode deviennent des espaces.
pub fn strip_control(s: &str, keep_newline: bool) -> String {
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
    strip_control(name, false)
        .trim()
        .chars()
        .take(100)
        .collect::<String>()
        .trim()
        .to_string()
}

/// Couleur hexadécimale (`#?[0-9A-Fa-f]{3,8}`) ou nom alphabétique.
pub fn is_valid_color(color: &str) -> bool {
    let c = color.trim();
    let hex = c.strip_prefix('#').unwrap_or(c);
    let is_hex = (3..=8).contains(&hex.len()) && hex.chars().all(|ch| ch.is_ascii_hexdigit());
    let is_name = !c.is_empty() && c.chars().all(|ch| ch.is_ascii_alphabetic());
    is_hex || is_name
}

const MAX_COLORS: usize = 50;

/// Ne garde que les couleurs valides (50 au maximum, dans l'ordre alphabétique des catégories).
pub fn sanitize_colors(colors: HashMap<String, String>) -> HashMap<String, String> {
    let mut valid: Vec<(String, String)> = colors
        .into_iter()
        .filter(|(k, v)| k.chars().count() <= 200 && is_valid_color(v.trim()))
        .map(|(k, v)| (k, v.trim().to_string()))
        .collect();
    valid.sort();
    valid.truncate(MAX_COLORS);
    valid.into_iter().collect()
}

/// Clé stable d'un événement (sert aussi d'UID). Sans identifiant exploitable (absent, `null`,
/// vide ou contenant des caractères inattendus), on la dérive du contenu pour que des événements
/// différents ne soient pas fusionnés.
fn event_key(ev: &Value) -> String {
    let id = match ev.get("id") {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    };
    if !id.is_empty()
        && id.len() <= 100
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.:".contains(c))
    {
        return id;
    }
    let field = |k: &str| ev.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let raw = format!(
        "{}|{}|{}|{}",
        id,
        field("start"),
        field("end"),
        field("description")
    );
    format!("h{}", &hex::encode(Sha256::digest(raw.as_bytes()))[..24])
}

fn parse_local(dt_str: &str) -> Option<NaiveDateTime> {
    let clean = dt_str.trim().trim_end_matches('Z');
    if let Ok(dt) = NaiveDateTime::parse_from_str(clean, "%Y-%m-%dT%H:%M:%S") {
        return Some(dt);
    }
    NaiveDate::parse_from_str(clean, "%Y-%m-%d")
        .ok()
        .and_then(|d| d.and_hms_opt(0, 0, 0))
}

/// Celcat renvoie des heures locales (Europe/Paris) sans fuseau. `None` si l'heure n'existe pas (passage à l'heure d'été).
fn local_to_utc(dt: NaiveDateTime) -> Option<DateTime<Utc>> {
    Paris
        .from_local_datetime(&dt)
        .earliest()
        .map(|d| d.with_timezone(&Utc))
}

/// Durée d'un événement dans l'ICS.
enum Span {
    Timed(DateTime<Utc>, DateTime<Utc>),
    /// Jours entiers : début inclus, fin exclue (convention iCalendar pour `VALUE=DATE`).
    Days(NaiveDate, NaiveDate),
}

fn event_span(start_local: NaiveDateTime, end_raw: Option<&str>, all_day: bool) -> Span {
    let day = start_local.date();
    let end_local = end_raw.and_then(parse_local);
    if all_day {
        let end_day = match end_local {
            // La fin d'un événement « journée » est exclusive ; une heure non nulle compte le jour entier.
            Some(e) => e.date() + Duration::days(i64::from(e.time() != NaiveTime::MIN)),
            None => day + Duration::days(1),
        };
        return Span::Days(
            day,
            if end_day > day {
                end_day
            } else {
                day + Duration::days(1)
            },
        );
    }
    match end_local.and_then(|e| Some((local_to_utc(start_local)?, local_to_utc(e)?))) {
        Some((s, e)) if e > s => Span::Timed(s, e),
        // Fin absente ou invalide (ou heure inexistante) : date locale, pas UTC.
        _ => Span::Days(day, day + Duration::days(1)),
    }
}

fn build_ics(
    events: Vec<&Value>,
    cal_name: &str,
    custom_colors: Option<&HashMap<String, String>>,
    note: Option<&str>,
) -> (Calendar, Vec<String>) {
    let mut cal = Calendar::new();
    let cal_name = sanitize_calendar_name(cal_name);
    cal.name(if cal_name.is_empty() {
        "Calendrier"
    } else {
        &cal_name
    });
    cal.append_property(icalendar::Property::new("X-WR-TIMEZONE", "Europe/Paris"));
    // Suggère aux clients de rafraîchir le calendrier toutes les heures.
    cal.append_property(icalendar::Property::new(
        "REFRESH-INTERVAL;VALUE=DURATION",
        "PT1H",
    ));
    cal.append_property(icalendar::Property::new("X-PUBLISHED-TTL", "PT1H"));
    if let Some(n) = note {
        cal.description(&strip_control(n, false));
    }

    let mut logs = Vec::new();

    for ev in events {
        let start_raw = ev.get("start").and_then(|v| v.as_str()).unwrap_or("");
        let end_raw = ev.get("end").and_then(|v| v.as_str());

        let Some(start_local) = parse_local(start_raw) else {
            logs.push(format!(
                "IGNORÉ start invalide: {}",
                strip_control(start_raw, false)
            ));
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
        let title = strip_control(&title, false);
        let location = strip_control(&parsed.room.clone().unwrap_or_default(), false);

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

        let all_day = ev.get("allDay").and_then(|v| v.as_bool()).unwrap_or(false);
        let span = event_span(start_local, end_raw, all_day);
        // DTSTAMP dérivé du début de l'événement, et non de l'heure de récupération : à contenu
        // identique, l'ICS est identique octet pour octet, donc l'ETag reste stable et les clients
        // reçoivent un 304 au lieu de retélécharger (et de « voir » une mise à jour) à chaque refetch.
        let stamp = match &span {
            Span::Timed(s, _) => *s,
            Span::Days(d, _) => d.and_time(NaiveTime::MIN).and_utc(),
        };

        let mut cal_ev = Event::new();
        cal_ev
            .summary(&title)
            .uid(&format!("{}@celcat-to-ics", event_key(ev)))
            .timestamp(stamp);
        match span {
            Span::Timed(s, e) => {
                cal_ev.starts(s).ends(e);
            }
            Span::Days(s, e) => {
                cal_ev.starts(s).ends(e);
            }
        }

        if !location.is_empty() {
            cal_ev.location(&location);
        }
        if !desc_lines.is_empty() {
            cal_ev.description(&strip_control(&desc_lines.join("\n"), true));
        }

        if let Some(color) = custom_colors
            .and_then(|c| c.get(&category))
            .map(|c| c.trim())
            .filter(|c| is_valid_color(c))
        {
            cal_ev.append_property(icalendar::Property::new("COLOR", color));
            cal_ev.append_property(icalendar::Property::new("X-APPLE-CALENDAR-COLOR", color));
        }

        cal.push(cal_ev);
    }

    if !logs.is_empty() {
        warn!(
            "{} événement(s) ignoré(s) lors de la génération de l'ICS.",
            logs.len()
        );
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
        assert_eq!(
            p.title.as_deref(),
            Some("4TMS717U outils informatiques pour le traitement des données")
        );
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
        let (cal, _) = build_ics(vec![&seminar, &holiday], "x", None, None);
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
        let (cal, _) = build_ics(vec![&ev], "x", None, None);
        assert!(cal.to_string().contains("DTSTART;VALUE=DATE:20270328"));
    }

    #[test]
    fn dst_fold_and_gap_helpers() {
        let d = |s| NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S").unwrap();
        // Repli d'octobre (02:30 existe deux fois) : on prend la première occurrence (CEST, UTC+2).
        assert_eq!(
            local_to_utc(d("2026-10-25T02:30:00")).unwrap().to_rfc3339(),
            "2026-10-25T00:30:00+00:00"
        );
        assert!(local_to_utc(d("2027-03-28T02:30:00")).is_none());
    }

    #[test]
    fn date_only_uses_local_date() {
        let ev =
            json!({ "id": "3", "start": "2026-10-26T00:00:00", "end": null, "description": "" });
        let (cal, _) = build_ics(vec![&ev], "x", None, None);
        let s = cal.to_string();
        assert!(s.contains("DTSTART;VALUE=DATE:20261026"));
        assert!(s.contains("DTEND;VALUE=DATE:20261027"));
    }

    #[test]
    fn blocks_are_aligned() {
        let a = block_start_for(NaiveDate::from_ymd_opt(2026, 9, 1).unwrap());
        let b = block_start_for(NaiveDate::from_ymd_opt(2026, 9, 10).unwrap());
        assert_eq!(
            (a - NaiveDate::from_ymd_opt(1970, 1, 1).unwrap()).num_days() % BLOCK_DAYS,
            0
        );
        assert!(b >= a && (b - a).num_days() % BLOCK_DAYS == 0);
    }

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn all_day_events_use_value_date_with_exclusive_end() {
        let one = json!({ "id": "1", "start": "2026-10-26T00:00:00", "end": "2026-10-27T00:00:00", "allDay": true, "description": "" });
        let multi = json!({ "id": "2", "start": "2026-10-26T00:00:00", "end": "2026-10-30T00:00:00", "allDay": true, "description": "" });
        let partial = json!({ "id": "3", "start": "2026-11-02T00:00:00", "end": "2026-11-03T12:00:00", "allDay": true, "description": "" });
        let (cal, _) = build_ics(vec![&one, &multi, &partial], "x", None, None);
        let s = cal.to_string();
        assert!(s.contains("DTSTART;VALUE=DATE:20261026"));
        assert!(s.contains("DTEND;VALUE=DATE:20261027"));
        assert!(s.contains("DTEND;VALUE=DATE:20261030"));
        assert!(s.contains("DTEND;VALUE=DATE:20261104"));
    }

    #[test]
    fn null_id_events_do_not_collapse() {
        let a = json!({ "id": null, "start": "2026-10-26T08:00:00", "end": "2026-10-26T10:00:00", "description": "A" });
        let b = json!({ "id": null, "start": "2026-10-26T10:00:00", "end": "2026-10-26T12:00:00", "description": "B" });
        let c = json!({ "start": "2026-10-26T14:00:00", "end": "2026-10-26T16:00:00", "description": "C" });
        let e = json!({ "id": "", "start": "2026-10-26T16:00:00", "end": "2026-10-26T17:00:00", "description": "D" });
        assert_ne!(event_key(&a), event_key(&b));
        let block = vec![a.clone(), b, c, e];
        let merged = merge_events(
            &[block.as_slice(), block.as_slice()],
            d(2026, 10, 1),
            d(2026, 10, 31),
        );
        assert_eq!(merged.len(), 4);
        assert_eq!(event_key(&a), event_key(&a.clone()));
    }

    #[test]
    fn merge_filters_and_sorts() {
        let late = json!({ "id": "b", "start": "2026-10-28T08:00:00", "description": "" });
        let early = json!({ "id": "a", "start": "2026-10-26T08:00:00", "description": "" });
        let out = json!({ "id": "c", "start": "2026-12-26T08:00:00", "description": "" });
        let block = vec![late, early, out];
        let merged = merge_events(&[block.as_slice()], d(2026, 10, 1), d(2026, 10, 31));
        assert_eq!(
            merged
                .iter()
                .map(|e| e["id"].as_str().unwrap())
                .collect::<Vec<_>>(),
            vec!["a", "b"]
        );
    }

    #[test]
    fn ics_output_is_deterministic() {
        let ev = json!({
            "id": "1", "start": "2026-12-02T14:00:00", "end": "2026-12-02T17:00:00", "allDay": false,
            "description": blob(&["TP", "4TMS717U Truc", "M1", "DUPONT", "Salle 1", "38"]),
            "eventCategory": "TP", "modules": ["4TMS717U Truc"], "sites": ["A"],
        });
        let holiday = json!({ "id": "2", "start": "2026-10-26T00:00:00", "end": null, "allDay": true, "description": "" });
        let mut colors = HashMap::new();
        colors.insert("TP".to_string(), "#FF0000".to_string());
        let a = build_ics(vec![&ev, &holiday], "Mon agenda", Some(&colors), None)
            .0
            .to_string();
        std::thread::sleep(std::time::Duration::from_millis(1100));
        let b = build_ics(vec![&ev, &holiday], "Mon agenda", Some(&colors), None)
            .0
            .to_string();
        assert_eq!(a, b);
        assert!(a.contains("DTSTAMP:20261202T130000Z"));
        assert!(a.contains("COLOR:#FF0000"));
    }

    #[test]
    fn name_sanitization() {
        assert_eq!(
            sanitize_calendar_name("Mon\r\nBEGIN:VEVENT\tx"),
            "Mon BEGIN:VEVENT x"
        );
        assert_eq!(sanitize_calendar_name("  \r\n "), "");
        assert_eq!(
            sanitize_calendar_name(&"é".repeat(300)).chars().count(),
            100
        );
        assert_eq!(strip_control("a\r\nb\x07c", true), "a\nbc");
        assert_eq!(strip_control("a\nb", false), "a b");
    }

    #[test]
    fn color_sanitization() {
        for ok in [
            "#fff",
            "#A1b2C3",
            "red",
            "RebeccaPurple",
            "FFAA00",
            "#12345678",
        ] {
            assert!(is_valid_color(ok), "{}", ok);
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
            "#ggg1",
        ] {
            assert!(!is_valid_color(bad), "{}", bad);
        }
        let mut m: HashMap<String, String> = (0..80)
            .map(|i| (format!("c{:02}", i), "#fff".to_string()))
            .collect();
        m.insert("bad".into(), "x\r\nEVIL".into());
        let s = sanitize_colors(m);
        assert_eq!(s.len(), MAX_COLORS);
        assert!(!s.contains_key("bad"));
        // Une couleur invalide n'est jamais injectée dans l'ICS.
        let ev = json!({ "id": "1", "start": "2026-12-02T14:00:00", "end": "2026-12-02T17:00:00", "eventCategory": "TP", "description": "" });
        let mut colors = HashMap::new();
        colors.insert("TP".to_string(), "red\r\nX-EVIL:1".to_string());
        assert!(!build_ics(vec![&ev], "x", Some(&colors), None)
            .0
            .to_string()
            .contains("EVIL"));
    }

    #[test]
    fn event_text_has_no_control_chars() {
        let ev = json!({
            "id": "1", "start": "2026-12-02T14:00:00", "end": "2026-12-02T17:00:00",
            "description": "Séminaire\u{7}\r\n\r\n<br />\r\n\r\n49\r\n\r\n<br />\r\n\r\nremarque\u{0}\u{1b}",
            "eventCategory": "Séminaire",
        });
        let s = build_ics(vec![&ev], "x", None, None).0.to_string();
        assert!(!s.contains('\u{7}') && !s.contains('\u{0}') && !s.contains('\u{1b}'));
    }
}
