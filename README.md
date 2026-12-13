# Celcat → ICS

**Site : [celcat.ethanfacca.fr](https://celcat.ethanfacca.fr)**

Mets ton emploi du temps **Celcat** (Université de Bordeaux et toute autre instance Celcat Calendar publique) dans **Google Agenda**, **Apple Calendar**, **Outlook** ou n'importe quelle application compatible iCal. Gratuit, sans compte, mis à jour automatiquement.

1. Recherche ton groupe, ta salle ou ta matière (ou colle un lien Celcat).
2. Choisis une période, glissante de préférence pour que le calendrier reste à jour.
3. Abonne-toi au lien généré depuis ton application d'agenda.

> Projet étudiant non officiel, sans lien avec l'université ni avec l'éditeur de Celcat.

## Fonctionnement

- `frontend/` : site Nuxt qui construit le lien d'abonnement.
- `backend/` : API Rust (axum) qui interroge Celcat et renvoie un fichier `.ics`.
  - `GET /calendar.ics?resource_type=group&resource_id=...&past_days=14&future_days=120`
  - `GET /resources?resource_type=group&q=OSIA` : recherche de ressources.
  - `POST /token` (JSON `{"cookie": "...", "base_url": "..."}`) : renvoie `{"token": "..."}`, le cookie de session
    chiffré (XChaCha20-Poly1305) et lié à l'instance. Le lien du calendrier utilise `?token=` au lieu du cookie en
    clair (`?cookie=` reste accepté mais est obsolète). Nécessite `TOKEN_SECRET` (`openssl rand -hex 32`) ; sans
    lui, `/token` répond 503 et le site désactive l'option. Quiconque possède le lien peut lire le calendrier.
  - Cache par blocs de 4 semaines : les données sont relues sur Celcat après 5 minutes, et une
    copie de secours (30 jours, sur disque) est servie si Celcat est en panne pour que les
    calendriers ne se vident pas.
  - Les données périmées sont servies immédiatement et rafraîchies en arrière-plan (`X-Cache: STALE`
    uniquement si Celcat est en échec). Le paramètre `no_cache` est ignoré.
  - Protections : `base_url` limité aux hôtes publics (adresses vérifiées aussi à la résolution DNS, ports 80/443),
    le `CELCAT_COOKIE` n'est envoyé qu'à `CELCAT_BASE_URL`, réponses Celcat limitées à 8 Mo, délais de 45 s
    (`/calendar.ics`) et 15 s (`/resources`), limite de `/resources` et `/token` par IP.
  - Variables facultatives (voir `backend/.env.example`) : `BIND_ADDR`, `MAX_PARALLEL_FETCHES`,
    `MAX_CONCURRENT_REQUESTS`, `TOKEN_SECRET`, `RESOURCES_RATE_PER_MINUTE`, `MEM_CACHE_MB`, `DISK_CACHE_MAX_FILES`.

## Images

Le workflow GitHub `Images` (`.github/workflows/images.yml`) lance les tests puis publie, à chaque push sur
`main`, deux images sur GHCR :

- `ghcr.io/untypequicode/celcat-scraping-backend`
- `ghcr.io/untypequicode/celcat-scraping-frontend`

Chacune est étiquetée `latest` et `sha-<commit>`. La configuration du backend se fait par variables
d’environnement (voir `backend/.env.example`) ; le frontend lit `NUXT_PUBLIC_API_BASE_URL` et
`NUXT_PUBLIC_SITE_URL` au démarrage.

## Développement

```sh
nix-shell                                    # cargo, pnpm...
cd backend && cargo run                      # http://localhost:8000
cd frontend && pnpm install && pnpm dev      # http://localhost:3000
```

## Licence

Voir [LICENSE](LICENSE).
