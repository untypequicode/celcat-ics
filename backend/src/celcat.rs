//! Dialogue avec Celcat : récupération par blocs, cache et tolérance aux pannes.

use crate::event::{Event, merge, parse_events, text};
use crate::ics;
use crate::net::Instance;
use crate::state::AppState;
use crate::store::CachedBlock;
use crate::time::{PARIS, add_days, days_between, now_ms};
use axum::body::Bytes;
use jiff::Timestamp;
use jiff::civil::{Date, date};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};
use tokio::sync::{OwnedSemaphorePermit, SemaphorePermit};
use tracing::{info, warn};

/// Taille (en jours) des blocs récupérés et mis en cache. Des blocs alignés sur un calendrier fixe
/// permettent à des périodes différentes (ou glissantes) de partager les mêmes entrées de cache.
const BLOCK_DAYS: i64 = 28;
/// Taille maximale d'une réponse de Celcat (un groupe chargé fait environ 100 Ko par bloc).
const MAX_BODY_BYTES: usize = 3 * 1024 * 1024;
/// Taille maximale d'un bloc dans le cache.
const MAX_BLOCK_BYTES: usize = 3 * 512 * 1024;
/// Taille maximale des blocs d'un même calendrier (une année chargée : environ 1 Mo).
const MAX_CALENDAR_BYTES: usize = 3 * 1024 * 1024;
/// Au-delà, un bloc n'est pas gardé en mémoire pendant que le calendrier attend les autres.
const HELD_BLOCK_BYTES: usize = 64 * 1024;
/// Délai total pour construire un calendrier (reste sous le délai du serveur, 45 s).
const GENERATE_DEADLINE: Duration = Duration::from_secs(35);
/// Nombre maximal de rafraîchissements en arrière-plan en même temps.
const MAX_REFRESHES: usize = 256;
const MSG_DOWN: &str = "Celcat est momentanément injoignable";

#[derive(Debug, Clone)]
pub enum CelcatError {
    /// Celcat répond n'importe quoi, ou refuse l'accès (emploi du temps non public).
    Upstream(String),
    /// L'instance Celcat est injoignable ou trop lente (seule cause qui déclenche le disjoncteur).
    Unreachable(String),
    /// Quota de l'instance ou budget mémoire atteint.
    Busy,
}

impl fmt::Display for CelcatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            CelcatError::Upstream(m) | CelcatError::Unreachable(m) => m,
            CelcatError::Busy => "Trop de demandes en ce moment, réessayez bientôt",
        })
    }
}

fn upstream(message: &str) -> CelcatError {
    CelcatError::Upstream(message.into())
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Group,
    Room,
    Module,
}

impl Kind {
    pub fn parse(raw: &str) -> Option<Kind> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "group" => Some(Kind::Group),
            "room" => Some(Kind::Room),
            "module" => Some(Kind::Module),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Kind::Group => "group",
            Kind::Room => "room",
            Kind::Module => "module",
        }
    }

    fn code(self) -> &'static str {
        match self {
            Kind::Group => "103",
            Kind::Room => "102",
            Kind::Module => "100",
        }
    }
}

pub struct CalendarRequest {
    pub instance: Instance,
    pub kind: Kind,
    pub resource: String,
    pub start: Date,
    pub end: Date,
    pub name: String,
    pub colors: HashMap<String, String>,
}

pub struct CalendarOutput {
    pub ics: Bytes,
    /// Au moins un bloc est périmé et Celcat est actuellement en échec.
    pub stale: bool,
    /// Aucun appel à Celcat n'a été nécessaire pour cette réponse.
    pub from_cache: bool,
    /// Âge (ms) de la donnée la plus ancienne utilisée.
    pub oldest_ms: u64,
    /// Nombre de vrais cours (hors vacances, renvoyées pour toute ressource).
    pub courses: usize,
}

fn block_start_for(d: Date) -> Date {
    let epoch = date(1970, 1, 1);
    add_days(
        epoch,
        days_between(epoch, d).div_euclid(BLOCK_DAYS) * BLOCK_DAYS,
    )
}

fn fresh_ms(state: &AppState) -> u64 {
    state.config.cache_ttl_seconds.saturating_mul(1000)
}

enum BlockSource {
    /// Servi depuis le cache (frais, ou périmé mais rafraîchi en arrière-plan).
    Cache,
    Fetched,
    /// Périmé, et Celcat échoue actuellement (raison pour les logs).
    Stale(String),
}

pub async fn generate_calendar(
    state: &Arc<AppState>,
    req: CalendarRequest,
) -> Result<CalendarOutput, CelcatError> {
    // Chaque bloc est traité par une tâche détachée : si le client se déconnecte (ou si le délai
    // global expire), la récupération se termine quand même et réchauffe le cache.
    let mut tasks = Vec::new();
    let mut block_start = block_start_for(req.start);
    while block_start <= req.end {
        let target = BlockTarget {
            instance: req.instance.clone(),
            kind: req.kind,
            resource: req.resource.clone(),
            start: block_start,
            // Le `|` final (champ vide) garde les clés de la version 1 : ses copies de secours
            // restent utilisables.
            key: format!(
                "{}|{}|{}|{block_start}|",
                req.instance.base_url,
                req.kind.name(),
                req.resource
            ),
        };
        let state = state.clone();
        tasks.push((block_start, tokio::spawn(gather_block(state, target))));
        block_start = add_days(block_start, BLOCK_DAYS);
    }

    let collected = tokio::time::timeout(GENERATE_DEADLINE, async {
        let mut out = Vec::with_capacity(tasks.len());
        for (block_start, task) in tasks {
            let block = task.await.map_err(|e| {
                warn!("Tâche de récupération interrompue: {e}");
                upstream("Erreur interne lors de la récupération")
            })??;
            out.push((block_start, block));
        }
        Ok::<_, CelcatError>(out)
    })
    .await
    .map_err(|_| upstream("Celcat met trop de temps à répondre"))??;

    let (mut stale, mut from_cache) = (false, true);
    let (mut oldest_fetch, mut oldest_ms) = (u64::MAX, 0);
    let mut gathered = Vec::with_capacity(collected.len());
    for (block_start, block) in collected {
        match &block.source {
            BlockSource::Cache => {}
            BlockSource::Fetched => from_cache = false,
            BlockSource::Stale(reason) => {
                stale = true;
                from_cache = false;
                warn!(
                    "Bloc {block_start} servi depuis la copie de secours ({} min): {reason}",
                    block.age_ms / 60_000
                );
            }
        }
        oldest_fetch = oldest_fetch.min(block.fetched_at);
        oldest_ms = oldest_ms.max(block.age_ms);
        gathered.push(block.held);
    }

    // À partir d'ici, tout est en mémoire : peu de calendriers à la fois.
    let build_permit = state.build_sem.acquire().await;
    let mut weight = 0;
    let mut blocks: Vec<CachedBlock> = Vec::with_capacity(gathered.len());
    for held in gathered {
        let block = match held {
            Held::Block(b) => b,
            Held::OnDisk(key) => state
                .blocks
                .get(&key, req.instance.trusted)
                .await
                .ok_or(CelcatError::Busy)?,
        };
        weight += block.size();
        if weight > MAX_CALENDAR_BYTES {
            return Err(upstream("Emploi du temps trop volumineux"));
        }
        blocks.push(block);
    }

    let note = stale.then(|| {
        let at = Timestamp::from_millisecond(oldest_fetch as i64)
            .unwrap_or_default()
            .to_zoned_datetime(PARIS);
        format!(
            "Celcat injoignable : données du {}",
            at.strftime("%d/%m/%Y à %H:%M")
        )
    });
    let (ics, courses) = tokio::task::spawn_blocking(move || {
        let blocks: Vec<Vec<Event>> = blocks.iter().map(CachedBlock::events).collect();
        let events = merge(blocks.iter().map(Vec::as_slice), req.start, req.end);
        let courses = events.iter().filter(|(_, e)| !e.all_day).count();
        info!(
            "{} événement(s) pour {} {:?} ({} -> {})",
            events.len(),
            req.kind.name(),
            req.resource,
            req.start,
            req.end
        );
        let ics = ics::build(&events, &req.name, &req.colors, note.as_deref());
        (ics, courses)
    })
    .await
    .map_err(|_| upstream("Erreur interne lors de la génération"))?;
    drop(build_permit);

    Ok(CalendarOutput {
        ics: state.budget_body(ics)?,
        stale,
        from_cache,
        oldest_ms,
        courses,
    })
}

/// Bloc prêt, en attendant les autres blocs du calendrier.
struct Gathered {
    held: Held,
    source: BlockSource,
    fetched_at: u64,
    age_ms: u64,
}

enum Held {
    Block(CachedBlock),
    /// Trop gros pour être gardé : relu au moment de construire le calendrier (clé).
    OnDisk(String),
}

/// `get_block`, sans garder en mémoire les gros blocs : sinon, assez de calendriers en attente
/// d'une instance hostile satureraient le serveur.
async fn gather_block(state: Arc<AppState>, t: BlockTarget) -> Result<Gathered, CelcatError> {
    let (key, trusted) = (t.key.clone(), t.instance.trusted);
    let (block, source) = get_block(state.clone(), t).await?;
    let (fetched_at, age_ms) = (block.fetched_at, block.age_ms(fresh_ms(&state)));
    let held = if block.size() <= HELD_BLOCK_BYTES {
        Held::Block(block)
    } else if state.blocks.on_disk(&key, trusted).await {
        Held::OnDisk(key)
    } else if trusted {
        Held::Block(block)
    } else {
        return Err(CelcatError::Busy);
    };
    Ok(Gathered {
        held,
        source,
        fetched_at,
        age_ms,
    })
}

#[derive(Clone)]
struct BlockTarget {
    instance: Instance,
    kind: Kind,
    resource: String,
    start: Date,
    key: String,
}

/// Échec récent (disjoncteur de l'instance ou échec mémorisé de ce bloc) : inutile de réessayer.
async fn recent_failure(state: &AppState, t: &BlockTarget) -> Option<CelcatError> {
    if let Some(e) = state.neg_cache.get(&t.key).await {
        return Some(e);
    }
    state.down_error(&t.instance).await
}

impl AppState {
    /// Corps de réponse décompté du budget mémoire jusqu'à la fin de son envoi : des clients qui
    /// lisent très lentement ne peuvent pas accumuler de gros calendriers.
    fn budget_body(&self, ics: String) -> Result<Bytes, CelcatError> {
        struct Body(String, #[allow(dead_code)] OwnedSemaphorePermit);
        impl AsRef<[u8]> for Body {
            fn as_ref(&self) -> &[u8] {
                self.0.as_bytes()
            }
        }
        let kib = u32::try_from(ics.len() / 1024 + 1).map_err(|_| CelcatError::Busy)?;
        let permit = self
            .body_kib
            .clone()
            .try_acquire_many_owned(kib)
            .map_err(|_| CelcatError::Busy)?;
        Ok(Bytes::from_owner(Body(ics, permit)))
    }

    /// Erreur à renvoyer si l'instance vient d'être injoignable (disjoncteur).
    pub async fn down_error(&self, instance: &Instance) -> Option<CelcatError> {
        self.celcat_down
            .contains_key(&instance.base_url)
            .then(|| CelcatError::Unreachable(MSG_DOWN.into()))
    }
}

/// Renvoie le bloc depuis le cache (en le rafraîchissant en arrière-plan s'il est périmé), ou, s'il
/// n'y a rien en cache, le récupère chez Celcat.
async fn get_block(
    state: Arc<AppState>,
    t: BlockTarget,
) -> Result<(CachedBlock, BlockSource), CelcatError> {
    let trusted = t.instance.trusted;
    if let Some(b) = state.blocks.get(&t.key, trusted).await {
        return Ok(serve_cached(&state, &t, b).await);
    }
    if let Some(e) = recent_failure(&state, &t).await {
        return Err(e);
    }

    // Une seule requête vers Celcat par bloc, les requêtes simultanées attendent son résultat.
    let lock = state.locks.get(&t.key);
    let _guard = lock.lock().await;

    if let Some(b) = state.blocks.get(&t.key, trusted).await {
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
        return (b, BlockSource::Cache);
    }
    let down = state.celcat_down.contains_key(&t.instance.base_url);
    if !down && !state.neg_cache.contains_key(&t.key) {
        spawn_refresh(state, t);
    }
    if age > fresh.saturating_mul(2) {
        let reason = match state.refresh_failed.get(&t.key).await {
            Some(r) => Some(r),
            None => down.then(|| MSG_DOWN.to_string()),
        };
        if let Some(reason) = reason {
            return (b, BlockSource::Stale(reason));
        }
    }
    (b, BlockSource::Cache)
}

struct RefreshGuard {
    state: Arc<AppState>,
    key: String,
}

impl Drop for RefreshGuard {
    fn drop(&mut self) {
        let mut set = self
            .state
            .refreshing
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        set.remove(&self.key);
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
    let (state, t) = (state.clone(), t.clone());
    tokio::spawn(async move {
        let _guard = RefreshGuard {
            state: state.clone(),
            key: t.key.clone(),
        };
        let lock = state.locks.get(&t.key);
        let _lock = lock.lock().await;
        let Some(cached) = state.blocks.get(&t.key, t.instance.trusted).await else {
            return;
        };
        let fresh = fresh_ms(&state);
        if cached.age_ms(fresh) < fresh || recent_failure(&state, &t).await.is_some() {
            return; // déjà rafraîchi entre-temps, ou Celcat vient d'échouer
        }
        if let Err(e) = fetch_and_store(&state, &t, Some(&cached)).await {
            warn!(
                "Rafraîchissement du bloc {} de {:?} impossible: {e}",
                t.start, t.resource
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
        let _permit = Permit::acquire(state, &t.instance).await?;
        let mut outcome = fetch_block(state, t).await;
        // Un seul nouvel essai, et seulement quand il n'y a rien d'autre à servir.
        if cached.is_none() && matches!(outcome, Err(CelcatError::Upstream(_))) {
            tokio::time::sleep(Duration::from_millis(500)).await;
            outcome = fetch_block(state, t).await;
        }
        tokio::time::sleep(state.config.request_sleep).await;
        outcome
    };

    let trusted = t.instance.trusted;
    match outcome {
        Ok(block) => {
            // Celcat a répondu correctement : plus d'échec à mémoriser.
            state.celcat_down.invalidate(&t.instance.base_url).await;
            state.neg_cache.invalidate(&t.key).await;
            state.refresh_failed.invalidate(&t.key).await;

            // Garde-fou : un bloc qui passe soudainement de N cours à zéro ressemble plus à une panne
            // côté Celcat qu'à une vraie annulation. On garde l'ancienne version tant que ça n'a pas
            // été confirmé pendant `empty_confirm_seconds`.
            if let Some(old) = cached
                && block.courses == 0
                && old.courses > 0
            {
                let since = state
                    .empty_since
                    .get_with(t.key.clone(), async { now_ms() })
                    .await;
                let window = state.config.empty_confirm_seconds.saturating_mul(1000);
                if now_ms().saturating_sub(since) < window {
                    warn!(
                        "Bloc {} de {:?} soudainement vide, ancienne version conservée",
                        t.start, t.resource
                    );
                    // Celcat a répondu : on date l'ancienne version d'aujourd'hui pour ne pas
                    // le solliciter à chaque requête pendant la fenêtre de confirmation.
                    let kept = old.dated_now();
                    state.blocks.put(&t.key, kept.clone(), true, trusted).await;
                    return Ok(kept);
                }
            }
            state.empty_since.invalidate(&t.key).await;
            let had_events = cached.is_some_and(|c| c.count > 0);
            state
                .blocks
                .put(&t.key, block.clone(), had_events, trusted)
                .await;
            Ok(block)
        }
        Err(e) => {
            state.note_failure(&t.instance, &e).await;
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

impl AppState {
    /// Le disjoncteur ne concerne que la santé de l'instance, pas l'échec d'une ressource.
    pub async fn note_failure(&self, instance: &Instance, e: &CelcatError) {
        if matches!(e, CelcatError::Unreachable(_)) {
            self.celcat_down.insert(instance.base_url.clone(), ()).await;
        }
    }
}

/// Droit d'appeler Celcat. Les instances hors liste de confiance se partagent la moitié des places
/// et ont chacune un quota : elles ne peuvent ni bloquer les autres, ni transformer ce serveur en
/// relais de requêtes en masse.
struct Permit<'a> {
    _shared: Option<SemaphorePermit<'a>>,
    _slot: SemaphorePermit<'a>,
}

impl<'a> Permit<'a> {
    async fn acquire(state: &'a AppState, instance: &Instance) -> Result<Self, CelcatError> {
        let stopping = |_| upstream("Service en cours d'arrêt");
        let mut shared = None;
        if !instance.trusted {
            let counter = state
                .instance_rate
                .get_with(instance.base_url.clone(), async {
                    Arc::new(AtomicU32::new(0))
                })
                .await;
            if counter.fetch_add(1, Ordering::Relaxed) >= state.config.instance_rate_per_minute {
                return Err(CelcatError::Busy);
            }
            shared = Some(state.public_sem.acquire().await.map_err(stopping)?);
        }
        Ok(Permit {
            _shared: shared,
            _slot: state.fetch_sem.acquire().await.map_err(stopping)?,
        })
    }
}

/// Lit le corps de la réponse en refusant de dépasser `MAX_BODY_BYTES`.
async fn read_limited(mut resp: reqwest::Response) -> Result<Vec<u8>, CelcatError> {
    let mut buf = Vec::new();
    loop {
        match resp.chunk().await {
            Ok(Some(chunk)) if buf.len() + chunk.len() <= MAX_BODY_BYTES => {
                buf.extend_from_slice(&chunk);
            }
            Ok(Some(_)) => return Err(upstream("Réponse Celcat trop volumineuse")),
            Ok(None) => return Ok(buf),
            Err(e) => return Err(request_error(e)),
        }
    }
}

fn request_error(e: reqwest::Error) -> CelcatError {
    // Le détail (qui contient l'URL) reste dans les logs.
    warn!("Requête Celcat échouée: {e}");
    if e.is_timeout() {
        CelcatError::Unreachable("Celcat n'a pas répondu à temps".into())
    } else if e.is_connect() {
        CelcatError::Unreachable(MSG_DOWN.into())
    } else {
        upstream("Échec de la requête vers Celcat")
    }
}

/// Envoie la requête et renvoie le corps (sans BOM). Le temps de réponse va dans les statistiques.
async fn send(state: &AppState, req: reqwest::RequestBuilder) -> Result<Vec<u8>, CelcatError> {
    let started = Instant::now();
    let result = async {
        let resp = req.send().await.map_err(request_error)?;
        let status = resp.status();
        if status.is_redirection() || matches!(status.as_u16(), 401 | 403) {
            return Err(upstream(
                "Celcat a refusé l'accès : cet emploi du temps n'est pas public.",
            ));
        }
        if !status.is_success() {
            return Err(CelcatError::Upstream(format!(
                "Erreur Celcat (statut {})",
                status.as_u16()
            )));
        }
        let body = read_limited(resp).await?;
        Ok(match body.strip_prefix(b"\xEF\xBB\xBF") {
            Some(rest) => rest.to_vec(),
            None => body,
        })
    }
    .await;
    state.stats.celcat(result.is_ok(), started.elapsed());
    result
}

async fn fetch_block(state: &AppState, t: &BlockTarget) -> Result<CachedBlock, CelcatError> {
    let base = &t.instance.base_url;
    let encode = |s: &str| {
        percent_encoding::utf8_percent_encode(s, percent_encoding::NON_ALPHANUMERIC).to_string()
    };
    let resource = encode(&t.resource);
    let form = format!(
        "start={}&end={}&resType={}&calView=agendaWeek&federationIds%5B%5D={resource}&colourScheme=3",
        t.start,
        add_days(t.start, BLOCK_DAYS),
        t.kind.code(),
    );
    let origin = base.split("/calendar").next().unwrap_or(base);
    let req = state
        .http_client
        .post(format!("{base}/Home/GetCalendarData"))
        .header("Accept", "application/json, text/javascript, */*; q=0.01")
        .header("X-Requested-With", "XMLHttpRequest")
        .header("Origin", origin)
        .header(
            "Referer",
            format!(
                "{base}/cal?vt=agendaWeek&et={}&fid0={resource}",
                t.kind.name()
            ),
        )
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(form);
    let body = send(state, req).await?;
    // Un JSON déplié prend beaucoup de place : peu de lectures à la fois.
    let _permit = state.build_sem.acquire().await;
    let events = parse_events(&body).ok_or_else(|| {
        // « Aucun cours » se traduit par `[]` : tout le reste est anormal.
        upstream("Réponse Celcat inattendue (cet emploi du temps est-il public ?)")
    })?;
    let block = CachedBlock::new(&events);
    if block.size() > MAX_BLOCK_BYTES {
        return Err(upstream("Réponse Celcat trop volumineuse"));
    }
    Ok(block)
}

/// Groupe, salle ou matière proposé par la recherche.
#[derive(Clone, Serialize)]
pub struct Resource {
    /// Identifiant exact (des espaces finaux peuvent être significatifs).
    pub id: String,
    pub label: String,
    pub dept: Option<String>,
}

#[derive(Deserialize)]
struct RawResource {
    #[serde(default, deserialize_with = "text")]
    id: String,
    #[serde(default, deserialize_with = "text")]
    dept: String,
}

#[derive(Deserialize)]
struct RawPage {
    #[serde(default)]
    total: u64,
    results: Vec<RawResource>,
}

/// Une page de la liste de ressources Celcat : (total, éléments utilisables).
async fn fetch_resource_page(
    state: &AppState,
    instance: &Instance,
    kind: Kind,
    term: &str,
    page_size: u32,
    page: u64,
) -> Result<(u64, Vec<Resource>), CelcatError> {
    let _permit = Permit::acquire(state, instance).await?;
    let mut url = reqwest::Url::parse(&format!("{}/Home/ReadResourceListItems", instance.base_url))
        .map_err(|_| upstream("base_url invalide"))?;
    url.query_pairs_mut()
        .append_pair("searchTerm", term)
        .append_pair("pageSize", &page_size.to_string())
        .append_pair("pageNumber", &page.to_string())
        .append_pair("resType", kind.code());
    let req = state
        .http_client
        .get(url)
        .header("Accept", "application/json");
    let body = send(state, req).await?;
    let raw: RawPage = serde_json::from_slice(&body)
        .map_err(|_| upstream("Réponse Celcat inattendue (cette instance est-elle publique ?)"))?;
    let items: Vec<Resource> = raw
        .results
        .into_iter()
        .filter(|r| !r.id.trim().is_empty() && r.id.len() <= 600)
        .take(page_size as usize)
        .map(|r| Resource {
            label: r.id.trim().to_string(),
            dept: Some(r.dept.trim().chars().take(200).collect())
                .filter(|d: &String| !d.is_empty()),
            id: r.id,
        })
        .collect();
    Ok((raw.total.max(items.len() as u64), items))
}

pub async fn search_resources(
    state: &AppState,
    instance: &Instance,
    kind: Kind,
    query: &str,
) -> Result<Vec<Resource>, CelcatError> {
    Ok(fetch_resource_page(state, instance, kind, query, 30, 1)
        .await?
        .1)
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
/// (le terme `_` sert de joker).
pub async fn sample_page(
    state: &AppState,
    instance: &Instance,
    kind: Kind,
) -> Result<Vec<Resource>, CelcatError> {
    let page = |n| fetch_resource_page(state, instance, kind, "_", SAMPLE_PAGE_SIZE, n);
    let (total, first) = page(1).await?;
    let chosen = random_u64() % total.div_ceil(u64::from(SAMPLE_PAGE_SIZE)).max(1) + 1;
    if chosen == 1 {
        return Ok(first);
    }
    Ok(page(chosen).await?.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_are_aligned() {
        let (a, b) = (
            block_start_for(date(2026, 9, 1)),
            block_start_for(date(2026, 9, 10)),
        );
        assert_eq!(days_between(date(1970, 1, 1), a) % BLOCK_DAYS, 0);
        assert!(b >= a && days_between(a, b) % BLOCK_DAYS == 0);
        assert!(block_start_for(date(1969, 12, 31)) < date(1970, 1, 1));
    }
}
