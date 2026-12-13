use axum::{
    extract::{ConnectInfo, DefaultBodyLimit, Query, Request, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    routing::{get, post},
    Router,
};
use chrono::{Duration, NaiveDate, Utc};
use chrono_tz::Europe::Paris;
use moka::future::Cache;
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use store::{BlockStore, KeyLocks};
use token::TokenKey;
use tokio::net::TcpListener;
use tokio::sync::Semaphore;
use tower_http::cors::{Any, CorsLayer};
use tracing::{error, info, warn};

mod celcat;
mod store;
mod token;

/// Taille maximale du corps de `POST /token` (un cookie fait quelques centaines d'octets).
const TOKEN_BODY_LIMIT: usize = 8 * 1024;
/// Longueur maximale d'un cookie accepté par `POST /token`.
const MAX_COOKIE_LEN: usize = 4096;

#[derive(Deserialize, Clone)]
pub struct Config {
    #[serde(default = "default_base_url")]
    pub celcat_base_url: String,
    pub celcat_cookie: Option<String>,
    pub celcat_default_group: Option<String>,
    #[serde(default = "default_range_days")]
    pub default_range_days: i64,
    #[serde(default)]
    pub default_past_days: i64,
    #[serde(default = "default_max_range")]
    pub max_range_days: i64,
    #[serde(default = "default_sleep")]
    pub request_sleep_seconds: f32,
    #[serde(default = "default_timeout")]
    pub request_timeout_seconds: u64,
    /// Durée pendant laquelle une donnée Celcat est considérée comme fraîche.
    #[serde(default = "default_cache_ttl")]
    pub cache_ttl_seconds: u64,
    /// Durée pendant laquelle une donnée périmée reste utilisable si Celcat est injoignable.
    #[serde(default = "default_stale_ttl")]
    pub stale_ttl_seconds: u64,
    /// Délai pendant lequel un bloc devenu soudainement vide est ignoré (protection contre les pannes).
    #[serde(default = "default_empty_confirm")]
    pub empty_confirm_seconds: u64,
    /// Dossier du cache disque (vide = cache en mémoire uniquement).
    pub cache_dir: Option<String>,
    /// Nombre maximal de fichiers dans le cache disque (les plus anciens sont supprimés).
    #[serde(default = "default_disk_max_files")]
    pub disk_cache_max_files: usize,
    /// Budget (en Mo) du cache mémoire des blocs.
    #[serde(default = "default_mem_cache_mb")]
    pub mem_cache_mb: u64,
    /// Nombre maximal de requêtes simultanées vers Celcat (toutes requêtes confondues).
    #[serde(default = "default_parallel_fetches")]
    pub max_parallel_fetches: usize,
    /// Nombre maximal de requêtes entrantes traitées en même temps.
    #[serde(default = "default_concurrent_requests")]
    pub max_concurrent_requests: usize,
    /// Recherches de ressources autorisées par minute et par IP (cache non compris).
    #[serde(default = "default_resources_rate")]
    pub resources_rate_per_minute: u32,
    /// Adresse d'écoute.
    #[serde(default = "default_bind_addr")]
    pub bind_addr: String,
    /// Hôtes autorisés pour `base_url`, séparés par des virgules (vide = tous les hôtes publics).
    pub allowed_base_hosts: Option<String>,
    #[serde(default = "default_cors")]
    pub cors_origins: String,
    /// Clé de 32 octets (hex ou base64) qui chiffre les jetons de cookie (`POST /token`). Absente = jetons désactivés.
    pub token_secret: Option<String>,
}

fn default_base_url() -> String {
    "https://celcat.u-bordeaux.fr/calendar".into()
}
fn default_range_days() -> i64 {
    90
}
fn default_max_range() -> i64 {
    400
}
fn default_sleep() -> f32 {
    0.2
}
fn default_timeout() -> u64 {
    20
}
fn default_cache_ttl() -> u64 {
    300
}
fn default_stale_ttl() -> u64 {
    30 * 24 * 3600
}
fn default_empty_confirm() -> u64 {
    3600
}
fn default_disk_max_files() -> usize {
    50_000
}
fn default_mem_cache_mb() -> u64 {
    64
}
fn default_parallel_fetches() -> usize {
    6
}
fn default_concurrent_requests() -> usize {
    256
}
fn default_resources_rate() -> u32 {
    // Large : de nombreux étudiants partagent la même IP (NAT du campus).
    120
}
fn default_bind_addr() -> String {
    "0.0.0.0:8000".into()
}
/// Plafond absolu de la période demandée (jours), quelle que soit la configuration.
const MAX_RANGE_CAP_DAYS: i64 = 366;

fn default_cors() -> String {
    "*".into()
}

impl Config {
    /// Vérifie et borne les valeurs qui feraient paniquer ou bloquer le serveur plus tard.
    fn validate(&mut self) -> anyhow::Result<()> {
        if self.max_range_days < 1 {
            anyhow::bail!("MAX_RANGE_DAYS doit être supérieur ou égal à 1");
        }
        self.max_range_days = self.max_range_days.min(MAX_RANGE_CAP_DAYS);
        self.request_timeout_seconds = self.request_timeout_seconds.clamp(1, 300);
        self.max_parallel_fetches = self.max_parallel_fetches.clamp(1, 100);
        self.max_concurrent_requests = self.max_concurrent_requests.clamp(1, 100_000);
        Ok(())
    }

    /// Pause entre deux requêtes Celcat (`None` si désactivée ou si la valeur est absurde).
    pub fn request_sleep(&self) -> Option<std::time::Duration> {
        let s = self.request_sleep_seconds;
        (s.is_finite() && s > 0.0).then(|| std::time::Duration::from_secs_f32(s.min(10.0)))
    }
}

// L'état partagé entre toutes les requêtes (Thread-safe)
pub struct AppState {
    pub config: Config,
    pub http_client: reqwest::Client,
    /// Événements bruts par bloc de dates. Conservés `stale_ttl` : sert de secours si Celcat tombe.
    pub blocks: BlockStore,
    /// Verrous par bloc pour que deux requêtes simultanées ne sollicitent Celcat qu'une fois.
    pub locks: KeyLocks,
    /// Instances Celcat injoignables (disjoncteur, 60 s).
    pub celcat_down: Cache<String, ()>,
    /// Échecs récents par bloc (30 s) : évite de marteler Celcat et fait échouer vite les files d'attente.
    pub neg_cache: Cache<String, celcat::CelcatError>,
    /// Blocs dont le dernier rafraîchissement a échoué (raison), jusqu'au prochain succès.
    pub refresh_failed: Cache<String, String>,
    /// Blocs en cours de rafraîchissement en arrière-plan.
    pub refreshing: Mutex<HashSet<String>>,
    /// Depuis quand un bloc est revenu vide alors qu'il contenait des cours.
    pub empty_since: Cache<String, u64>,
    /// Résultats de recherche de ressources (1 h).
    pub search_cache: Cache<String, Arc<Vec<Value>>>,
    /// Nombre total de ressources par (instance, type), pour les suggestions (1 h).
    pub total_cache: Cache<String, u64>,
    /// Page de ressources candidates aux suggestions par (instance, type) (10 min).
    pub sample_cache: Cache<String, Arc<Vec<Value>>>,
    /// Requêtes simultanées vers Celcat, tous clients confondus.
    pub fetch_sem: Semaphore,
    /// Requêtes entrantes en cours de traitement.
    pub request_sem: Arc<Semaphore>,
    /// Compteurs de /resources par IP (fenêtre fixe d'une minute).
    pub rate: Cache<String, Arc<AtomicU32>>,
    /// Clé des jetons de cookie (`None` : `/token` répond 503).
    pub token_key: Option<TokenKey>,
}

#[derive(Deserialize)]
struct CalendarQuery {
    resource_type: Option<String>,
    resource_id: Option<String>,
    group: Option<String>,
    start: Option<NaiveDate>,
    end: Option<NaiveDate>,
    /// Fenêtre glissante : nombre de jours avant aujourd'hui (utilisé si `start` est absent).
    past_days: Option<i64>,
    /// Fenêtre glissante : nombre de jours après aujourd'hui (utilisé si `end` est absent).
    future_days: Option<i64>,
    base_url: Option<String>,
    /// Obsolète (le cookie apparaît en clair dans l'URL), conservé pour les abonnements existants :
    /// préférer `token`, obtenu via `POST /token`.
    cookie: Option<String>,
    /// Cookie de session chiffré par `POST /token`, lié au `base_url`.
    token: Option<String>,
    calendar_name: Option<String>,
    #[serde(default = "default_disposition")]
    disposition: String,
    /// Accepté pour compatibilité, ignoré : le cache ne peut pas être contourné.
    #[serde(default, rename = "no_cache")]
    _no_cache: bool,
    colors: Option<String>,
}

fn default_disposition() -> String {
    "inline".into()
}

#[derive(Deserialize)]
struct ResourcesQuery {
    resource_type: Option<String>,
    q: Option<String>,
    base_url: Option<String>,
}

#[derive(Deserialize)]
struct SampleQuery {
    resource_type: Option<String>,
    base_url: Option<String>,
    count: Option<usize>,
}

type HttpError = (StatusCode, String);

/// Réponse d'erreur déjà construite (avec ses en-têtes) ; boîtée pour garder le `Result` léger.
struct ApiError(Box<Response>);

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        *self.0
    }
}

/// Résolveur DNS qui refuse toute adresse non publique : empêche de joindre un réseau interne via
/// un nom de domaine (ou une redirection DNS) que `validate_base_url` ne peut pas voir. Les hôtes
/// de confiance (CELCAT_BASE_URL, ALLOWED_BASE_HOSTS) ne sont pas filtrés.
struct PublicOnlyResolver {
    trusted: HashSet<String>,
}

impl Resolve for PublicOnlyResolver {
    fn resolve(&self, name: Name) -> Resolving {
        let host = normalize_host(name.as_str());
        let trusted = self.trusted.contains(&host);
        Box::pin(async move {
            let addrs: Vec<SocketAddr> =
                tokio::net::lookup_host((host.as_str(), 0)).await?.collect();
            if addrs.is_empty() || (!trusted && addrs.iter().any(|a| !is_public_ip(a.ip()))) {
                return Err("adresse non autorisée".into());
            }
            Ok(Box::new(addrs.into_iter()) as Addrs)
        })
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let _ = dotenvy::dotenv(); // Charge .env si présent (avant les logs : RUST_LOG peut y être défini)

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::from_default_env()
                .add_directive("celcat_to_ics=info".parse()?),
        )
        .init();

    let mut config: Config = envy::from_env()?;
    config.validate()?;

    let http_client = build_http_client(&config)?;

    let cache_dir = config
        .cache_dir
        .as_deref()
        .map(str::trim)
        .filter(|d| !d.is_empty())
        .map(std::path::PathBuf::from);
    let blocks = BlockStore::new(
        cache_dir,
        config.stale_ttl_seconds.max(config.cache_ttl_seconds),
        config.disk_cache_max_files,
        config.mem_cache_mb.saturating_mul(1024 * 1024),
    )
    .await;
    info!(
        "Cache : frais {} s, secours {} j, disque {}",
        config.cache_ttl_seconds,
        config.stale_ttl_seconds / 86_400,
        if blocks.disk_enabled() {
            "activé"
        } else {
            "désactivé (CACHE_DIR non défini)"
        }
    );

    let token_key = match config.token_secret.as_deref().map(str::trim) {
        Some(secret) if !secret.is_empty() => {
            Some(TokenKey::parse(secret).map_err(anyhow::Error::msg)?)
        }
        _ => None,
    };
    if token_key.is_none() {
        warn!("TOKEN_SECRET non défini : l'option « cookie de session » par jeton est désactivée");
    }
    let secs = std::time::Duration::from_secs;
    let state = build_state(config.clone(), http_client, blocks, token_key);

    // Purge périodique du cache disque (fichiers expirés, orphelins, excédent).
    {
        let state = state.clone();
        tokio::spawn(async move {
            let mut tick =
                tokio::time::interval_at(tokio::time::Instant::now() + secs(3_600), secs(3_600));
            loop {
                tick.tick().await;
                state.blocks.purge_disk().await;
            }
        });
    }

    let app = build_router(state.clone(), &config);

    let addr = config.bind_addr.trim().to_string();
    let listener = TcpListener::bind(&addr).await?;
    info!("Serveur démarré sur http://{}", addr);

    // Arrêt borné : Docker envoie SIGKILL après 10 s, on abandonne les connexions lentes avant.
    let stop = Arc::new(tokio::sync::Notify::new());
    let stop_rx = stop.clone();
    let server = axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async move { stop_rx.notified().await });
    let server = std::future::IntoFuture::into_future(server);
    tokio::pin!(server);
    tokio::select! {
        r = &mut server => r?,
        _ = async {
            shutdown_signal().await;
            stop.notify_one();
            tokio::time::sleep(secs(8)).await;
        } => warn!("Arrêt forcé : des connexions étaient encore ouvertes"),
    }

    Ok(())
}

/// Client HTTP vers Celcat : sans redirection, et dont le résolveur DNS refuse les adresses non publiques.
fn build_http_client(config: &Config) -> anyhow::Result<reqwest::Client> {
    let mut trusted: HashSet<String> = config
        .allowed_base_hosts
        .as_deref()
        .unwrap_or("")
        .split(',')
        .map(normalize_host)
        .collect();
    if let Some(h) = reqwest::Url::parse(config.celcat_base_url.trim())
        .ok()
        .and_then(|u| u.host_str().map(normalize_host))
    {
        trusted.insert(h);
    }
    trusted.remove("");

    Ok(reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(
            config.request_timeout_seconds,
        ))
        .connect_timeout(std::time::Duration::from_secs(5))
        .redirect(reqwest::redirect::Policy::none())
        .dns_resolver(Arc::new(PublicOnlyResolver { trusted }))
        .build()?)
}

fn build_state(
    config: Config,
    http_client: reqwest::Client,
    blocks: BlockStore,
    token_key: Option<TokenKey>,
) -> Arc<AppState> {
    let secs = std::time::Duration::from_secs;
    Arc::new(AppState {
        fetch_sem: Semaphore::new(config.max_parallel_fetches),
        request_sem: Arc::new(Semaphore::new(config.max_concurrent_requests)),
        config,
        http_client,
        blocks,
        locks: KeyLocks::default(),
        celcat_down: Cache::builder()
            .max_capacity(10_000)
            .time_to_live(secs(60))
            .build(),
        neg_cache: Cache::builder()
            .max_capacity(20_000)
            .time_to_live(secs(30))
            .build(),
        refresh_failed: Cache::builder()
            .max_capacity(20_000)
            .time_to_live(secs(3_600))
            .build(),
        refreshing: Mutex::new(HashSet::new()),
        empty_since: Cache::builder()
            .max_capacity(5_000)
            .time_to_live(secs(86_400))
            .build(),
        search_cache: Cache::builder()
            .max_capacity(2_000)
            .time_to_live(secs(3_600))
            .build(),
        total_cache: Cache::builder()
            .max_capacity(2_000)
            .time_to_live(secs(3_600))
            .build(),
        sample_cache: Cache::builder()
            .max_capacity(2_000)
            .time_to_live(secs(600))
            .build(),
        rate: Cache::builder()
            .max_capacity(50_000)
            .time_to_live(secs(60))
            .build(),
        token_key,
    })
}

fn build_router(state: Arc<AppState>, config: &Config) -> Router {
    let cors = if config.cors_origins.trim() == "*" {
        CorsLayer::new()
            .allow_origin(Any)
            .allow_methods(Any)
            .allow_headers(Any)
    } else {
        let origins: Vec<HeaderValue> = config
            .cors_origins
            .split(',')
            .filter_map(|o| o.trim().parse().ok())
            .collect();
        CorsLayer::new()
            .allow_origin(origins)
            .allow_methods(Any)
            .allow_headers(Any)
    };
    let cors = cors.expose_headers([
        header::HeaderName::from_static("x-cache"),
        header::HeaderName::from_static("x-data-age"),
    ]);

    // Les routes qui sollicitent Celcat ont un délai maximal et partagent une limite globale de
    // requêtes simultanées (pas de limite par IP sur le calendrier : tout un campus peut passer par une seule IP).
    let api = Router::new()
        .route(
            "/calendar.ics",
            get(calendar_handler).layer(axum::middleware::from_fn(calendar_deadline)),
        )
        .route(
            "/resources",
            get(resources_handler).layer(axum::middleware::from_fn(resources_deadline)),
        )
        .route(
            "/resources/sample",
            get(sample_handler).layer(axum::middleware::from_fn(resources_deadline)),
        )
        .route(
            "/token",
            post(token_handler).layer(DefaultBodyLimit::max(TOKEN_BODY_LIMIT)),
        )
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            limit_concurrency,
        ));

    Router::new()
        .route("/", get(root_handler))
        .route("/health", get(health_handler))
        .merge(api)
        // L'API (et les liens ICS, qui peuvent contenir un cookie) ne doit pas être indexée. Pas de
        // `Disallow` dans un robots.txt : Google Agenda le respecte et refuserait les abonnements.
        .layer(axum::middleware::map_response(common_headers))
        .layer(cors)
        .with_state(state)
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let term = async {
        if let Ok(mut s) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            s.recv().await;
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! { _ = ctrl_c => {}, _ = term => {} }
    info!("Arrêt du serveur");
}

async fn common_headers(mut res: Response) -> Response {
    res.headers_mut().insert(
        "x-robots-tag",
        HeaderValue::from_static("noindex, nofollow"),
    );
    // Le cookie peut figurer dans l'URL : ne jamais la transmettre en Referer.
    res.headers_mut().insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    // Indique aux clients (et à leurs abonnements) de ne pas réessayer tout de suite.
    if matches!(
        res.status(),
        StatusCode::BAD_GATEWAY | StatusCode::SERVICE_UNAVAILABLE
    ) && !res.headers().contains_key(header::RETRY_AFTER)
    {
        res.headers_mut()
            .insert(header::RETRY_AFTER, HeaderValue::from_static("300"));
    }
    res
}

async fn with_deadline(secs: u64, req: Request, next: Next) -> Response {
    match tokio::time::timeout(std::time::Duration::from_secs(secs), next.run(req)).await {
        Ok(res) => res,
        Err(_) => (
            StatusCode::GATEWAY_TIMEOUT,
            "Délai dépassé : Celcat met trop de temps à répondre. Réessayez plus tard.",
        )
            .into_response(),
    }
}

async fn calendar_deadline(req: Request, next: Next) -> Response {
    with_deadline(45, req, next).await
}

async fn resources_deadline(req: Request, next: Next) -> Response {
    with_deadline(15, req, next).await
}

async fn limit_concurrency(
    State(state): State<Arc<AppState>>,
    req: Request,
    next: Next,
) -> Response {
    match state.request_sem.clone().try_acquire_owned() {
        Ok(_permit) => next.run(req).await,
        Err(_) => {
            let mut res = (
                StatusCode::SERVICE_UNAVAILABLE,
                "Serveur surchargé, réessayez dans quelques instants.",
            )
                .into_response();
            res.headers_mut()
                .insert(header::RETRY_AFTER, HeaderValue::from_static("5"));
            res
        }
    }
}

async fn root_handler() -> axum::Json<serde_json::Value> {
    axum::Json(serde_json::json!({
        "name": "celcat-to-ics (Rust)",
        "calendar_endpoint": "/calendar.ics",
        "resources_endpoint": "/resources?resource_type=group&q=...",
        "token_endpoint": "POST /token"
    }))
}

async fn health_handler(State(state): State<Arc<AppState>>) -> axum::Json<serde_json::Value> {
    let base = state.config.celcat_base_url.trim().trim_end_matches('/');
    axum::Json(serde_json::json!({
        "status": "ok",
        "cached_blocks": state.blocks.mem_entries(),
        "disk_cache": state.blocks.disk_enabled(),
        "celcat_recently_down": state.celcat_down.get(base).await.is_some(),
    }))
}

/// Minuscules, sans point final (`localhost.` et `localhost` désignent le même hôte).
fn normalize_host(host: &str) -> String {
    host.trim().trim_end_matches('.').to_ascii_lowercase()
}

fn v4_from_segments(hi: u16, lo: u16) -> Ipv4Addr {
    Ipv4Addr::new((hi >> 8) as u8, hi as u8, (lo >> 8) as u8, lo as u8)
}

fn is_public_v4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    !(o[0] == 0                                      // 0.0.0.0/8
        || o[0] == 10                                // privé
        || (o[0] == 100 && (o[1] & 0xc0) == 64)      // CGNAT 100.64.0.0/10
        || o[0] == 127                               // loopback
        || (o[0] == 169 && o[1] == 254)              // link-local
        || (o[0] == 172 && (o[1] & 0xf0) == 16)      // privé
        || (o[0] == 192 && o[1] == 0 && o[2] == 0)   // 192.0.0.0/24
        || (o[0] == 192 && o[1] == 0 && o[2] == 2)   // documentation
        || (o[0] == 192 && o[1] == 88 && o[2] == 99) // relais 6to4
        || (o[0] == 192 && o[1] == 168)              // privé
        || (o[0] == 198 && (o[1] & 0xfe) == 18)      // benchmark
        || (o[0] == 198 && o[1] == 51 && o[2] == 100)// documentation
        || (o[0] == 203 && o[1] == 0 && o[2] == 113) // documentation
        || o[0] >= 224) // multicast, réservé, broadcast
}

fn is_public_v6(ip: Ipv6Addr) -> bool {
    let s = ip.segments();
    if ip.is_unspecified() || ip.is_loopback() || ip.is_multicast() {
        return false;
    }
    if (s[0] & 0xfe00) == 0xfc00 || (s[0] & 0xffc0) == 0xfe80 || (s[0] & 0xffc0) == 0xfec0 {
        return false; // ULA, link-local, site-local
    }
    // IPv4 intégrée : mappée (::ffff:a.b.c.d) ou compatible (::a.b.c.d)
    if s[..5] == [0; 5] && (s[5] == 0xffff || s[5] == 0) {
        return is_public_v4(v4_from_segments(s[6], s[7]));
    }
    // NAT64 64:ff9b::/96 ; 64:ff9b:1::/48 (usage local) est refusé
    if s[0] == 0x64 && s[1] == 0xff9b {
        return s[2] == 0 && s[3..6] == [0; 3] && is_public_v4(v4_from_segments(s[6], s[7]));
    }
    if s[0] == 0x2002 {
        return is_public_v4(v4_from_segments(s[1], s[2])); // 6to4
    }
    if s[0] == 0x2001 && (s[1] == 0 || s[1] == 0xdb8 || (s[1] == 2 && s[2] == 0)) {
        return false; // Teredo, documentation
    }
    if (s[0] == 0x0100 && s[1..4] == [0; 3]) || (s[0] == 0x3fff && (s[1] & 0xf000) == 0) {
        return false; // discard-only, documentation
    }
    true
}

/// `true` si l'adresse est joignable publiquement (ni locale, ni privée, ni réservée).
fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_public_v4(v4),
        IpAddr::V6(v6) => is_public_v6(v6),
    }
}

fn host_and_port(url: &reqwest::Url) -> Option<(String, u16)> {
    Some((
        normalize_host(url.host_str()?),
        url.port_or_known_default()?,
    ))
}

/// Refuse les URL qui permettraient d'utiliser le serveur comme relais vers un réseau interne.
/// L'hôte de `configured` (CELCAT_BASE_URL) est toujours accepté ; avec une liste d'hôtes autorisés,
/// seuls ceux-ci le sont (sur n'importe quel port). Sinon : hôtes publics, ports 80/443 uniquement.
/// (Le résolveur DNS refait la vérification des adresses au moment de la connexion.)
fn validate_base_url(
    base_url: &str,
    allowed: Option<&str>,
    configured: &str,
) -> Result<(), String> {
    let url = reqwest::Url::parse(base_url).map_err(|_| "base_url invalide".to_string())?;
    if url.scheme() != "https" && url.scheme() != "http" {
        return Err("base_url doit être en http(s)".into());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("base_url ne doit pas contenir d'identifiants".into());
    }
    let host = normalize_host(url.host_str().ok_or("base_url sans hôte")?);
    if host.is_empty() {
        return Err("base_url sans hôte".into());
    }

    if let (Some(a), Some(b)) = (
        host_and_port(&url),
        reqwest::Url::parse(configured.trim())
            .ok()
            .as_ref()
            .and_then(host_and_port),
    ) {
        if a == b {
            return Ok(());
        }
    }

    if let Some(list) = allowed.map(str::trim).filter(|l| !l.is_empty()) {
        if !list.split(',').any(|h| normalize_host(h) == host) {
            return Err(format!(
                "Hôte « {} » non autorisé",
                host.chars().take(100).collect::<String>()
            ));
        }
        return Ok(());
    }

    if let Some(port) = url.port() {
        if port != 80 && port != 443 {
            return Err("base_url : seuls les ports 80 et 443 sont autorisés".into());
        }
    }

    let private = match url.host() {
        Some(url::Host::Ipv4(ip)) => !is_public_ip(IpAddr::V4(ip)),
        Some(url::Host::Ipv6(ip)) => !is_public_ip(IpAddr::V6(ip)),
        _ => {
            host == "localhost"
                || [
                    ".localhost",
                    ".local",
                    ".internal",
                    ".lan",
                    ".localdomain",
                    ".home.arpa",
                ]
                .iter()
                .any(|s| host.ends_with(s))
                || !host.contains('.')
        }
    };
    if private {
        return Err("base_url ne peut pas pointer vers un hôte local ou privé".into());
    }
    Ok(())
}

fn resolve_base_url(state: &AppState, param: Option<String>) -> Result<String, HttpError> {
    let base_url = param
        .filter(|b| !b.trim().is_empty())
        .unwrap_or(state.config.celcat_base_url.clone());
    let base_url = base_url.trim().trim_end_matches('/').to_string();
    validate_base_url(
        &base_url,
        state.config.allowed_base_hosts.as_deref(),
        &state.config.celcat_base_url,
    )
    .map_err(|e| (StatusCode::BAD_REQUEST, e))?;
    Ok(base_url)
}

fn parse_resource_type(raw: Option<String>) -> Result<String, HttpError> {
    let res_type = raw.unwrap_or_else(|| "group".into()).trim().to_lowercase();
    if !["group", "module", "room"].contains(&res_type.as_str()) {
        return Err((
            StatusCode::BAD_REQUEST,
            "resource_type invalide (group, module ou room)".into(),
        ));
    }
    Ok(res_type)
}

/// Statut HTTP d'une erreur Celcat. Jamais 401 : certains clients (Apple...) afficheraient une
/// demande d'identifiants ou désactiveraient l'abonnement.
fn celcat_error_response(e: &celcat::CelcatError) -> HttpError {
    let status = match e {
        celcat::CelcatError::Auth(_) | celcat::CelcatError::Upstream(_) => StatusCode::BAD_GATEWAY,
        celcat::CelcatError::Unreachable(_) => StatusCode::SERVICE_UNAVAILABLE,
    };
    (status, e.to_string())
}

/// IP du client : premier élément de `X-Forwarded-For` (reverse proxy), sinon l'adresse de la connexion.
fn client_ip(headers: &HeaderMap, peer: SocketAddr) -> IpAddr {
    headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(',').next())
        .and_then(|s| s.trim().parse::<IpAddr>().ok())
        .unwrap_or(peer.ip())
}

/// Limite par IP (fenêtre fixe d'une minute, `RESOURCES_RATE_PER_MINUTE`) ; `scope` sépare les compteurs.
async fn check_rate(
    state: &AppState,
    scope: &str,
    headers: &HeaderMap,
    peer: SocketAddr,
) -> Result<(), ApiError> {
    let counter = state
        .rate
        .get_with(format!("{}|{}", scope, client_ip(headers, peer)), async {
            Arc::new(AtomicU32::new(0))
        })
        .await;
    if counter.fetch_add(1, Ordering::Relaxed) >= state.config.resources_rate_per_minute {
        let mut res = (
            StatusCode::TOO_MANY_REQUESTS,
            "Trop de requêtes, réessayez dans une minute.",
        )
            .into_response();
        res.headers_mut()
            .insert(header::RETRY_AFTER, HeaderValue::from_static("60"));
        return Err(ApiError(Box::new(res)));
    }
    Ok(())
}

#[derive(Deserialize)]
struct TokenRequest {
    cookie: String,
    base_url: Option<String>,
}

/// `POST /token` : chiffre un cookie de session pour qu'il n'apparaisse pas en clair dans l'URL du
/// calendrier. Ni le cookie ni le jeton ne sont jamais journalisés.
async fn token_handler(
    State(state): State<Arc<AppState>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Result<axum::Json<TokenRequest>, axum::extract::rejection::JsonRejection>,
) -> Result<Response, ApiError> {
    let plain = |e: HttpError| ApiError(Box::new(e.into_response()));
    let Some(key) = state.token_key.as_ref() else {
        return Err(plain((
            StatusCode::SERVICE_UNAVAILABLE,
            "Les jetons de cookie ne sont pas activés sur ce serveur (TOKEN_SECRET non défini)"
                .into(),
        )));
    };
    check_rate(&state, "token", &headers, peer).await?;
    let axum::Json(req) = body.map_err(|e| {
        plain((
            e.status(),
            "Corps JSON invalide (attendu : {\"cookie\": \"...\", \"base_url\": \"...\"})".into(),
        ))
    })?;
    let cookie = req.cookie.trim();
    if cookie.is_empty() {
        return Err(plain((StatusCode::BAD_REQUEST, "cookie est requis".into())));
    }
    if cookie.len() > MAX_COOKIE_LEN {
        return Err(plain((StatusCode::BAD_REQUEST, "cookie trop long".into())));
    }
    let base_url = resolve_base_url(&state, req.base_url).map_err(plain)?;
    let token = key.seal(cookie, &base_url).map_err(|_| {
        plain((
            StatusCode::INTERNAL_SERVER_ERROR,
            "Impossible de créer le jeton".into(),
        ))
    })?;
    let mut res = axum::Json(serde_json::json!({ "token": token })).into_response();
    res.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(res)
}

async fn resources_handler(
    State(state): State<Arc<AppState>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(params): Query<ResourcesQuery>,
) -> Result<axum::Json<Value>, ApiError> {
    let plain = |e: HttpError| ApiError(Box::new(e.into_response()));
    let res_type = parse_resource_type(params.resource_type).map_err(plain)?;
    let base_url = resolve_base_url(&state, params.base_url).map_err(plain)?;
    let q = params.q.unwrap_or_default().trim().to_string();
    if q.chars().count() < 2 {
        return Ok(axum::Json(serde_json::json!({ "results": [] })));
    }
    if q.chars().count() > 100 {
        return Err(plain((
            StatusCode::BAD_REQUEST,
            "Recherche trop longue".into(),
        )));
    }

    let key = format!("{}|{}|{}", base_url, res_type, q.to_lowercase());
    if let Some(r) = state.search_cache.get(&key).await {
        return Ok(axum::Json(serde_json::json!({ "results": r.as_ref() })));
    }

    // Seules les recherches qui sollicitent Celcat sont limitées par IP.
    check_rate(&state, "resources", &headers, peer).await?;
    if state.celcat_down.get(&base_url).await.is_some() {
        return Err(plain((
            StatusCode::SERVICE_UNAVAILABLE,
            "Celcat est momentanément injoignable".into(),
        )));
    }

    // Les recherches identiques simultanées ne font qu'un seul appel à Celcat.
    let results = state
        .search_cache
        .try_get_with(key, async {
            celcat::search_resources(&state, &base_url, &res_type, &q)
                .await
                .map(Arc::new)
        })
        .await
        .map_err(|e| {
            warn!("Recherche Celcat impossible: {}", e);
            if matches!(*e, celcat::CelcatError::Unreachable(_)) {
                let state = state.clone();
                let base_url = base_url.clone();
                tokio::spawn(async move { state.celcat_down.insert(base_url, ()).await });
            }
            plain(celcat_error_response(&e))
        })?;
    Ok(axum::Json(
        serde_json::json!({ "results": results.as_ref() }),
    ))
}

/// `GET /resources/sample` : quelques ressources au hasard de l'instance, pour les suggestions.
async fn sample_handler(
    State(state): State<Arc<AppState>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(params): Query<SampleQuery>,
) -> Result<axum::Json<Value>, ApiError> {
    let plain = |e: HttpError| ApiError(Box::new(e.into_response()));
    let res_type = parse_resource_type(params.resource_type).map_err(plain)?;
    let base_url = resolve_base_url(&state, params.base_url).map_err(plain)?;
    let count = params.count.unwrap_or(3).clamp(1, 6);
    let key = format!("{}|{}", base_url, res_type);

    let candidates = match state.sample_cache.get(&key).await {
        Some(c) => c,
        None => {
            check_rate(&state, "resources", &headers, peer).await?;
            if state.celcat_down.get(&base_url).await.is_some() {
                return Err(plain((
                    StatusCode::SERVICE_UNAVAILABLE,
                    "Celcat est momentanément injoignable".into(),
                )));
            }
            state
                .sample_cache
                .try_get_with(key, async {
                    celcat::sample_page(&state, &base_url, &res_type)
                        .await
                        .map(Arc::new)
                })
                .await
                .map_err(|e| {
                    warn!("Échantillon Celcat impossible: {}", e);
                    if matches!(*e, celcat::CelcatError::Unreachable(_)) {
                        let state = state.clone();
                        let base_url = base_url.clone();
                        tokio::spawn(async move { state.celcat_down.insert(base_url, ()).await });
                    }
                    plain(celcat_error_response(&e))
                })?
        }
    };

    // Mélange partiel (Fisher-Yates) : `count` éléments distincts.
    let mut pool: Vec<&Value> = candidates.iter().collect();
    let n = count.min(pool.len());
    for i in 0..n {
        let j = i + (celcat::random_u64() as usize) % (pool.len() - i);
        pool.swap(i, j);
    }
    pool.truncate(n);
    Ok(axum::Json(serde_json::json!({ "results": pool })))
}

fn valid_date(d: NaiveDate) -> bool {
    (2000..=2100).contains(&chrono::Datelike::year(&d))
}

#[derive(Clone, Copy)]
struct RangeLimits {
    default_past: i64,
    default_range: i64,
    max_range: i64,
}

/// Calcule la période demandée. `max_range` doit être ≥ 0.
fn compute_range(
    today: NaiveDate,
    start: Option<NaiveDate>,
    end: Option<NaiveDate>,
    past_days: Option<i64>,
    future_days: Option<i64>,
    limits: RangeLimits,
) -> Result<(NaiveDate, NaiveDate), String> {
    let RangeLimits {
        default_past,
        default_range,
        max_range,
    } = limits;
    let start_explicit = start.is_some();
    let start = match (start, past_days) {
        (Some(s), _) => s,
        (None, Some(d)) => today - Duration::days(d.clamp(0, max_range)),
        (None, None) => today - Duration::days(default_past.clamp(0, max_range)),
    };
    if !valid_date(start) {
        return Err("start doit être entre 2000 et 2100".into());
    }
    let end = match (end, future_days) {
        (Some(e), _) => e,
        (None, Some(d)) => today + Duration::days(d.clamp(0, max_range)),
        // `start` explicite : la période par défaut part de `start` (et ne dépasse jamais la durée maximale).
        (None, None) if start_explicit => start + Duration::days(default_range.clamp(0, max_range)),
        (None, None) => start.max(today) + Duration::days(default_range.clamp(0, max_range)),
    };
    if !valid_date(end) {
        return Err("end doit être entre 2000 et 2100".into());
    }
    if end < start {
        return Err("end doit être postérieur ou égal à start".into());
    }
    if (end - start).num_days() > max_range {
        return Err(format!("Période trop longue (maximum {} jours)", max_range));
    }
    Ok((start, end))
}

async fn calendar_handler(
    State(state): State<Arc<AppState>>,
    req_headers: HeaderMap,
    Query(params): Query<CalendarQuery>,
) -> Result<Response, HttpError> {
    let res_type = parse_resource_type(params.resource_type)?;

    let default_id = if res_type == "group" {
        state.config.celcat_default_group.clone()
    } else {
        None
    };
    let res_id = params
        .resource_id
        .or(params.group)
        .or(default_id)
        .unwrap_or_default();
    // Les identifiants Celcat peuvent contenir des espaces significatifs : on ne les modifie pas.
    if res_id.trim().is_empty() {
        return Err((StatusCode::BAD_REQUEST, "resource_id est requis".into()));
    }
    if res_id.chars().count() > 300 {
        return Err((StatusCode::BAD_REQUEST, "resource_id trop long".into()));
    }

    let today = Utc::now().with_timezone(&Paris).date_naive();
    let (start, end) = compute_range(
        today,
        params.start,
        params.end,
        params.past_days,
        params.future_days,
        RangeLimits {
            default_past: state.config.default_past_days,
            default_range: state.config.default_range_days,
            max_range: state.config.max_range_days,
        },
    )
    .map_err(|e| (StatusCode::BAD_REQUEST, e))?;

    let base_url = resolve_base_url(&state, params.base_url)?;

    // Le cookie est facultatif : Celcat répond sans session pour les instances publiques. Celui du
    // serveur n'est envoyé qu'à l'instance configurée, jamais à un `base_url` choisi par l'appelant.
    let configured = state.config.celcat_base_url.trim().trim_end_matches('/');
    let token = params.token.filter(|t| !t.trim().is_empty());
    let legacy_cookie = params.cookie.filter(|c| !c.trim().is_empty());
    let cookie = match (token, legacy_cookie) {
        // Le jeton est lié à l'instance : un jeton émis pour une autre `base_url` est refusé.
        (Some(t), _) => match state.token_key.as_ref() {
            Some(key) => key.open(&t, &base_url).map_err(|_| {
                (
                    StatusCode::BAD_REQUEST,
                    "Jeton invalide ou émis pour une autre instance : générez de nouveau le lien dans l'interface".to_string(),
                )
            })?,
            None => {
                return Err((
                    StatusCode::SERVICE_UNAVAILABLE,
                    "Les jetons de cookie ne sont pas activés sur ce serveur".into(),
                ))
            }
        },
        // Obsolète : le cookie en clair dans l'URL n'est conservé que pour les abonnements existants.
        (None, Some(c)) => c,
        (None, None) if base_url == configured => {
            state.config.celcat_cookie.clone().unwrap_or_default()
        }
        (None, None) => String::new(),
    };
    let cookie = cookie.trim().to_string();

    let cal_name = params
        .calendar_name
        .as_deref()
        .map(celcat::sanitize_calendar_name)
        .filter(|n| !n.is_empty());
    let cal_name = cal_name.unwrap_or_else(|| celcat::sanitize_calendar_name(res_id.trim()));
    let disposition = parse_disposition(&params.disposition)?;

    let custom_colors: Option<HashMap<String, String>> =
        match params.colors.as_deref().map(str::trim) {
            Some(c) if !c.is_empty() => {
                let parsed: HashMap<String, String> = serde_json::from_str(c)
                    .map_err(|_| (StatusCode::BAD_REQUEST, "JSON colors invalide".to_string()))?;
                if parsed.values().any(|v| !celcat::is_valid_color(v)) {
                    return Err((
                        StatusCode::BAD_REQUEST,
                        "colors : couleur invalide (hex ou nom)".into(),
                    ));
                }
                Some(celcat::sanitize_colors(parsed))
            }
            _ => None,
        };

    let result = celcat::generate_calendar(
        &state,
        celcat::CalendarRequest {
            base_url: &base_url,
            res_type: &res_type,
            res_id: &res_id,
            start,
            end,
            cookie: &cookie,
            cal_name: &cal_name,
            custom_colors,
        },
    )
    .await;

    match result {
        Ok(out) => {
            for line in out.logs.iter() {
                warn!("{}", line);
            }
            Ok(build_response(
                &out,
                &res_id,
                disposition,
                state.config.cache_ttl_seconds,
                &req_headers,
                !cookie.is_empty(),
            ))
        }
        Err(e) => {
            error!("Erreur génération Celcat: {}", e);
            Err(celcat_error_response(&e))
        }
    }
}

fn parse_disposition(d: &str) -> Result<&'static str, HttpError> {
    match d.trim() {
        "inline" => Ok("inline"),
        "attachment" => Ok("attachment"),
        _ => Err((
            StatusCode::BAD_REQUEST,
            "disposition invalide (inline ou attachment)".into(),
        )),
    }
}

fn build_response(
    out: &celcat::CalendarOutput,
    res_id: &str,
    disposition: &'static str,
    max_age: u64,
    req_headers: &HeaderMap,
    private: bool,
) -> Response {
    use sha2::{Digest, Sha256};

    let safe: String = res_id
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let filename = format!("{}.ics", if safe.is_empty() { "calendar" } else { &safe });
    let etag = format!("\"{}\"", &hex::encode(Sha256::digest(&out.ics))[..32]);

    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/calendar; charset=utf-8"),
    );
    if let Ok(v) = HeaderValue::from_str(&format!("{}; filename=\"{}\"", disposition, filename)) {
        headers.insert(header::CONTENT_DISPOSITION, v);
    }
    // Un calendrier de secours ne doit pas être gardé par les proxys ; un calendrier obtenu avec un
    // cookie (donc personnel) ne doit jamais être mis en cache partagé.
    let cache_control = if out.stale {
        "no-cache".to_string()
    } else {
        format!(
            "{}, max-age={}",
            if private { "private" } else { "public" },
            max_age
        )
    };
    if let Ok(v) = HeaderValue::from_str(&cache_control) {
        headers.insert(header::CACHE_CONTROL, v);
    }
    if let Ok(v) = HeaderValue::from_str(&etag) {
        headers.insert(header::ETAG, v);
    }
    headers.insert(
        "x-cache",
        HeaderValue::from_static(if out.stale {
            "STALE"
        } else if out.from_cache {
            "HIT"
        } else {
            "MISS"
        }),
    );
    if let Ok(v) = HeaderValue::from_str(&(out.oldest_ms / 1000).to_string()) {
        headers.insert("x-data-age", v);
    }

    let not_modified = req_headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.split(',').any(|t| t.trim() == etag || t.trim() == "*"))
        .unwrap_or(false);
    if not_modified {
        return (StatusCode::NOT_MODIFIED, headers).into_response();
    }

    (headers, out.ics.clone()).into_response()
}

#[cfg(test)]
mod http_tests;

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    fn lim(default_past: i64, default_range: i64, max_range: i64) -> RangeLimits {
        RangeLimits {
            default_past,
            default_range,
            max_range,
        }
    }

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn public_ip_ranges() {
        for ok in [
            "8.8.8.8",
            "1.1.1.1",
            "93.184.216.34",
            "100.63.255.255",
            "100.128.0.1",
            "172.15.0.1",
            "172.32.0.1",
            "2606:4700:4700::1111",
            "2a00:1450:4007:80f::200e",
            "64:ff9b::808:808",
            "2002:0808:0808::1",
            "::ffff:8.8.8.8",
        ] {
            assert!(is_public_ip(ip(ok)), "{} devrait être public", ok);
        }
        for bad in [
            "0.0.0.0",
            "0.1.2.3",
            "10.0.0.1",
            "127.0.0.1",
            "127.255.255.254",
            "169.254.169.254",
            "172.16.0.1",
            "172.31.255.255",
            "192.168.1.1",
            "100.64.0.1",
            "100.127.255.255",
            "192.0.0.1",
            "192.0.2.5",
            "198.18.0.1",
            "198.19.255.255",
            "198.51.100.7",
            "203.0.113.9",
            "224.0.0.1",
            "239.255.255.255",
            "240.0.0.1",
            "255.255.255.255",
            "::",
            "::1",
            "fe80::1",
            "fc00::1",
            "fd12:3456::1",
            "ff02::1",
            "::ffff:127.0.0.1",
            "::ffff:10.0.0.1",
            "::127.0.0.1",
            "::10.1.2.3",
            "64:ff9b::7f00:1",
            "64:ff9b::a00:1",
            "64:ff9b:1::1",
            "2002:7f00:1::1",
            "2002:0a00:0001::",
            "2002:c0a8:0101::",
            "2001:db8::1",
            "2001::1",
            "100::1",
        ] {
            assert!(!is_public_ip(ip(bad)), "{} ne devrait pas être public", bad);
        }
    }

    const CFG: &str = "https://celcat.example.org/calendar";

    #[test]
    fn base_url_basics() {
        assert!(validate_base_url("https://celcat.u-bordeaux.fr/calendar", None, CFG).is_ok());
        assert!(validate_base_url("http://edt.univ.fr", None, CFG).is_ok());
        assert!(validate_base_url("ftp://edt.univ.fr", None, CFG).is_err());
        assert!(validate_base_url("pas une url", None, CFG).is_err());
        assert!(validate_base_url("https://user:pw@edt.univ.fr/", None, CFG).is_err());
    }

    #[test]
    fn base_url_local_names_and_trailing_dot() {
        for bad in [
            "http://localhost",
            "http://localhost.",
            "http://LOCALHOST./x",
            "http://a.localhost",
            "http://b.local.",
            "http://svc.internal",
            "http://intranet",
            "http://nas.lan",
        ] {
            assert!(validate_base_url(bad, None, CFG).is_err(), "{}", bad);
        }
    }

    #[test]
    fn base_url_literal_ips() {
        for bad in [
            "http://127.0.0.1",
            "http://127.1",
            "http://2130706433",
            "http://0x7f.0.0.1",
            "http://[::1]",
            "http://10.1.2.3",
            "http://169.254.169.254/latest",
            "http://[::ffff:127.0.0.1]",
            "http://100.64.0.1",
            "http://0.0.0.0",
        ] {
            assert!(validate_base_url(bad, None, CFG).is_err(), "{}", bad);
        }
        assert!(validate_base_url("https://8.8.8.8/calendar", None, CFG).is_ok());
    }

    #[test]
    fn base_url_ports() {
        assert!(validate_base_url("https://edt.univ.fr:443/x", None, CFG).is_ok());
        assert!(validate_base_url("http://edt.univ.fr:80", None, CFG).is_ok());
        assert!(validate_base_url("https://edt.univ.fr:8443", None, CFG).is_err());
        assert!(validate_base_url("http://edt.univ.fr:22", None, CFG).is_err());
        // Un hôte explicitement autorisé peut utiliser un autre port.
        assert!(validate_base_url("https://edt.univ.fr:8443", Some("edt.univ.fr"), CFG).is_ok());
    }

    #[test]
    fn base_url_allowlist_and_configured_host() {
        let list = Some("celcat.a.fr, Celcat.B.fr.");
        assert!(validate_base_url("https://celcat.a.fr/calendar", list, CFG).is_ok());
        assert!(validate_base_url("https://celcat.b.fr./calendar", list, CFG).is_ok());
        assert!(validate_base_url("https://evil.example.com", list, CFG).is_err());
        // L'hôte configuré est toujours accepté, même hors liste, même privé ou sur un autre port.
        assert!(validate_base_url("https://celcat.example.org/calendar", list, CFG).is_ok());
        assert!(validate_base_url(
            "http://celcat:8080/calendar",
            None,
            "http://celcat:8080/calendar"
        )
        .is_ok());
        assert!(validate_base_url(
            "http://celcat:9999/calendar",
            None,
            "http://celcat:8080/calendar"
        )
        .is_err());
        // Liste vide = comme pas de liste.
        assert!(validate_base_url("https://edt.univ.fr", Some("  "), CFG).is_ok());
        assert!(validate_base_url("http://localhost", Some(""), CFG).is_err());
    }

    #[test]
    fn range_defaults_and_rolling() {
        let today = d(2026, 12, 13);
        // Défauts : aujourd'hui -> aujourd'hui + 90.
        assert_eq!(
            compute_range(today, None, None, None, None, lim(0, 90, 400)).unwrap(),
            (today, d(2027, 3, 13))
        );
        // Fenêtre glissante.
        assert_eq!(
            compute_range(today, None, None, Some(14), Some(120), lim(0, 90, 400)).unwrap(),
            (d(2026, 11, 29), today + Duration::days(120))
        );
        // 400 jours avant + 400 après dépasse le maximum : refusé proprement, sans panique.
        assert!(compute_range(
            today,
            None,
            None,
            Some(10_000),
            Some(10_000),
            lim(0, 90, 400)
        )
        .is_err());
        assert!(compute_range(today, None, None, Some(10_000), None, lim(0, 90, 400)).is_err());
    }

    #[test]
    fn range_start_without_end_is_clamped() {
        let today = d(2026, 12, 13);
        // start ancien sans end : start + période par défaut, jamais plus que le maximum.
        let (s, e) = compute_range(
            today,
            Some(d(2026, 1, 1)),
            None,
            None,
            None,
            lim(0, 90, 400),
        )
        .unwrap();
        assert_eq!((s, e), (d(2026, 1, 1), d(2026, 4, 1)));
        let (s, e) = compute_range(
            today,
            Some(d(2026, 1, 1)),
            None,
            None,
            None,
            lim(0, 9_999, 400),
        )
        .unwrap();
        assert_eq!((e - s).num_days(), 400);
        // start dans le futur.
        let (s, e) = compute_range(
            today,
            Some(d(2027, 2, 1)),
            None,
            None,
            None,
            lim(0, 30, 400),
        )
        .unwrap();
        assert_eq!((e - s).num_days(), 30);
    }

    #[test]
    fn range_errors() {
        let today = d(2026, 12, 13);
        assert!(compute_range(
            today,
            Some(d(1999, 1, 1)),
            None,
            None,
            None,
            lim(0, 90, 400)
        )
        .is_err());
        assert!(compute_range(
            today,
            Some(d(2026, 5, 2)),
            Some(d(2026, 5, 1)),
            None,
            None,
            lim(0, 90, 400)
        )
        .is_err());
        assert!(compute_range(
            today,
            Some(d(2026, 1, 1)),
            Some(d(2027, 12, 1)),
            None,
            None,
            lim(0, 90, 400)
        )
        .is_err());
        assert!(compute_range(
            today,
            Some(d(2026, 1, 1)),
            Some(d(2101, 1, 1)),
            None,
            None,
            lim(0, 90, 4000)
        )
        .is_err());
        // max_range minimal : pas de panique.
        assert!(compute_range(today, None, None, Some(5), Some(5), lim(5, 5, 1)).is_err());
        assert!(compute_range(today, None, None, None, None, lim(-5, -5, 1)).is_ok());
    }

    #[test]
    fn config_validation() {
        let mut cfg: Config = envy::from_iter::<_, Config>(Vec::<(String, String)>::new()).unwrap();
        cfg.max_range_days = 0;
        assert!(cfg.validate().is_err());
        cfg.max_range_days = i64::MAX;
        cfg.validate().unwrap();
        assert_eq!(cfg.max_range_days, MAX_RANGE_CAP_DAYS);
        for bad in [f32::NAN, f32::INFINITY, -1.0, 0.0] {
            cfg.request_sleep_seconds = bad;
            assert!(cfg.request_sleep().is_none());
        }
        cfg.request_sleep_seconds = 1e30;
        assert_eq!(
            cfg.request_sleep(),
            Some(std::time::Duration::from_secs(10))
        );
    }

    #[test]
    fn client_ip_prefers_forwarded_for() {
        let peer: SocketAddr = "10.0.0.1:1234".parse().unwrap();
        let mut h = HeaderMap::new();
        assert_eq!(client_ip(&h, peer), ip("10.0.0.1"));
        h.insert(
            "x-forwarded-for",
            HeaderValue::from_static("203.0.113.5, 10.0.0.2"),
        );
        assert_eq!(client_ip(&h, peer), ip("203.0.113.5"));
        h.insert(
            "x-forwarded-for",
            HeaderValue::from_static("n'importe quoi"),
        );
        assert_eq!(client_ip(&h, peer), ip("10.0.0.1"));
    }

    #[test]
    fn colors() {
        for ok in ["#fff", "FFAA00", "#12345678", "red"] {
            assert!(celcat::is_valid_color(ok), "{ok}");
        }
        for bad in [
            "",
            "#",
            "#12",
            "#123456789",
            "rgb(1,2,3)",
            "red\r\nX:1",
            "#ggg1",
        ] {
            assert!(!celcat::is_valid_color(bad), "{bad}");
        }
    }

    #[test]
    fn text_and_disposition() {
        assert_eq!(celcat::sanitize_calendar_name(" a\r\nB:c\t "), "a B:c");
        assert!(parse_disposition("inline").is_ok());
        assert!(parse_disposition("attachment").is_ok());
        assert!(parse_disposition("x\"").is_err());
    }

    #[test]
    fn cache_control_private_with_cookie() {
        let out = celcat::CalendarOutput {
            ics: b"x".to_vec(),
            logs: vec![],
            stale: false,
            from_cache: true,
            oldest_ms: 0,
        };
        let r = build_response(&out, "g", "inline", 300, &HeaderMap::new(), true);
        assert_eq!(r.headers()[header::CACHE_CONTROL], "private, max-age=300");
        let r = build_response(&out, "g", "inline", 300, &HeaderMap::new(), false);
        assert_eq!(r.headers()[header::CACHE_CONTROL], "public, max-age=300");
        let etag = r.headers()[header::ETAG].clone();
        let mut h = HeaderMap::new();
        h.insert(header::IF_NONE_MATCH, etag);
        assert_eq!(
            build_response(&out, "g", "inline", 300, &h, false).status(),
            StatusCode::NOT_MODIFIED
        );
    }
}
