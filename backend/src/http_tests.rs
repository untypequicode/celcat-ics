//! Tests de bout en bout avec un faux serveur Celcat local (127.0.0.1).
//!
//! L'instance configurée est toujours acceptée et n'est pas filtrée par le résolveur DNS : le faux
//! serveur est donc simplement `CELCAT_BASE_URL`, sans rien affaiblir pour la production.

use crate::api;
use crate::config::Config;
use crate::state::AppState;
use axum::Router;
use axum::extract::State;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde_json::Value;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::TcpListener;

#[derive(Clone)]
enum Mode {
    /// Statut, en-tête `Location`, corps.
    Reply(u16, Option<&'static str>, String),
    /// Ne répond jamais (provoque le délai dépassé côté serveur).
    Hang,
}

#[derive(Clone)]
struct Mock {
    mode: Arc<Mutex<Mode>>,
    hits: Arc<AtomicU32>,
}

async fn mock_handler(State(m): State<Mock>) -> Response {
    m.hits.fetch_add(1, Ordering::SeqCst);
    let mode = m.mode.lock().unwrap().clone();
    match mode {
        Mode::Hang => {
            tokio::time::sleep(Duration::from_secs(30)).await;
            StatusCode::OK.into_response()
        }
        Mode::Reply(status, location, body) => {
            let mut res = (StatusCode::from_u16(status).unwrap(), body).into_response();
            if let Some(l) = location {
                res.headers_mut()
                    .insert(header::LOCATION, l.parse().unwrap());
            }
            res
        }
    }
}

const EVENTS: &str = r#"[{"id":"1","start":"2026-12-02T14:00:00","end":"2026-12-02T17:00:00","allDay":false,"eventCategory":"TP","description":"Algo"}]"#;
const URL: &str = "/calendar.ics?resource_id=g1&start=2026-12-01&end=2026-12-02";

fn ok(body: &str) -> Mode {
    Mode::Reply(200, None, body.into())
}

struct Env {
    mock: Mock,
    state: Arc<AppState>,
    api: String,
    admin: String,
    http: reqwest::Client,
    dir: tempfile::TempDir,
}

async fn serve(app: Router) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let app = app.into_make_service_with_connect_info::<SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    url
}

impl Env {
    async fn new(mode: Mode) -> Env {
        let mock = Mock {
            mode: Arc::new(Mutex::new(mode)),
            hits: Arc::default(),
        };
        let app = Router::new()
            .route("/calendar/Home/GetCalendarData", post(mock_handler))
            .route("/calendar/Home/ReadResourceListItems", get(mock_handler))
            .with_state(mock.clone());
        let base = format!("{}/calendar", serve(app).await);
        Self::with_base(mock, base).await
    }

    async fn with_base(mock: Mock, base: String) -> Env {
        let dir = tempfile::tempdir().unwrap();
        let config = Config::from_lookup(|k| {
            Some(match k {
                "CELCAT_BASE_URL" => base.clone(),
                "REQUEST_TIMEOUT_SECONDS" | "CACHE_TTL_SECONDS" => "1".into(),
                "REQUEST_SLEEP_SECONDS" => "0".into(),
                "CACHE_DIR" => dir.path().join("cache").to_string_lossy().into_owned(),
                "SITE_URL" => "http://127.0.0.1".into(),
                _ => return None,
            })
        })
        .unwrap();
        let state = AppState::new(config).await.unwrap();
        Env {
            mock,
            api: serve(api::router(state.clone(), None)).await,
            admin: serve(api::admin_router(state.clone(), None)).await,
            state,
            http: reqwest::Client::new(),
            dir,
        }
    }

    fn set(&self, mode: Mode) {
        *self.mock.mode.lock().unwrap() = mode;
    }

    fn hits(&self) -> u32 {
        self.mock.hits.load(Ordering::SeqCst)
    }

    async fn get(&self, path: &str) -> reqwest::Response {
        self.http
            .get(format!("{}{path}", self.api))
            .send()
            .await
            .unwrap()
    }

    fn files(&self) -> usize {
        std::fs::read_dir(self.dir.path().join("cache"))
            .unwrap()
            .filter(|e| {
                e.as_ref()
                    .unwrap()
                    .path()
                    .extension()
                    .is_some_and(|x| x == "json")
            })
            .count()
    }

    async fn report(&self) -> Value {
        let url = format!("{}/admin/stats.json", self.admin);
        self.http
            .get(url)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap()
    }
}

#[tokio::test]
async fn answers_that_are_not_celcat_are_never_cached() {
    for (name, mode) in [
        ("302", Mode::Reply(302, Some("/login"), String::new())),
        ("401", Mode::Reply(401, None, String::new())),
        ("403", Mode::Reply(403, None, String::new())),
        ("500", Mode::Reply(500, None, String::new())),
        ("corps vide", ok("  \n")),
        ("HTML", ok("<html><body>Connexion SSO</body></html>")),
        ("autre JSON", ok(r#"[{"a":1},{"b":2}]"#)),
        ("trop gros", ok(&format!("[{}]", " ".repeat(5 << 20)))),
    ] {
        let env = Env::new(mode).await;
        // 502, jamais 401 : Apple Calendrier désactiverait l'abonnement.
        let r = env.get(URL).await;
        assert_eq!(r.status(), StatusCode::BAD_GATEWAY, "{name}");
        assert_eq!(r.headers()[header::RETRY_AFTER], "300", "{name}");
        assert_eq!(r.headers()["x-robots-tag"], "noindex, nofollow", "{name}");
        assert_eq!(
            (env.state.blocks.mem_entries(), env.files()),
            (0, 0),
            "{name}"
        );
        assert_eq!(env.report().await["days"][0]["errors"], 1, "{name}");
    }
}

#[tokio::test]
async fn unreachable_celcat_is_503() {
    // Connexion refusée : on réserve un port puis on le libère.
    let port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let mock = Mock {
        mode: Arc::new(Mutex::new(Mode::Hang)),
        hits: Arc::default(),
    };
    let env = Env::with_base(mock, format!("http://127.0.0.1:{port}/calendar")).await;
    assert_eq!(env.get(URL).await.status(), StatusCode::SERVICE_UNAVAILABLE);

    // Délai dépassé (le faux Celcat ne répond jamais), puis disjoncteur : plus aucun appel.
    let env = Env::new(Mode::Hang).await;
    assert_eq!(env.get(URL).await.status(), StatusCode::SERVICE_UNAVAILABLE);
    let hits = env.hits();
    assert_eq!(env.get(URL).await.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(
        env.get("/resources?q=abc").await.status(),
        StatusCode::SERVICE_UNAVAILABLE
    );
    assert_eq!(env.hits(), hits);
    assert_eq!(env.files(), 0);
}

#[tokio::test]
async fn stale_calendar_is_served_when_celcat_goes_down() {
    let env = Env::new(ok(EVENTS)).await;
    let r = env.get(URL).await;
    assert_eq!(r.status(), StatusCode::OK);
    assert_eq!(r.headers()["x-cache"], "MISS");
    assert_eq!(r.headers()[header::CACHE_CONTROL], "public, max-age=1");
    let etag = r.headers()[header::ETAG].clone();
    assert!(r.text().await.unwrap().contains("BEGIN:VEVENT"));
    assert_eq!(env.files(), 1, "le bloc doit être écrit sur disque");
    let r = env
        .http
        .get(format!("{}{URL}", env.api))
        .header(header::IF_NONE_MATCH, etag)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::NOT_MODIFIED);

    // Celcat ne répond plus ; la donnée devient assez vieille (> 2 x TTL) pour servir de secours.
    env.set(Mode::Hang);
    tokio::time::sleep(Duration::from_millis(2300)).await;
    // Cette requête sert le cache et déclenche un rafraîchissement en arrière-plan qui échoue.
    assert_eq!(env.get(URL).await.status(), StatusCode::OK);
    let base = &env.state.config.celcat_base_url;
    for _ in 0..50 {
        if env.state.celcat_down.contains_key(base) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let r = env.get(URL).await;
    assert_eq!(r.status(), StatusCode::OK);
    assert_eq!(r.headers()["x-cache"], "STALE");
    assert_eq!(r.headers()[header::CACHE_CONTROL], "no-cache");
    let ics = r.text().await.unwrap();
    assert!(ics.contains("BEGIN:VEVENT") && ics.contains("Celcat injoignable"));
}

#[tokio::test]
async fn sudden_empty_answer_keeps_the_courses() {
    let env = Env::new(ok(EVENTS)).await;
    env.get(URL).await;
    env.set(ok("[]"));
    tokio::time::sleep(Duration::from_millis(1100)).await;
    for _ in 0..3 {
        let ics = env.get(URL).await.text().await.unwrap();
        assert!(ics.contains("BEGIN:VEVENT"));
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

#[tokio::test]
async fn cookie_links_are_gone() {
    let env = Env::new(ok(EVENTS)).await;
    for extra in ["cookie=a%3Db", "token=abc"] {
        let r = env.get(&format!("{URL}&{extra}")).await;
        assert_eq!(r.status(), StatusCode::GONE);
        assert!(!r.text().await.unwrap().contains("BEGIN"));
    }
    // Un paramètre vide n'a jamais voulu dire « avec cookie ».
    assert_eq!(
        env.get(&format!("{URL}&cookie=&no_cache=true"))
            .await
            .status(),
        200
    );
    let r = env
        .http
        .post(format!("{}/token", env.api))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::GONE);
}

#[tokio::test]
async fn invalid_requests_never_reach_celcat() {
    let env = Env::new(ok(EVENTS)).await;
    for path in [
        "/calendar.ics",
        "/calendar.ics?resource_id=%20",
        "/calendar.ics?resource_id=g&start=hier",
        "/calendar.ics?resource_id=g&resource_type=nope",
        "/calendar.ics?resource_id=g&base_url=http://127.0.0.1:9/calendar",
        "/calendar.ics?resource_id=g&base_url=http://169.254.169.254/",
        "/calendar.ics?resource_id=g&past_days=9999",
        "/calendar.ics?resource_id=g&colors=%7B%22a%22%3A%22x%0Ay%22%7D",
        "/calendar.ics?resource_id=g&disposition=x",
        "/resources?q=abc&base_url=http://localhost/",
        "/resources/sample?resource_type=nope",
    ] {
        assert_eq!(
            env.get(path).await.status(),
            StatusCode::BAD_REQUEST,
            "{path}"
        );
    }
    assert_eq!(env.hits(), 0);
}

#[tokio::test]
async fn search_is_cached_and_rate_limited() {
    let env = Env::new(ok(
        r#"{"total":1,"results":[{"id":"G1 ","dept":" Info "}]}"#,
    ))
    .await;
    for _ in 0..2 {
        let json: Value = env.get("/resources?q=abc").await.json().await.unwrap();
        assert_eq!(
            json["results"][0],
            serde_json::json!({ "id": "G1 ", "label": "G1", "dept": "Info" })
        );
    }
    assert_eq!(env.hits(), 1);
    let limit = env.state.config.resources_rate_per_minute;
    let mut last = StatusCode::OK;
    for i in 0..limit {
        // Une adresse inventée par le client ne remet pas le compteur à zéro.
        let r = env
            .http
            .get(format!("{}/resources?q=abc{i}", env.api))
            .header("x-forwarded-for", format!("1.1.1.{i}, 9.9.9.9"))
            .send();
        last = r.await.unwrap().status();
    }
    assert_eq!(last, StatusCode::OK);
    let r = env
        .http
        .get(format!("{}/resources?q=encore", env.api))
        .header("x-forwarded-for", "9.9.9.9")
        .send();
    assert_eq!(r.await.unwrap().status(), StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn sample_returns_distinct_items() {
    let body = r#"{"total":5,"results":[{"id":"G1 ","dept":" Info "},{"id":"  "},{"id":"G2"},{"id":"G3"},{"id":"G4"}]}"#;
    let env = Env::new(ok(body)).await;
    let json: Value = env
        .get("/resources/sample?count=99")
        .await
        .json()
        .await
        .unwrap();
    let mut ids: Vec<&str> = json["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_str().unwrap())
        .collect();
    ids.sort();
    assert_eq!(ids, ["G1 ", "G2", "G3", "G4"]);
    let hits = env.hits();
    env.get("/resources/sample?count=2").await;
    assert_eq!(env.hits(), hits);
}

#[tokio::test]
async fn stats_count_agendas_not_previews() {
    let env = Env::new(ok(EVENTS)).await;
    let call = |extra: &str, agent: &str, host: &str, browser: bool| {
        let mut r = env
            .http
            .get(format!("{}{URL}{extra}", env.api))
            .header(header::USER_AGENT, agent)
            .header(header::HOST, host);
        if browser {
            r = r.header("sec-fetch-mode", "cors");
        }
        r.send()
    };
    call("", "Mozilla/5.0 Firefox", "127.0.0.1", true)
        .await
        .unwrap();
    call("", "Google-Calendar-Importer", "127.0.0.1", false)
        .await
        .unwrap();
    call(
        "&calendar_name=Secret",
        "iOS/18 dataaccessd/1.0",
        "api.ancien.fr",
        false,
    )
    .await
    .unwrap();
    let r = env.report().await;
    let day = &r["days"][0];
    assert_eq!((&day["previews"], &day["reads"]), (&1.into(), &2.into()));
    assert_eq!(
        (&day["active_links"], &day["legacy_links"]),
        (&2.into(), &1.into())
    );
    assert_eq!(r["timetables"].as_array().unwrap().len(), 1);
    assert_eq!(r["timetables"][0]["resource"], "g1");
    assert!(!r.to_string().contains("Secret"));
    // Rien de tout cela n'est accessible par l'écoute publique.
    for path in ["/admin", "/admin/stats.json"] {
        assert_eq!(env.get(path).await.status(), StatusCode::NOT_FOUND);
    }
}

#[tokio::test]
async fn memory_per_calendar_is_bounded() {
    // Chaque bloc est accepté, mais pas leur somme sur une année.
    let text = "x".repeat(1200);
    let events: Vec<String> = (0..1000)
        .map(|i| format!(r#"{{"id":"{i}","start":"2026-12-02T14:00:00","description":"{text}"}}"#))
        .collect();
    let env = Env::new(ok(&format!("[{}]", events.join(",")))).await;
    assert_eq!(env.get(URL).await.status(), StatusCode::OK);
    let year = "/calendar.ics?resource_id=g1&start=2026-06-01&end=2027-05-31";
    assert_eq!(env.get(year).await.status(), StatusCode::BAD_GATEWAY);
    // Budget des réponses en cours d'envoi : rendu une fois la réponse envoyée.
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(env.state.body_kib.available_permits(), 32 * 1024);
    let all = env.state.body_kib.clone().try_acquire_many_owned(32 * 1024);
    assert_eq!(env.get(URL).await.status(), StatusCode::SERVICE_UNAVAILABLE);
    drop(all);
    assert_eq!(env.get(URL).await.status(), StatusCode::OK);
}
