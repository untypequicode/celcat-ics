//! Cache des emplois du temps : en mémoire, doublé d'une copie de secours sur disque.

use crate::event::{Event, Events, course_count};
use crate::time::{hex, now_ms};
use axum::body::Bytes;
use moka::future::Cache;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tracing::{info, warn};

/// Un fichier `.tmp` plus vieux que ça est un reste d'écriture interrompue.
const ORPHAN_TMP_AGE: Duration = Duration::from_secs(300);

/// Bloc de dates, avec l'instant (ms depuis l'époque) de récupération. Les événements restent sous
/// forme compacte (JSON) : dépliés, ils occupent bien plus de mémoire. On ne les déplie que le temps
/// d'écrire un calendrier.
#[derive(Clone)]
pub struct CachedBlock {
    json: Bytes,
    pub fetched_at: u64,
    /// Nombre d'événements, et parmi eux de vrais cours.
    pub count: usize,
    pub courses: usize,
}

impl CachedBlock {
    pub fn new(events: &[Event]) -> Self {
        Self::dated(events, now_ms())
    }

    fn dated(events: &[Event], fetched_at: u64) -> Self {
        CachedBlock {
            json: serde_json::to_vec(events).unwrap_or_default().into(),
            fetched_at,
            count: events.len(),
            courses: course_count(events),
        }
    }

    /// Mêmes événements, datés d'aujourd'hui.
    pub fn dated_now(&self) -> Self {
        CachedBlock {
            fetched_at: now_ms(),
            ..self.clone()
        }
    }

    pub fn events(&self) -> Vec<Event> {
        serde_json::from_slice(&self.json)
            .map(|Events(list)| list)
            .unwrap_or_default()
    }

    /// Âge du bloc. Une date de récupération dans le futur (horloge déréglée) ne doit pas rendre
    /// le bloc éternellement frais : on le considère alors comme tout juste périmé (`fresh_ms`).
    pub fn age_ms(&self, fresh_ms: u64) -> u64 {
        now_ms().checked_sub(self.fetched_at).unwrap_or(fresh_ms)
    }

    pub fn size(&self) -> usize {
        self.json.len()
    }
}

#[derive(Deserialize)]
struct DiskBlock {
    key: String,
    fetched_at: u64,
    events: Events,
}

/// Dossier de blocs avec son propre budget.
struct Tier {
    dir: PathBuf,
    max_files: usize,
    max_bytes: u64,
    max_age: Duration,
    used: AtomicU64,
    last_purge: AtomicU64,
}

impl Tier {
    async fn open(
        dir: PathBuf,
        max_files: usize,
        max_bytes: u64,
        max_age: Duration,
    ) -> Option<Self> {
        if let Err(e) = tokio::fs::create_dir_all(&dir).await {
            warn!(
                "Cache disque désactivé, impossible de créer {}: {e}",
                dir.display()
            );
            return None;
        }
        Some(Tier {
            dir,
            max_files: max_files.max(1),
            max_bytes,
            max_age,
            used: AtomicU64::new(0),
            last_purge: AtomicU64::new(0),
        })
    }

    fn path_for(&self, key: &str) -> PathBuf {
        self.dir
            .join(format!("{}.json", hex(&Sha256::digest(key.as_bytes()))))
    }

    async fn read(&self, key: &str) -> Option<CachedBlock> {
        let path = self.path_for(key);
        let raw = tokio::fs::read(&path).await.ok()?;
        let max_age = self.max_age.as_millis() as u64;
        match serde_json::from_slice::<DiskBlock>(&raw) {
            Ok(d) if d.key == key && now_ms().saturating_sub(d.fetched_at) <= max_age => {
                Some(CachedBlock::dated(&d.events.0, d.fetched_at))
            }
            _ => {
                // Fichier corrompu ou expiré : inutile de le relire à chaque requête.
                let _ = tokio::fs::remove_file(&path).await;
                None
            }
        }
    }

    async fn write(&self, key: &str, block: &CachedBlock) {
        // L'ordre des champs compte (voir `key_in_head`).
        let head = format!(
            "{{\"key\":{},\"fetched_at\":{},\"events\":",
            serde_json::Value::from(key),
            block.fetched_at
        );
        let bytes = [head.as_bytes(), &block.json, b"}"].concat();
        let size = bytes.len() as u64;
        if self.used.load(Ordering::Relaxed) + size > self.max_bytes {
            // Plein : on fait de la place, au plus une fois par minute.
            let now = now_ms();
            if now.saturating_sub(self.last_purge.swap(now, Ordering::Relaxed)) > 60_000 {
                self.purge().await;
            }
            if self.used.load(Ordering::Relaxed) + size > self.max_bytes {
                return;
            }
        }
        let path = self.path_for(key);
        let replaced = tokio::fs::metadata(&path).await.map_or(0, |m| m.len());
        match write_atomic(&path, &bytes).await {
            Ok(()) => {
                self.used.fetch_add(size, Ordering::Relaxed);
                let _ = self
                    .used
                    .try_update(Ordering::Relaxed, Ordering::Relaxed, |u| {
                        Some(u.saturating_sub(replaced))
                    });
            }
            Err(e) => warn!(
                "Écriture du cache disque impossible ({}): {e}",
                path.display()
            ),
        }
    }

    /// Supprime les fichiers trop vieux pour servir de secours et les restes d'écritures
    /// interrompues, puis les plus anciens si le budget est dépassé.
    async fn purge(&self) {
        let Ok(mut entries) = tokio::fs::read_dir(&self.dir).await else {
            return;
        };
        let mut removed = 0;
        let mut kept: Vec<(PathBuf, SystemTime, u64)> = Vec::new();
        while let Ok(Some(entry)) = entries.next_entry().await {
            let path = entry.path();
            let is_tmp = entry.file_name().to_string_lossy().contains(".tmp");
            let is_json = path.extension().is_some_and(|e| e == "json");
            let Ok(meta) = entry.metadata().await else {
                continue;
            };
            if !meta.is_file() || !(is_json || is_tmp) {
                continue; // pas à nous
            }
            let mtime = meta.modified().unwrap_or(UNIX_EPOCH);
            let limit = if is_tmp { ORPHAN_TMP_AGE } else { self.max_age };
            if mtime.elapsed().is_ok_and(|age| age > limit) {
                let _ = tokio::fs::remove_file(&path).await;
                removed += 1;
            } else if !is_tmp {
                kept.push((path, mtime, meta.len()));
            }
        }
        let mut bytes: u64 = kept.iter().map(|k| k.2).sum();
        if kept.len() > self.max_files || bytes > self.max_bytes / 10 * 9 {
            // Redescend un peu sous la limite, pour ne pas purger à chaque écriture.
            let (files_goal, bytes_goal) = (self.max_files, self.max_bytes / 10 * 8);
            kept.sort_by_key(|k| k.1);
            let mut left = kept.len();
            for (path, _, size) in &kept {
                if left <= files_goal && bytes <= bytes_goal {
                    break;
                }
                let _ = tokio::fs::remove_file(path).await;
                left -= 1;
                bytes -= size;
                removed += 1;
            }
            kept.truncate(left);
        }
        self.used.store(bytes, Ordering::Relaxed);
        info!(
            "Cache disque {} : {} bloc(s), {} Mo, {removed} supprimé(s)",
            self.dir.display(),
            kept.len(),
            bytes / (1024 * 1024)
        );
    }
}

/// Écriture atomique : un fichier à moitié écrit ne doit jamais être relu.
pub async fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(format!(
        ".tmp{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let tmp = PathBuf::from(tmp);
    let written = async {
        let mut f = tokio::fs::File::create(&tmp).await?;
        f.write_all(bytes).await?;
        f.sync_all().await?;
        drop(f);
        tokio::fs::rename(&tmp, path).await
    }
    .await;
    if written.is_err() {
        let _ = tokio::fs::remove_file(&tmp).await;
    }
    written
}

/// Clé d'un bloc, lue dans les premiers octets du fichier.
fn key_in_head(head: &str) -> Option<&str> {
    let rest = head.strip_prefix("{\"key\":\"")?;
    Some(&rest[..rest.find("\",\"fetched_at\"")?])
}

/// Les instances hors liste de confiance ont leur propre dossier et leur propre budget : une
/// instance hostile ne peut pas chasser les copies de secours des autres.
pub struct BlockStore {
    mem: Cache<String, CachedBlock>,
    trusted: Option<Tier>,
    public: Option<Tier>,
}

pub struct Budget {
    pub max_age: Duration,
    pub disk_files: usize,
    pub disk_bytes: u64,
    pub mem_bytes: u64,
}

impl BlockStore {
    pub async fn open(dir: Option<PathBuf>, budget: Budget) -> Self {
        let (mut trusted, mut public) = (None, None);
        if let Some(dir) = dir {
            let (files, bytes) = (budget.disk_files, budget.disk_bytes);
            let other = dir.join("public");
            trusted = Tier::open(dir, files / 4 * 3, bytes / 4 * 3, budget.max_age).await;
            public = Tier::open(other, files / 4, bytes / 4, budget.max_age).await;
        }
        BlockStore {
            mem: Cache::builder()
                .max_capacity(budget.mem_bytes)
                .weigher(|k: &String, v: &CachedBlock| {
                    u32::try_from(v.size() + k.len() + 256).unwrap_or(u32::MAX)
                })
                .time_to_live(budget.max_age)
                .build(),
            trusted,
            public,
        }
    }

    fn tier(&self, trusted: bool) -> Option<&Tier> {
        if trusted {
            self.trusted.as_ref()
        } else {
            self.public.as_ref()
        }
    }

    pub async fn get(&self, key: &str, trusted: bool) -> Option<CachedBlock> {
        if let Some(b) = self.mem.get(key).await {
            return Some(b);
        }
        let block = self.tier(trusted)?.read(key).await?;
        self.mem.insert(key.to_string(), block.clone()).await;
        Some(block)
    }

    /// Enregistre un bloc. Un bloc vide n'est écrit sur disque que si `had_events` (une version non
    /// vide existait déjà) : évite d'accumuler des fichiers pour des ressources qui n'existent pas.
    pub async fn put(&self, key: &str, block: CachedBlock, had_events: bool, trusted: bool) {
        self.mem.insert(key.to_string(), block.clone()).await;
        if block.count == 0 && !had_events {
            return;
        }
        if let Some(tier) = self.tier(trusted) {
            tier.write(key, &block).await;
        }
    }

    pub async fn on_disk(&self, key: &str, trusted: bool) -> bool {
        match self.tier(trusted) {
            Some(t) => tokio::fs::try_exists(t.path_for(key))
                .await
                .unwrap_or(false),
            None => false,
        }
    }

    /// Range les fichiers écrits par la version 1 : supprime les emplois du temps privés (obtenus
    /// avec un cookie de session, option retirée) et déplace ceux des instances hors liste de confiance.
    pub async fn migrate(&self, is_trusted: impl Fn(&str) -> bool) {
        let (Some(trusted), Some(public)) = (&self.trusted, &self.public) else {
            return;
        };
        let Ok(mut entries) = tokio::fs::read_dir(&trusted.dir).await else {
            return;
        };
        while let Ok(Some(entry)) = entries.next_entry().await {
            let path = entry.path();
            if path.extension().is_none_or(|e| e != "json") {
                continue;
            }
            let mut head = Vec::new();
            if let Ok(f) = tokio::fs::File::open(&path).await {
                let _ = f.take(4096).read_to_end(&mut head).await;
            }
            let head = String::from_utf8_lossy(&head);
            let Some(key) = key_in_head(&head) else {
                continue;
            };
            let base = key.split('|').next().unwrap_or_default();
            if !key.ends_with('|') {
                let _ = tokio::fs::remove_file(&path).await;
            } else if !is_trusted(base) {
                let _ = tokio::fs::rename(&path, public.dir.join(entry.file_name())).await;
            }
        }
    }

    pub async fn purge(&self) {
        for tier in [&self.trusted, &self.public].into_iter().flatten() {
            tier.purge().await;
        }
    }

    pub fn mem_entries(&self) -> u64 {
        self.mem.entry_count()
    }

    pub fn disk_enabled(&self) -> bool {
        self.trusted.is_some()
    }
}

/// Verrous par clé. Ils ne sont retenus que faiblement : un verrou tenu par une requête en cours
/// ne peut donc jamais être évincé, et il disparaît dès que plus personne ne l'utilise.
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::parse_events;

    fn budget(disk_bytes: u64) -> Budget {
        Budget {
            max_age: Duration::from_secs(3600),
            disk_files: 100,
            disk_bytes,
            mem_bytes: 8 << 20,
        }
    }

    fn block() -> CachedBlock {
        CachedBlock::new(
            &parse_events(br#"[{"id":"1","start":"2026-12-02","description":"Algo"}]"#).unwrap(),
        )
    }

    #[test]
    fn future_fetch_is_not_forever_fresh() {
        let mut b = CachedBlock::new(&[]);
        assert!(b.age_ms(300_000) < 1_000);
        b.fetched_at += 10_000_000;
        assert_eq!(b.age_ms(300_000), 300_000);
    }

    #[test]
    fn key_locks_share_and_cleanup() {
        let locks = KeyLocks::default();
        let held = locks.get("held");
        assert!(Arc::ptr_eq(&held, &locks.get("held")));
        for i in 0..5000 {
            let _ = locks.get(&format!("k{i}"));
        }
        assert!(locks.map.lock().unwrap().locks.len() < 3000);
        assert!(Arc::ptr_eq(&held, &locks.get("held")));
    }

    #[tokio::test]
    async fn disk_survives_restart_and_skips_empty_blocks() {
        let dir = tempfile::tempdir().unwrap();
        let store = BlockStore::open(Some(dir.path().into()), budget(1 << 20)).await;
        store.put("a", block(), false, true).await;
        store.put("b", CachedBlock::new(&[]), false, true).await;
        store.put("c", block(), false, false).await;
        let store = BlockStore::open(Some(dir.path().into()), budget(1 << 20)).await;
        assert_eq!(store.get("a", true).await.unwrap().events().len(), 1);
        assert!(store.get("b", true).await.is_none());
        assert!(store.get("c", true).await.is_none());
        assert!(store.get("c", false).await.is_some());
    }

    #[tokio::test]
    async fn disk_budget_is_enforced_per_tier() {
        let dir = tempfile::tempdir().unwrap();
        let store = BlockStore::open(Some(dir.path().into()), budget(8_000)).await;
        store.put("bordeaux", block(), false, true).await;
        for i in 0..200 {
            store
                .put(&format!("hostile{i}"), block(), false, false)
                .await;
        }
        let size = |d: PathBuf| -> u64 {
            std::fs::read_dir(d)
                .unwrap()
                .map(|e| e.unwrap().metadata().unwrap())
                .filter(|m| m.is_file())
                .map(|m| m.len())
                .sum()
        };
        assert!(size(dir.path().join("public")) <= 2_000);
        assert!(
            store
                .trusted
                .as_ref()
                .unwrap()
                .read("bordeaux")
                .await
                .is_some()
        );
    }

    #[tokio::test]
    async fn v1_files_are_sorted_out() {
        let dir = tempfile::tempdir().unwrap();
        let store = BlockStore::open(Some(dir.path().into()), budget(1 << 20)).await;
        let (ours, private, other) = (
            "https://a.fr|group|G|2026-12-01|",
            "https://a.fr|group|G|2026-12-01|0123456789abcdef",
            "https://b.fr|group|G|2026-12-01|",
        );
        for k in [ours, private, other] {
            store.trusted.as_ref().unwrap().write(k, &block()).await;
        }
        store.migrate(|base| base == "https://a.fr").await;
        assert!(store.get(ours, true).await.is_some());
        assert!(store.get(private, true).await.is_none());
        assert!(store.get(other, false).await.is_some());
    }
}
