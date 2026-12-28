//! Site statique construit par Astro : lu, complété et compressé une fois au démarrage, puis servi
//! depuis la mémoire.

use crate::config::Config;
use crate::time::hex;
use anyhow::Context;
use axum::body::Bytes;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use base64::Engine;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::Path;

/// Adresse écrite par Astro à la construction, remplacée ici par `SITE_URL` : la même image sert
/// pour n'importe quel domaine.
const URL_PLACEHOLDER: &str = "https://site.invalid";
/// Emplacement des balises qui dépendent de la configuration (Umami, codes de vérification).
const HEAD_PLACEHOLDER: &str = "<meta name=\"celcat-ics-head\">";
const HTML_CACHE: &str = "public, max-age=300, s-maxage=3600, stale-while-revalidate=86400";
const ADMIN_PAGE: &str = "/admin";

struct Asset {
    content_type: &'static str,
    body: Bytes,
    brotli: Option<Bytes>,
    etag: HeaderValue,
    cache: &'static str,
    /// Politique de sécurité du contenu (pages HTML).
    csp: Option<HeaderValue>,
}

pub struct Site {
    public: HashMap<String, Asset>,
    /// Page de statistiques : servie seulement par l'écoute d'administration.
    admin: Option<Asset>,
}

fn content_type(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or_default() {
        "html" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "json" | "webmanifest" => "application/manifest+json",
        "xml" => "application/xml; charset=utf-8",
        "txt" => "text/plain; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}

fn compress(raw: &[u8]) -> Option<Bytes> {
    let mut out = Vec::new();
    let params = brotli::enc::BrotliEncoderParams {
        quality: 10,
        ..Default::default()
    };
    brotli::BrotliCompress(&mut &raw[..], &mut out, &params).ok()?;
    (out.len() < raw.len()).then(|| out.into())
}

/// Empreintes CSP des éléments `tag` écrits dans la page (`<script>` sans `src`, `<style>`).
fn inline_hashes(html: &str, tag: &str) -> String {
    let (open, close) = (format!("<{tag}"), format!("</{tag}>"));
    let mut out = String::new();
    let mut rest = html;
    while let Some(i) = rest.find(&open) {
        rest = &rest[i + open.len()..];
        let Some(end) = rest.find('>') else { break };
        let attrs = &rest[..end];
        rest = &rest[end + 1..];
        let Some(len) = rest.find(&close) else { break };
        // Les données JSON-LD ne sont pas exécutées : pas d'empreinte à donner.
        if !attrs.contains("src=") && !attrs.contains("ld+json") {
            let digest = Sha256::digest(&rest[..len]);
            let b64 = base64::engine::general_purpose::STANDARD.encode(digest);
            let source = format!(" 'sha256-{b64}'");
            if !out.contains(&source) {
                out.push_str(&source);
            }
        }
        rest = &rest[len..];
    }
    out
}

fn csp(html: &str, umami: Option<&str>) -> Option<HeaderValue> {
    let umami = umami.map(|o| format!(" {o}")).unwrap_or_default();
    let policy = format!(
        "default-src 'none'; script-src 'self'{}{umami}; style-src 'self'{}; img-src 'self' data:; \
         font-src 'self'; connect-src 'self'{umami}; manifest-src 'self'; base-uri 'none'; \
         form-action 'self'; frame-ancestors 'none'",
        inline_hashes(html, "script"),
        inline_hashes(html, "style"),
    );
    HeaderValue::from_str(&policy).ok()
}

fn head_tags(config: &Config) -> String {
    let mut out = String::new();
    for (name, value) in [
        ("google-site-verification", &config.google_site_verification),
        ("msvalidate.01", &config.bing_site_verification),
    ] {
        if let Some(v) = value {
            let v = html_escape::encode_double_quoted_attribute(v);
            out.push_str(&format!("<meta name=\"{name}\" content=\"{v}\">"));
        }
    }
    if let Some((origin, id)) = &config.umami {
        out.push_str(&format!(
            "<script defer src=\"{origin}/script.js\" data-website-id=\"{id}\"></script>"
        ));
    }
    out
}

impl Site {
    pub fn load(dir: &Path, config: &Config) -> anyhow::Result<Self> {
        let head = head_tags(config);
        let site_url = config
            .site_url
            .clone()
            .unwrap_or_else(|| "http://localhost:8000".into());
        let umami = config.umami.as_ref().map(|(origin, _)| origin.as_str());
        let mut site = Site {
            public: HashMap::new(),
            admin: None,
        };
        let mut folders = vec![dir.to_path_buf()];
        while let Some(folder) = folders.pop() {
            let entries = std::fs::read_dir(&folder)
                .with_context(|| format!("site introuvable : {}", folder.display()))?;
            for entry in entries {
                let path = entry?.path();
                if path.is_dir() {
                    folders.push(path);
                    continue;
                }
                let name = format!("/{}", path.strip_prefix(dir)?.to_string_lossy());
                let mut body = std::fs::read(&path)?;
                let kind = content_type(&name);
                let is_html = kind.starts_with("text/html");
                if is_html || kind.starts_with("application/xml") || kind.starts_with("text/plain")
                {
                    body = String::from_utf8(body)?
                        .replace(URL_PLACEHOLDER, &site_url)
                        .replace(
                            HEAD_PLACEHOLDER,
                            if name == "/admin.html" { "" } else { &head },
                        )
                        .into_bytes();
                }
                let is_text = !kind.starts_with("image/") && !kind.starts_with("font/")
                    || kind == "image/svg+xml";
                let asset = Asset {
                    content_type: kind,
                    brotli: is_text.then(|| compress(&body)).flatten(),
                    etag: HeaderValue::from_str(&format!(
                        "\"{}\"",
                        &hex(&Sha256::digest(&body))[..32]
                    ))?,
                    cache: if name.starts_with("/_astro/") {
                        "public, max-age=31536000, immutable"
                    } else if is_html {
                        HTML_CACHE
                    } else {
                        "public, max-age=86400"
                    },
                    csp: is_html
                        .then(|| csp(std::str::from_utf8(&body).unwrap_or_default(), umami))
                        .flatten(),
                    body: body.into(),
                };
                match name.strip_suffix(".html") {
                    Some(ADMIN_PAGE) => site.admin = Some(asset),
                    Some("/index") => {
                        site.public.insert("/".into(), asset);
                    }
                    Some(page) => {
                        site.public.insert(page.into(), asset);
                    }
                    None => {
                        site.public.insert(name, asset);
                    }
                }
            }
        }
        anyhow::ensure!(
            site.public.contains_key("/") && site.public.contains_key("/404"),
            "site incomplet dans {}",
            dir.display()
        );
        Ok(site)
    }

    /// Réponse pour un chemin du site public (page 404 comprise).
    pub fn serve(&self, path: &str, headers: &HeaderMap) -> Response {
        if let Some(asset) = self.public.get(path).filter(|_| path != "/404") {
            return asset.response(StatusCode::OK, headers);
        }
        // `/google-agenda/` et `/google-agenda.html` : une seule adresse par page.
        let short = path.trim_end_matches('/');
        let short = short.strip_suffix(".html").unwrap_or(short);
        if short != path
            && short != "/404"
            && self.public.contains_key(short)
            && let Ok(to) = HeaderValue::from_str(short)
        {
            return (StatusCode::PERMANENT_REDIRECT, [(header::LOCATION, to)]).into_response();
        }
        self.public["/404"].response(StatusCode::NOT_FOUND, headers)
    }

    /// Réponse de l'écoute d'administration : la page de statistiques et ses fichiers.
    pub fn serve_admin(&self, path: &str, headers: &HeaderMap) -> Response {
        let asset = match path {
            ADMIN_PAGE => self.admin.as_ref(),
            p if p.starts_with("/_astro/") || p.starts_with("/favicon") => self.public.get(p),
            _ => None,
        };
        let Some(asset) = asset else {
            return StatusCode::NOT_FOUND.into_response();
        };
        let mut res = asset.response(StatusCode::OK, headers);
        if path == ADMIN_PAGE {
            let h = res.headers_mut();
            h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
            h.insert(
                "x-robots-tag",
                HeaderValue::from_static("noindex, nofollow"),
            );
        }
        res
    }
}

impl Asset {
    fn response(&self, status: StatusCode, req: &HeaderMap) -> Response {
        let mut h = HeaderMap::new();
        h.insert(header::ETAG, self.etag.clone());
        let cache = if status == StatusCode::OK {
            self.cache
        } else {
            "no-cache"
        };
        h.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
        h.insert(
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        );
        h.insert(header::VARY, HeaderValue::from_static("accept-encoding"));
        if let Some(csp) = &self.csp {
            h.insert(header::CONTENT_SECURITY_POLICY, csp.clone());
            for (name, value) in [
                ("referrer-policy", "strict-origin-when-cross-origin"),
                ("x-frame-options", "DENY"),
                ("cross-origin-opener-policy", "same-origin"),
                (
                    "permissions-policy",
                    "camera=(), microphone=(), geolocation=(), payment=(), usb=()",
                ),
            ] {
                h.insert(name, HeaderValue::from_static(value));
            }
        }
        if status == StatusCode::OK && matches_etag(req, &self.etag) {
            return (StatusCode::NOT_MODIFIED, h).into_response();
        }
        h.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static(self.content_type),
        );
        let accepts_br = req
            .get(header::ACCEPT_ENCODING)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| {
                v.split(',')
                    .map(str::trim)
                    .any(|e| e == "br" || (e.starts_with("br;") && !e.ends_with("q=0")))
            });
        let body = match &self.brotli {
            Some(br) if accepts_br => {
                h.insert(header::CONTENT_ENCODING, HeaderValue::from_static("br"));
                br.clone()
            }
            _ => self.body.clone(),
        };
        (status, h, body).into_response()
    }
}

/// `If-None-Match` contient-il cet ETag ? (Les proxys qui compressent le rendent « faible » : `W/`.)
pub fn matches_etag(req: &HeaderMap, etag: &HeaderValue) -> bool {
    let (Some(wanted), Ok(etag)) = (
        req.get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok()),
        etag.to_str(),
    ) else {
        return false;
    };
    wanted.split(',').any(|t| {
        let t = t.trim();
        t == "*" || t.strip_prefix("W/").unwrap_or(t) == etag
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site(vars: &[(&str, &str)]) -> Site {
        let dir = tempfile::tempdir().unwrap();
        let write = |name: &str, text: &str| {
            let p = dir.path().join(name);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        };
        write(
            "index.html",
            "<head><meta name=\"celcat-ics-head\"><link href=\"https://site.invalid/\"><script>a()</script><style>b{}</style></head>",
        );
        write("404.html", "perdu");
        write("outlook.html", "guide");
        write("admin.html", "stats");
        write("_astro/x.js", &"let x;".repeat(200));
        write("robots.txt", "Sitemap: https://site.invalid/sitemap.xml");
        let config =
            Config::from_lookup(|k| vars.iter().find(|(n, _)| *n == k).map(|v| v.1.into()))
                .unwrap();
        Site::load(dir.path(), &config).unwrap()
    }

    fn text(site: &Site, path: &str) -> String {
        String::from_utf8(site.public[path].body.to_vec()).unwrap()
    }

    #[test]
    fn runtime_configuration_is_injected() {
        let s = site(&[
            ("SITE_URL", "https://edt.fr"),
            ("UMAMI_URL", "https://umami.fr/script.js"),
            ("UMAMI_WEBSITE_ID", "abc-1"),
            ("GOOGLE_SITE_VERIFICATION", "x\"><script>"),
        ]);
        let html = text(&s, "/");
        assert!(html.contains("href=\"https://edt.fr/\"") && !html.contains("site.invalid"));
        assert!(html.contains("src=\"https://umami.fr/script.js\" data-website-id=\"abc-1\""));
        assert!(!html.contains("x\"><script>"));
        assert_eq!(
            text(&s, "/robots.txt"),
            "Sitemap: https://edt.fr/sitemap.xml"
        );
        let csp = s.public["/"].csp.as_ref().unwrap().to_str().unwrap();
        assert!(!csp.contains("unsafe"));
        assert!(csp.contains("connect-src 'self' https://umami.fr;"));
        assert_eq!(csp.matches("'sha256-").count(), 2);
        // Sans configuration : rien de tiers.
        let s = site(&[]);
        assert!(!text(&s, "/").contains("umami"));
    }

    #[test]
    fn routes() {
        let s = site(&[]);
        let h = HeaderMap::new();
        assert_eq!(s.serve("/", &h).status(), 200);
        assert_eq!(s.serve("/outlook", &h).status(), 200);
        assert_eq!(s.serve("/outlook/", &h).headers()["location"], "/outlook");
        assert_eq!(
            s.serve("/outlook.html", &h).headers()["location"],
            "/outlook"
        );
        for lost in [
            "/nope",
            "/404",
            "/404.html",
            "/../Cargo.toml",
            "//evil.fr/",
            "/admin",
            "/admin.html",
            "/admin/",
        ] {
            assert_eq!(s.serve(lost, &h).status(), 404, "{lost}");
        }
        assert_eq!(s.serve_admin("/admin", &h).status(), 200);
        assert_eq!(
            s.serve_admin("/admin", &h).headers()["cache-control"],
            "no-store"
        );
        assert_eq!(s.serve_admin("/_astro/x.js", &h).status(), 200);
        assert_eq!(s.serve_admin("/", &h).status(), 404);
    }

    #[test]
    fn compression_and_revalidation() {
        let s = site(&[]);
        let mut h = HeaderMap::new();
        assert!(
            !s.serve("/_astro/x.js", &h)
                .headers()
                .contains_key("content-encoding")
        );
        h.insert("accept-encoding", HeaderValue::from_static("gzip, br"));
        let r = s.serve("/_astro/x.js", &h);
        assert_eq!(r.headers()["content-encoding"], "br");
        assert!(
            r.headers()["cache-control"]
                .to_str()
                .unwrap()
                .contains("immutable")
        );
        let weak = format!("W/{}", r.headers()["etag"].to_str().unwrap());
        h.insert("if-none-match", HeaderValue::from_str(&weak).unwrap());
        assert_eq!(s.serve("/_astro/x.js", &h).status(), 304);
    }
}
