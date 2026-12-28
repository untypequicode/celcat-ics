//! Routes HTTP publiques.

use crate::celcat::{self, CalendarRequest, CelcatError, Kind, Resource};
use crate::ics;
use crate::net::{Instance, resolve_instance};
use crate::site::{Site, matches_etag};
use crate::state::AppState;
use crate::stats::{App, Read, Timetable};
use crate::time::{add_days, days_between, hex, parse_date, today};
use axum::extract::{ConnectInfo, Query, Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, Uri, header};
use axum::middleware::{Next, from_fn, from_fn_with_state, map_response};
use axum::response::{IntoResponse, Response};
use axum::routing::{any, get};
use axum::{Json, Router};
use jiff::civil::Date;
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;
use tower_http::cors::{Any, CorsLayer};
use tracing::warn;

type HttpError = (StatusCode, String);

fn bad_request(message: impl Into<String>) -> HttpError {
    (StatusCode::BAD_REQUEST, message.into())
}

pub fn router(state: Arc<AppState>, site: Option<Arc<Site>>) -> Router {
    let cors = CorsLayer::new()
        .allow_methods([Method::GET])
        .expose_headers([
            header::HeaderName::from_static("x-cache"),
            header::HeaderName::from_static("x-data-age"),
        ]);
    let cors = if state.config.cors_origins == "*" {
        cors.allow_origin(Any)
    } else {
        let origins: Vec<HeaderValue> = state
            .config
            .cors_origins
            .split(',')
            .filter_map(|o| o.trim().parse().ok())
            .collect();
        cors.allow_origin(origins)
    };

    // Les routes qui sollicitent Celcat ont un délai maximal et partagent une limite globale de
    // requêtes simultanées (pas de limite par IP sur le calendrier : tout un campus peut passer par une seule IP).
    let api = Router::new()
        .route(
            "/calendar.ics",
            get(calendar).layer(from_fn(|r, n| with_deadline(45, r, n))),
        )
        .route(
            "/resources",
            get(resources).layer(from_fn(|r, n| with_deadline(25, r, n))),
        )
        .route(
            "/resources/sample",
            get(sample).layer(from_fn(|r, n| with_deadline(25, r, n))),
        )
        .layer(from_fn_with_state(state.clone(), limit_concurrency))
        .route("/health", get(health))
        .route("/token", any(token_gone))
        // L'API ne doit pas être indexée. Pas de `Disallow` dans robots.txt : Google Agenda le
        // respecte et refuserait les abonnements.
        .layer(map_response(api_headers))
        .layer(cors)
        .with_state(state.clone());

    let pages = move |uri: Uri, method: Method, headers: HeaderMap| {
        let (state, site) = (state.clone(), site.clone());
        async move { serve_page(&state, site.as_deref(), &uri, &method, &headers) }
    };
    api.fallback(pages)
}

/// Écoute d'administration : page de statistiques et ses données, rien d'autre.
pub fn admin_router(state: Arc<AppState>, site: Option<Arc<Site>>) -> Router {
    let report = move || {
        let state = state.clone();
        async move {
            (
                [(header::CACHE_CONTROL, "no-store")],
                Json(state.stats.report()),
            )
        }
    };
    let pages = move |uri: Uri, headers: HeaderMap| {
        let site = site.clone();
        async move {
            match &site {
                Some(site) => site.serve_admin(uri.path(), &headers),
                None => StatusCode::NOT_FOUND.into_response(),
            }
        }
    };
    Router::new()
        .route("/admin/stats.json", get(report))
        .fallback(pages)
}

fn request_host(uri: &Uri, headers: &HeaderMap) -> Option<String> {
    let host = uri
        .host()
        .or_else(|| headers.get(header::HOST)?.to_str().ok())?;
    Some(host.split(':').next().unwrap_or(host).to_ascii_lowercase())
}

/// Requête arrivée par un autre nom que celui du site : l'ancien domaine de l'API, encore utilisé
/// par les abonnements créés avant la version 2.
fn is_legacy_host(state: &AppState, uri: &Uri, headers: &HeaderMap) -> bool {
    let site_host = state
        .config
        .site_url
        .as_deref()
        .and_then(|u| reqwest::Url::parse(u).ok())
        .and_then(|u| u.host_str().map(str::to_string));
    match (site_host, request_host(uri, headers)) {
        (Some(site), Some(host)) => site != host,
        _ => false,
    }
}

fn serve_page(
    state: &AppState,
    site: Option<&Site>,
    uri: &Uri,
    method: &Method,
    headers: &HeaderMap,
) -> Response {
    if !matches!(*method, Method::GET | Method::HEAD) {
        return StatusCode::METHOD_NOT_ALLOWED.into_response();
    }
    let Some(site) = site else {
        return match uri.path() {
            "/" => Json(json!({
                "name": "celcat-ics",
                "calendar_endpoint": "/calendar.ics",
                "resources_endpoint": "/resources?resource_type=group&q=..."
            }))
            .into_response(),
            _ => StatusCode::NOT_FOUND.into_response(),
        };
    };
    // Une seule adresse pour les pages : l'ancien domaine renvoie vers le site.
    if let Some(url) = &state.config.site_url
        && is_legacy_host(state, uri, headers)
        && request_host(uri, headers)
            .is_some_and(|h| h.parse::<IpAddr>().is_err() && h != "localhost")
        && let Ok(to) = HeaderValue::from_str(&format!("{url}{}", uri.path()))
    {
        return (StatusCode::PERMANENT_REDIRECT, [(header::LOCATION, to)]).into_response();
    }
    site.serve(uri.path(), headers)
}

async fn api_headers(mut res: Response) -> Response {
    let unavailable = matches!(
        res.status(),
        StatusCode::BAD_GATEWAY | StatusCode::SERVICE_UNAVAILABLE | StatusCode::GATEWAY_TIMEOUT
    );
    let h = res.headers_mut();
    for (name, value) in [
        ("x-robots-tag", "noindex, nofollow"),
        ("referrer-policy", "no-referrer"),
        ("x-content-type-options", "nosniff"),
        (
            "content-security-policy",
            "default-src 'none'; frame-ancestors 'none'",
        ),
    ] {
        h.insert(name, HeaderValue::from_static(value));
    }
    // Indique aux agendas de ne pas réessayer tout de suite.
    if unavailable && !h.contains_key(header::RETRY_AFTER) {
        h.insert(header::RETRY_AFTER, HeaderValue::from_static("300"));
    }
    res
}

async fn with_deadline(secs: u64, req: Request, next: Next) -> Response {
    match tokio::time::timeout(Duration::from_secs(secs), next.run(req)).await {
        Ok(res) => res,
        Err(_) => (
            StatusCode::GATEWAY_TIMEOUT,
            "Délai dépassé : Celcat met trop de temps à répondre. Réessayez plus tard.",
        )
            .into_response(),
    }
}

async fn limit_concurrency(
    State(state): State<Arc<AppState>>,
    req: Request,
    next: Next,
) -> Response {
    match state.request_sem.clone().try_acquire_owned() {
        Ok(_permit) => next.run(req).await,
        Err(_) => (
            StatusCode::SERVICE_UNAVAILABLE,
            [(header::RETRY_AFTER, "5")],
            "Serveur surchargé, réessayez dans quelques instants.",
        )
            .into_response(),
    }
}

async fn health(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    Json(json!({
        "status": "ok",
        "cached_blocks": state.blocks.mem_entries(),
        "disk_cache": state.blocks.disk_enabled(),
        "celcat_recently_down": state.celcat_down.contains_key(&state.config.celcat_base_url),
    }))
}

const COOKIE_GONE: &str = "Les liens créés avec un cookie de session ne sont plus pris en charge. \
     Crée un nouveau lien sur le site, sans cookie.";

async fn token_gone() -> HttpError {
    (StatusCode::GONE, COOKIE_GONE.into())
}

/// IP du client : dernière adresse de `X-Forwarded-For`, la seule écrite par le reverse proxy
/// (les précédentes viennent du client), sinon l'adresse de la connexion.
fn client_ip(headers: &HeaderMap, peer: SocketAddr) -> IpAddr {
    headers
        .get_all("x-forwarded-for")
        .iter()
        .next_back()
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.rsplit(',').next())
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(peer.ip())
}

/// Limite par IP des recherches qui sollicitent Celcat (fenêtre fixe d'une minute).
async fn check_rate(
    state: &AppState,
    headers: &HeaderMap,
    peer: SocketAddr,
) -> Result<(), Response> {
    let counter = state
        .rate
        .get_with(client_ip(headers, peer).to_string(), async {
            Arc::new(AtomicU32::new(0))
        })
        .await;
    if counter.fetch_add(1, Ordering::Relaxed) >= state.config.resources_rate_per_minute {
        return Err((
            StatusCode::TOO_MANY_REQUESTS,
            [(header::RETRY_AFTER, "60")],
            "Trop de requêtes, réessayez dans une minute.",
        )
            .into_response());
    }
    Ok(())
}

/// Jamais 401 : certains agendas (Apple...) afficheraient une demande d'identifiants ou
/// désactiveraient l'abonnement.
fn celcat_error(e: &CelcatError) -> HttpError {
    let status = match e {
        CelcatError::Upstream(_) => StatusCode::BAD_GATEWAY,
        CelcatError::Unreachable(_) | CelcatError::Busy => StatusCode::SERVICE_UNAVAILABLE,
    };
    (status, e.to_string())
}

fn target(
    state: &AppState,
    kind: Option<&str>,
    base_url: Option<&str>,
) -> Result<(Kind, Instance), HttpError> {
    let kind = Kind::parse(kind.unwrap_or("group"))
        .ok_or_else(|| bad_request("resource_type invalide (group, module ou room)"))?;
    let instance = resolve_instance(base_url, &state.config).map_err(bad_request)?;
    Ok((kind, instance))
}

#[derive(Deserialize)]
struct ResourcesQuery {
    resource_type: Option<String>,
    q: Option<String>,
    base_url: Option<String>,
    count: Option<usize>,
}

/// Lit `cache[key]`, ou interroge Celcat une seule fois pour toutes les requêtes identiques.
async fn cached_resources(
    state: &AppState,
    cache: &moka::future::Cache<String, Arc<Vec<Resource>>>,
    key: String,
    instance: &Instance,
    (headers, peer): (&HeaderMap, SocketAddr),
    fetch: impl Future<Output = Result<Vec<Resource>, CelcatError>>,
) -> Result<Arc<Vec<Resource>>, Response> {
    if let Some(found) = cache.get(&key).await {
        return Ok(found);
    }
    check_rate(state, headers, peer).await?;
    if let Some(e) = state.down_error(instance).await {
        return Err(celcat_error(&e).into_response());
    }
    match cache
        .try_get_with(key, async { fetch.await.map(Arc::new) })
        .await
    {
        Ok(found) => Ok(found),
        Err(e) => {
            warn!("Recherche Celcat impossible: {e}");
            state.note_failure(instance, &e).await;
            Err(celcat_error(&e).into_response())
        }
    }
}

async fn resources(
    State(state): State<Arc<AppState>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(params): Query<ResourcesQuery>,
) -> Result<Response, Response> {
    let (kind, instance) = target(
        &state,
        params.resource_type.as_deref(),
        params.base_url.as_deref(),
    )
    .map_err(IntoResponse::into_response)?;
    let q = params.q.unwrap_or_default().trim().to_string();
    let length = q.chars().count();
    if length > 100 {
        return Err(bad_request("Recherche trop longue").into_response());
    }
    if length < 2 {
        return Ok(Json(json!({ "results": [] })).into_response());
    }
    state.stats.search();
    let key = format!("{}|{}|{}", instance.base_url, kind.name(), q.to_lowercase());
    let found = cached_resources(
        &state,
        &state.search_cache,
        key,
        &instance,
        (&headers, peer),
        celcat::search_resources(&state, &instance, kind, &q),
    )
    .await?;
    Ok(Json(json!({ "results": *found })).into_response())
}

/// `GET /resources/sample` : quelques ressources au hasard de l'instance, pour les suggestions.
async fn sample(
    State(state): State<Arc<AppState>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(params): Query<ResourcesQuery>,
) -> Result<Response, Response> {
    let (kind, instance) = target(
        &state,
        params.resource_type.as_deref(),
        params.base_url.as_deref(),
    )
    .map_err(IntoResponse::into_response)?;
    let candidates = cached_resources(
        &state,
        &state.sample_cache,
        format!("{}|{}", instance.base_url, kind.name()),
        &instance,
        (&headers, peer),
        celcat::sample_page(&state, &instance, kind),
    )
    .await?;

    // Mélange partiel (Fisher-Yates) : `count` éléments distincts.
    let mut pool: Vec<&Resource> = candidates.iter().collect();
    let count = params.count.unwrap_or(3).clamp(1, 6).min(pool.len());
    for i in 0..count {
        let j = i + (celcat::random_u64() as usize) % (pool.len() - i);
        pool.swap(i, j);
    }
    pool.truncate(count);
    Ok(Json(json!({ "results": pool })).into_response())
}

#[derive(Deserialize)]
struct CalendarQuery {
    resource_type: Option<String>,
    resource_id: Option<String>,
    group: Option<String>,
    start: Option<String>,
    end: Option<String>,
    /// Fenêtre glissante : nombre de jours avant aujourd'hui (utilisé si `start` est absent).
    past_days: Option<i64>,
    /// Fenêtre glissante : nombre de jours après aujourd'hui (utilisé si `end` est absent).
    future_days: Option<i64>,
    base_url: Option<String>,
    calendar_name: Option<String>,
    disposition: Option<String>,
    colors: Option<String>,
    /// Options retirées en version 2.
    cookie: Option<String>,
    token: Option<String>,
}

#[derive(Clone, Copy)]
struct RangeLimits {
    default_past: i64,
    default_range: i64,
    max_range: i64,
}

/// Calcule la période demandée. `max_range` doit être ≥ 0.
fn compute_range(
    today: Date,
    start: Option<Date>,
    end: Option<Date>,
    past_days: Option<i64>,
    future_days: Option<i64>,
    limits: RangeLimits,
) -> Result<(Date, Date), String> {
    let RangeLimits {
        default_past,
        default_range,
        max_range,
    } = limits;
    let valid = |d: Date| (2000..=2100).contains(&d.year());
    let from = start.unwrap_or_else(|| {
        add_days(
            today,
            -past_days.unwrap_or(default_past).clamp(0, max_range),
        )
    });
    if !valid(from) {
        return Err("start doit être entre 2000 et 2100".into());
    }
    let to = match (end, future_days) {
        (Some(e), _) => e,
        (None, Some(d)) => add_days(today, d.clamp(0, max_range)),
        // `start` explicite : la période par défaut part de `start`.
        (None, None) => {
            let origin = if start.is_some() {
                from
            } else {
                from.max(today)
            };
            add_days(origin, default_range.clamp(0, max_range))
        }
    };
    if !valid(to) {
        return Err("end doit être entre 2000 et 2100".into());
    }
    if to < from {
        return Err("end doit être postérieur ou égal à start".into());
    }
    if days_between(from, to) > max_range {
        return Err(format!("Période trop longue (maximum {max_range} jours)"));
    }
    Ok((from, to))
}

fn explicit_date(raw: &Option<String>, name: &str) -> Result<Option<Date>, HttpError> {
    match raw.as_deref().map(str::trim) {
        None => Ok(None),
        Some(s) => parse_date(s)
            .map(Some)
            .ok_or_else(|| bad_request(format!("{name} invalide (attendu : AAAA-MM-JJ)"))),
    }
}

async fn calendar(
    State(state): State<Arc<AppState>>,
    uri: Uri,
    headers: HeaderMap,
    Query(p): Query<CalendarQuery>,
) -> Result<Response, HttpError> {
    let given = |v: &Option<String>| v.as_deref().is_some_and(|v| !v.trim().is_empty());
    if given(&p.cookie) || given(&p.token) {
        return Err((StatusCode::GONE, COOKIE_GONE.into()));
    }
    let (kind, instance) = target(&state, p.resource_type.as_deref(), p.base_url.as_deref())?;
    let default = || {
        state
            .config
            .celcat_default_group
            .clone()
            .filter(|_| kind == Kind::Group)
    };
    // Les identifiants Celcat peuvent contenir des espaces significatifs : on ne les modifie pas.
    let resource = p
        .resource_id
        .or(p.group)
        .or_else(default)
        .unwrap_or_default();
    if resource.trim().is_empty() {
        return Err(bad_request("resource_id est requis"));
    }
    if resource.chars().count() > 300 {
        return Err(bad_request("resource_id trop long"));
    }
    let (start, end) = compute_range(
        today(),
        explicit_date(&p.start, "start")?,
        explicit_date(&p.end, "end")?,
        p.past_days,
        p.future_days,
        RangeLimits {
            default_past: state.config.default_past_days,
            default_range: state.config.default_range_days,
            max_range: state.config.max_range_days,
        },
    )
    .map_err(bad_request)?;
    let name = p
        .calendar_name
        .as_deref()
        .map(ics::sanitize_calendar_name)
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| ics::sanitize_calendar_name(&resource));
    let disposition = match p.disposition.as_deref().map(str::trim) {
        None | Some("inline") => "inline",
        Some("attachment") => "attachment",
        _ => return Err(bad_request("disposition invalide (inline ou attachment)")),
    };
    let colors = match p.colors.as_deref().map(str::trim) {
        Some(c) if !c.is_empty() => ics::parse_colors(c).map_err(bad_request)?,
        _ => Default::default(),
    };

    let mut sorted: Vec<_> = colors.iter().collect();
    sorted.sort();
    let variant = format!(
        "{:?}|{:?}|{:?}|{:?}|{name:?}|{sorted:?}",
        p.start, p.end, p.past_days, p.future_days
    );
    let timetable = Timetable {
        instance: instance.base_url.clone(),
        kind: kind.name().into(),
        resource: resource.trim().into(),
    };
    // Un navigateur qui lit le flux, c'est l'aperçu du site ; les agendas n'envoient pas cet en-tête.
    let from_browser = headers.contains_key("sec-fetch-mode");

    let request = CalendarRequest {
        instance,
        kind,
        resource,
        start,
        end,
        name,
        colors,
    };
    let filename = file_name(&timetable.resource);
    let out = celcat::generate_calendar(&state, request)
        .await
        .map_err(|e| {
            warn!("Calendrier impossible: {e}");
            state.stats.error();
            celcat_error(&e)
        })?;

    if from_browser {
        state.stats.preview();
    } else {
        let agent = headers
            .get(header::USER_AGENT)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default();
        state.stats.read(Read {
            timetable,
            variant: &variant,
            app: App::from_user_agent(agent),
            legacy: is_legacy_host(&state, &uri, &headers),
            has_courses: out.courses > 0,
            cache_hit: out.from_cache,
            stale: out.stale,
        });
    }
    let max_age = state.config.cache_ttl_seconds;
    Ok(calendar_response(
        out,
        &filename,
        disposition,
        max_age,
        &headers,
    ))
}

fn file_name(resource: &str) -> String {
    let safe: String = resource
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '-'
            }
        })
        .collect();
    format!("{safe}.ics")
}

fn calendar_response(
    out: celcat::CalendarOutput,
    filename: &str,
    disposition: &str,
    max_age: u64,
    req: &HeaderMap,
) -> Response {
    let etag = format!("\"{}\"", &hex(&Sha256::digest(&out.ics))[..32]);
    // Un calendrier de secours ne doit pas être gardé par les proxys.
    let cache_control = if out.stale {
        "no-cache".to_string()
    } else {
        format!("public, max-age={max_age}")
    };
    let state = match (out.stale, out.from_cache) {
        (true, _) => "STALE",
        (_, true) => "HIT",
        _ => "MISS",
    };
    let mut h = HeaderMap::new();
    for (name, value) in [
        ("content-type", "text/calendar; charset=utf-8".to_string()),
        (
            "content-disposition",
            format!("{disposition}; filename=\"{filename}\""),
        ),
        ("cache-control", cache_control),
        ("etag", etag),
        ("x-cache", state.to_string()),
        ("x-data-age", (out.oldest_ms / 1000).to_string()),
    ] {
        if let Ok(v) = HeaderValue::from_str(&value) {
            h.insert(name, v);
        }
    }
    if h.get("etag").is_some_and(|e| matches_etag(req, e)) {
        return (StatusCode::NOT_MODIFIED, h).into_response();
    }
    (h, out.ics).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Date {
        parse_date(s).unwrap()
    }

    fn lim(default_past: i64, default_range: i64, max_range: i64) -> RangeLimits {
        RangeLimits {
            default_past,
            default_range,
            max_range,
        }
    }

    #[test]
    fn range_defaults_and_rolling() {
        let today = d("2026-12-13");
        let range = |s, e, p, f, l| compute_range(today, s, e, p, f, l);
        assert_eq!(
            range(None, None, None, None, lim(0, 90, 366)).unwrap(),
            (today, d("2027-03-13"))
        );
        assert_eq!(
            range(None, None, Some(14), Some(120), lim(0, 90, 366)).unwrap(),
            (d("2026-11-29"), add_days(today, 120))
        );
        // Trop long : refusé proprement, sans panique.
        assert!(range(None, None, Some(i64::MAX), Some(i64::MAX), lim(0, 90, 366)).is_err());
        assert!(range(None, None, Some(10_000), None, lim(0, 90, 366)).is_err());
        assert!(range(None, None, Some(5), Some(5), lim(5, 5, 1)).is_err());
        assert!(range(None, None, None, None, lim(-5, -5, 1)).is_ok());
    }

    #[test]
    fn range_with_explicit_dates() {
        let today = d("2026-12-13");
        let range =
            |s: &str, e: Option<&str>, l| compute_range(today, Some(d(s)), e.map(d), None, None, l);
        assert_eq!(
            range("2026-01-01", None, lim(0, 90, 366)).unwrap().1,
            d("2026-04-01")
        );
        let (s, e) = range("2027-02-01", None, lim(0, 9_999, 366)).unwrap();
        assert_eq!(days_between(s, e), 366);
        assert!(range("1999-01-01", None, lim(0, 90, 366)).is_err());
        assert!(range("2026-05-02", Some("2026-05-01"), lim(0, 90, 366)).is_err());
        assert!(range("2026-01-01", Some("2027-12-01"), lim(0, 90, 366)).is_err());
        assert!(range("2026-01-01", Some("2101-01-01"), lim(0, 90, 40_000)).is_err());
    }

    #[test]
    fn client_ip_cannot_be_forged() {
        let peer: SocketAddr = "10.0.0.1:1234".parse().unwrap();
        let mut h = HeaderMap::new();
        assert_eq!(client_ip(&h, peer), peer.ip());
        // Le client a envoyé la première adresse, le proxy a ajouté la seconde.
        h.insert(
            "x-forwarded-for",
            HeaderValue::from_static("1.2.3.4, 203.0.113.5"),
        );
        assert_eq!(client_ip(&h, peer).to_string(), "203.0.113.5");
        h.insert(
            "x-forwarded-for",
            HeaderValue::from_static("n'importe quoi"),
        );
        assert_eq!(client_ip(&h, peer), peer.ip());
    }

    #[test]
    fn file_names_are_safe() {
        assert_eq!(file_name("A22/ \"é\r\n"), "A22------.ics");
    }
}
