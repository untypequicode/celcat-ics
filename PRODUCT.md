# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Users

Étudiants (Université de Bordeaux en premier lieu, et de toute université qui publie un Celcat Calendar public), le plus souvent sur téléphone, souvent peu techniques. Leur besoin : retrouver leur emploi du temps Celcat dans l'agenda qu'ils utilisent déjà (Google Agenda, Apple Calendrier, Outlook), sans avoir à le recopier ni à le reconsulter sur Celcat.

## Product Purpose

Transformer un emploi du temps Celcat (groupe, salle ou matière) en lien d'abonnement ICS qui se met à jour tout seul. Succès : l'étudiant trouve son groupe, s'abonne en une minute et n'a plus jamais à y penser.

## Positioning

Gratuit, sans compte, sans identifiants universitaires. Lit uniquement l'emploi du temps public. Une copie de secours de 30 jours évite qu'un calendrier se vide quand Celcat est en panne.

## Operating Context

- Parcours : rechercher sa ressource par son nom (ou coller un lien copié depuis Celcat), choisir une période (glissante recommandée : 14 jours passés, 120 à venir ; ou dates fixes), puis s'abonner depuis son application d'agenda.
- Les rythmes de rafraîchissement dépendent des applications (environ une heure pour Apple et Outlook, jusqu'à une journée pour Google Agenda).
- Trafic d'acquisition principalement par moteurs de recherche : la page d'accueil et les guides (`/google-agenda`, `/apple-calendrier`, `/outlook`, `/universite-de-bordeaux`) servent aussi au référencement.

## Capabilities and Constraints

- Site statique Astro 7 et Preact (`frontend/`), servi avec l'API (`/calendar.ics`, `/resources`) par un seul programme Rust (`backend/`).
- Page de statistiques (`/admin`) sur une écoute séparée, réservée à l'hébergeur.
- L'aperçu de la semaine lit le même fichier ICS que celui de l'abonnement (aucune route JSON dédiée), pour que l'aperçu corresponde exactement à l'agenda.
- Options avancées : nom du calendrier, couleurs par type de cours (CM, TD, TP, Examen…), lien Celcat collé.
- Mesure d'audience Umami à conserver sur l'instance publique (facultative pour les autres hébergeurs).

## Brand Commitments

- Projet étudiant **non officiel**, sans lien avec l'université ni avec l'éditeur de Celcat ; le dire clairement, une fois, sans en faire un avertissement envahissant.
- Couleurs de l'Université de Bordeaux (brun profond, bleu) conservées.
- Tutoiement, ton simple et direct, en français.

## Evidence on Hand

Aucun témoignage, chiffre d'usage ou logo partenaire : n'en inventer aucun.

## Product Principles

- Aller droit au but : une décision (quel groupe ?) au premier écran, le reste rangé.
- Montrer plutôt qu'affirmer : l'aperçu de la semaine prouve que le lien fonctionne avant l'abonnement.
- Fiabilité avant tout : un calendrier qui se vide est pire qu'un calendrier en retard.
- Honnêteté : non officiel, sans garantie, vérifier les examens sur la source.

## Accessibility & Inclusion

Usage majoritaire sur téléphone : cibles tactiles d'au moins 44 px, contraste WCAG AA, navigation clavier complète, mouvements réduits respectés.
