# Celcat → ICS

**Ton emploi du temps Celcat dans Google Agenda, Apple Calendrier ou Outlook. Gratuit, sans compte, mis à jour tout seul.**

👉 **[celcat.ethanfacca.fr](https://celcat.ethanfacca.fr)**

[![Images](https://github.com/untypequicode/celcat-ics/actions/workflows/images.yml/badge.svg)](https://github.com/untypequicode/celcat-ics/actions/workflows/images.yml)
[![Licence GPL-3.0](https://img.shields.io/badge/licence-GPL--3.0-blue)](LICENSE)

![Recherche d'un groupe, lien d'abonnement et aperçu de la semaine](docs/captures/resultat.png)

> *English: turns any public Celcat Calendar timetable into a live iCal (`.ics`) subscription for Google Calendar,
> Apple Calendar or Outlook. The interface is in French.*

> Projet étudiant **non officiel**, sans lien avec les universités ni avec l'éditeur de Celcat.
> Vérifie toujours tes examens sur la source officielle.

## Pourquoi

Celcat n'offre pas d'abonnement iCal fiable. Ce service lit l'emploi du temps public de ton groupe, de ta salle ou de
ta matière et le sert sous forme de lien `.ics`. Tu t'y abonnes une fois depuis ton agenda, qui se met ensuite à jour
tout seul.

## Utilisation

1. Ouvre le site et cherche ton groupe, une salle ou une matière (ou colle un lien Celcat).
2. Regarde l'aperçu de ta semaine pour vérifier que ce sont bien tes cours.
3. Appuie sur **Ajouter à mon agenda** (Google, Apple ou Outlook), ou copie le lien et colle-le dans
   « S'abonner à un calendrier » / « À partir de l'URL ».

Des guides pas à pas existent pour [Google Agenda](https://celcat.ethanfacca.fr/google-agenda),
[Apple Calendrier](https://celcat.ethanfacca.fr/apple-calendrier) et [Outlook](https://celcat.ethanfacca.fr/outlook).

| Mode sombre | Sur téléphone |
|---|---|
| ![Aperçu de la semaine en mode sombre](docs/captures/resultat-sombre.png) | ![Résultat sur téléphone](docs/captures/mobile.png) |

## Fonctionnalités

- **Recherche directe** d'un groupe, d'une salle ou d'une matière, ou collage d'un lien Celcat existant.
- **Aperçu de la semaine** avant de t'abonner, lu depuis le même flux `.ics` que ton agenda.
- **Période glissante** : le lien suit la date du jour, pas besoin de le regénérer en cours d'année.
- **Couleurs par type de cours** (CM, TD, TP, examens…), reprises par les agendas qui les affichent.
- **Résistant aux pannes** : si Celcat tombe, la dernière copie connue (jusqu'à 30 jours) est servie au lieu d'un
  calendrier vide.
- **Instances privées** : un cookie de session peut être fourni ; il est chiffré par le serveur et le lien ne contient
  qu'un jeton opaque.
- Aucun compte ni cookie de suivi : seule une mesure d'audience anonyme (Umami, sans cookie) est utilisée.

## Universités compatibles

L'outil fonctionne avec **toute instance Celcat Calendar publique** : colle l'adresse de l'emploi du temps de ton
établissement via « Changer d'établissement », juste au-dessus de la recherche. Il est développé et testé sur celle de l'**Université de Bordeaux**, qui est
l'instance par défaut. Si ton université marche (ou pas), ouvre une [issue](https://github.com/untypequicode/celcat-ics/issues) :
ça aide les autres.

## Architecture

```
frontend/   site Nuxt 4 (Vue, Tailwind) : recherche, aperçu de la semaine, lien d'abonnement
backend/    API Rust (axum) : interroge Celcat, met en cache et produit le fichier .ics
```

### API du backend

| Route | Rôle |
|---|---|
| `GET /calendar.ics?resource_type=group&resource_id=…&past_days=14&future_days=120` | Flux iCal d'une ressource (`group`, `room`, `module`). Options : `base_url`, `calendar_name`, `colors`, `start`/`end`, `token`. |
| `GET /resources?resource_type=group&q=OSIA` | Recherche de ressources sur l'instance. |
| `GET /resources/sample?resource_type=group&count=3` | Quelques ressources au hasard de l'instance (suggestions de la page d'accueil ; `count` de 1 à 6, 3 par défaut). Mises en cache 10 min, même limite par IP que `/resources`. |
| `POST /token` `{"cookie": "…", "base_url": "…"}` | Chiffre un cookie de session en jeton opaque (XChaCha20-Poly1305), lié à l'instance. |
| `GET /health` | Sonde de santé. |

Points notables :

- Cache par blocs de 4 semaines : données relues après 5 minutes, servies immédiatement puis rafraîchies en
  arrière-plan, copie de secours sur disque pendant 30 jours.
- `ETag` stable : les agendas qui revérifient le lien reçoivent un `304` quand rien n'a changé.
- Protections : `base_url` limité aux hôtes publics (vérifiés aussi à la résolution DNS), réponses Celcat plafonnées à
  8 Mo, délais maximum, limitation par IP de la recherche et des jetons, `Referrer-Policy: no-referrer`.

## Héberger ta propre instance

Le workflow [`Images`](.github/workflows/images.yml) lance les tests puis publie deux images à chaque push sur `main` :

- `ghcr.io/untypequicode/celcat-ics-backend`
- `ghcr.io/untypequicode/celcat-ics-frontend`

Étiquettes : `latest` et `sha-<commit>` (pour figer une version). Exemple minimal :

```yaml
services:
  backend:
    image: ghcr.io/untypequicode/celcat-ics-backend:latest
    environment:
      CELCAT_BASE_URL: https://celcat.example.edu/calendar
      CORS_ORIGINS: https://celcat.example.com
      TOKEN_SECRET: ${TOKEN_SECRET}   # openssl rand -hex 32, à ne plus changer ensuite
    volumes:
      - cache:/app/cache
  frontend:
    image: ghcr.io/untypequicode/celcat-ics-frontend:latest
    environment:
      NUXT_PUBLIC_API_BASE_URL: https://api.celcat.example.com
      NUXT_PUBLIC_SITE_URL: https://celcat.example.com
volumes:
  cache:
```

Le backend écoute sur le port `8000`, le frontend sur `3000` ; place un reverse proxy HTTPS devant. Toutes les
variables du backend sont décrites dans [`backend/.env.example`](backend/.env.example).

## Développement

```sh
nix-shell                                   # ou : Rust stable, Node 22 et pnpm
cd backend && cargo run                     # http://localhost:8000
cd frontend && pnpm install && pnpm dev     # http://localhost:3000
```

Avant une contribution :

```sh
cd backend && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
cd frontend && pnpm exec nuxi typecheck
```

## Contribuer

Les issues et pull requests sont bienvenues : bug, université testée, amélioration de l'interface ou de la
documentation. Pour un changement important, ouvre d'abord une issue pour en discuter.

## Licence

[GPL-3.0](LICENSE).
