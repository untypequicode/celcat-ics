//! Jetons opaques et sans état qui contiennent un cookie de session Celcat chiffré.
//!
//! Le lien du calendrier ne contient ainsi plus le cookie en clair : il faut la clé du serveur
//! (`TOKEN_SECRET`) pour le lire. Le jeton est lié à l'instance Celcat (`base_url`, passé comme
//! données authentifiées) : il ne peut pas être rejoué contre une autre instance.
//!
//! Format : base64url(version (1 octet) || nonce (24 octets) || chiffré XChaCha20-Poly1305).

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use chacha20poly1305::{
    aead::{Aead, KeyInit, OsRng, Payload},
    AeadCore, Key, XChaCha20Poly1305, XNonce,
};

const VERSION: u8 = 1;
const NONCE_LEN: usize = 24;

/// Clé de chiffrement des jetons (32 octets). Ne s'affiche jamais.
#[derive(Clone)]
pub struct TokenKey([u8; 32]);

impl std::fmt::Debug for TokenKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TokenKey(..)")
    }
}

impl TokenKey {
    /// Lit une clé de 32 octets, en hexadécimal (64 caractères) ou en base64.
    pub fn parse(secret: &str) -> Result<Self, String> {
        let s = secret.trim();
        let bytes = hex::decode(s).ok().filter(|b| b.len() == 32).or_else(|| {
            use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE};
            [&STANDARD, &STANDARD_NO_PAD, &URL_SAFE, &URL_SAFE_NO_PAD]
                .iter()
                .find_map(|e| e.decode(s).ok().filter(|b| b.len() == 32))
        });
        let bytes = bytes.ok_or_else(|| {
            "TOKEN_SECRET doit faire 32 octets (hexadécimal ou base64), ex. `openssl rand -hex 32`"
                .to_string()
        })?;
        let mut key = [0u8; 32];
        key.copy_from_slice(&bytes);
        Ok(TokenKey(key))
    }

    fn cipher(&self) -> XChaCha20Poly1305 {
        XChaCha20Poly1305::new(Key::from_slice(&self.0))
    }

    /// Chiffre `cookie` pour l'instance `base_url`.
    pub fn seal(&self, cookie: &str, base_url: &str) -> Result<String, String> {
        let nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);
        let ct = self
            .cipher()
            .encrypt(
                &nonce,
                Payload {
                    msg: cookie.as_bytes(),
                    aad: base_url.as_bytes(),
                },
            )
            .map_err(|_| "Chiffrement impossible".to_string())?;
        let mut raw = Vec::with_capacity(1 + NONCE_LEN + ct.len());
        raw.push(VERSION);
        raw.extend_from_slice(&nonce);
        raw.extend_from_slice(&ct);
        Ok(URL_SAFE_NO_PAD.encode(raw))
    }

    /// Déchiffre un jeton. Échoue s'il est altéré, produit avec une autre clé ou pour une autre
    /// instance que `base_url`.
    pub fn open(&self, token: &str, base_url: &str) -> Result<String, String> {
        let invalid = || "Jeton invalide".to_string();
        let raw = URL_SAFE_NO_PAD
            .decode(token.trim())
            .map_err(|_| invalid())?;
        if raw.len() <= 1 + NONCE_LEN || raw[0] != VERSION {
            return Err(invalid());
        }
        let (nonce, ct) = raw[1..].split_at(NONCE_LEN);
        let plain = self
            .cipher()
            .decrypt(
                XNonce::from_slice(nonce),
                Payload {
                    msg: ct,
                    aad: base_url.as_bytes(),
                },
            )
            .map_err(|_| invalid())?;
        String::from_utf8(plain).map_err(|_| invalid())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(b: u8) -> TokenKey {
        TokenKey([b; 32])
    }

    const BASE: &str = "https://celcat.example.fr/calendar";

    #[test]
    fn roundtrip() {
        let k = key(1);
        let t = k.seal("ASP.NET_SessionId=abc; .AUTH=xyz", BASE).unwrap();
        assert!(!t.contains("abc"));
        assert_eq!(
            k.open(&t, BASE).unwrap(),
            "ASP.NET_SessionId=abc; .AUTH=xyz"
        );
        // Deux jetons du même cookie sont différents (nonce aléatoire).
        assert_ne!(t, k.seal("ASP.NET_SessionId=abc; .AUTH=xyz", BASE).unwrap());
    }

    #[test]
    fn tampered_token_is_rejected() {
        let k = key(1);
        let t = k.seal("secret", BASE).unwrap();
        let mut raw = URL_SAFE_NO_PAD.decode(&t).unwrap();
        for i in [0, 5, raw.len() - 1] {
            let saved = raw[i];
            raw[i] ^= 1;
            assert!(k.open(&URL_SAFE_NO_PAD.encode(&raw), BASE).is_err());
            raw[i] = saved;
        }
        assert!(k.open(&t[..t.len() - 2], BASE).is_err());
        assert!(k.open("", BASE).is_err());
        assert!(k.open("pas du base64 !", BASE).is_err());
    }

    #[test]
    fn wrong_base_url_is_rejected() {
        let k = key(1);
        let t = k.seal("secret", BASE).unwrap();
        assert!(k.open(&t, "https://autre.example.fr/calendar").is_err());
    }

    #[test]
    fn wrong_key_is_rejected() {
        let t = key(1).seal("secret", BASE).unwrap();
        assert!(key(2).open(&t, BASE).is_err());
    }

    #[test]
    fn secret_parsing() {
        let hex = "ab".repeat(32);
        assert!(TokenKey::parse(&hex).is_ok());
        assert!(TokenKey::parse(&format!(" {hex}\n")).is_ok());
        assert!(
            TokenKey::parse(&base64::engine::general_purpose::STANDARD.encode([7u8; 32])).is_ok()
        );
        assert!(TokenKey::parse(&URL_SAFE_NO_PAD.encode([7u8; 32])).is_ok());
        assert!(TokenKey::parse("trop-court").is_err());
        assert!(TokenKey::parse(&"ab".repeat(16)).is_err());
        assert!(TokenKey::parse("").is_err());
    }
}
