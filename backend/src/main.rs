use axum::{
    extract::{Query, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
    Router,
};
use chrono::{Duration, NaiveDate, Utc};
use chrono_tz::Europe::Paris;
use moka::future::Cache;
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio::sync::Mutex;
use store::BlockStore;
use tower_http::cors::{Any, CorsLayer};
use tracing::{error, info, warn};

mod celcat;
mod store;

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
    /// Hôtes autorisés pour `base_url`, séparés par des virgules (vide = tous les hôtes publics).
    pub allowed_base_hosts: Option<String>,
    #[serde(default = "default_cors")]
    pub cors_origins: String,
}

fn default_base_url() -> String { "https://celcat.u-bordeaux.fr/calendar".into() }
fn default_range_days() -> i64 { 90 }
fn default_max_range() -> i64 { 400 }
fn default_sleep() -> f32 { 0.2 }
fn default_timeout() -> u64 { 20 }
fn default_cache_ttl() -> u64 { 300 }
fn default_stale_ttl() -> u64 { 30 * 24 * 3600 }
fn default_empty_confirm() -> u64 { 3600 }
fn default_cors() -> String { "*".into() }

// L'état partagé entre toutes les requêtes (Thread-safe)
pub struct AppState {
    pub config: Config,
    pub http_client: reqwest::Client,
    /// Événements bruts par bloc de dates. Conservés `stale_ttl` : sert de secours si Celcat tombe.
    pub blocks: BlockStore,
    /// Verrous par bloc pour que deux requêtes simultanées ne sollicitent Celcat qu'une fois.
    pub locks: Cache<String, Arc<Mutex<()>>>,
    /// Instances Celcat qui viennent d'échouer (disjoncteur, 60 s).
    pub celcat_down: Cache<String, ()>,
    /// Depuis quand un bloc est revenu vide alors qu'il contenait des cours.
    pub empty_since: Cache<String, u64>,
    /// Résultats de recherche de ressources (1 h).
    pub search_cache: Cache<String, Arc<Vec<Value>>>,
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
    cookie: Option<String>,
    calendar_name: Option<String>,
    #[serde(default = "default_disposition")]
    disposition: String,
    #[serde(default)]
    no_cache: bool,
    colors: Option<String>,
}

fn default_disposition() -> String { "inline".into() }

#[derive(Deserialize)]
struct ResourcesQuery {
    resource_type: Option<String>,
    q: Option<String>,
    base_url: Option<String>,
}

type HttpError = (StatusCode, String);

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Initialisation des logs
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env().add_directive("celcat_to_ics=info".parse()?))
        .init();

    let _ = dotenvy::dotenv(); // Charge .env si présent
    let config: Config = envy::from_env()?;

    let http_client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(config.request_timeout_seconds))
        .connect_timeout(std::time::Duration::from_secs(5))
        .redirect(reqwest::redirect::Policy::none())
        .build()?;

    let cache_dir = config.cache_dir.as_deref().map(str::trim).filter(|d| !d.is_empty()).map(std::path::PathBuf::from);
    let blocks = BlockStore::new(cache_dir, config.stale_ttl_seconds.max(config.cache_ttl_seconds)).await;
    info!(
        "Cache : frais {} s, secours {} j, disque {}",
        config.cache_ttl_seconds,
        config.stale_ttl_seconds / 86_400,
        if blocks.disk_enabled() { "activé" } else { "désactivé (CACHE_DIR non défini)" }
    );

    let state = Arc::new(AppState {
        config: config.clone(),
        http_client,
        blocks,
        locks: Cache::builder().max_capacity(5_000).time_to_idle(std::time::Duration::from_secs(120)).build(),
        celcat_down: Cache::builder().time_to_live(std::time::Duration::from_secs(60)).build(),
        empty_since: Cache::builder().max_capacity(5_000).time_to_live(std::time::Duration::from_secs(86_400)).build(),
        search_cache: Cache::builder().max_capacity(2_000).time_to_live(std::time::Duration::from_secs(3_600)).build(),
    });

    let cors = if config.cors_origins.trim() == "*" {
        CorsLayer::new().allow_origin(Any).allow_methods(Any).allow_headers(Any)
    } else {
        let origins: Vec<HeaderValue> = config
            .cors_origins
            .split(',')
            .filter_map(|o| o.trim().parse().ok())
            .collect();
        CorsLayer::new().allow_origin(origins).allow_methods(Any).allow_headers(Any)
    };
    let cors = cors.expose_headers([
        header::HeaderName::from_static("x-cache"),
        header::HeaderName::from_static("x-data-age"),
    ]);

    let app = Router::new()
        .route("/", get(root_handler))
        .route("/health", get(health_handler))
        .route("/calendar.ics", get(calendar_handler))
        .route("/resources", get(resources_handler))
        // L'API (et les liens ICS, qui peuvent contenir un cookie) ne doit pas être indexée. Pas de
        // `Disallow` dans un robots.txt : Google Agenda le respecte et refuserait les abonnements.
        .layer(axum::middleware::map_response(noindex))
        .layer(cors)
        .with_state(state);

    let addr = "0.0.0.0:8000";
    info!("Serveur démarré sur http://{}", addr);
    let listener = TcpListener::bind(addr).await?;
    axum::serve(listener, app).with_graceful_shutdown(shutdown_signal()).await?;

    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let term = async {
        if let Ok(mut s) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            s.recv().await;
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! { _ = ctrl_c => {}, _ = term => {} }
    info!("Arrêt du serveur");
}

async fn noindex(mut res: Response) -> Response {
    res.headers_mut().insert("x-robots-tag", HeaderValue::from_static("noindex, nofollow"));
    // Le cookie peut figurer dans l'URL : ne jamais la transmettre en Referer.
    res.headers_mut().insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    res
}

async fn root_handler() -> axum::Json<serde_json::Value> {
    axum::Json(serde_json::json!({
        "name": "celcat-to-ics (Rust)",
        "calendar_endpoint": "/calendar.ics",
        "resources_endpoint": "/resources?resource_type=group&q=..."
    }))
}

async fn health_handler(State(state): State<Arc<AppState>>) -> axum::Json<serde_json::Value> {
    let base = state.config.celcat_base_url.trim_end_matches('/');
    axum::Json(serde_json::json!({
        "status": "ok",
        "cached_blocks": state.blocks.mem_entries(),
        "disk_cache": state.blocks.disk_enabled(),
        "celcat_recently_down": state.celcat_down.get(base).await.is_some(),
    }))
}

/// Refuse les URL qui permettraient d'utiliser le serveur comme relais vers un réseau interne.
fn validate_base_url(base_url: &str, allowed: Option<&str>) -> Result<(), String> {
    let url = reqwest::Url::parse(base_url).map_err(|_| "base_url invalide".to_string())?;
    if url.scheme() != "https" && url.scheme() != "http" {
        return Err("base_url doit être en http(s)".into());
    }
    let host = url.host_str().ok_or("base_url sans hôte")?.to_lowercase();

    if let Some(list) = allowed.map(str::trim).filter(|l| !l.is_empty()) {
        if !list.split(',').any(|h| h.trim().eq_ignore_ascii_case(&host)) {
            return Err(format!("Hôte « {} » non autorisé", host));
        }
        return Ok(());
    }

    let private_name = host == "localhost"
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || host.ends_with(".internal")
        || (!host.contains('.') && !host.contains(':'));
    let private_ip = match url.host() {
        Some(url::Host::Ipv4(ip)) => ip.is_private() || ip.is_loopback() || ip.is_link_local() || ip.is_unspecified(),
        Some(url::Host::Ipv6(ip)) => {
            ip.is_loopback()
                || ip.is_unspecified()
                || (ip.segments()[0] & 0xfe00) == 0xfc00
                || (ip.segments()[0] & 0xffc0) == 0xfe80
                || ip.to_ipv4_mapped().is_some()
        }
        _ => false,
    };
    if private_name || private_ip {
        return Err("base_url ne peut pas pointer vers un hôte local ou privé".into());
    }
    Ok(())
}

fn resolve_base_url(state: &AppState, param: Option<String>) -> Result<String, HttpError> {
    let base_url = param.filter(|b| !b.trim().is_empty()).unwrap_or(state.config.celcat_base_url.clone());
    let base_url = base_url.trim().trim_end_matches('/').to_string();
    validate_base_url(&base_url, state.config.allowed_base_hosts.as_deref()).map_err(|e| (StatusCode::BAD_REQUEST, e))?;
    Ok(base_url)
}

fn parse_resource_type(raw: Option<String>) -> Result<String, HttpError> {
    let res_type = raw.unwrap_or_else(|| "group".into()).trim().to_lowercase();
    if !["group", "module", "room"].contains(&res_type.as_str()) {
        return Err((StatusCode::BAD_REQUEST, "resource_type invalide (group, module ou room)".into()));
    }
    Ok(res_type)
}

async fn resources_handler(
    State(state): State<Arc<AppState>>,
    Query(params): Query<ResourcesQuery>,
) -> Result<axum::Json<Value>, HttpError> {
    let res_type = parse_resource_type(params.resource_type)?;
    let base_url = resolve_base_url(&state, params.base_url)?;
    let q = params.q.unwrap_or_default().trim().to_string();
    if q.chars().count() < 2 {
        return Ok(axum::Json(serde_json::json!({ "results": [] })));
    }
    if q.chars().count() > 100 {
        return Err((StatusCode::BAD_REQUEST, "Recherche trop longue".into()));
    }

    let key = format!("{}|{}|{}", base_url, res_type, q.to_lowercase());
    let results = match state.search_cache.get(&key).await {
        Some(r) => r,
        None => {
            let r = celcat::search_resources(&state, &base_url, &res_type, &q).await.map_err(|e| {
                warn!("Recherche Celcat impossible: {}", e);
                (StatusCode::BAD_GATEWAY, e.to_string())
            })?;
            let r = Arc::new(r);
            state.search_cache.insert(key, r.clone()).await;
            r
        }
    };
    Ok(axum::Json(serde_json::json!({ "results": results.as_ref() })))
}

const MAX_RANGE_CAP_DAYS: i64 = 366;

/// Retire les caractères de contrôle (dont CR/LF, qui permettraient d'injecter des propriétés ICS).
fn sanitize_text(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).collect::<String>().trim().to_string()
}

/// Couleur hexadécimale (`#?[0-9A-Fa-f]{3,8}`) ou nom alphabétique.
fn valid_color(c: &str) -> bool {
    let c = c.trim();
    let hex = c.strip_prefix('#').unwrap_or(c);
    let is_hex = (3..=8).contains(&hex.len()) && hex.chars().all(|ch| ch.is_ascii_hexdigit());
    let is_name = !c.is_empty() && c.chars().all(|ch| ch.is_ascii_alphabetic());
    is_hex || is_name
}

fn parse_disposition(d: &str) -> Result<&'static str, HttpError> {
    match d.trim() {
        "inline" => Ok("inline"),
        "attachment" => Ok("attachment"),
        _ => Err((StatusCode::BAD_REQUEST, "disposition invalide (inline ou attachment)".into())),
    }
}

fn valid_date(d: NaiveDate) -> bool {
    (2000..=2100).contains(&chrono::Datelike::year(&d))
}

async fn calendar_handler(
    State(state): State<Arc<AppState>>,
    req_headers: HeaderMap,
    Query(params): Query<CalendarQuery>,
) -> Result<Response, HttpError> {
    let res_type = parse_resource_type(params.resource_type)?;

    let default_id = if res_type == "group" { state.config.celcat_default_group.clone() } else { None };
    let res_id = params.resource_id.or(params.group).or(default_id).unwrap_or_default();
    // Les identifiants Celcat peuvent contenir des espaces significatifs : on ne les modifie pas.
    if res_id.trim().is_empty() {
        return Err((StatusCode::BAD_REQUEST, "resource_id est requis".into()));
    }

    // Le cookie est facultatif : Celcat répond sans session pour les instances publiques.
    let cookie = params.cookie.or(state.config.celcat_cookie.clone()).unwrap_or_default();
    let cookie = cookie.trim().to_string();

    let max_range = state.config.max_range_days;
    let today = Utc::now().with_timezone(&Paris).date_naive();
    let start = match (params.start, params.past_days) {
        (Some(s), _) => s,
        (None, Some(d)) => today - Duration::days(d.clamp(0, max_range)),
        (None, None) => today - Duration::days(state.config.default_past_days.clamp(0, max_range)),
    };
    if !valid_date(start) {
        return Err((StatusCode::BAD_REQUEST, "start doit être entre 2000 et 2100".into()));
    }
    let end = match (params.end, params.future_days) {
        (Some(e), _) => e,
        (None, Some(d)) => today + Duration::days(d.clamp(0, max_range)),
        (None, None) => start.max(today) + Duration::days(state.config.default_range_days.clamp(0, max_range)),
    };
    if !valid_date(end) {
        return Err((StatusCode::BAD_REQUEST, "end doit être entre 2000 et 2100".into()));
    }

    if end < start {
        return Err((StatusCode::BAD_REQUEST, "end doit être postérieur ou égal à start".into()));
    }
    let max_range = max_range.min(MAX_RANGE_CAP_DAYS);
    if (end - start).num_days() > max_range {
        return Err((StatusCode::BAD_REQUEST, format!("Période trop longue (maximum {} jours)", max_range)));
    }

    let base_url = resolve_base_url(&state, params.base_url)?;
    let cal_name = params
        .calendar_name
        .map(|n| sanitize_text(&n))
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| sanitize_text(&res_id));
    let disposition = parse_disposition(&params.disposition)?;

    let custom_colors: Option<HashMap<String, String>> = match params.colors.as_deref().map(str::trim) {
        Some(c) if !c.is_empty() => {
            let map: HashMap<String, String> =
                serde_json::from_str(c).map_err(|_| (StatusCode::BAD_REQUEST, "JSON colors invalide".to_string()))?;
            if map.values().any(|v| !valid_color(v)) {
                return Err((StatusCode::BAD_REQUEST, "colors : couleur invalide (hex ou nom)".into()));
            }
            Some(map)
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
            no_cache: params.no_cache,
        },
    )
    .await;

    match result {
        Ok(out) => {
            for line in out.logs.iter() {
                warn!("{}", line);
            }
            Ok(build_response(&out, &res_id, disposition, state.config.cache_ttl_seconds, &req_headers, !cookie.is_empty()))
        }
        Err(e) => {
            error!("Erreur génération Celcat: {}", e);
            let status = match e {
                celcat::CelcatError::Auth(_) => StatusCode::UNAUTHORIZED,
                celcat::CelcatError::Upstream(_) => StatusCode::BAD_GATEWAY,
            };
            Err((status, e.to_string()))
        }
    }
}

fn build_response(out: &celcat::CalendarOutput, res_id: &str, disposition: &'static str, max_age: u64, req_headers: &HeaderMap, private: bool) -> Response {
    use sha2::{Digest, Sha256};

    let safe: String = res_id
        .trim()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' { c } else { '-' })
        .collect();
    let filename = format!("{}.ics", if safe.is_empty() { "calendar" } else { &safe });
    let etag = format!("\"{}\"", &hex::encode(Sha256::digest(&out.ics))[..32]);

    let mut headers = HeaderMap::new();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("text/calendar; charset=utf-8"));
    if let Ok(v) = HeaderValue::from_str(&format!("{}; filename=\"{}\"", disposition, filename)) {
        headers.insert(header::CONTENT_DISPOSITION, v);
    }
    // Un calendrier servi depuis le cache de secours ne doit pas être gardé par les proxys.
    // Avec un cookie de session, la réponse contient des données privées : jamais de cache partagé.
    let scope = if private { "private" } else { "public" };
    let cache_control = if out.stale { "no-cache".to_string() } else { format!("{}, max-age={}", scope, max_age) };
    if let Ok(v) = HeaderValue::from_str(&cache_control) {
        headers.insert(header::CACHE_CONTROL, v);
    }
    if let Ok(v) = HeaderValue::from_str(&etag) {
        headers.insert(header::ETAG, v);
    }
    headers.insert("x-cache", HeaderValue::from_static(if out.stale { "STALE" } else if out.from_cache { "HIT" } else { "MISS" }));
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
mod tests {
    use super::*;

    #[test]
    fn colors() {
        for ok in ["#fff", "FFAA00", "#12345678", "red"] {
            assert!(valid_color(ok), "{ok}");
        }
        for bad in ["", "#", "#12", "#123456789", "rgb(1,2,3)", "red\r\nX:1", "#ggg1"] {
            assert!(!valid_color(bad), "{bad}");
        }
    }

    #[test]
    fn text_and_disposition() {
        assert_eq!(sanitize_text(" a\r\nB:c\t "), "aB:c");
        assert!(parse_disposition("inline").is_ok());
        assert!(parse_disposition("attachment").is_ok());
        assert!(parse_disposition("x\"").is_err());
    }
}
