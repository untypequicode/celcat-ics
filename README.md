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
- **Sans compte et sans traçage** : mesure d'audience anonyme (Umami, sans cookie), et des statistiques qui comptent les
  liens encore suivis, sans adresse IP ni identifiant.

## Universités compatibles

L'outil fonctionne avec **toute instance Celcat Calendar publique** : colle l'adresse de l'emploi du temps de ton
établissement via « Changer d'établissement », juste au-dessus de la recherche. Il est développé et testé sur celle de l'**Université de Bordeaux**, qui est
l'instance par défaut. Si ton université marche (ou pas), ouvre une [issue](https://github.com/untypequicode/celcat-ics/issues) :
ça aide les autres.

## Architecture

```
frontend/   site statique (Astro, Preact) : recherche, aperçu de la semaine, lien d'abonnement
backend/    programme Rust (axum) : sert le site, interroge Celcat, met en cache et produit le fichier .ics
```

En production, un seul programme et une seule image, d'environ 3 Mo, sans shell ni Node. Le vocabulaire du projet est dans
[`GLOSSARY.md`](GLOSSARY.md), les choix structurants dans [`docs/adr`](docs/adr).

### API

| Route | Rôle |
|---|---|
| `GET /calendar.ics?resource_type=group&resource_id=…&past_days=14&future_days=120` | Flux iCal d'une ressource (`group`, `room`, `module`). Options : `base_url`, `calendar_name`, `colors`, `start`/`end` (366 jours au plus). |
| `GET /resources?resource_type=group&q=OSIA` | Recherche de ressources sur l'instance. |
| `GET /resources/sample?resource_type=group&count=3` | Quelques ressources au hasard (suggestions de la page d'accueil ; `count` de 1 à 6). |
| `GET /health` | Sonde de santé. |

Points notables :

- Cache par blocs de 4 semaines : données relues après 5 minutes, servies immédiatement puis rafraîchies en
  arrière-plan, copie de secours sur disque pendant 30 jours.
- `ETag` stable : les agendas qui revérifient le lien reçoivent un `304` quand rien n'a changé.
- Instances Celcat limitées aux hôtes publics, vérifiés aussi à la résolution DNS, et en HTTPS. Celles que l'hébergeur n'a
  pas choisies ont un quota et un espace de cache à part. Une réponse qui ne ressemble pas à du Celcat n'est jamais gardée.
- Mémoire, disque, durées et nombre de requêtes bornés. Content-Security-Policy stricte sur le site.

## Héberger ta propre instance

Le workflow [`Images`](.github/workflows/images.yml) lance les tests puis publie `ghcr.io/untypequicode/celcat-ics` à chaque
push sur `main`. Étiquettes : `latest` et `sha-<commit>` (pour figer une version).

```yaml
services:
  celcat-ics:
    image: ghcr.io/untypequicode/celcat-ics:latest
    restart: unless-stopped
    read_only: true
    cap_drop: [ALL]
    security_opt: ["no-new-privileges:true"]
    environment:
      SITE_URL: https://celcat.example.com
      CELCAT_BASE_URL: https://celcat.example.edu/calendar
    volumes:
      - cache:/app/cache
volumes:
  cache:
```

Le programme écoute sur le port `8000` ; place un reverse proxy HTTPS devant. Toutes les variables sont décrites dans
[`backend/.env.example`](backend/.env.example).

### Statistiques d'utilisation

`ADMIN_ADDR=0.0.0.0:8001` ouvre une page `/admin` sur un port à part : emplois du temps suivis, liens actifs, applications
d'agenda, établissements et santé de Celcat. **Elle n'a pas de mot de passe** : route seulement `/admin` vers ce port, derrière
ton authentification (Tinyauth, Authelia…), et ne le publie jamais directement. Le port `8000` ne connaît pas cette page.

### Passer de la version 1 à la version 2

Les images `celcat-ics-backend` et `celcat-ics-frontend` ne sont plus mises à jour.

1. Remplace les deux services par celui ci-dessus, avec **le même volume de cache** : les copies de secours sont reprises.
2. Remplace `NUXT_PUBLIC_SITE_URL` par `SITE_URL`. `NUXT_PUBLIC_API_BASE_URL`, `TOKEN_SECRET` et `CELCAT_COOKIE` ne servent
   plus.
3. La mesure d'audience n'est plus activée d'office : définis `UMAMI_URL` et `UMAMI_WEBSITE_ID` si tu en veux une.
4. Garde l'ancien domaine de l'API dirigé vers le nouveau service : les abonnements existants l'utilisent encore. La page
   `/admin` montre combien il en reste.

Les liens créés avec un cookie de session ne sont plus pris en charge
([pourquoi](docs/adr/0002-pas-de-session-celcat.md)).

## Développement

```sh
nix-shell                                              # ou : Rust stable, Node 24 et pnpm
cd backend && cargo run                                # l'API, sur http://localhost:8000
cd frontend && pnpm install && pnpm dev                # le site, sur http://localhost:4321
```

Pour voir le site servi par le programme Rust : `pnpm build`, puis `SITE_DIR=../frontend/dist cargo run`.

Avant une contribution :

```sh
cd backend && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
cd frontend && pnpm check && pnpm test
```

## Contribuer

Les issues et pull requests sont bienvenues : bug, université testée, amélioration de l'interface ou de la
documentation. Pour un changement important, ouvre d'abord une issue pour en discuter.

## Licence

[GPL-3.0](LICENSE).
