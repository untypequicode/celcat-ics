---
name: Celcat → Agenda
description: Ton emploi du temps Celcat dans Google Agenda, Apple ou Outlook — gratuit, sans compte, mis à jour tout seul.
colors:
  paper: "#F6F4EF"
  paper-2: "#F0EDE6"
  graphite: "#120B08"
  graphite-2: "#1E1410"
  ink: "#3B1C13"
  mist: "#6E655F"
  mist-dark: "#A39D97"
  line-soft: "#D6D0C6"
  line-soft-dark: "#3A2D27"
  field: "#FFFFFF"
  field-dark: "#1A100C"
  signal: "#009DE0"
  signal-ink: "#006FA6"
  focus-dark: "#2DB6F2"
  danger: "#B3261E"
  danger-dark: "#FF8A80"
  ok: "#1B6B3A"
  ok-dark: "#7FD39A"
  ghost: "#E4E0D8"
  ghost-dark: "#2A201B"
  neutral-event: "#ECE8E0"
typography:
  display:
    fontFamily: "Fraunces, ui-serif, Georgia, serif"
    fontSize: "clamp(1.875rem, 7.6vw, 3rem)"
    fontWeight: 500
    lineHeight: 1.06
    letterSpacing: "-0.02em"
  headline:
    fontFamily: "Fraunces, ui-serif, Georgia, serif"
    fontSize: "clamp(1.5rem, 5vw, 2.125rem)"
    fontWeight: 500
    lineHeight: 1.1
    letterSpacing: "-0.015em"
  title:
    fontFamily: "Fraunces, ui-serif, Georgia, serif"
    fontSize: "1.5rem"
    fontWeight: 500
    lineHeight: 1.15
    letterSpacing: "-0.01em"
  body:
    fontFamily: "Inter, ui-sans-serif, system-ui, sans-serif"
    fontSize: "1rem"
    fontWeight: 400
    lineHeight: 1.55
  label:
    fontFamily: "Space Mono, ui-monospace, SFMono-Regular, monospace"
    fontSize: "0.8125rem"
    fontWeight: 700
    lineHeight: 1.3
    letterSpacing: "0.1em"
  label-muted:
    fontFamily: "Space Mono, ui-monospace, SFMono-Regular, monospace"
    fontSize: "0.8125rem"
    fontWeight: 400
    lineHeight: 1.3
    letterSpacing: "0.04em"
  label-section:
    fontFamily: "Space Mono, ui-monospace, SFMono-Regular, monospace"
    fontSize: "0.75rem"
    fontWeight: 400
    lineHeight: 1.3
    letterSpacing: "0.08em"
  button:
    fontFamily: "Space Mono, ui-monospace, SFMono-Regular, monospace"
    fontSize: "0.875rem"
    fontWeight: 700
    letterSpacing: "0.04em"
  data:
    fontFamily: "Space Mono, ui-monospace, SFMono-Regular, monospace"
    fontSize: "0.75rem"
    fontWeight: 400
    lineHeight: 1.5
rounded:
  none: "0px"
spacing:
  xs: "4px"
  sm: "8px"
  md: "12px"
  lg: "16px"
  xl: "20px"
  2xl: "24px"
  gutter-mobile: "20px"
  gutter-desktop: "32px"
  tap: "44px"
components:
  button-primary:
    backgroundColor: "{colors.signal-ink}"
    textColor: "{colors.field}"
    typography: "{typography.button}"
    rounded: "{rounded.none}"
    padding: "10px 20px"
    height: "64px"
  button-primary-hover:
    backgroundColor: "{colors.ink}"
    textColor: "{colors.paper}"
  button-secondary:
    backgroundColor: "transparent"
    textColor: "{colors.ink}"
    typography: "{typography.button}"
    rounded: "{rounded.none}"
    padding: "10px 20px"
    height: "52px"
  button-secondary-hover:
    backgroundColor: "{colors.ink}"
    textColor: "{colors.paper}"
  button-small:
    backgroundColor: "transparent"
    textColor: "{colors.ink}"
    rounded: "{rounded.none}"
    padding: "0 14px"
    height: "44px"
  button-icon:
    backgroundColor: "transparent"
    textColor: "{colors.ink}"
    rounded: "{rounded.none}"
    size: "44px"
  input-search:
    backgroundColor: "{colors.field}"
    textColor: "{colors.ink}"
    rounded: "{rounded.none}"
    padding: "0 56px 0 54px"
    height: "64px"
  input-field:
    backgroundColor: "{colors.field}"
    textColor: "{colors.ink}"
    rounded: "{rounded.none}"
    padding: "10px 14px"
    height: "48px"
  segmented-option-selected:
    backgroundColor: "{colors.ink}"
    textColor: "{colors.paper}"
    typography: "{typography.label-muted}"
    height: "44px"
  chip:
    backgroundColor: "transparent"
    textColor: "{colors.ink}"
    rounded: "{rounded.none}"
    padding: "0 14px"
    height: "44px"
  card:
    backgroundColor: "{colors.paper}"
    rounded: "{rounded.none}"
    padding: "20px"
  color-row:
    backgroundColor: "{colors.field}"
    rounded: "{rounded.none}"
    padding: "6px 6px 6px 8px"
    height: "64px"
---

# Design System: Celcat → Agenda

## Overview

**Creative North Star: "La feuille d'emploi du temps"**

Une feuille de papier tirée à l'encre brune, réglée de filets fins, sur laquelle une seule chose est en bleu : ce qui compte. Le site est un outil à une question (« quel est ton groupe ? ») et sa preuve est une vraie semaine de cours, posée à côté. Tout le reste est rangé, plié, ou écrit en petit dans une police de machine à écrire.

Le monde est plat et carré. Pas d'ombres, pas d'arrondis, pas de dégradés décoratifs : la profondeur vient du trait (filet d'1 px en encre pleine pour la structure, filet doux pour les séparations internes) et de l'inversion encre/papier pour l'état sélectionné. Les deux thèmes partagent la même grammaire : papier cassé et encre brune Bordeaux en clair, graphite profond et texte papier en sombre. La densité est celle d'un outil : colonne étroite, cibles généreuses, peu de texte.

Trois voix typographiques, chacune à sa place : Fraunces pour ce qu'on lit comme un titre (avec un accent italique bleu en fin de phrase), Inter pour ce qu'on lit comme une phrase, Space Mono pour ce qu'on lit comme une donnée (libellés, boutons, horaires, liens générés).

**Key Characteristics:**
- Papier et encre, deux thèmes à grammaire identique.
- Angles droits partout (0px), filets d'1 px, aucune ombre.
- Un seul accent, le bleu université, réservé aux liens, au focus, à l'action principale et à l'accent italique des titres.
- Petit carré bleu plein comme marque et comme puce.
- Blocs de cours colorés dans l'aperçu de la semaine : la seule zone polychrome du site.
- Mono pour les données, jamais pour la prose.

## Colors

Une palette de papier et d'encre, à un seul accent bleu, avec la polychromie confinée aux cours.

### Primary
- **Bleu université, encre** (signal-ink): couleur du texte bleu sur fond clair : liens, accent italique des titres, anneau de focus, fond du bouton principal « Ajouter à mon agenda ». Variante foncée choisie pour tenir le contraste AA sur papier.
- **Bleu université, aplat** (signal): grands aplats (carré de marque, puces carrées des repères, sélection de texte) en clair ; en sombre, il devient la couleur de tout le texte bleu et du bouton principal (texte graphite dessus).

### Neutral
- **Papier** (paper): fond de page en clair, fond des cartes, texte en thème sombre.
- **Papier froissé** (paper-2): fond au survol des options de liste et des segments.
- **Graphite** (graphite): fond de page en sombre ; texte foncé posé sur les blocs de cours clairs.
- **Graphite relevé** (graphite-2): fond secondaire en sombre.
- **Encre brune Bordeaux** (ink): texte courant en clair, filets structurels, fond des états sélectionnés et des survols de boutons (inversion encre/papier).
- **Brume** (mist / mist-dark): texte secondaire, indices, libellés de champ, icônes passives.
- **Filet doux** (line-soft / line-soft-dark): séparations internes (lignes de liste, grille horaire, cadre des lignes de couleur).
- **Champ** (field / field-dark): fond des champs de saisie, de la liste de suggestions et de l'aperçu de la semaine.
- **Erreur / Succès** (danger, ok, et leurs variantes sombres): messages de validation et résultat de la vérification du lien, toujours accompagnés d'une icône et d'un texte.
- **Fantôme** (ghost / ghost-dark): blocs squelettes de l'aperçu pendant le chargement, bordés en pointillés.
- **Cours neutre** (neutral-event): bloc d'un cours dont le type n'a pas de couleur attribuée.

### Named Rules

**The One Blue Rule.** Le bleu est la seule couleur d'accent de l'interface. Il marque ce qui agit (lien, focus, action principale) ou ce qu'on doit lire en dernier (l'italique du titre). Jamais en fond de section, jamais décoratif.

**The Two Blues Rule.** Sur fond clair, tout texte bleu utilise signal-ink ; signal ne sert qu'aux aplats. En sombre, signal sert au texte. On ne pose jamais du signal en texte sur papier.

**The Ink Inversion Rule.** L'état sélectionné ou survolé d'un contrôle carré est l'inversion encre/papier (fond ink, texte paper), pas une teinte d'accent.

**The Course Colour Rule.** Les couleurs de cours vivent uniquement dans l'aperçu de la semaine et dans les pastilles de l'option « Couleurs par type de cours ». Leur texte est choisi automatiquement (blanc ou graphite) pour atteindre au moins 4,5:1 sur la teinte, et chaque bloc porte un filet noir à 30 % pour tenir sur les deux fonds. Palette par défaut (`frontend/src/lib/defaultColors.ts`), tirée du monde papier/encre : Cours/TD bleu signal #009DE0, Cours ocre #E8A33D, TD Machine sauge #6DBE8C, TP bleu profond #1F6F9F, QCM brique #C8402E, DS rouge sombre #9E2F22 ; une ligne ajoutée à la main part en brun neutre #8C7B6B. Jamais de violet ni de teintes Tailwind génériques. Les couleurs voyagent dans le paramètre `colors` du lien : changer la palette ne touche que les nouveaux liens.

## Typography

**Display Font:** Fraunces (avec ui-serif, Georgia)
**Body Font:** Inter (avec ui-sans-serif, system-ui)
**Label/Mono Font:** Space Mono (avec ui-monospace, SFMono-Regular), chiffres tabulaires

**Character:** Un sérif éditorial à graisse moyenne, qui finit ses titres en italique bleu, tenu par un sans neutre et une mono de machine à écrire qui donne aux données un air de relevé.

### Hierarchy
- **Display** (500, fluide 1,875 à 3rem, interligne 1,06): le h1 de l'accueil, seul. Se réduit à 1,625–2rem une fois le groupe choisi. Les h1 des guides et de la 404 utilisent la même voix un cran en dessous (jusqu'à 2,75rem).
- **Headline** (500, fluide 1,5 à 2,125rem, 1,1): titres de section (mode d'emploi, FAQ, guides).
- **Title** (500, 1,5rem, 1,15–1,2): nom du groupe dans la carte, h2 des guides, encart d'appel. L'en-tête de semaine utilise la même voix à 1,1875rem, et le numéro du jour à 1,25rem.
- **Body** (400, 1rem, 1,55): tout le texte courant. Prose des guides à 1,7 d'interligne et 68ch maximum ; chapeau à 52–60ch.
- **Label** (700, 0,8125rem, 0,1em, majuscules): libellé du champ principal de recherche.
- **Label muted** (400, 0,8125rem, 0,04em, brume): libellés de champ, légende de la période, segments.
- **Label section** (400, 0,75rem, 0,08em, majuscules, brume): titres des groupes du panneau « Plus d'options » et repères sous le chapeau.
- **Button** (700, 0,875rem, 0,04em): texte des boutons et du déclencheur « Plus d'options ».
- **Data** (400, 0,75rem, 1,5): lien ICS généré, horaires de la grille, sous-titre de la semaine.

### Named Rules

**The Blue Italic Rule.** Un titre Fraunces peut finir par un segment en italique bleu (`em`) : la fin de la phrase, une seule fois par titre. C'est la signature du site ; elle n'apparaît que sur des titres (h1, h2 de section), et le jour courant de la grille reprend l'italique bleu pour son numéro.

**The Mono Is Data Rule.** Space Mono ne porte que des données et des libellés : liens, horaires, noms de types de cours, boutons, libellés de champ. Jamais un paragraphe.

**The One Label Family Rule.** Tous les libellés secondaires (champ, période, titres de groupes d'options) sont de la même famille : Space Mono, brume, petite taille. Les titres de groupes du panneau d'options en sont la variante majuscule, pas un nouveau style.

## Layout

Une colonne centrée de 720px maximum, gouttières de 20px sur téléphone et 32px dès 640px. Le premier écran tient le titre, une phrase, les repères et le grand champ de recherche, à 390×844 comme à 1440×900. Le haut du héros respire (clamp 28–88px) puis se resserre à 24px quand un groupe est choisi ; le chapeau et les repères se replient alors (grille 1fr → 0fr).

À partir de 1024px, une fois le groupe choisi et l'aperçu ouvert, la page passe à deux colonnes dans un conteneur de 1360px : à gauche une colonne de carte de 380–420px (`clamp(380px, 32vw, 420px)`), à droite l'aperçu de la semaine en position collante (16px du haut, hauteur `min(100svh − 32px, 760px)`, 520px minimum), espacement de colonnes 40–56px. Sous 1024px, l'aperçu s'empile sous la carte, montre un jour à la fois avec des onglets de jours et un défilement horizontal aimanté.

Les sections de contenu (mode d'emploi, FAQ, guides) vivent dans un conteneur de 1120px ; les pages guides et la 404 reprennent la colonne de 720px. Les sections sont séparées par un filet d'encre plein et 48–88px d'espace.

Le rythme est construit sur 4px : 4, 8, 12, 16, 20, 24, puis 36 et 56 pour les grandes séparations. La grille horaire de l'aperçu fait 44px par heure (48px dès 1024px), gouttière horaire de 46px, en-tête de jour de 48px.

### Named Rules

**The Single Question Rule.** Au premier écran, une seule décision visible : le champ de recherche. Les réglages (période, couleurs, nom, instance) restent dans la carte ou repliés dans « Plus d'options ».

**The Vertical Colour List Rule.** Les couleurs par type de cours sont une liste verticale de lignes pleine largeur : pastille de 52px | code et description | bouton supprimer de 44px. Jamais une grille de couleurs multi-colonnes (rejetée explicitement par l'utilisateur : trop serrée, libellés tronqués).

## Elevation & Depth

Le système est plat. Aucune ombre portée, nulle part. La profondeur vient de trois moyens seulement : le filet (1px encre pleine pour délimiter un objet, 1,5px pour le grand champ et la liste de suggestions, filet doux pour les séparations internes), l'inversion encre/papier pour l'état actif, et la teinte très légère `--tint` (encre ou papier à 7–8 %) pour le jour courant, le survol des boutons-icônes et le fond du code en ligne. Le pointillé est réservé à ce qui n'est pas encore là : squelettes de cours et voile « aucune semaine ».

### Named Rules

**The No Shadow Rule.** Pas de `box-shadow`, ni douce ni décalée. Si un objet doit se détacher, il reçoit un filet.

**The Dashed Means Pending Rule.** Une bordure en pointillés signifie un contenu en attente ou absent (squelette, voile vide). Elle n'est jamais décorative.

## Shapes

Tout est à angle droit : boutons, champs, cartes, puces de légende, pastilles de couleur, blocs de cours (0px). La seule géométrie récurrente est le carré plein : carré bleu de 12px de la marque, puces carrées de 6px des repères, carrés de 10px de la légende. Les icônes sont dessinées en un seul trait de 1,75px à bouts carrés, sur une grille de 24px, sans remplissage (sauf la moitié pleine de l'icône de contraste). Les puces de listes des guides sont carrées et bleues.

## Components

### Buttons
Des rectangles d'encre qui s'inversent au survol, avec un léger enfoncement de 1px au clic.
- **Shape:** angles droits (0px), filet d'1px en encre.
- **Primary (« Ajouter à mon agenda »):** fond bleu (signal-ink en clair, signal en sombre), texte blanc en clair et graphite en sombre, 64px de haut, deux lignes (action en gras 1rem, sous-titre mono 0,8125rem), icône à gauche. Un seul par écran.
- **Secondary:** fond transparent, filet encre, texte mono 700, 52px de haut, pleine largeur dans la carte.
- **Small:** même style, 44px de haut, mono 400 0,8125rem, largeur au contenu (ajouter une couleur, réinitialiser).
- **Icon:** carré de 44px, filet encre (navigation de semaine, bascule de thème) ou sans filet (effacer, supprimer une couleur, avec fond `--tint` au survol).
- **Text button:** lien souligné bleu, 44px de haut minimum, pour les actions secondaires (« Changer », « Vérifier le lien », « Masquer »).
- **Hover / Focus:** survol = inversion encre/papier en 150ms, avec un vrai pointeur seulement ; appui = échelle 0,97 en 120ms ; le bouton principal passe aussi à l'encre. Focus = contour de 3px bleu, décalé de 2px. Désactivé = 50 % d'opacité.

### Chips
- **Style:** rectangles de 44px, filet encre d'1px, texte Inter 0,9375rem ; précédés d'un libellé mono brume (« Récemment » pour les dernières ressources choisies, avec un bouton texte « Effacer » ; « Par exemple » pour des suggestions tirées de l'instance).
- **State:** inversion encre/papier au survol ; ce sont des raccourcis qui choisissent directement la ressource, pas des filtres.

### Segmented control
- **Style:** une barre encadrée d'un filet encre, segments séparés par des filets, texte mono 0,8125rem, 44px de haut. Le segment recommandé porte une mention mono bleue.
- **State:** sélectionné = encre pleine, texte papier en gras ; survol = papier froissé ; focus = contour bleu de 3px sur le segment.

### Cards / Containers
- **Corner Style:** angles droits.
- **Background:** papier.
- **Shadow Strategy:** aucune (voir Elevation & Depth).
- **Border:** filet encre d'1px ; séparations internes en filet doux.
- **Internal Padding:** 20px ; l'en-tête de la carte (nom du groupe en Fraunces 1,5rem + type en brume) est séparé du corps par un filet doux et 16px.

### Inputs / Fields
- **Style:** fond champ (blanc / brun très sombre), filet encre, angles droits. Le grand champ de recherche fait 64px, filet de 1,5px, texte 1,125rem 500, loupe à gauche et bouton effacer de 44px à droite. Les champs ordinaires font 48px.
- **Focus:** bordure bleue + contour de 3px bleu. Survol : bordure bleue.
- **Error / Disabled:** bordure rouge de 2px (`aria-invalid`), message rouge 500 avec icône d'alerte en dessous.
- **Suggestions:** liste sous le champ, même cadre de 1,5px, options de 56px séparées par des filets doux ; le texte tapé est en gras bleu souligné ; l'option active est en inversion encre/papier.

### Navigation
- **En-tête:** une barre de 56px fermée par un filet encre ; à gauche la marque (carré bleu de 12px + nom en Space Mono 700), à droite la bascule de thème carrée de 44px. Pas de menu.
- **Liens de guides et pied de page:** liens bleus soulignés au survol, 44px de haut minimum, précédés d'un libellé mono brume.
- **Fil d'Ariane (guides):** mono 0,8125rem brume, liens de 44px de haut.

### Plus d'options
- **Déclencheur:** une rangée pleine largeur de 56px entre deux filets encre, titre mono 700 + sous-titre Inter brume, chevron qui pivote de 180°.
- **Panneau:** groupes espacés de 24px, chacun titré en libellé section (mono majuscule brume). Ouverture par grille 0fr → 1fr en 280ms.
- **Couleurs par type de cours:** liste verticale de lignes de 64px (cadre filet doux, fond champ) : pastille de couleur native de 44px dans une colonne de 52px | code du type en mono 700 éditable + description en brume | bouton supprimer de 44px (rouge au survol). Actions « Ajouter » et « Réinitialiser » en boutons small sous la liste.

### Aperçu de la semaine (signature)
La preuve que le lien marche : la vraie semaine de l'étudiant, lue depuis le même ICS que l'abonnement.
- **Cadre:** filet encre, fond champ ; en-tête avec flèches carrées de 44px, bouton « Aujourd'hui », titre de semaine en Fraunces, légende des couleurs (carrés de 10px).
- **Grille:** gouttière horaire collante de 46px (heures en mono 0,6875rem), en-têtes de jours collants (jour en mono majuscule, numéro en Fraunces), lignes d'heures en filet doux. Le jour courant prend la teinte `--tint` et son numéro passe en italique bleu.
- **Blocs de cours:** rectangles à angles droits, fond de la couleur du type, texte lisible calculé, filet noir à 30 %, type en mono 700, titre en gras, salle dessous. Quand plusieurs cours se chevauchent, seul le titre reste. Les cours sur la journée entière vivent dans une bande collante sous l'en-tête.
- **États:** squelettes en pointillés qui pulsent pendant le chargement ; voile central en pointillés avec un message Fraunces quand la semaine est vide.
- **Mouvement:** à l'arrivée, les blocs montent de 6px en fondu, décalés de 30ms (12 rangs au plus) ; à 1024px, le panneau entre par la droite (20px). Tout est coupé en mouvement réduit.

## Do's and Don'ts

### Do:
- **Do** garder tous les angles à 0px et délimiter les objets par un filet d'1px en encre.
- **Do** réserver le bleu aux liens, au focus, à l'action principale et à l'italique final des titres ; signal-ink pour tout texte bleu sur papier.
- **Do** marquer l'état sélectionné ou survolé par l'inversion encre/papier.
- **Do** utiliser Space Mono pour les libellés, boutons et données, Inter pour la prose, Fraunces 500 pour les titres.
- **Do** donner à toute cible tactile au moins 44px de côté (champs 48px, boutons 52–64px, options et rangées 56px).
- **Do** garder un contraste AA partout, y compris sur les blocs de cours (texte calculé par `readableOn`).
- **Do** montrer un focus visible : contour bleu de 3px, décalé de 2px.
- **Do** n'animer l'entrée du héros qu'en translation (6px, 400ms) sans fondu, pour que le h1 (LCP) soit lisible dès la première peinture.
- **Do** couper animations et transitions sous `prefers-reduced-motion: reduce`.
- **Do** présenter les couleurs par type comme une liste verticale de lignes pleine largeur (52px | texte | 44px).

### Don't:
- **Don't** ajouter d'ombre portée, d'arrondi ou de dégradé décoratif.
- **Don't** poser du bleu signal (#009DE0) en texte sur fond papier : il ne tient pas l'AA.
- **Don't** disposer les couleurs par type de cours en grille multi-colonnes : l'utilisateur l'a rejetée.
- **Don't** inventer un nouveau style de titre pour un groupe d'options : reprendre le libellé mono brume.
- **Don't** utiliser les couleurs de cours ailleurs que dans l'aperçu et l'option de couleurs.
- **Don't** faire apparaître le titre principal en fondu d'opacité.
- **Don't** utiliser la bordure en pointillés hors des états en attente ou vides.
