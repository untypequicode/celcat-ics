//! État partagé entre toutes les requêtes.

use crate::celcat::{CelcatError, Resource};
use crate::config::Config;
use crate::net::build_http_client;
use crate::stats::Stats;
use crate::store::{BlockStore, Budget, KeyLocks};
use moka::future::Cache;
use std::collections::HashSet;
use std::sync::atomic::AtomicU32;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::Semaphore;

pub struct AppState {
    pub config: Config,
    pub http_client: reqwest::Client,
    pub stats: Stats,
    /// Événements par bloc de dates. Conservés `stale_ttl` : sert de secours si Celcat tombe.
    pub blocks: BlockStore,
    /// Verrous par bloc pour que deux requêtes simultanées ne sollicitent Celcat qu'une fois.
    pub locks: KeyLocks,
    /// Instances Celcat injoignables (disjoncteur, 60 s).
    pub celcat_down: Cache<String, ()>,
    /// Échecs récents par bloc (30 s) : évite de marteler Celcat et fait échouer vite les files d'attente.
    pub neg_cache: Cache<String, CelcatError>,
    /// Blocs dont le dernier rafraîchissement a échoué (raison), jusqu'au prochain succès.
    pub refresh_failed: Cache<String, String>,
    /// Blocs en cours de rafraîchissement en arrière-plan.
    pub refreshing: Mutex<HashSet<String>>,
    /// Depuis quand un bloc est revenu vide alors qu'il contenait des cours.
    pub empty_since: Cache<String, u64>,
    /// Résultats de recherche de ressources (1 h).
    pub search_cache: Cache<String, Arc<Vec<Resource>>>,
    /// Page de ressources candidates aux suggestions par (instance, type) (10 min).
    pub sample_cache: Cache<String, Arc<Vec<Resource>>>,
    /// Requêtes simultanées vers Celcat, tous clients confondus.
    pub fetch_sem: Semaphore,
    /// Part de `fetch_sem` ouverte aux instances hors liste de confiance.
    pub public_sem: Semaphore,
    /// Calendriers construits et réponses lues en même temps (mémoire et processeur).
    pub build_sem: Semaphore,
    /// Mémoire (Kio) des calendriers en cours d'envoi.
    pub body_kib: Arc<Semaphore>,
    /// Requêtes entrantes en cours de traitement.
    pub request_sem: Arc<Semaphore>,
    /// Compteurs de recherche par IP, et d'appels par instance (fenêtre fixe d'une minute).
    pub rate: Cache<String, Arc<AtomicU32>>,
    pub instance_rate: Cache<String, Arc<AtomicU32>>,
}

impl AppState {
    pub async fn new(config: Config) -> anyhow::Result<Arc<Self>> {
        fn cache<V: Clone + Send + Sync + 'static>(entries: u64, secs: u64) -> Cache<String, V> {
            Cache::builder()
                .max_capacity(entries)
                .time_to_live(Duration::from_secs(secs))
                .build()
        }
        let blocks = BlockStore::open(
            config.cache_dir.clone(),
            Budget {
                max_age: Duration::from_secs(
                    config.stale_ttl_seconds.max(config.cache_ttl_seconds),
                ),
                disk_files: config.disk_cache_max_files,
                disk_bytes: config.disk_cache_mb.saturating_mul(1024 * 1024),
                mem_bytes: config.mem_cache_mb.saturating_mul(1024 * 1024),
            },
        )
        .await;
        Ok(Arc::new(AppState {
            http_client: build_http_client(&config)?,
            stats: Stats::open(config.stats_dir.clone())?,
            blocks,
            locks: KeyLocks::default(),
            celcat_down: cache(10_000, 60),
            neg_cache: cache(20_000, 30),
            refresh_failed: cache(20_000, 3_600),
            refreshing: Mutex::new(HashSet::new()),
            empty_since: cache(5_000, 86_400),
            search_cache: cache(1_000, 3_600),
            sample_cache: cache(200, 600),
            fetch_sem: Semaphore::new(config.max_parallel_fetches),
            public_sem: Semaphore::new((config.max_parallel_fetches / 2).max(1)),
            build_sem: Semaphore::new(2),
            body_kib: Arc::new(Semaphore::new(32 * 1024)),
            request_sem: Arc::new(Semaphore::new(config.max_concurrent_requests)),
            rate: cache(50_000, 60),
            instance_rate: cache(10_000, 60),
            config,
        }))
    }
}
