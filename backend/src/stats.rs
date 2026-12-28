//! Statistiques d'utilisation, sans donnée personnelle.
//!
//! Gardé : des compteurs par jour (13 mois) et, pour chaque lien relu par une application d'agenda,
//! une empreinte à clé secrète avec l'emploi du temps suivi (30 jours). Jamais gardé : adresses IP,
//! textes de recherche, noms de calendrier, liens complets.

use crate::store::write_atomic;
use crate::time::{add_days, hex, today};
use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Read as _;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use tracing::warn;

/// Un lien est actif s'il a été relu par un agenda dans les 7 derniers jours (aujourd'hui compris).
pub const ACTIVE_DAYS: i64 = 7;
const LINK_DAYS: i64 = 30;
const HISTORY_DAYS: i64 = 396;
/// Au-delà, les nouveaux liens ne sont plus suivis (les compteurs du jour, si).
const MAX_LINKS: usize = 50_000;
/// Bornes hautes (ms) des tranches de temps de réponse de Celcat ; la dernière est ouverte.
const LATENCY_MS: [u32; 7] = [250, 500, 1_000, 2_000, 5_000, 10_000, 20_000];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum App {
    Google,
    Apple,
    Outlook,
    Other,
}

impl App {
    pub fn from_user_agent(ua: &str) -> App {
        let ua = ua.to_ascii_lowercase();
        let has = |list: &[&str]| list.iter().any(|s| ua.contains(s));
        if has(&["google-calendar", "googlebot", "google.com"]) {
            App::Google
        } else if has(&["microsoft", "outlook", "exchange", "ms-office"]) {
            App::Outlook
        } else if has(&[
            "dataaccessd",
            "calendaragent",
            "calendard",
            "ios/",
            "macos/",
            "mac+os",
            "remindd",
        ]) {
            App::Apple
        } else {
            App::Other
        }
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Day {
    /// Lectures par des agendas.
    reads: u64,
    previews: u64,
    searches: u64,
    new_links: u64,
    active_links: u64,
    active_timetables: u64,
    /// Liens actifs encore sur l'ancien domaine.
    legacy_links: u64,
    /// Calendriers non servis (erreur renvoyée à l'agenda).
    errors: u64,
    /// Calendriers servis depuis la copie de secours.
    stale: u64,
    cache_hits: u64,
    celcat_ok: u64,
    celcat_errors: u64,
    celcat_ms: u64,
    latency: [u64; LATENCY_MS.len() + 1],
}

/// Emploi du temps suivi : une instance, un type et une ressource, quels que soient les réglages.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Timetable {
    pub instance: String,
    pub kind: String,
    pub resource: String,
}

#[derive(Serialize, Deserialize)]
struct Link {
    #[serde(flatten)]
    timetable: Timetable,
    legacy: bool,
    first: Date,
    last: Date,
    apps: BTreeMap<App, Date>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Data {
    days: BTreeMap<Date, Day>,
    links: HashMap<String, Link>,
}

pub struct Read<'a> {
    pub timetable: Timetable,
    /// Réglages du lien (dates, nom, couleurs) : distinguent deux liens d'un même emploi du temps.
    pub variant: &'a str,
    pub app: App,
    /// Lu par l'ancien domaine.
    pub legacy: bool,
    /// Le calendrier contient au moins un cours (une ressource inconnue n'en a jamais).
    pub has_courses: bool,
    pub cache_hit: bool,
    pub stale: bool,
}

pub struct Stats {
    data: Mutex<(Data, bool)>,
    secret: [u8; 32],
    dir: Option<PathBuf>,
}

fn random_secret() -> std::io::Result<[u8; 32]> {
    let mut key = [0; 32];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut key)?;
    Ok(key)
}

/// Lit la clé des empreintes, ou la crée (lisible par le serveur seulement).
fn load_secret(dir: &std::path::Path) -> std::io::Result<[u8; 32]> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let path = dir.join("key");
    if let Ok(raw) = std::fs::read(&path)
        && let Ok(key) = raw.try_into()
    {
        return Ok(key);
    }
    let key = random_secret()?;
    std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&path)?
        .write_all(&key)?;
    Ok(key)
}

impl Stats {
    /// Charge les statistiques. Un problème de disque ne doit jamais empêcher le service de démarrer.
    pub fn open(dir: Option<PathBuf>) -> std::io::Result<Self> {
        let dir = dir.filter(|d| {
            std::fs::create_dir_all(d)
                .inspect_err(|e| warn!("Statistiques non conservées ({}): {e}", d.display()))
                .is_ok()
        });
        let mut data = Data::default();
        let mut secret = random_secret()?;
        if let Some(d) = &dir {
            match load_secret(d) {
                Ok(s) => secret = s,
                Err(e) => warn!("Clé des statistiques non conservée: {e}"),
            }
            let file = d.join("stats.json");
            if let Ok(raw) = std::fs::read(&file) {
                match serde_json::from_slice(&raw) {
                    Ok(saved) => data = saved,
                    Err(e) => {
                        warn!("Statistiques illisibles, mises de côté: {e}");
                        let _ = std::fs::rename(&file, d.join("stats.json.illisible"));
                    }
                }
            }
        }
        Ok(Stats {
            data: Mutex::new((data, false)),
            secret,
            dir,
        })
    }

    fn lock(&self) -> MutexGuard<'_, (Data, bool)> {
        self.data.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn on_day(&self, day: Date, f: impl FnOnce(&mut Day)) {
        let mut guard = self.lock();
        f(guard.0.days.entry(day).or_default());
        guard.1 = true;
    }

    pub fn preview(&self) {
        self.on_day(today(), |d| d.previews += 1);
    }

    pub fn search(&self) {
        self.on_day(today(), |d| d.searches += 1);
    }

    pub fn error(&self) {
        self.on_day(today(), |d| d.errors += 1);
    }

    /// Une requête vers Celcat, réussie ou non.
    pub fn celcat(&self, ok: bool, elapsed: std::time::Duration) {
        let ms = u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX);
        let slot = LATENCY_MS
            .iter()
            .position(|&m| ms <= u64::from(m))
            .unwrap_or(LATENCY_MS.len());
        self.on_day(today(), |d| {
            if ok {
                d.celcat_ok += 1;
            } else {
                d.celcat_errors += 1;
            }
            d.celcat_ms = d.celcat_ms.saturating_add(ms);
            d.latency[slot] += 1;
        });
    }

    pub fn read(&self, read: Read) {
        self.read_on(today(), read);
    }

    fn read_on(&self, day: Date, r: Read) {
        let mut hash = Sha256::new();
        hash.update(self.secret);
        let host = if r.legacy { "ancien" } else { "actuel" };
        for part in [
            &r.timetable.instance,
            &r.timetable.kind,
            &r.timetable.resource,
            r.variant,
            host,
        ] {
            hash.update((part.len() as u64).to_le_bytes());
            hash.update(part);
        }
        let print = hex(&hash.finalize()[..12]);

        let mut guard = self.lock();
        let (data, dirty) = &mut *guard;
        *dirty = true;
        let mut is_new = false;
        if let Some(link) = data.links.get_mut(&print) {
            link.last = day;
            link.apps.insert(r.app, day);
        } else if r.has_courses && data.links.len() < MAX_LINKS {
            is_new = true;
            data.links.insert(
                print,
                Link {
                    timetable: r.timetable,
                    legacy: r.legacy,
                    first: day,
                    last: day,
                    apps: BTreeMap::from([(r.app, day)]),
                },
            );
        }
        let d = data.days.entry(day).or_default();
        d.reads += 1;
        d.new_links += u64::from(is_new);
        d.cache_hits += u64::from(r.cache_hit);
        d.stale += u64::from(r.stale);
    }

    /// Met à jour les totaux du jour et oublie ce qui dépasse la durée de conservation.
    fn settle(data: &mut Data, day: Date) {
        let active_since = add_days(day, 1 - ACTIVE_DAYS);
        let link_limit = add_days(day, -LINK_DAYS);
        let day_limit = add_days(day, -HISTORY_DAYS);
        data.links.retain(|_, l| l.last > link_limit);
        data.days.retain(|d, _| *d > day_limit);
        let active: Vec<&Link> = data
            .links
            .values()
            .filter(|l| l.last >= active_since)
            .collect();
        let timetables: HashSet<&Timetable> = active.iter().map(|l| &l.timetable).collect();
        let (links, legacy) = (active.len(), active.iter().filter(|l| l.legacy).count());
        let timetables = timetables.len();
        if links > 0 || data.days.contains_key(&day) {
            let d = data.days.entry(day).or_default();
            d.active_links = links as u64;
            d.active_timetables = timetables as u64;
            d.legacy_links = legacy as u64;
        }
    }

    /// Écrit les statistiques sur disque si elles ont changé.
    pub async fn save(&self) {
        let Some(dir) = &self.dir else { return };
        let bytes = {
            let mut guard = self.lock();
            if !guard.1 {
                return;
            }
            Self::settle(&mut guard.0, today());
            guard.1 = false;
            serde_json::to_vec(&guard.0)
        };
        let written = match bytes {
            Ok(b) => write_atomic(&dir.join("stats.json"), &b).await,
            Err(e) => Err(e.into()),
        };
        if let Err(e) = written {
            warn!("Statistiques non enregistrées: {e}");
            self.lock().1 = true;
        }
    }

    pub fn report(&self) -> Report {
        self.report_on(today())
    }

    fn report_on(&self, day: Date) -> Report {
        let mut guard = self.lock();
        let data = &mut guard.0;
        Self::settle(data, day);
        let since = add_days(day, 1 - ACTIVE_DAYS);

        let mut timetables: HashMap<&Timetable, TimetableRow> = HashMap::new();
        let mut instances: HashMap<&str, InstanceRow> = HashMap::new();
        let mut apps: BTreeMap<App, u64> = BTreeMap::new();
        for link in data.links.values().filter(|l| l.last >= since) {
            let t = &link.timetable;
            let instance = instances.entry(&t.instance).or_insert_with(|| InstanceRow {
                instance: t.instance.clone(),
                timetables: 0,
                links: 0,
            });
            instance.links += 1;
            let row = timetables.entry(t).or_insert_with(|| {
                instance.timetables += 1;
                TimetableRow {
                    timetable: t.clone(),
                    links: 0,
                    legacy: 0,
                    apps: vec![],
                    since: link.first,
                }
            });
            row.links += 1;
            row.legacy += u64::from(link.legacy);
            row.since = row.since.min(link.first);
            for (app, _) in link.apps.iter().filter(|(_, last)| **last >= since) {
                *apps.entry(*app).or_default() += 1;
                if !row.apps.contains(app) {
                    row.apps.push(*app);
                }
            }
        }
        let mut timetables: Vec<_> = timetables.into_values().collect();
        timetables.sort_by(|a, b| b.links.cmp(&a.links).then(a.timetable.cmp(&b.timetable)));
        timetables.truncate(100);
        for t in &mut timetables {
            t.apps.sort();
        }
        let mut instances: Vec<_> = instances.into_values().collect();
        instances.sort_by(|a, b| b.links.cmp(&a.links).then(a.instance.cmp(&b.instance)));
        instances.truncate(100);

        Report {
            today: day,
            active_days: ACTIVE_DAYS,
            latency_bounds: LATENCY_MS,
            days: data
                .days
                .iter()
                .map(|(date, d)| DayRow {
                    date: *date,
                    day: d.clone(),
                })
                .collect(),
            timetables,
            instances,
            apps: apps
                .into_iter()
                .map(|(app, links)| AppRow { app, links })
                .collect(),
        }
    }
}

#[derive(Serialize)]
pub struct Report {
    today: Date,
    active_days: i64,
    latency_bounds: [u32; LATENCY_MS.len()],
    days: Vec<DayRow>,
    timetables: Vec<TimetableRow>,
    instances: Vec<InstanceRow>,
    apps: Vec<AppRow>,
}

#[derive(Serialize)]
struct DayRow {
    date: Date,
    #[serde(flatten)]
    day: Day,
}

#[derive(Serialize)]
struct TimetableRow {
    #[serde(flatten)]
    timetable: Timetable,
    links: u64,
    legacy: u64,
    apps: Vec<App>,
    since: Date,
}

#[derive(Serialize)]
struct InstanceRow {
    instance: String,
    timetables: u64,
    links: u64,
}

#[derive(Serialize)]
struct AppRow {
    app: App,
    links: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(n: i64) -> Date {
        add_days("2026-12-01".parse().unwrap(), n)
    }

    fn read<'a>(resource: &str, variant: &'a str, app: App, legacy: bool) -> Read<'a> {
        Read {
            timetable: Timetable {
                instance: "https://celcat.u-bordeaux.fr/calendar".into(),
                kind: "group".into(),
                resource: resource.into(),
            },
            variant,
            app,
            legacy,
            has_courses: true,
            cache_hit: true,
            stale: false,
        }
    }

    #[test]
    fn variants_are_grouped_by_timetable() {
        let s = Stats::open(None).unwrap();
        for v in ["bleu", "rouge", "rouge", "120 jours"] {
            s.read_on(day(0), read("OSIA", v, App::Google, false));
        }
        s.read_on(day(0), read("OSIA", "bleu", App::Apple, true));
        s.read_on(day(0), read("MIAGE", "bleu", App::Apple, false));
        // Une ressource inconnue (aucun cours) n'est pas un emploi du temps suivi.
        s.read_on(
            day(0),
            Read {
                has_courses: false,
                ..read("n'existe pas", "", App::Other, false)
            },
        );
        let r = s.report_on(day(0));
        assert_eq!(r.timetables.len(), 2);
        assert_eq!((r.timetables[0].links, r.timetables[0].legacy), (4, 1));
        assert_eq!(r.timetables[0].apps, [App::Google, App::Apple]);
        assert_eq!((r.instances[0].timetables, r.instances[0].links), (2, 5));
        let d = &r.days[0].day;
        assert_eq!((d.reads, d.new_links, d.active_links), (7, 5, 5));
        assert_eq!((d.active_timetables, d.legacy_links), (2, 1));
    }

    #[test]
    fn links_expire() {
        let s = Stats::open(None).unwrap();
        s.read_on(day(0), read("OSIA", "", App::Google, false));
        assert_eq!(s.report_on(day(6)).timetables.len(), 1);
        assert_eq!(s.report_on(day(7)).timetables.len(), 0);
        assert_eq!(s.lock().0.links.len(), 1);
        s.report_on(day(30));
        assert_eq!(s.lock().0.links.len(), 0);
        s.report_on(day(400));
        assert!(!s.lock().0.days.contains_key(&day(0)));
    }

    #[tokio::test]
    async fn saved_without_names_or_links() {
        let dir = tempfile::tempdir().unwrap();
        let s = Stats::open(Some(dir.path().into())).unwrap();
        s.read(read("OSIA", "nom=Mon agenda secret", App::Google, false));
        s.save().await;
        let raw = std::fs::read_to_string(dir.path().join("stats.json")).unwrap();
        assert!(raw.contains("OSIA") && !raw.contains("secret"));
        // Même lien après un redémarrage : ce n'est pas un nouveau lien.
        let s = Stats::open(Some(dir.path().into())).unwrap();
        s.read(read("OSIA", "nom=Mon agenda secret", App::Google, false));
        let r = s.report();
        assert_eq!((r.days[0].day.reads, r.days[0].day.new_links), (2, 1));
    }

    #[test]
    fn unreadable_file_is_set_aside() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("stats.json"), "{oups").unwrap();
        assert!(
            Stats::open(Some(dir.path().into()))
                .unwrap()
                .report()
                .days
                .is_empty()
        );
        assert!(dir.path().join("stats.json.illisible").exists());
    }

    #[test]
    fn known_apps() {
        for (ua, app) in [
            ("Google-Calendar-Importer", App::Google),
            ("iOS/18.1 (22B83) dataaccessd/1.0", App::Apple),
            ("macOS/15.1 (24B83) CalendarAgent/1141", App::Apple),
            (
                "Microsoft.Exchange/15.20 (Windows NT 10.0; Win64; x64)",
                App::Outlook,
            ),
            ("Mozilla/5.0 (X11; Linux) Thunderbird/128.0", App::Other),
            ("", App::Other),
        ] {
            assert_eq!(App::from_user_agent(ua), app, "{ua}");
        }
    }
}
