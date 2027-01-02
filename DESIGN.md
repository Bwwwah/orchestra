---
name: Orchestra
description: Un tableau de bord de bureau pour suivre ses projets et les IA qui travaillent dessus.
colors:
  accent-blue: "#2383E2"
  orchestra-violet: "#6D4ADE"
  orchestra-violet-dark: "#A78BFA"
  sidebar-light: "#F6F4FC"
  sidebar-dark: "#1B1923"
  running-green: "#448361"
  attention-orange: "#D9730D"
  danger-red: "#E03E3E"
  ai-purple: "#9065B0"
  claude-coral: "#CC785C"
  highlight-pink: "#D44C7D"
  paper: "#FFFFFF"
  paper-secondary: "#F9F8F7"
  paper-tertiary: "#F0EFED"
  paper-hover: "#F4F3F3"
  ink: "#2C2C2B"
  ink-secondary: "#7D7A75"
  ink-tertiary: "#A19E99"
  line: "#E6E5E3"
  night: "#191919"
  night-secondary: "#202020"
  night-popup: "#252525"
  night-tertiary: "#383836"
  night-hover: "#262626"
  moon: "#F0EFED"
  moon-secondary: "#ADA9A3"
  moon-tertiary: "#7D7A75"
  night-line: "#383836"
typography:
  page-title:
    fontFamily: "SF Pro (macOS), Segoe UI (Windows), Inter (Linux), egui default as fallback"
    fontSize: "40px"
    fontWeight: 700
  title:
    fontFamily: "system"
    fontSize: "30px"
    fontWeight: 600
  heading:
    fontFamily: "system"
    fontSize: "16px"
    fontWeight: 600
  body:
    fontFamily: "system"
    fontSize: "14px"
    fontWeight: 400
  editor-body:
    fontFamily: "system"
    fontSize: "16px"
    fontWeight: 400
    lineHeight: "24px"
  button:
    fontFamily: "system"
    fontSize: "13.5px"
    fontWeight: 400
  small:
    fontFamily: "system"
    fontSize: "12.5px"
    fontWeight: 400
  card-title:
    fontFamily: "system"
    fontSize: "12.5px"
    fontWeight: 600
rounded:
  check: "3px"
  widget: "6px"
  chip: "6px"
  pill: "7px"
  button: "8px"
  menu: "10px"
  card: "12px"
spacing:
  item-x: "6px"
  item-y: "5px"
  button-h: "30px"
  pill-h: "24px"
  sidebar-row: "30px"
  sidebar-w: "268px"
  card-pad-x: "18px"
  card-pad-y: "16px"
  section-pad-y: "12px"
  page-text-column: "708px"
components:
  button-primary:
    backgroundColor: "{colors.accent-blue}"
    textColor: "{colors.paper}"
    typography: "{typography.button}"
    rounded: "{rounded.button}"
    height: "{spacing.button-h}"
    padding: "0 14px"
  button-secondary:
    backgroundColor: "{colors.paper-hover}"
    textColor: "{colors.ink}"
    typography: "{typography.button}"
    rounded: "{rounded.button}"
    height: "{spacing.button-h}"
    padding: "0 14px"
  button-quiet:
    textColor: "{colors.ink-secondary}"
    typography: "{typography.button}"
    rounded: "{rounded.button}"
    height: "{spacing.button-h}"
    padding: "0 10px"
  chip:
    textColor: "{colors.attention-orange}"
    typography: "{typography.small}"
    rounded: "{rounded.chip}"
    padding: "3px 7px"
  status-pill:
    textColor: "{colors.ink-secondary}"
    typography: "{typography.small}"
    rounded: "{rounded.pill}"
    height: "{spacing.pill-h}"
  card:
    backgroundColor: "{colors.paper}"
    rounded: "{rounded.card}"
    padding: "16px 18px"
  sidebar:
    backgroundColor: "{colors.sidebar-light}"
    width: "{spacing.sidebar-w}"
  sidebar-row:
    textColor: "{colors.ink}"
    typography: "{typography.body}"
    rounded: "{rounded.widget}"
    height: "{spacing.sidebar-row}"
---

<!-- Écrit par une IA en session autonome à partir du code (src/app/style.rs, Tone et
     setup_style dans src/app.rs, src/app/chrome.rs, src/app/projects.rs) et de MECHANICS.md.
     Les valeurs sont celles du code au 07/12/2026. La métaphore (Creative North Star) et les
     noms des couleurs sont proposés, pas encore confirmés par la personne. Pas de fichier
     .impeccable/design.json : Orchestra n'est pas une app web, le panneau « live » ne s'y
     applique pas. -->

# Design System: Orchestra

> **À réécrire.** Ce document décrit l'ancienne interface, retirée en décembre 2026 (barre
> latérale violette, thème clair, bleu d'action, police du système). Pour un écran, suivre le
> code : `palette` et `typo` dans `src/app/style.rs`, les composants `kit` dans
> `src/app/parts.rs` et les menus dans `src/app/parts/kit/menu.rs`.

## Overview

**Creative North Star: « Le pupitre du chef »** (proposée)

Orchestra est l'endroit d'où l'on dirige des IA qui jouent chacune leur partie : un pupitre,
pas une scène. La surface est calme, claire et dense comme un carnet de travail : du papier
blanc ou une nuit gris neutre, une encre presque noire, des lignes fines. On y passe souvent,
peu de temps, pour lire où en est chaque projet et répondre à ce qui attend. Le décor se tait
pour que les signaux se voient.

La couleur est réservée au sens. Un seul bleu pour l'action qui compte et les liens ; du vert
pour ce qui tourne ou est fini, de l'orange pour ce qui attend la personne, du rouge pour les
erreurs et ce qui ne se défait pas. Le violet de l'icône, un anneau plat sur fond transparent, est la signature
d'Orchestra : il teinte la barre latérale et rien d'autre.

La profondeur est faible : des cartes à peine soulevées, des menus flottants avec une ombre
douce, des survols qui s'animent en 0,14 à 0,18 s. Les icônes sont des traits, pas des emoji,
sauf l'icône qu'une personne choisit pour sa page.

**Key Characteristics:**
- Gris chauds et neutres, encre presque noire, une ligne de 1 px pour séparer.
- Une couleur = un sens ; jamais de couleur pour décorer.
- Le violet d'Orchestra seulement dans la barre latérale et la marque.
- Police du système (SF, Segoe UI, Inter), titres en demi-gras 600.
- Thèmes clair et sombre au même niveau ; chaque valeur existe dans les deux.

## Colors

Une palette neutre et chaude, où quatre couleurs de signal et un violet de marque portent tout
le sens.

### Primary
- **Bleu d'action** (accent-blue) : le bouton principal d'un écran ou d'une carte, les liens,
  un choix sélectionné, un interrupteur allumé, une étape « en cours ». La sélection de texte
  le reprend à 35 %.

### Secondary
- **Violet Orchestra** (orchestra-violet, orchestra-violet-dark en thème sombre) : la couleur
  de l'icône. Barre de l'élément ouvert dans la barre latérale, et teinte de son survol
  (6 à 9 %), de sa sélection (12 à 16 %) et de ses traits.
- **Fond de barre latérale** (sidebar-light / sidebar-dark) : un blanc ou une nuit à peine
  violets, qui séparent la barre latérale de la page sans trait.

### Tertiary
- **Vert « en marche »** (running-green) : ce qui tourne, ce qui est fait, ce qui va bien.
- **Orange « à regarder »** (attention-orange) : une question qui attend, un avertissement.
- **Rouge « danger »** (danger-red) : erreurs et actions destructrices.
- **Violet IA** (ai-purple) : ce qu'une IA a écrit (état des lieux, suggestions).
- **Corail Claude** (claude-coral) : les sessions et la tuile de Claude.
- **Rose** (highlight-pink) : ce qu'on veut faire ressortir sans que ce soit bon ou mauvais.

### Neutral
- **Papier** (paper / night) : fond de la page et des fenêtres.
- **Papier second** (paper-secondary / night-secondary) : cartes en thème sombre, fonds
  légers.
- **Papier tertiaire** (paper-tertiary / night-tertiary) : blocs encadrés et code, barre des
  onglets, bouton principal désactivé.
- **Survol** (paper-hover / night-hover) : fond d'un élément sous le pointeur.
- **Fenêtre flottante sombre** (night-popup) : menus et fenêtres en thème sombre.
- **Encre** (ink / moon) : le texte.
- **Encre seconde** (ink-secondary / moon-secondary) : textes d'appoint, titres de carte.
- **Encre tertiaire** (ink-tertiary / moon-tertiary) : dates, compteurs, étapes faites.
- **Ligne** (line / night-line) : bordures et séparateurs de 1 px.

### Named Rules
**La règle « une couleur, un sens ».** Bleu = agir, vert = en marche ou fait, orange =
attend la personne, rouge = erreur ou irréversible. Une couleur qui ne dit rien n'a pas sa
place ; le titre d'une carte reste gris.

**La règle du violet gardé.** Le violet d'Orchestra ne sort pas de la barre latérale et de la
marque. Il ne remplace jamais le bleu pour une action.

**La règle des jetons.** Un écran prend ses couleurs dans `style.rs` (`BLUE`, `GREEN`,
`ORANGE`, `RED`…) et dans `Tone` ; il n'écrit pas son propre `Color32::from_rgb`, sinon le
thème sombre se casse.

## Typography

**Display Font:** la police du système (SF Pro sur macOS, Segoe UI sur Windows, Inter sur
Linux), avec la police d'egui en secours
**Body Font:** la même
**Label/Mono Font:** la police à chasse fixe d'egui pour le code, le terminal et les chemins

**Character:** Une seule famille, celle du système, pour que l'app se sente chez elle sur
chaque machine. La hiérarchie se fait par la taille et le passage au demi-gras (600, axe de
graisse de la police variable), jamais par une seconde police.

### Hierarchy
- **Page title** (700, 40 px) : titre d'une page de l'éditeur ou d'un projet.
- **Title** (600, 30 px) : titre d'un écran (Orchestration, Boîte de réception…).
- **Heading** (600, 16 px) : titre de section ou de carte importante.
- **Body** (400, 14 px) : texte des écrans, lignes de la barre latérale ; 16 px sur des
  lignes de 24 px dans l'éditeur de pages.
- **Button** (400, 13,5 px ; 600 pour le bouton principal).
- **Small** (400, 12,5 px) : dates, compteurs, infobulles, pastilles, puces.
- **Card title** (600, 12,5 px, encre seconde) : le nom d'une carte ou d'une section, en
  casse de phrase.

### Named Rules
**La règle de la casse de phrase.** Titres, boutons et sections s'écrivent comme une phrase
(« Questions des IA »), pas en capitales.

## Layout

Une fenêtre en deux colonnes : la barre latérale à gauche (268 px, redimensionnable, sur
toute la hauteur à côté des boutons de fenêtre de macOS), et à droite l'écran, sous
une bande de 36 px sans onglets (Retour, Suivant, et la place pour déplacer la fenêtre). Une page du wiki centre une colonne de texte de 760 px, avec une gouttière
de 44 px pour les poignées des blocs ; « pleine largeur » garde 96 px de chaque côté. La page
d'un projet prend toute la largeur moins 32 px de chaque côté, sans réglage : les poignées de
ses blocs, plus serrées, tiennent dans cette marge, et les cases du flux des équipes se
partagent la largeur. Quand la place manque, les onglets se rapprochent (de 24 à 12 px) puis
passent à la ligne.

Le rythme est serré : 6 px entre éléments côte à côte, 5 px entre lignes, lignes de barre
latérale à 30 px, contrôles de 28 à 30 px de haut. Les cartes ont 16 × 18 px de marge
intérieure ; les sections de la page projet 12 px au-dessus et au-dessous, alignées sur le
texte de la page.

La page d'un projet a deux zones dès que la page fait 860 px de large. À gauche, le travail :
l'icône et le nom sur une ligne, la partition, les questions, les tâches, puis le texte de la
personne. À droite, un panneau sur toute la hauteur, au fond de la barre latérale neutre et
séparé par un trait : l'état des lieux et les sessions. En dessous de 860 px, tout revient
dans une seule colonne.

Les tâches s'affichent en **kanban** par défaut, ou en liste (le choix est gardé par projet sur
cet ordinateur). Le kanban prend toute la largeur, jusqu'à 1180 px : le panneau de droite
disparaît, l'état des lieux et les sessions passent dessous, côte à côte. Une section vide ne s'affiche pas. L'IA s'ouvre par la boule flottante
en bas à droite, pas par un champ dans la page.

Tout doit tenir dans la fenêtre minimale de 640 × 480 et au zoom de 0,5 à 4,9. La fenêtre des
paramètres (au plus 1190 × 725) réduit ses marges sous 1000 et 600 px de large, et sa colonne
de gauche passe en icônes seules sous 720 px ; une ligne de réglage met son contrôle sous le
texte quand la colonne fait moins de 460 px.

## Elevation & Depth

Presque plat. Les surfaces se distinguent d'abord par leur fond (papier, papier second, barre
latérale violette) et une ligne de 1 px. L'ombre ne sert qu'à deux choses : décoller un peu les
cartes, et faire flotter les menus et fenêtres au-dessus de la page.

### Shadow Vocabulary
- **Carte au repos** (`0 2px 6px rgba(0,0,0,0.07)`) : une carte de projet ou de tableau de
  bord.
- **Carte survolée** (`0 6px 16px rgba(0,0,0,0.19)`, bordure qui fonce) : la même sous le
  pointeur, en 0,18 s.
- **Fenêtre flottante** (`0 12px 24px rgba(25,25,25,0.09)` en clair, `0.35` en sombre, avec un
  trait de 1 px `rgba(42,28,0,0.07)` en clair ou la ligne en sombre) : menus, pop-ups,
  fenêtres.
- **Voile des paramètres** (noir à 44 %) : derrière la fenêtre des paramètres.

### Named Rules
**La règle du plat d'abord.** Une surface ne prend une ombre que si elle flotte ou se soulève
sous le pointeur.

## Shapes

Des coins doux, qui grandissent avec la surface : 3 px pour une case à cocher, 6 px pour les
champs, puces et survols, 7 px pour une pastille de statut, 8 px pour un bouton, 10 px pour un
menu ou une fenêtre, 12 px pour une carte. Les pastilles de statut portent un point de 3,5 px
de rayon dans leur couleur. Les traits font 1 px ; 1,5 à 2 px pour une case, une coche ou un
signe dessiné.

## Components

### Buttons
Trois poids, dessinés par `style::button` ; jamais le bouton egui par défaut.
- **Shape:** coins de 8 px, 30 px de haut, 14 px de marge (10 px pour le discret).
- **Primary:** fond bleu d'action, texte blanc demi-gras. Un seul par écran ou par carte : ce
  dont il s'agit.
- **Secondary:** fond de survol, trait de 1 px de la couleur de ligne, texte encre. Les autres
  actions.
- **Quiet:** texte seul en encre seconde, fond de survol sous le pointeur. Les actions qu'on
  utilise rarement (effacer, tout marquer comme lu).
- **Hover / Press:** le fond s'éclaircit en 0,14 s ; le bouton rétrécit d'1 px quand on
  appuie ; le pointeur devient une main. Désactivé : texte en encre tertiaire, sans clic.

### Chips
- **Style:** texte de 12 px dans la couleur de son sens, sur un fond de la même couleur à
  16 % (28 % au survol), coins de 6 px. « À répondre » en orange, le nom d'une IA en gris.
- **State:** les puces d'outil (« Claude Code », « Codex ») ont une colonne de largeur fixe
  pour que les titres des lignes s'alignent.

### Status pill
- **Style:** 24 px de haut, point de couleur puis le mot du statut en encre seconde, sans
  fond ; fond de survol en 7 px de coin. Le clic ouvre un menu des statuts, chacun avec son
  point.

### Cards / Containers
- **Corner Style:** 12 px.
- **Background:** papier en clair, papier second en sombre.
- **Shadow Strategy:** carte au repos, puis carte survolée (voir Elevation & Depth).
- **Border:** 1 px de ligne, qui fonce vers l'encre tertiaire au survol.
- **Internal Padding:** 16 px en haut et en bas, 18 px sur les côtés.
- **Title:** titre de carte gris demi-gras à gauche, un compteur ou une date en encre tertiaire
  à droite ; un trait fin sépare la liste de ses actions en bas.
- Sur la page d'un projet, les sections ne sont pas des cartes : leur contenu s'aligne sur le
  texte de la page ou du panneau de droite, sans cadre. Seules les questions des IA en ont un,
  orange, parce qu'elles attendent la personne.

### Composants d'Orchestra
Dans `src/app/parts.rs`, pour tous les écrans ; on les réutilise avant d'en dessiner un autre.
- **Partition** (`score`) : une barre par tâche, rangée par thème. Haute et verte, elle est
  faite ; moyenne et bleue, en cours ; basse et grise, à faire. La hauteur dit l'état sans la
  couleur, et « 3/11 » le résume. Grande en tête de la page projet, petite sur les cartes de
  Projets.
- **Kanban des tâches** (`projects/tasks/board.rs`) : trois colonnes (À faire, En cours,
  Terminé) au fond à peine plus marqué que la page, sans trait, coins de 12 px. La couleur se
  limite au point de l'état. Une carte (coins de 10 px, trait de 1 px, sans ombre) porte le thème
  en petit, le titre sur quatre lignes au plus, « Bloquée » en orange avec sa raison, la session
  en cours, puis priorité, échéance, IA et personne. On la glisse d'une colonne à l'autre : la
  carte tenue a une ombre, un trait bleu montre où elle tombe. Son menu « … » fait la même
  chose sans glisser. Un clic ouvre le détail par-dessus la droite de la page ; Échap le ferme.
  Colonnes de 210 px au moins, sinon le kanban défile de côté. « Terminé » montre les cinq
  dernières.
- **Champ d'une ligne** (`ask_field`) : une phrase à envoyer, avec sa flèche au bout.
- **Ligne de session** (`session_line`) : l'IA, le titre et l'âge.
- **Âge** (`age`) : « 1 j », en encre seconde ; « il y a 1 j » au survol.
- **Bulle IA** (`ai_bubble.rs`) : un rond de 56 px à 22 px du bas et de la droite de la place
  laissée à la page, donc jamais sur le volet ni le terminal ; les messages passagers se posent
  au-dessus. Un clic ouvre et ferme toujours la question, sur tous les écrans qui n'ont pas leur
  propre champ : un panneau de 360 px, avec un champ sur plusieurs lignes (Entrée envoie,
  Maj+Entrée va à la ligne). Dans un projet, deux boutons sous le champ : « Ouvrir en grand »,
  l'onglet « Demander à l'IA » avec le texte déjà tapé, et « Terminal », sur un projet de code au
  module Terminal actif, qui affiche ou réduit le terminal intégré du projet, ou l'ouvre avec
  l'IA réglée pour ses sessions, sinon celle de la dernière session. Sa pastille est violette
  quand l'IA répond, rouge quand une réponse attend d'être lue. L'infobulle dit toujours en mots
  ce que fait le clic. Une page garde `BALL_ROOM` sous sa dernière ligne. Sans la place, elle ne
  s'affiche pas.
- **Page Skills** (`skills_ui/screen.rs`) : une section des Réglages (groupe IA), sans entrée dans
  le volet de gauche ; ⌘K, la boîte de réception et le menu d'un projet y mènent. Elle prend toute
  la place à droite des sections, avec son propre titre, et s'ouvre sur le projet affiché derrière.
  Une phrase dit ce qu'est un skill, puis la recherche,
  un projet à la fois : la carte « Qui choisit les skills dans … », ses suggestions et ses skills
  en cartes, les éteints à la fin de la même liste. Une carte = interrupteur (38 × 22), nom, équipes, ce que fait le skill en français simple
  (`packs::summary` pour les skills connus, sinon sa description), puis une ligne d'état :
  utilisations, « actif ici », « actif partout » ou « éteint ici », lu ou non quand l'IA est seule.
  Pour un skill inutile, la raison remplace les utilisations et la ligne passe en orange.
  L'interrupteur n'agit que sur le projet affiché ; il est grisé, avec la raison au survol, pour un
  skill lu dans le dossier d'une IA. Le reste (mode d'emploi, origine, version, sécurité) est dans
  la fenêtre du skill. « Automatique » ou « Manuel » (`skills_ui/auto.rs`) vaut pour le projet
  affiché, et se grise s'il est en lecture seule. En « Automatique », l'ouverture du projet peut
  écrire dans la boîte de réception ; le message porte « Ajouter » ou « Annuler ». Les réglages
  de l'écran sont en bas.

### Inputs / Fields
- **Style:** coins de 6 px, trait de 1 px de ligne, fond de la page ; 28 px de haut.
- **Focus:** curseur de 1,5 px couleur encre ; envoi par Entrée là où c'est indiqué
  (« ⌘ Entrée pour envoyer »).

### Navigation
- **Barre latérale:** fond légèrement violet, lignes de 30 px en 14 px avec une icône à trait,
  survol et sélection teintés de violet en 6 px de coin, une barre violette devant l'élément
  ouvert. Sections (« Projets », « Pages ») en petit titre gris, avec « + Ajouter » en encre
  tertiaire. En bas : la carte de l'IA, Corbeille, Paramètres et le sélecteur d'espace.
- **Bande du haut:** 36 px, du fond de l'écran affiché, sans trait dessous. À gauche, le bouton
  de la barre latérale quand elle est masquée, puis Retour et Suivant, éteints quand ils ne
  mènent nulle part. Pas d'onglets : un seul écran ouvert à la fois.
- **Barre de page:** fil d'Ariane à gauche ; à droite, partage, lien, favori et « ••• ». Sous
  560 px, « Conversation » et « Inviter » n'ont plus que leur icône, et les noms du fil
  d'Ariane sont coupés par « … » à la place qui reste.

### Menus
- **Style:** fenêtre flottante en 10 px de coin, 6 px de marge, lignes de 28 à 32 px avec une
  icône à trait, le nom et un raccourci en encre tertiaire à droite ; fond de survol sur la
  ligne choisie.

## Do's and Don'ts

### Do:
- **Do** prendre les couleurs dans `style.rs` et `Tone`, et vérifier l'écran dans les deux
  thèmes.
- **Do** garder un seul bouton principal par écran ou par carte ; les autres sont secondaires
  ou discrets.
- **Do** accompagner toute couleur de statut d'un mot (« À répondre », « En cours ») ou d'une
  icône.
- **Do** utiliser des icônes à trait (`icons.rs`) dans l'interface ; l'emoji est réservé à
  l'icône qu'une personne donne à sa page.
- **Do** demander un second geste (confirmation, double clic) avant une action qu'on ne peut
  pas défaire, et la mettre en rouge.
- **Do** donner à chaque contrôle dessiné à la main un `widget_info` avec son texte, pour les
  lecteurs d'écran et les tests.

### Don't:
- **Don't** écrire un `Color32::from_rgb` dans un écran pour une couleur qui existe déjà dans
  les jetons.
- **Don't** utiliser le violet d'Orchestra pour une action ou un statut.
- **Don't** colorer un titre, un fond ou une bordure pour décorer.
- **Don't** écrire des titres en capitales.
- **Don't** laisser un écran au look egui par défaut (boutons encadrés gris, titre à emoji) à
  côté des écrans retravaillés.
- **Don't** dépasser la fenêtre minimale de 640 × 480 : un contrôle sorti de la fenêtre est un
  défaut.
