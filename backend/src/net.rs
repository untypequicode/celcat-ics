//! Adresses des instances Celcat : normalisation, et refus de tout ce qui n'est pas public (SSRF).

use crate::config::Config;
use reqwest::Url;
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Arc;

/// Instance Celcat vérifiée.
#[derive(Clone, Debug, PartialEq)]
pub struct Instance {
    /// Adresse normalisée, sans `/` final (ex. `https://celcat.u-bordeaux.fr/calendar`).
    pub base_url: String,
    /// Instance configurée par l'hébergeur (`CELCAT_BASE_URL` ou `ALLOWED_BASE_HOSTS`) : pas de quota.
    pub trusted: bool,
}

/// Minuscules, sans point final (`localhost.` et `localhost` désignent le même hôte).
pub fn normalize_host(host: &str) -> String {
    host.trim().trim_end_matches('.').to_ascii_lowercase()
}

fn v4_from_segments(hi: u16, lo: u16) -> Ipv4Addr {
    Ipv4Addr::new((hi >> 8) as u8, hi as u8, (lo >> 8) as u8, lo as u8)
}

fn is_public_v4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    !(o[0] == 0                                      // 0.0.0.0/8
        || o[0] == 10                                // privé
        || (o[0] == 100 && (o[1] & 0xc0) == 64)      // CGNAT 100.64.0.0/10
        || o[0] == 127                               // loopback
        || (o[0] == 169 && o[1] == 254)              // link-local
        || (o[0] == 172 && (o[1] & 0xf0) == 16)      // privé
        || (o[0] == 192 && o[1] == 0 && o[2] == 0)   // 192.0.0.0/24
        || (o[0] == 192 && o[1] == 0 && o[2] == 2)   // documentation
        || (o[0] == 192 && o[1] == 88 && o[2] == 99) // relais 6to4
        || (o[0] == 192 && o[1] == 168)              // privé
        || (o[0] == 198 && (o[1] & 0xfe) == 18)      // benchmark
        || (o[0] == 198 && o[1] == 51 && o[2] == 100)// documentation
        || (o[0] == 203 && o[1] == 0 && o[2] == 113) // documentation
        || o[0] >= 224) // multicast, réservé, broadcast
}

fn is_public_v6(ip: Ipv6Addr) -> bool {
    let s = ip.segments();
    if ip.is_unspecified() || ip.is_loopback() || ip.is_multicast() {
        return false;
    }
    if (s[0] & 0xfe00) == 0xfc00 || (s[0] & 0xffc0) == 0xfe80 || (s[0] & 0xffc0) == 0xfec0 {
        return false; // ULA, link-local, site-local
    }
    // IPv4 intégrée : mappée (::ffff:a.b.c.d) ou compatible (::a.b.c.d)
    if s[..5] == [0; 5] && (s[5] == 0xffff || s[5] == 0) {
        return is_public_v4(v4_from_segments(s[6], s[7]));
    }
    // NAT64 64:ff9b::/96 ; 64:ff9b:1::/48 (usage local) est refusé
    if s[0] == 0x64 && s[1] == 0xff9b {
        return s[2] == 0 && s[3..6] == [0; 3] && is_public_v4(v4_from_segments(s[6], s[7]));
    }
    if s[0] == 0x2002 {
        return is_public_v4(v4_from_segments(s[1], s[2])); // 6to4
    }
    if s[0] == 0x2001 && (s[1] == 0 || s[1] == 0xdb8 || (s[1] == 2 && s[2] == 0)) {
        return false; // Teredo, documentation
    }
    if (s[0] == 0x0100 && s[1..4] == [0; 3]) || (s[0] == 0x3fff && (s[1] & 0xf000) == 0) {
        return false; // discard-only, documentation
    }
    true
}

/// `true` si l'adresse est joignable publiquement (ni locale, ni privée, ni réservée).
pub fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_public_v4(v4),
        IpAddr::V6(v6) => is_public_v6(v6),
    }
}

fn is_private_name(host: &str) -> bool {
    const SUFFIXES: [&str; 6] = [
        ".localhost",
        ".local",
        ".internal",
        ".lan",
        ".localdomain",
        ".home.arpa",
    ];
    host == "localhost" || !host.contains('.') || SUFFIXES.iter().any(|s| host.ends_with(s))
}

/// Forme unique d'une adresse : hôte en minuscules, sans port par défaut, paramètres ni `/` final.
fn canonical(url: &Url, host: &str) -> String {
    let port = url.port().map(|p| format!(":{p}")).unwrap_or_default();
    let path = url.path().trim_end_matches('/');
    format!("{}://{host}{port}{path}", url.scheme())
}

/// Vérifie et normalise l'instance demandée (celle de la configuration si `raw` est vide).
///
/// L'instance configurée est toujours acceptée. Avec `ALLOWED_BASE_HOSTS`, seuls ces hôtes le sont
/// en plus. Sinon : hôtes publics, en HTTPS, sur le port 443 (`http://` est relu en `https://`,
/// pour que les anciens liens continuent de marcher). Le résolveur DNS revérifie les adresses au
/// moment de la connexion.
pub fn resolve_instance(raw: Option<&str>, config: &Config) -> Result<Instance, String> {
    let trusted = |base_url: String| Instance {
        base_url,
        trusted: true,
    };
    let Some(raw) = raw.map(str::trim).filter(|r| !r.is_empty()) else {
        return Ok(trusted(config.celcat_base_url.clone()));
    };
    if raw.len() > 500 {
        return Err("base_url trop longue".into());
    }
    let mut url = Url::parse(raw).map_err(|_| "base_url invalide")?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err("base_url doit être en http(s)".into());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("base_url ne doit pas contenir d'identifiants".into());
    }
    let host = normalize_host(url.host_str().unwrap_or_default());
    if host.is_empty() {
        return Err("base_url sans hôte".into());
    }

    if let Ok(configured) = Url::parse(&config.celcat_base_url) {
        let configured_host = normalize_host(configured.host_str().unwrap_or_default());
        let same_port = url.port_or_known_default() == configured.port_or_known_default();
        if host == configured_host
            && (same_port || (url.port().is_none() && url.scheme() == "http"))
        {
            let _ = url.set_scheme(configured.scheme());
            return Ok(trusted(canonical(&url, &host)));
        }
    }
    if !config.allowed_base_hosts.is_empty() {
        if config.allowed_base_hosts.contains(&host) {
            return Ok(trusted(canonical(&url, &host)));
        }
        let shown: String = host.chars().take(100).collect();
        return Err(format!("Hôte « {shown} » non autorisé"));
    }

    if url.port().is_some() {
        return Err("base_url : seul le port 443 (HTTPS) est autorisé".into());
    }
    let private = match url.host() {
        Some(url::Host::Ipv4(ip)) => !is_public_v4(ip),
        Some(url::Host::Ipv6(ip)) => !is_public_v6(ip),
        _ => is_private_name(&host),
    };
    if private {
        return Err("base_url ne peut pas pointer vers un hôte local ou privé".into());
    }
    url.set_scheme("https").map_err(|_| "base_url invalide")?;
    Ok(Instance {
        base_url: canonical(&url, &host),
        trusted: false,
    })
}

/// Résolveur DNS qui refuse toute adresse non publique : empêche de joindre un réseau interne via
/// un nom de domaine que `resolve_instance` ne peut pas voir. Les hôtes de confiance ne sont pas
/// filtrés.
struct PublicOnlyResolver {
    trusted: HashSet<String>,
}

impl Resolve for PublicOnlyResolver {
    fn resolve(&self, name: Name) -> Resolving {
        let host = normalize_host(name.as_str());
        let trusted = self.trusted.contains(&host);
        Box::pin(async move {
            let addrs: Vec<SocketAddr> =
                tokio::net::lookup_host((host.as_str(), 0)).await?.collect();
            if addrs.is_empty() || (!trusted && addrs.iter().any(|a| !is_public_ip(a.ip()))) {
                return Err("adresse non autorisée".into());
            }
            Ok(Box::new(addrs.into_iter()) as Addrs)
        })
    }
}

/// Client HTTP vers Celcat : sans redirection ni proxy, et limité aux adresses publiques.
pub fn build_http_client(config: &Config) -> anyhow::Result<reqwest::Client> {
    let mut trusted: HashSet<String> = config.allowed_base_hosts.iter().cloned().collect();
    if let Ok(u) = Url::parse(&config.celcat_base_url) {
        trusted.extend(u.host_str().map(normalize_host));
    }
    Ok(reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (compatible; celcat-to-ics/2.0)")
        .timeout(config.request_timeout)
        .connect_timeout(std::time::Duration::from_secs(5))
        .pool_idle_timeout(std::time::Duration::from_secs(30))
        .pool_max_idle_per_host(2)
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .dns_resolver(Arc::new(PublicOnlyResolver { trusted }))
        .build()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CFG: &str = "https://celcat.example.org/calendar";

    fn check(raw: &str, allowed: &str, configured: &str) -> Result<Instance, String> {
        let config = Config::from_lookup(|k| match k {
            "CELCAT_BASE_URL" => Some(configured.into()),
            "ALLOWED_BASE_HOSTS" => Some(allowed.into()),
            _ => None,
        })
        .unwrap();
        resolve_instance(Some(raw), &config)
    }

    #[test]
    fn public_ip_ranges() {
        for ok in [
            "8.8.8.8",
            "1.1.1.1",
            "93.184.216.34",
            "100.63.255.255",
            "100.128.0.1",
            "172.15.0.1",
            "172.32.0.1",
            "2606:4700:4700::1111",
            "2a00:1450:4007:80f::200e",
            "64:ff9b::808:808",
            "2002:0808:0808::1",
            "::ffff:8.8.8.8",
        ] {
            assert!(
                is_public_ip(ok.parse().unwrap()),
                "{ok} devrait être public"
            );
        }
        for bad in [
            "0.0.0.0",
            "0.1.2.3",
            "10.0.0.1",
            "127.0.0.1",
            "127.255.255.254",
            "169.254.169.254",
            "172.16.0.1",
            "172.31.255.255",
            "192.168.1.1",
            "100.64.0.1",
            "100.127.255.255",
            "192.0.0.1",
            "192.0.2.5",
            "198.18.0.1",
            "198.19.255.255",
            "198.51.100.7",
            "203.0.113.9",
            "224.0.0.1",
            "239.255.255.255",
            "240.0.0.1",
            "255.255.255.255",
            "::",
            "::1",
            "fe80::1",
            "fc00::1",
            "fd12:3456::1",
            "ff02::1",
            "::ffff:127.0.0.1",
            "::ffff:10.0.0.1",
            "::127.0.0.1",
            "::10.1.2.3",
            "64:ff9b::7f00:1",
            "64:ff9b::a00:1",
            "64:ff9b:1::1",
            "2002:7f00:1::1",
            "2002:0a00:0001::",
            "2002:c0a8:0101::",
            "2001:db8::1",
            "2001::1",
            "100::1",
        ] {
            assert!(
                !is_public_ip(bad.parse().unwrap()),
                "{bad} ne devrait pas être public"
            );
        }
    }

    #[test]
    fn rejected_addresses() {
        for bad in [
            "ftp://edt.univ.fr",
            "pas une url",
            "https://user:pw@edt.univ.fr/",
            "http://localhost",
            "http://localhost.",
            "http://LOCALHOST./x",
            "http://a.localhost",
            "http://b.local.",
            "http://svc.internal",
            "http://intranet",
            "http://nas.lan",
            "http://127.0.0.1",
            "http://127.1",
            "http://2130706433",
            "http://0x7f.0.0.1",
            "http://[::1]",
            "http://10.1.2.3",
            "http://169.254.169.254/latest",
            "http://[::ffff:127.0.0.1]",
            "http://100.64.0.1",
            "http://0.0.0.0",
            "https://edt.univ.fr:8443",
            "http://edt.univ.fr:22",
            "https://edt.univ.fr:80",
        ] {
            assert!(check(bad, "", CFG).is_err(), "{bad}");
        }
        assert!(check(&format!("https://a.fr/{}", "a".repeat(600)), "", CFG).is_err());
    }

    #[test]
    fn same_instance_has_one_form() {
        for raw in [
            "https://edt.univ.fr/calendar",
            "https://EDT.univ.fr./calendar/",
            "https://edt.univ.fr:443/calendar//",
            "http://edt.univ.fr/calendar",
            "https://edt.univ.fr/calendar?x=1#y",
        ] {
            let i = check(raw, "", CFG).unwrap();
            assert_eq!(i.base_url, "https://edt.univ.fr/calendar", "{raw}");
            assert!(!i.trusted);
        }
        assert_eq!(
            check("https://celcat.u-bordeaux.fr/calendar", "", CFG)
                .unwrap()
                .base_url,
            "https://celcat.u-bordeaux.fr/calendar"
        );
    }

    #[test]
    fn allowlist_and_configured_host() {
        let list = "celcat.a.fr, Celcat.B.fr.";
        assert!(
            check("https://celcat.a.fr/calendar", list, CFG)
                .unwrap()
                .trusted
        );
        assert!(check("https://celcat.b.fr.:8443/calendar", list, CFG).is_ok());
        assert!(check("https://evil.example.com", list, CFG).is_err());
        // L'instance configurée est toujours acceptée, même hors liste ou sur un réseau privé.
        assert!(
            check("https://celcat.example.org/calendar", list, CFG)
                .unwrap()
                .trusted
        );
        assert_eq!(
            check("http://celcat.example.org/calendar", "", CFG).unwrap(),
            Instance {
                base_url: CFG.into(),
                trusted: true
            }
        );
        let private = "http://celcat:8080/calendar";
        assert!(check(private, "", private).unwrap().trusted);
        assert!(check("http://celcat:9999/calendar", "", private).is_err());
    }
}
