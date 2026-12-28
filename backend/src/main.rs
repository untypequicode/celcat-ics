//! Celcat → ICS : le site, l'API iCal et la page de statistiques, dans un seul programme.

mod api;
mod celcat;
mod config;
mod event;
#[cfg(test)]
mod http_tests;
mod ics;
mod net;
mod site;
mod state;
mod stats;
mod store;
mod time;

use anyhow::Context;
use config::Config;
use site::Site;
use state::AppState;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::watch;
use tracing::{info, warn};

fn main() -> anyhow::Result<()> {
    let _ = dotenvy::dotenv(); // Charge .env si présent
    let config = Config::from_env()?;
    // Sonde de santé : l'image ne contient ni shell ni curl.
    if std::env::args().nth(1).as_deref() == Some("healthcheck") {
        return healthcheck(&config.bind_addr);
    }
    let level = std::env::var("RUST_LOG")
        .ok()
        .and_then(|l| l.parse().ok())
        .unwrap_or(tracing::Level::INFO);
    tracing_subscriber::fmt().with_max_level(level).init();
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .max_blocking_threads(16)
        .enable_all()
        .build()?
        .block_on(run(config))
}

fn healthcheck(bind_addr: &str) -> anyhow::Result<()> {
    use std::io::{Read, Write};
    let port = bind_addr.rsplit(':').next().unwrap_or("8000");
    let addr: SocketAddr = format!("127.0.0.1:{port}").parse()?;
    let limit = Duration::from_secs(4);
    let mut s = std::net::TcpStream::connect_timeout(&addr, limit)?;
    s.set_read_timeout(Some(limit))?;
    s.write_all(b"GET /health HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")?;
    let mut answer = [0; 12];
    s.read_exact(&mut answer)?;
    anyhow::ensure!(&answer == b"HTTP/1.1 200", "réponse inattendue");
    Ok(())
}

async fn run(config: Config) -> anyhow::Result<()> {
    if std::env::var("CELCAT_COOKIE").is_ok_and(|v| !v.trim().is_empty()) {
        warn!(
            "CELCAT_COOKIE est ignoré : les instances qui exigent une session ne sont plus prises en charge"
        );
    }
    let site = match &config.site_dir {
        Some(dir) => Some(Arc::new(Site::load(dir, &config)?)),
        None => {
            info!("SITE_DIR non défini : API seule, sans le site");
            None
        }
    };
    let state = AppState::new(config).await?;
    state
        .blocks
        .migrate(|base| net::resolve_instance(Some(base), &state.config).is_ok_and(|i| i.trusted))
        .await;
    state.blocks.purge().await;

    let every = |secs| tokio::time::interval(Duration::from_secs(secs));
    tokio::spawn({
        let state = state.clone();
        async move {
            let (mut purge, mut save) = (every(3_600), every(60));
            purge.tick().await; // le premier tour est immédiat
            loop {
                tokio::select! {
                    _ = purge.tick() => state.blocks.purge().await,
                    _ = save.tick() => state.stats.save().await,
                }
            }
        }
    });

    let (stop, stopped) = watch::channel(false);
    let bind = async |addr: &str| {
        TcpListener::bind(addr)
            .await
            .with_context(|| format!("impossible d'écouter sur {addr}"))
    };
    let listener = bind(&state.config.bind_addr).await?;
    info!("Serveur démarré sur http://{}", state.config.bind_addr);
    let mut servers = tokio::task::JoinSet::new();
    let app = api::router(state.clone(), site.clone())
        .into_make_service_with_connect_info::<SocketAddr>();
    servers.spawn(
        axum::serve(listener, app)
            .with_graceful_shutdown(wait_for(stopped.clone()))
            .into_future(),
    );
    if let Some(addr) = &state.config.admin_addr {
        let listener = bind(addr).await?;
        info!("Statistiques sur http://{addr}/admin (à placer derrière une authentification)");
        let app = api::admin_router(state.clone(), site);
        servers.spawn(
            axum::serve(listener, app)
                .with_graceful_shutdown(wait_for(stopped))
                .into_future(),
        );
    }

    tokio::select! {
        r = servers.join_next() => { r.transpose()?.transpose()?; }
        _ = shutdown_signal() => {}
    }
    info!("Arrêt du serveur");
    // Arrêt borné : Docker envoie SIGKILL après 10 s, on abandonne les connexions lentes avant.
    let _ = stop.send(true);
    let drained = async { while servers.join_next().await.is_some() {} };
    if tokio::time::timeout(Duration::from_secs(8), drained)
        .await
        .is_err()
    {
        warn!("Arrêt forcé : des connexions étaient encore ouvertes");
    }
    state.stats.save().await;
    Ok(())
}

async fn wait_for(mut stopped: watch::Receiver<bool>) {
    let _ = stopped.wait_for(|s| *s).await;
}

async fn shutdown_signal() {
    use tokio::signal::unix::{SignalKind, signal};
    let term = async {
        match signal(SignalKind::terminate()) {
            Ok(mut s) => {
                s.recv().await;
            }
            Err(_) => std::future::pending().await,
        }
    };
    tokio::select! { _ = tokio::signal::ctrl_c() => {}, _ = term => {} }
}
