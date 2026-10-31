use moka::future::Cache;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tracing::{info, warn};

pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Événements bruts d'un bloc de dates, avec l'instant (ms depuis l'époque) de récupération.
#[derive(Clone)]
pub struct CachedBlock {
    pub events: Arc<Vec<Value>>,
    pub fetched_at: u64,
}

impl CachedBlock {
    pub fn age_ms(&self) -> u64 {
        now_ms().saturating_sub(self.fetched_at)
    }
}

#[derive(Serialize, Deserialize)]
struct DiskBlock {
    key: String,
    fetched_at: u64,
    events: Vec<Value>,
}

/// Cache des blocs : en mémoire, doublé d'une copie sur disque (si `dir` est défini) pour que les
/// emplois du temps survivent à un redémarrage pendant une panne de Celcat.
pub struct BlockStore {
    mem: Cache<String, CachedBlock>,
    dir: Option<PathBuf>,
    max_age_ms: u64,
}

impl BlockStore {
    pub async fn new(dir: Option<PathBuf>, max_age_secs: u64) -> Self {
        let dir = match dir {
            Some(d) => match tokio::fs::create_dir_all(&d).await {
                Ok(()) => Some(d),
                Err(e) => {
                    warn!("Cache disque désactivé, impossible de créer {}: {}", d.display(), e);
                    None
                }
            },
            None => None,
        };
        let store = BlockStore {
            mem: Cache::builder()
                .max_capacity(5_000)
                .time_to_live(std::time::Duration::from_secs(max_age_secs))
                .build(),
            dir,
            max_age_ms: max_age_secs * 1000,
        };
        store.purge_disk().await;
        store
    }

    fn path_for(&self, key: &str) -> Option<PathBuf> {
        let dir = self.dir.as_ref()?;
        Some(dir.join(format!("{}.json", hex::encode(Sha256::digest(key.as_bytes())))))
    }

    pub async fn get(&self, key: &str) -> Option<CachedBlock> {
        if let Some(b) = self.mem.get(key).await {
            return Some(b);
        }
        let path = self.path_for(key)?;
        let raw = tokio::fs::read(&path).await.ok()?;
        let disk: DiskBlock = serde_json::from_slice(&raw).ok()?;
        if disk.key != key || now_ms().saturating_sub(disk.fetched_at) > self.max_age_ms {
            return None;
        }
        let block = CachedBlock { events: Arc::new(disk.events), fetched_at: disk.fetched_at };
        self.mem.insert(key.to_string(), block.clone()).await;
        Some(block)
    }

    pub async fn put(&self, key: &str, block: CachedBlock) {
        self.mem.insert(key.to_string(), block.clone()).await;
        let Some(path) = self.path_for(key) else { return };
        let disk = DiskBlock { key: key.to_string(), fetched_at: block.fetched_at, events: block.events.to_vec() };
        let Ok(bytes) = serde_json::to_vec(&disk) else { return };
        // Écriture atomique : un fichier à moitié écrit ne doit jamais être relu.
        let tmp = path.with_extension(format!("tmp{}", std::process::id()));
        let res = async {
            tokio::fs::write(&tmp, &bytes).await?;
            tokio::fs::rename(&tmp, &path).await
        }
        .await;
        if let Err(e) = res {
            warn!("Écriture du cache disque impossible ({}): {}", path.display(), e);
            let _ = tokio::fs::remove_file(&tmp).await;
        }
    }

    pub fn mem_entries(&self) -> u64 {
        self.mem.entry_count()
    }

    pub fn disk_enabled(&self) -> bool {
        self.dir.is_some()
    }

    /// Supprime les fichiers trop vieux pour servir de secours.
    async fn purge_disk(&self) {
        let Some(dir) = &self.dir else { return };
        let Ok(mut entries) = tokio::fs::read_dir(dir).await else { return };
        let (mut kept, mut removed) = (0, 0);
        let max_age = std::time::Duration::from_millis(self.max_age_ms);
        while let Ok(Some(entry)) = entries.next_entry().await {
            let old = entry
                .metadata()
                .await
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.elapsed().ok())
                .map(|age| age > max_age)
                .unwrap_or(false);
            let is_tmp = entry.path().extension().map(|e| e != "json").unwrap_or(true);
            if old || is_tmp {
                let _ = tokio::fs::remove_file(entry.path()).await;
                removed += 1;
            } else {
                kept += 1;
            }
        }
        info!("Cache disque {} : {} bloc(s) conservé(s), {} supprimé(s)", dir.display(), kept, removed);
    }
}
