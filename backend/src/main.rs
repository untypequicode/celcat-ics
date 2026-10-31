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
use tower_http::cors::{Any, CorsLayer};
use tracing::{error, info, warn};

mod celcat;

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
fn default_cors() -> String { "*".into() }

/// Données brutes d'un bloc de dates, avec l'instant de récupération.
#[derive(Clone)]
pub struct CachedBlock {
    pub events: Arc<Vec<Value>>,
    pub fetched_at: std::time::Instant,
}

// L'état partagé entre toutes les requêtes (Thread-safe)
pub struct AppState {
    pub config: Config,
    pub http_client: reqwest::Client,
    /// Événements bruts par bloc de dates. Conservés `stale_ttl` : sert de secours si Celcat tombe.
    pub blocks: Cache<String, CachedBlock>,
    /// Verrous par bloc pour que deux requêtes simultanées ne sollicitent Celcat qu'une fois.
    pub locks: Cache<String, Arc<Mutex<()>>>,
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
        .redirect(reqwest::redirect::Policy::none())
        .build()?;

    let blocks = Cache::builder()
        .max_capacity(5_000)
        .time_to_live(std::time::Duration::from_secs(config.stale_ttl_seconds.max(config.cache_ttl_seconds)))
        .build();
    let locks = Cache::builder()
        .max_capacity(5_000)
        .time_to_idle(std::time::Duration::from_secs(120))
        .build();

    let state = Arc::new(AppState { config: config.clone(), http_client, blocks, locks });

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

    let app = Router::new()
        .route("/", get(root_handler))
        .route("/health", get(health_handler))
        .route("/calendar.ics", get(calendar_handler))
        .layer(cors)
        .with_state(state);

    let addr = "0.0.0.0:8000";
    info!("Serveur démarré sur http://{}", addr);
    let listener = TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;

    Ok(())
}

async fn root_handler() -> axum::Json<serde_json::Value> {
    axum::Json(serde_json::json!({
        "name": "celcat-to-ics (Rust)",
        "calendar_endpoint": "/calendar.ics"
    }))
}

async fn health_handler() -> axum::Json<serde_json::Value> {
    axum::Json(serde_json::json!({ "status": "ok" }))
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

    let private_name = host == "localhost" || host.ends_with(".local") || host.ends_with(".internal") || !host.contains('.') && host.parse::<std::net::IpAddr>().is_err();
    let private_ip = match url.host() {
        Some(url::Host::Ipv4(ip)) => ip.is_private() || ip.is_loopback() || ip.is_link_local() || ip.is_unspecified(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback() || ip.is_unspecified() || (ip.segments()[0] & 0xfe00) == 0xfc00 || (ip.segments()[0] & 0xffc0) == 0xfe80,
        _ => false,
    };
    if private_name || private_ip {
        return Err("base_url ne peut pas pointer vers un hôte local ou privé".into());
    }
    Ok(())
}

async fn calendar_handler(
    State(state): State<Arc<AppState>>,
    Query(params): Query<CalendarQuery>,
) -> Result<Response, (StatusCode, String)> {
    let res_type = params.resource_type.unwrap_or_else(|| "group".into()).to_lowercase();
    if !["group", "module", "room"].contains(&res_type.as_str()) {
        return Err((StatusCode::BAD_REQUEST, "resource_type invalide (group, module ou room)".into()));
    }

    let default_id = if res_type == "group" { state.config.celcat_default_group.clone() } else { None };
    let res_id = params.resource_id.or(params.group).or(default_id).unwrap_or_default();
    // Les identifiants Celcat peuvent contenir des espaces significatifs : on ne les modifie pas.
    if res_id.trim().is_empty() {
        return Err((StatusCode::BAD_REQUEST, "resource_id est requis".into()));
    }

    // Le cookie est facultatif : Celcat répond sans session pour les instances publiques.
    let cookie = params.cookie.or(state.config.celcat_cookie.clone()).unwrap_or_default();
    let cookie = cookie.trim().to_string();

    let today = Utc::now().with_timezone(&Paris).date_naive();
    let start = match (params.start, params.past_days) {
        (Some(s), _) => s,
        (None, Some(d)) => today - Duration::days(d.clamp(0, state.config.max_range_days)),
        (None, None) => today - Duration::days(state.config.default_past_days),
    };
    let end = match (params.end, params.future_days) {
        (Some(e), _) => e,
        (None, Some(d)) => today + Duration::days(d.clamp(0, state.config.max_range_days)),
        (None, None) => start.max(today) + Duration::days(state.config.default_range_days),
    };

    if end < start {
        return Err((StatusCode::BAD_REQUEST, "end doit être postérieur ou égal à start".into()));
    }
    if (end - start).num_days() > state.config.max_range_days {
        return Err((StatusCode::BAD_REQUEST, format!("Période trop longue (maximum {} jours)", state.config.max_range_days)));
    }

    let base_url = params.base_url.unwrap_or(state.config.celcat_base_url.clone());
    let base_url = base_url.trim().trim_end_matches('/').to_string();
    validate_base_url(&base_url, state.config.allowed_base_hosts.as_deref()).map_err(|e| (StatusCode::BAD_REQUEST, e))?;

    let cal_name = params.calendar_name.filter(|n| !n.trim().is_empty()).unwrap_or(res_id.trim().to_string());

    let custom_colors: Option<HashMap<String, String>> = match params.colors {
        Some(ref c) => Some(serde_json::from_str(c).map_err(|_| (StatusCode::BAD_REQUEST, "JSON colors invalide".into()))?),
        None => None,
    };

    let result = celcat::generate_calendar(
        &state, &base_url, &res_type, &res_id, start, end, &cookie, &cal_name, custom_colors, params.no_cache,
    )
    .await;

    match result {
        Ok(out) => {
            for line in out.logs.iter() {
                warn!("{}", line);
            }
            build_response(&out, &res_id, &params.disposition, state.config.cache_ttl_seconds)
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

fn build_response(
    out: &celcat::CalendarOutput,
    res_id: &str,
    disposition: &str,
    max_age: u64,
) -> Result<Response, (StatusCode, String)> {
    let disposition = if disposition == "attachment" { "attachment" } else { "inline" };
    let safe: String = res_id
        .trim()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' { c } else { '-' })
        .collect();
    let filename = format!("{}.ics", if safe.is_empty() { "calendar" } else { &safe });

    let mut headers = HeaderMap::new();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("text/calendar; charset=utf-8"));
    if let Ok(v) = HeaderValue::from_str(&format!("{}; filename=\"{}\"", disposition, filename)) {
        headers.insert(header::CONTENT_DISPOSITION, v);
    }
    // Un calendrier servi à partir de données périmées ne doit pas être mis en cache par les proxys.
    let cache_control = if out.stale { "no-cache".to_string() } else { format!("public, max-age={}", max_age) };
    if let Ok(v) = HeaderValue::from_str(&cache_control) {
        headers.insert(header::CACHE_CONTROL, v);
    }
    headers.insert("x-cache", HeaderValue::from_static(if out.stale { "STALE" } else if out.from_cache { "HIT" } else { "MISS" }));
    headers.insert("access-control-expose-headers", HeaderValue::from_static("x-cache"));

    Ok((headers, out.ics.clone()).into_response())
}
