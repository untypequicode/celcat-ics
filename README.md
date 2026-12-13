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

## Déploiement

```sh
cp .env.example .env                  # domaines (+ codes de vérification Search Console)
cp backend/.env.example backend/.env  # options du backend, toutes facultatives
docker compose up -d --build
```

Le compose est prévu pour Traefik. Le cache disque du backend est stocké dans le volume `celcat-cache`.

### Mettre à jour

Sur le VPS, depuis le dossier du dépôt :

```sh
./scripts/update.sh
```

Le script récupère `main` (`git pull --ff-only`), crée `TOKEN_SECRET` dans `backend/.env` s'il manque,
reconstruit les images, redémarre les conteneurs, vérifie que `https://$BACKEND_DOMAIN/health` répond 200
et supprime les anciennes images. Rien n'est planifié : il ne tourne que quand tu le lances.

Ne change pas `TOKEN_SECRET` une fois créé : les liens qui contiennent un jeton en dépendent.

### En-tête Referrer-Policy et Traefik

Le backend envoie `Referrer-Policy: no-referrer`, mais un middleware d'en-têtes posé sur le point d'entrée
de Traefik (configuration dynamique partagée avec les autres applications) le remplace par
`strict-origin-when-cross-origin`. Un middleware de routeur ne peut pas l'emporter : celui du point
d'entrée s'applique en dernier. Pour garder la valeur du backend sans toucher aux autres applications,
retire `referrerPolicy` de ce middleware global et ajoute-le aux routeurs qui en ont besoin, ou attache le
middleware global routeur par routeur au lieu du point d'entrée.

## Développement

```sh
nix-shell                                    # cargo, pnpm...
cd backend && cargo run                      # http://localhost:8000
cd frontend && pnpm install && pnpm dev      # http://localhost:3000
```

## Licence

Voir [LICENSE](LICENSE).
