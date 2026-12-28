//! Configuration lue dans l'environnement (voir `.env.example`).

use crate::net::normalize_host;
use anyhow::{Context, bail};
use std::path::PathBuf;
use std::str::FromStr;
use std::time::Duration;

/// Plafond absolu de la période demandée (jours). Le site applique la même limite.
pub const MAX_RANGE_CAP_DAYS: i64 = 366;

#[derive(Clone, Debug)]
pub struct Config {
    pub celcat_base_url: String,
    pub celcat_default_group: Option<String>,
    pub default_range_days: i64,
    pub default_past_days: i64,
    pub max_range_days: i64,
    /// Pause après chaque requête vers Celcat (limite la charge).
    pub request_sleep: Duration,
    pub request_timeout: Duration,
    /// Durée pendant laquelle une donnée Celcat est considérée comme fraîche.
    pub cache_ttl_seconds: u64,
    /// Durée pendant laquelle une donnée périmée reste utilisable si Celcat est injoignable.
    pub stale_ttl_seconds: u64,
    /// Délai pendant lequel un bloc devenu soudainement vide est ignoré.
    pub empty_confirm_seconds: u64,
    pub cache_dir: Option<PathBuf>,
    pub disk_cache_max_files: usize,
    pub disk_cache_mb: u64,
    pub mem_cache_mb: u64,
    pub max_parallel_fetches: usize,
    pub max_concurrent_requests: usize,
    pub resources_rate_per_minute: u32,
    /// Requêtes par minute vers une même instance hors liste de confiance.
    pub instance_rate_per_minute: u32,
    pub bind_addr: String,
    /// Écoute séparée de la page de statistiques (absente = page désactivée).
    pub admin_addr: Option<String>,
    pub stats_dir: Option<PathBuf>,
    /// Hôtes autorisés pour `base_url` (vide = tous les hôtes publics).
    pub allowed_base_hosts: Vec<String>,
    pub cors_origins: String,
    /// Dossier du site construit par Astro (absent = API seule).
    pub site_dir: Option<PathBuf>,
    /// Adresse publique du site, sans `/` final.
    pub site_url: Option<String>,
    pub google_site_verification: Option<String>,
    pub bing_site_verification: Option<String>,
    /// Origine du serveur Umami et identifiant du site (absents = pas de mesure d'audience).
    pub umami: Option<(String, String)>,
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        Self::from_lookup(|k| std::env::var(k).ok())
    }

    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> anyhow::Result<Self> {
        let text = |k: &str| {
            get(k)
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
        };
        fn num<T: FromStr>(value: Option<String>, key: &str, default: T) -> anyhow::Result<T>
        where
            T::Err: std::error::Error + Send + Sync + 'static,
        {
            value.map_or(Ok(default), |v| {
                v.parse().with_context(|| format!("{key} invalide : {v:?}"))
            })
        }
        macro_rules! num {
            ($key:literal, $default:expr) => {
                num(text($key), $key, $default)?
            };
        }

        let max_range_days: i64 = num!("MAX_RANGE_DAYS", MAX_RANGE_CAP_DAYS);
        if max_range_days < 1 {
            bail!("MAX_RANGE_DAYS doit être supérieur ou égal à 1");
        }
        let sleep: f32 = num!("REQUEST_SLEEP_SECONDS", 0.2);
        let timeout: u64 = num!("REQUEST_TIMEOUT_SECONDS", 20);
        let cache_dir = text("CACHE_DIR").map(PathBuf::from);
        let site_url = text("SITE_URL").map(|u| u.trim_end_matches('/').to_string());
        if let Some(u) = &site_url {
            let url = reqwest::Url::parse(u).context("SITE_URL invalide")?;
            if !matches!(url.scheme(), "http" | "https") || u.contains(['"', '<', '>', '&', ' ']) {
                bail!("SITE_URL invalide");
            }
        }
        let umami = match (text("UMAMI_URL"), text("UMAMI_WEBSITE_ID")) {
            (Some(url), Some(id)) => {
                let url = reqwest::Url::parse(&url).context("UMAMI_URL invalide")?;
                if !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
                    bail!("UMAMI_WEBSITE_ID invalide");
                }
                Some((url.origin().ascii_serialization(), id))
            }
            _ => None,
        };

        Ok(Config {
            celcat_base_url: text("CELCAT_BASE_URL")
                .unwrap_or_else(|| "https://celcat.u-bordeaux.fr/calendar".into())
                .trim_end_matches('/')
                .to_string(),
            celcat_default_group: text("CELCAT_DEFAULT_GROUP"),
            default_range_days: num!("DEFAULT_RANGE_DAYS", 90),
            default_past_days: num!("DEFAULT_PAST_DAYS", 0),
            max_range_days: max_range_days.min(MAX_RANGE_CAP_DAYS),
            request_sleep: if sleep.is_finite() && sleep > 0.0 {
                Duration::from_secs_f32(sleep.min(10.0))
            } else {
                Duration::ZERO
            },
            request_timeout: Duration::from_secs(timeout.clamp(1, 300)),
            cache_ttl_seconds: num!("CACHE_TTL_SECONDS", 300),
            stale_ttl_seconds: num!("STALE_TTL_SECONDS", 30 * 24 * 3600),
            empty_confirm_seconds: num!("EMPTY_CONFIRM_SECONDS", 3600),
            stats_dir: text("STATS_DIR")
                .map(PathBuf::from)
                .or_else(|| cache_dir.as_ref().map(|d| d.join("stats"))),
            cache_dir,
            disk_cache_max_files: num!("DISK_CACHE_MAX_FILES", 50_000usize).max(1),
            disk_cache_mb: num!("DISK_CACHE_MB", 512u64).max(1),
            mem_cache_mb: num!("MEM_CACHE_MB", 32u64).max(1),
            max_parallel_fetches: num!("MAX_PARALLEL_FETCHES", 6usize).clamp(1, 100),
            max_concurrent_requests: num!("MAX_CONCURRENT_REQUESTS", 256usize).clamp(1, 100_000),
            // Large : de nombreux étudiants partagent la même IP (NAT du campus).
            resources_rate_per_minute: num!("RESOURCES_RATE_PER_MINUTE", 120),
            instance_rate_per_minute: num!("INSTANCE_RATE_PER_MINUTE", 300),
            bind_addr: text("BIND_ADDR").unwrap_or_else(|| "0.0.0.0:8000".into()),
            admin_addr: text("ADMIN_ADDR"),
            allowed_base_hosts: text("ALLOWED_BASE_HOSTS")
                .unwrap_or_default()
                .split(',')
                .map(normalize_host)
                .filter(|h| !h.is_empty())
                .collect(),
            cors_origins: text("CORS_ORIGINS").unwrap_or_else(|| "*".into()),
            site_dir: text("SITE_DIR").map(PathBuf::from),
            site_url,
            google_site_verification: text("GOOGLE_SITE_VERIFICATION"),
            bing_site_verification: text("BING_SITE_VERIFICATION"),
            umami,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn load(vars: &[(&str, &str)]) -> anyhow::Result<Config> {
        let map: HashMap<_, _> = vars.iter().copied().collect();
        Config::from_lookup(|k| map.get(k).map(|v| v.to_string()))
    }

    #[test]
    fn defaults_and_bounds() {
        let c = load(&[]).unwrap();
        assert_eq!(c.max_range_days, 366);
        assert!(c.admin_addr.is_none() && c.umami.is_none());
        assert!(load(&[("MAX_RANGE_DAYS", "0")]).is_err());
        assert!(load(&[("CACHE_TTL_SECONDS", "abc")]).is_err());
        assert_eq!(
            load(&[("MAX_RANGE_DAYS", "9999")]).unwrap().max_range_days,
            366
        );
        // Une variable vide vaut la valeur par défaut.
        assert_eq!(
            load(&[("CACHE_TTL_SECONDS", "")])
                .unwrap()
                .cache_ttl_seconds,
            300
        );
        for bad in ["NaN", "inf", "-1", "0"] {
            let c = load(&[("REQUEST_SLEEP_SECONDS", bad)]).unwrap();
            assert_eq!(c.request_sleep, Duration::ZERO, "{bad}");
        }
        assert_eq!(
            load(&[("REQUEST_SLEEP_SECONDS", "1e30")])
                .unwrap()
                .request_sleep,
            Duration::from_secs(10)
        );
    }

    #[test]
    fn values_injected_in_html_are_checked() {
        assert!(load(&[("SITE_URL", "https://a.fr/\"><script>")]).is_err());
        assert!(load(&[("SITE_URL", "javascript:alert(1)")]).is_err());
        assert_eq!(
            load(&[("SITE_URL", "https://a.fr/")])
                .unwrap()
                .site_url
                .unwrap(),
            "https://a.fr"
        );
        assert!(load(&[("UMAMI_URL", "https://u.fr"), ("UMAMI_WEBSITE_ID", "a\"b")]).is_err());
    }
}
