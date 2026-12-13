//! Tests de bout en bout avec un faux serveur Celcat local (127.0.0.1).
//!
//! L'hôte de `CELCAT_BASE_URL` est toujours accepté par `validate_base_url` et n'est pas filtré
//! par le résolveur DNS : le faux serveur est donc simplement configuré comme instance Celcat du
//! serveur, sans rien affaiblir pour la production.

use super::*;
use axum::{body::Body, routing::post as route_post};
use celcat::CelcatError;
use std::time::Duration as StdDuration;

#[derive(Clone)]
enum Mode {
    /// Statut, en-têtes supplémentaires, corps.
    Reply(u16, Vec<(&'static str, &'static str)>, String),
    /// Ne répond jamais (provoque le délai dépassé côté serveur).
    Hang,
}

#[derive(Clone)]
struct Mock {
    mode: Arc<Mutex<Mode>>,
    hits: Arc<AtomicU32>,
    last_cookie: Arc<Mutex<Option<String>>>,
}

async fn mock_handler(State(m): State<Mock>, headers: HeaderMap) -> Response {
    m.hits.fetch_add(1, Ordering::SeqCst);
    *m.last_cookie.lock().unwrap() = headers
        .get(header::COOKIE)
        .and_then(|v| v.to_str().ok())
        .map(String::from);
    let mode = m.mode.lock().unwrap().clone();
    match mode {
        Mode::Hang => {
            tokio::time::sleep(StdDuration::from_secs(30)).await;
            StatusCode::OK.into_response()
        }
        Mode::Reply(status, extra, body) => {
            let mut b = Response::builder().status(status);
            for (k, v) in extra {
                b = b.header(k, v);
            }
            b.body(Body::from(body)).unwrap()
        }
    }
}

const EVENTS: &str = r#"[{"id":"1","start":"2026-12-02T14:00:00","end":"2026-12-02T17:00:00","allDay":false,"eventCategory":"TP","description":"Algo"}]"#;
const URL: &str = "/calendar.ics?resource_id=g1&start=2026-12-01&end=2026-12-02";

struct Env {
    mock: Mock,
    state: Arc<AppState>,
    base: String,
    api: String,
    http: reqwest::Client,
    dir: tempfile::TempDir,
}

impl Env {
    async fn new(mode: Mode, token: bool) -> Env {
        let mock = Mock {
            mode: Arc::new(Mutex::new(mode)),
            hits: Arc::new(AtomicU32::new(0)),
            last_cookie: Arc::new(Mutex::new(None)),
        };
        let app = Router::new()
            .route("/calendar/Home/GetCalendarData", route_post(mock_handler))
            .route("/calendar/Home/ReadResourceListItems", get(mock_handler))
            .with_state(mock.clone());
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/calendar", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        Self::with_base(mock, base, token).await
    }

    async fn with_base(mock: Mock, base: String, token: bool) -> Env {
        let dir = tempfile::tempdir().unwrap();
        let mut config: Config =
            envy::from_iter::<_, Config>(Vec::<(String, String)>::new()).unwrap();
        config.celcat_base_url = base.clone();
        config.request_timeout_seconds = 1;
        config.cache_ttl_seconds = 1;
        config.request_sleep_seconds = 0.0;
        config.cache_dir = Some(dir.path().to_string_lossy().into_owned());
        let http = build_http_client(&config).unwrap();
        let blocks = BlockStore::new(Some(dir.path().to_path_buf()), 3600, 100, 8 << 20).await;
        let key = token.then(|| TokenKey::parse(&"ab".repeat(32)).unwrap());
        let state = build_state(config.clone(), http, blocks, key);
        let app = build_router(state.clone(), &config);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let api = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            axum::serve(
                listener,
                app.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .await
            .unwrap()
        });
        Env {
            mock,
            state,
            base,
            api,
            http: reqwest::Client::new(),
            dir,
        }
    }

    async fn get(&self, path: &str) -> reqwest::Response {
        self.http
            .get(format!("{}{}", self.api, path))
            .send()
            .await
            .unwrap()
    }

    fn files(&self) -> usize {
        std::fs::read_dir(self.dir.path()).unwrap().count()
    }

    fn assert_nothing_cached(&self) {
        assert_eq!(self.state.blocks.mem_entries(), 0, "cache mémoire touché");
        assert_eq!(self.files(), 0, "cache disque touché");
    }

    /// Appel direct à `generate_calendar`, pour vérifier le type d'erreur exact.
    async fn generate(&self, cookie: &str) -> Result<celcat::CalendarOutput, CelcatError> {
        celcat::generate_calendar(
            &self.state,
            celcat::CalendarRequest {
                base_url: &self.base,
                res_type: "group",
                res_id: "g1",
                start: NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
                end: NaiveDate::from_ymd_opt(2026, 12, 2).unwrap(),
                cookie,
                cal_name: "x",
                custom_colors: None,
            },
        )
        .await
    }
}

fn reply(status: u16, extra: Vec<(&'static str, &'static str)>, body: &str) -> Mode {
    Mode::Reply(status, extra, body.to_string())
}

#[tokio::test]
async fn expired_cookie_maps_to_auth_and_502_without_caching() {
    let cases = [
        ("302", reply(302, vec![("location", "/login")], "")),
        ("401", reply(401, vec![], "")),
        ("403", reply(403, vec![], "")),
        ("corps vide", reply(200, vec![], "  \n")),
        (
            "HTML",
            reply(
                200,
                vec![("content-type", "text/html")],
                "<html><body>Connexion SSO</body></html>",
            ),
        ),
    ];
    for (name, mode) in cases {
        // Appel direct : l'erreur est bien `CelcatError::Auth`.
        let env = Env::new(mode.clone(), false).await;
        let err = env.generate("session=expiree").await.err();
        assert!(
            matches!(err, Some(CelcatError::Auth(_))),
            "{name} : {err:?}"
        );
        assert_eq!(env.mock.hits.load(Ordering::SeqCst), 1, "{name}");
        env.assert_nothing_cached();

        // Par HTTP : 502 (jamais 401, Apple Calendar désactiverait l'abonnement), rien en cache.
        let env = Env::new(mode, false).await;
        let r = env.get(&format!("{URL}&cookie=session%3Dexpiree")).await;
        assert_eq!(r.status(), StatusCode::BAD_GATEWAY, "{name}");
        assert_eq!(r.headers()[header::RETRY_AFTER], "300", "{name}");
        assert_eq!(r.headers()["x-robots-tag"], "noindex, nofollow", "{name}");
        let body = r.text().await.unwrap();
        assert!(
            !body.contains("session=expiree"),
            "{name} : cookie dans la réponse"
        );
        env.assert_nothing_cached();
    }
}

#[tokio::test]
async fn empty_or_html_without_cookie_is_not_auth() {
    // Sans cookie, une réponse vide ou HTML n'est pas une session expirée : erreur « amont » (502 aussi).
    let env = Env::new(reply(200, vec![], ""), false).await;
    let err = env.generate("").await.err();
    assert!(matches!(err, Some(CelcatError::Upstream(_))), "{err:?}");
    env.assert_nothing_cached();
}

#[tokio::test]
async fn unreachable_celcat_is_503_without_caching() {
    // Connexion refusée : on réserve un port puis on le libère.
    let port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let mock = Mock {
        mode: Arc::new(Mutex::new(Mode::Hang)),
        hits: Arc::new(AtomicU32::new(0)),
        last_cookie: Arc::new(Mutex::new(None)),
    };
    let env = Env::with_base(mock, format!("http://127.0.0.1:{port}/calendar"), false).await;
    let err = env.generate("").await.err();
    assert!(matches!(err, Some(CelcatError::Unreachable(_))), "{err:?}");
    let r = env.get(URL).await;
    assert_eq!(r.status(), StatusCode::SERVICE_UNAVAILABLE);
    env.assert_nothing_cached();

    // Délai dépassé (le faux Celcat ne répond jamais, timeout de 1 s).
    let env = Env::new(Mode::Hang, false).await;
    let err = env.generate("").await.err();
    assert!(matches!(err, Some(CelcatError::Unreachable(_))), "{err:?}");
    env.assert_nothing_cached();
}

#[tokio::test]
async fn stale_calendar_is_served_when_celcat_goes_down() {
    let env = Env::new(reply(200, vec![], EVENTS), false).await;
    let r = env.get(URL).await;
    assert_eq!(r.status(), StatusCode::OK);
    assert_eq!(r.headers()["x-cache"], "MISS");
    assert!(r.text().await.unwrap().contains("BEGIN:VEVENT"));
    assert_eq!(env.files(), 1, "le bloc doit être écrit sur disque");

    // Celcat ne répond plus ; la donnée devient assez vieille (> 2 x TTL) pour servir de secours.
    *env.mock.mode.lock().unwrap() = Mode::Hang;
    tokio::time::sleep(StdDuration::from_millis(2300)).await;

    // Cette requête sert le cache et déclenche un rafraîchissement en arrière-plan qui échoue.
    let r = env.get(URL).await;
    assert_eq!(r.status(), StatusCode::OK);
    for _ in 0..50 {
        if env.state.celcat_down.get(&env.base).await.is_some() {
            break;
        }
        tokio::time::sleep(StdDuration::from_millis(100)).await;
    }
    assert!(env.state.celcat_down.get(&env.base).await.is_some());

    let r = env.get(URL).await;
    assert_eq!(r.status(), StatusCode::OK);
    assert_eq!(r.headers()["x-cache"], "STALE");
    assert_eq!(r.headers()[header::CACHE_CONTROL], "no-cache");
    let ics = r.text().await.unwrap();
    assert!(ics.contains("BEGIN:VEVENT"));
    assert!(ics.contains("Celcat injoignable"));
}

#[tokio::test]
async fn auth_failure_keeps_previous_cache() {
    // Un cookie qui expire ne doit pas effacer ce qui est déjà en cache.
    let env = Env::new(reply(200, vec![], EVENTS), false).await;
    let first = env.get(&format!("{URL}&cookie=a")).await;
    assert_eq!(first.status(), StatusCode::OK);
    assert_eq!(env.files(), 1);
    *env.mock.mode.lock().unwrap() = reply(302, vec![("location", "/login")], "");
    tokio::time::sleep(StdDuration::from_millis(1200)).await;
    let r = env.get(&format!("{URL}&cookie=a")).await;
    assert_eq!(r.status(), StatusCode::OK);
    assert!(r.text().await.unwrap().contains("BEGIN:VEVENT"));
    assert_eq!(env.files(), 1);
}

#[tokio::test]
async fn token_endpoint_disabled_without_secret() {
    let env = Env::new(reply(200, vec![], "[]"), false).await;
    let r = env
        .http
        .post(format!("{}/token", env.api))
        .json(&serde_json::json!({ "cookie": "a=b" }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::SERVICE_UNAVAILABLE);
    // Un jeton dans l'URL du calendrier est refusé aussi.
    let r = env.get(&format!("{URL}&token=abc")).await;
    assert_eq!(r.status(), StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn token_roundtrip_through_calendar() {
    let env = Env::new(reply(200, vec![], EVENTS), true).await;
    let post = |body: serde_json::Value| {
        env.http
            .post(format!("{}/token", env.api))
            .json(&body)
            .send()
    };

    let r = post(serde_json::json!({ "cookie": " ASP=secret123 " }))
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    assert_eq!(r.headers()[header::CACHE_CONTROL], "no-store");
    let token = r.json::<serde_json::Value>().await.unwrap()["token"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(!token.contains("secret123"));

    // Le calendrier se comporte comme avec un cookie : Celcat le reçoit, réponse « private ».
    let r = env.get(&format!("{URL}&token={token}")).await;
    assert_eq!(r.status(), StatusCode::OK);
    assert_eq!(r.headers()[header::CACHE_CONTROL], "private, max-age=1");
    assert_eq!(r.headers()[header::REFERRER_POLICY], "no-referrer");
    assert_eq!(
        env.mock.last_cookie.lock().unwrap().as_deref(),
        Some("ASP=secret123")
    );

    // Jeton altéré, ou présenté pour une autre instance : 400.
    // Altère un caractère du milieu (toujours vers une autre valeur) : le dernier caractère
    // base64 peut ne porter que des bits de bourrage, et le changer ne modifierait rien.
    let mid = token.len() / 2;
    let swap = if &token[mid..mid + 1] == "A" {
        "B"
    } else {
        "A"
    };
    let bad = format!("{}{}{}", &token[..mid], swap, &token[mid + 1..]);
    assert_eq!(
        env.get(&format!("{URL}&token={bad}")).await.status(),
        StatusCode::BAD_REQUEST
    );
    let r = env
        .get(&format!(
            "{URL}&token={token}&base_url=https://celcat.example.org/calendar"
        ))
        .await;
    assert_eq!(r.status(), StatusCode::BAD_REQUEST);
    assert!(r.text().await.unwrap().contains("Jeton invalide"));

    // Entrées invalides.
    for body in [
        serde_json::json!({ "cookie": "  " }),
        serde_json::json!({ "cookie": "a".repeat(5000) }),
        serde_json::json!({ "cookie": "a=b", "base_url": "http://127.0.0.1:9/calendar" }),
        serde_json::json!({ "nope": 1 }),
    ] {
        let r = post(body).await.unwrap();
        assert!(r.status().is_client_error(), "{}", r.status());
    }
    // Corps trop gros : 413.
    let r = env
        .http
        .post(format!("{}/token", env.api))
        .header(header::CONTENT_TYPE, "application/json")
        .body(format!("{{\"cookie\":\"{}\"}}", "a".repeat(9000)))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::PAYLOAD_TOO_LARGE);

    // Le cookie en clair (obsolète) reste accepté.
    let r = env.get(&format!("{URL}&cookie=ancien")).await;
    assert_eq!(r.status(), StatusCode::OK);
    assert_eq!(
        env.mock.last_cookie.lock().unwrap().as_deref(),
        Some("ancien")
    );
}

#[tokio::test]
async fn token_endpoint_is_rate_limited() {
    let env = Env::new(reply(200, vec![], "[]"), true).await;
    // Seuil par défaut (120/min) : on le dépasse avec des requêtes invalides, sans coût de chiffrement.
    let limit = env.state.config.resources_rate_per_minute;
    let mut last = StatusCode::OK;
    for _ in 0..=limit {
        last = env
            .http
            .post(format!("{}/token", env.api))
            .json(&serde_json::json!({ "cookie": "" }))
            .send()
            .await
            .unwrap()
            .status();
    }
    assert_eq!(last, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn sample_returns_random_items_from_celcat() {
    let body = r#"{"total":120,"results":[{"id":"G1 ","dept":" Info "},{"id":"  "},{"id":"G2"},{"id":"G3"},{"id":"G4"}]}"#;
    let env = Env::new(reply(200, vec![], body), false).await;
    let res = env
        .get("/resources/sample?resource_type=group&count=2")
        .await;
    assert_eq!(res.status(), StatusCode::OK);
    let json: Value = res.json().await.unwrap();
    let items = json["results"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    for it in items {
        let id = it["id"].as_str().unwrap();
        assert!(["G1 ", "G2", "G3", "G4"].contains(&id), "{id}");
        assert_eq!(it["label"].as_str().unwrap(), id.trim());
    }
    // Deuxième appel : servi par le cache, count borné à 6 (ici 4 candidats valides).
    let hits = env.mock.hits.load(Ordering::SeqCst);
    let res = env
        .get("/resources/sample?resource_type=group&count=99")
        .await;
    let json: Value = res.json().await.unwrap();
    assert_eq!(json["results"].as_array().unwrap().len(), 4);
    assert_eq!(env.mock.hits.load(Ordering::SeqCst), hits);
}

#[tokio::test]
async fn sample_rejects_invalid_resource_type() {
    let env = Env::new(reply(200, vec![], "{}"), false).await;
    let res = env.get("/resources/sample?resource_type=nope").await;
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    assert_eq!(env.mock.hits.load(Ordering::SeqCst), 0);
}
