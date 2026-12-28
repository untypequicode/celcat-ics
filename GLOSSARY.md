# Celcat → ICS

Transforme un emploi du temps publié par Celcat en abonnement pour les applications d'agenda.

## Ce que l'on suit

**Instance** :
Un serveur Celcat Calendar, reconnu par son adresse de base. Dans l'interface, on parle à l'étudiant de son « établissement ».
_À éviter_ : serveur, université

**Ressource** :
Un groupe, une salle ou une matière d'une instance, désigné par son identifiant exact.
_À éviter_ : entité, calendrier

**Emploi du temps** :
Les cours d'une ressource d'une instance, quels que soient la période, les couleurs et le nom choisis.
_À éviter_ : planning, calendrier

**Lien** :
L'adresse `.ics` d'un emploi du temps avec des réglages précis (période, couleurs, nom). Deux étudiants qui font les mêmes choix ont le même lien.
_À éviter_ : flux, URL

**Abonnement** :
Un lien ajouté à une application d'agenda, qui le relit d'elle-même. On ne peut pas les compter, seulement compter les liens.
_À éviter_ : utilisateur

## Utilisation

**Lecture** :
Une application d'agenda qui relit un lien.
_À éviter_ : visite, vue

**Aperçu** :
Le site qui lit un lien pour montrer la semaine avant l'abonnement. Ce n'est pas une lecture.

**Lien actif** :
Un lien lu au moins une fois par une application d'agenda dans les 7 derniers jours.

**Emploi du temps suivi** :
Un emploi du temps qui a au moins un lien actif. C'est la mesure principale d'utilisation.
_À éviter_ : utilisateur actif

**Ancien domaine** :
Le nom sous lequel l'API était servie avant la version 2, encore utilisé par les abonnements créés à l'époque.

## Disponibilité

**Bloc** :
Quatre semaines consécutives d'un emploi du temps, unité de récupération et de cache.

**Copie de secours** :
Le dernier état connu d'un bloc, servi quand Celcat ne répond plus.
_À éviter_ : cache périmé

**Instance de confiance** :
Une instance choisie par l'hébergeur. Les autres sont acceptées, mais avec un quota et un espace de cache à part.
