use moka::future::Cache;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::io::AsyncWriteExt;
use tracing::{info, warn};

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Un fichier `.tmp` plus vieux que ça est un reste d'écriture interrompue.
const ORPHAN_TMP_AGE: std::time::Duration = std::time::Duration::from_secs(300);

/// Événements bruts d'un bloc de dates, avec l'instant (ms depuis l'époque) de récupération.
#[derive(Clone)]
pub struct CachedBlock {
    pub events: Arc<Vec<Value>>,
    pub fetched_at: u64,
}

impl CachedBlock {
    /// Âge du bloc. Une date de récupération dans le futur (horloge déréglée) ne doit pas rendre
    /// le bloc éternellement frais : on le considère alors comme tout juste périmé (`fresh_ms`).
    pub fn age_ms(&self, fresh_ms: u64) -> u64 {
        let now = now_ms();
        if self.fetched_at > now {
            fresh_ms
        } else {
            now - self.fetched_at
        }
    }

    /// Estimation grossière de l'empreinte mémoire (octets).
    fn weight(&self, key: &str) -> u32 {
        let total = self.events.iter().map(approx_size).sum::<usize>() + key.len() + 64;
        total.min(u32::MAX as usize) as u32
    }
}

fn approx_size(v: &Value) -> usize {
    match v {
        Value::Null | Value::Bool(_) => 16,
        Value::Number(_) => 24,
        Value::String(s) => s.len() + 24,
        Value::Array(a) => 24 + a.iter().map(approx_size).sum::<usize>(),
        Value::Object(o) => {
            48 + o
                .iter()
                .map(|(k, v)| k.len() + 32 + approx_size(v))
                .sum::<usize>()
        }
    }
}

#[derive(Deserialize)]
struct DiskBlock {
    key: String,
    fetched_at: u64,
    events: Vec<Value>,
}

/// Même format que `DiskBlock`, mais emprunté : évite de copier tous les événements à l'écriture.
#[derive(Serialize)]
struct DiskBlockRef<'a> {
    key: &'a str,
    fetched_at: u64,
    events: &'a [Value],
}

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Cache des blocs : en mémoire, doublé d'une copie sur disque (si `dir` est défini) pour que les
/// emplois du temps survivent à un redémarrage pendant une panne de Celcat.
pub struct BlockStore {
    mem: Cache<String, CachedBlock>,
    dir: Option<PathBuf>,
    max_age_ms: u64,
    max_files: usize,
}

impl BlockStore {
    pub async fn new(
        dir: Option<PathBuf>,
        max_age_secs: u64,
        max_files: usize,
        mem_budget_bytes: u64,
    ) -> Self {
        let dir = match dir {
            Some(d) => match tokio::fs::create_dir_all(&d).await {
                Ok(()) => Some(d),
                Err(e) => {
                    warn!(
                        "Cache disque désactivé, impossible de créer {}: {}",
                        d.display(),
                        e
                    );
                    None
                }
            },
            None => None,
        };
        let store = BlockStore {
            mem: Cache::builder()
                .max_capacity(mem_budget_bytes.max(1024 * 1024))
                .weigher(|k: &String, v: &CachedBlock| v.weight(k))
                .time_to_live(std::time::Duration::from_secs(max_age_secs))
                .build(),
            dir,
            max_age_ms: max_age_secs.saturating_mul(1000),
            max_files: max_files.max(1),
        };
        store.purge_disk().await;
        store
    }

    fn path_for(&self, key: &str) -> Option<PathBuf> {
        let dir = self.dir.as_ref()?;
        Some(dir.join(format!(
            "{}.json",
            hex::encode(Sha256::digest(key.as_bytes()))
        )))
    }

    pub async fn get(&self, key: &str) -> Option<CachedBlock> {
        if let Some(b) = self.mem.get(key).await {
            return Some(b);
        }
        let path = self.path_for(key)?;
        let raw = match tokio::fs::read(&path).await {
            Ok(r) => r,
            Err(_) => return None,
        };
        let disk: Option<DiskBlock> = serde_json::from_slice(&raw).ok();
        let valid = disk
            .filter(|d| d.key == key && now_ms().saturating_sub(d.fetched_at) <= self.max_age_ms);
        let Some(disk) = valid else {
            // Fichier corrompu ou expiré : inutile de le relire (et de le garder) à chaque requête.
            let _ = tokio::fs::remove_file(&path).await;
            return None;
        };
        let block = CachedBlock {
            events: Arc::new(disk.events),
            fetched_at: disk.fetched_at,
        };
        self.mem.insert(key.to_string(), block.clone()).await;
        Some(block)
    }

    /// Enregistre un bloc. Un bloc vide n'est écrit sur disque que si `had_events` (une version non
    /// vide existait déjà) : évite d'accumuler des fichiers pour des ressources qui n'existent pas.
    pub async fn put(&self, key: &str, block: CachedBlock, had_events: bool) {
        self.mem.insert(key.to_string(), block.clone()).await;
        if block.events.is_empty() && !had_events {
            return;
        }
        let Some(path) = self.path_for(key) else {
            return;
        };
        let disk = DiskBlockRef {
            key,
            fetched_at: block.fetched_at,
            events: &block.events,
        };
        let Ok(bytes) = serde_json::to_vec(&disk) else {
            return;
        };
        // Écriture atomique : un fichier à moitié écrit ne doit jamais être relu.
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let tmp = path.with_file_name(format!(
            "{}.tmp{}-{}",
            name,
            std::process::id(),
            TMP_COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let res = async {
            let mut f = tokio::fs::File::create(&tmp).await?;
            f.write_all(&bytes).await?;
            f.sync_all().await?;
            drop(f);
            tokio::fs::rename(&tmp, &path).await
        }
        .await;
        if let Err(e) = res {
            warn!(
                "Écriture du cache disque impossible ({}): {}",
                path.display(),
                e
            );
            let _ = tokio::fs::remove_file(&tmp).await;
        }
    }

    pub fn mem_entries(&self) -> u64 {
        self.mem.entry_count()
    }

    pub fn disk_enabled(&self) -> bool {
        self.dir.is_some()
    }

    /// Supprime les fichiers trop vieux pour servir de secours, les restes d'écritures
    /// interrompues, puis les plus anciens si le nombre maximal de fichiers est dépassé.
    pub async fn purge_disk(&self) {
        let Some(dir) = &self.dir else { return };
        let Ok(mut entries) = tokio::fs::read_dir(dir).await else {
            return;
        };
        let max_age = std::time::Duration::from_millis(self.max_age_ms);
        let mut removed = 0;
        let mut kept: Vec<(PathBuf, SystemTime)> = Vec::new();
        while let Ok(Some(entry)) = entries.next_entry().await {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            let is_json = Path::new(&name)
                .extension()
                .map(|e| e == "json")
                .unwrap_or(false);
            let is_tmp = name.contains(".tmp");
            if !is_json && !is_tmp {
                continue; // pas à nous
            }
            let mtime = entry.metadata().await.ok().and_then(|m| m.modified().ok());
            let age = mtime.and_then(|t| t.elapsed().ok());
            let expired = if is_tmp {
                age.map(|a| a > ORPHAN_TMP_AGE)
            } else {
                age.map(|a| a > max_age)
            }
            .unwrap_or(false);
            if expired {
                let _ = tokio::fs::remove_file(&path).await;
                removed += 1;
            } else if is_json {
                kept.push((path, mtime.unwrap_or(UNIX_EPOCH)));
            }
        }
        if kept.len() > self.max_files {
            kept.sort_by_key(|(_, t)| *t);
            let excess = kept.len() - self.max_files;
            for (path, _) in kept.drain(..excess) {
                let _ = tokio::fs::remove_file(&path).await;
                removed += 1;
            }
        }
        info!(
            "Cache disque {} : {} bloc(s) conservé(s), {} supprimé(s)",
            dir.display(),
            kept.len(),
            removed
        );
    }
}

/// Verrous par clé. Ils ne sont retenus que faiblement : un verrou tenu par une requête en cours
/// ne peut donc jamais être évincé (contrairement à un cache à capacité/durée limitées), et il
/// disparaît dès que plus personne ne l'utilise.
#[derive(Default)]
pub struct KeyLocks {
    map: Mutex<LocksInner>,
}

#[derive(Default)]
struct LocksInner {
    locks: HashMap<String, Weak<tokio::sync::Mutex<()>>>,
    next_cleanup: usize,
}

impl KeyLocks {
    pub fn get(&self, key: &str) -> Arc<tokio::sync::Mutex<()>> {
        let mut inner = self.map.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(lock) = inner.locks.get(key).and_then(Weak::upgrade) {
            return lock;
        }
        let lock = Arc::new(tokio::sync::Mutex::new(()));
        inner.locks.insert(key.to_string(), Arc::downgrade(&lock));
        if inner.locks.len() >= inner.next_cleanup.max(1024) {
            inner.locks.retain(|_, w| w.strong_count() > 0);
            inner.next_cleanup = inner.locks.len() * 2;
        }
        lock
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.map.lock().unwrap().locks.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn future_fetch_is_not_forever_fresh() {
        let b = CachedBlock {
            events: Arc::new(vec![]),
            fetched_at: now_ms() + 10_000_000,
        };
        assert_eq!(b.age_ms(300_000), 300_000);
        let b = CachedBlock {
            events: Arc::new(vec![]),
            fetched_at: now_ms(),
        };
        assert!(b.age_ms(300_000) < 1_000);
    }

    #[test]
    fn key_locks_share_and_cleanup() {
        let locks = KeyLocks::default();
        let a = locks.get("k");
        let b = locks.get("k");
        assert!(Arc::ptr_eq(&a, &b));
        drop((a, b));
        for i in 0..3000 {
            let _ = locks.get(&format!("k{}", i));
        }
        assert!(locks.len() < 3000);
        let held = locks.get("held");
        for i in 0..3000 {
            let _ = locks.get(&format!("z{}", i));
        }
        assert!(Arc::ptr_eq(&held, &locks.get("held")));
    }

    #[tokio::test]
    async fn disk_roundtrip_and_empty_rule() {
        let dir = std::env::temp_dir().join(format!("celcat-store-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = BlockStore::new(Some(dir.clone()), 3600, 10, 8 * 1024 * 1024).await;
        let block = CachedBlock {
            events: Arc::new(vec![serde_json::json!({"id": "1"})]),
            fetched_at: now_ms(),
        };
        store.put("a", block, false).await;
        store
            .put(
                "b",
                CachedBlock {
                    events: Arc::new(vec![]),
                    fetched_at: now_ms(),
                },
                false,
            )
            .await;
        // Un second magasin (redémarrage) ne voit que le bloc non vide.
        let store2 = BlockStore::new(Some(dir.clone()), 3600, 10, 8 * 1024 * 1024).await;
        assert!(store2.get("a").await.is_some());
        assert!(store2.get("b").await.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
