---
version: 1
slug: "frontend-src-components-home-tsx"
primary_target: "frontend/src/components/Home.tsx"
related_targets: ["frontend/src/pages/404.astro","frontend/src/layouts/Guide.astro"]
---

# Surface : page d'accueil (générateur) + guides + 404

Mode : Operate (outil) avec un premier écran qui sert aussi d'entrée de référencement. Build code-led : la maquette HTML approuvée `frontend/design/maquettes/m2-cote-a-cote.html` est la composition à reproduire.

Audience et tâche : étudiant sur téléphone ou ordinateur, trouve son groupe Celcat, choisit la période, s'abonne. Preuve : l'aperçu réel de sa semaine, lu depuis le même ICS que l'abonnement.

Décisions de l'utilisateur : fusion M2 (visuel de A, parcours de B, semaine de C côte à côte) ; corriger la grille « Couleurs par type de cours » trop serrée ; aperçu alimenté par le .ics existant ; guides et 404 au même design.

## Direction contract

THESIS : un outil qui ne pose qu'une question, « quel est ton groupe ? », puis montre la réponse sous forme de vraie semaine de cours. Il refuse le formulaire à quatre étapes numérotées et le panneau « Résultat » vide à côté.

OWN-WORLD : papier #F6F4EF / graphite #120B08, encre brun Bordeaux #3B1C13, bleu université (#006FA6 texte clair, #009DE0 sombre et grands aplats), angles droits, filets fins, petit carré bleu de marque, Fraunces avec accent italique bleu pour le h1 et les titres, Inter pour le texte, Space Mono réservé aux données (lien, horaires, libellés de champs), blocs de cours colorés CM/TD/TP/Examen.

STORY : le visiteur comprend en une phrase ce que fait l'outil (Celcat → Google Agenda, Apple, Outlook ; gratuit, sans compte), cherche son groupe, voit sa semaine apparaître, croit que ça marche, appuie sur « Ajouter à mon agenda ».

FIRST VIEWPORT : colonne centrée ≤ 720 px ; h1 « Ton emploi du temps Celcat dans Google Agenda, Apple ou Outlook » (fin en italique bleu), une phrase, repères « Gratuit · Sans compte · Mis à jour tout seul », grand champ de recherche visible au premier écran à 1440×900 et 390×844. Une fois le groupe choisi (≥ 1024 px) : carte ≈ 420 px à gauche, semaine collante à droite ; action principale « Ajouter à mon agenda » dans la carte.

FORM : structure M2 « Côte à côte », choisie parmi trois fusions (M1, M2, M3). seed: none (pinned) — « M2 par contre juste dans plus d'option il faut bien revoir les emplacements … tu peux intégrer ce design ». Interaction signature : la colonne glisse à gauche et la semaine se remplit (squelette puis cours), coupée en mouvement réduit.

FINISH : unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance
