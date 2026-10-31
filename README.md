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
  - Cache par blocs de 4 semaines : les données sont relues sur Celcat après 5 minutes, et une
    copie de secours (30 jours, sur disque) est servie si Celcat est en panne pour que les
    calendriers ne se vident pas.

## Déploiement

```sh
cp .env.example .env                  # domaines (+ codes de vérification Search Console)
cp backend/.env.example backend/.env  # options du backend, toutes facultatives
docker compose up -d --build
```

Le compose est prévu pour Traefik. Le cache disque du backend est stocké dans le volume `celcat-cache`.

## Développement

```sh
nix-shell                                    # cargo, pnpm...
cd backend && cargo run                      # http://localhost:8000
cd frontend && pnpm install && pnpm dev      # http://localhost:3000
```

## Licence

Voir [LICENSE](LICENSE).
