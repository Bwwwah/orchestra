# Product

<!-- impeccable:product-schema 1 -->

<!-- Écrit par une IA en session autonome, à partir du dépôt (README, docs/, MECHANICS.md,
     src/app/). Rien n'a encore été confirmé par la personne : les lignes marquées
     « (déduit) » sont des hypothèses à valider. Les titres de section restent en anglais
     pour les outils qui lisent ce fichier. -->

## Platform

desktop

Application de bureau native (pas de web) : une seule fenêtre egui/eframe, pour macOS,
Windows et Linux, avec le même dessin sur les trois. Aucune des valeurs `web`, `ios`,
`android` ou `adaptive` ne convient : l'interface ne change pas de langage visuel selon le
système, seule la police système change (SF, Segoe UI, Inter).

## Users

- **La personne qui fait travailler des IA de code** (Claude Code, Codex, GitHub Copilot CLI,
  Antigravity CLI, l'app Claude…) sur un ou plusieurs projets, et veut voir où chacun en est
  sans relire les terminaux. Elle passe dans Orchestra entre deux sessions : répondre à une
  question d'une IA, cocher ou ajouter des étapes, lancer une session autonome, relire un
  rapport.
- **Des personnes qui ne sont pas développeuses** (déduit) : modèles de projet « Étudiant »,
  « Équipe », « Événement », vocabulaire sans jargon (« enregistrer » plutôt que « commit »,
  « copie à part du dépôt » plutôt que « worktree »), tutoriel de premier lancement.
- **Une petite équipe** qui partage un espace (travail à plusieurs en direct ou par un serveur
  d'équipe), chacun avec ses IA.

## Product Purpose

Un tableau de bord de bureau pour suivre ses projets et les IA qui travaillent dessus. Chaque
projet a un état des lieux (fait, en cours, bloquants), des étapes que les IA cochent, leurs
questions, leurs sessions, ses versions git et ses pages. Les IA lisent et écrivent dans
Orchestra par MCP ; la personne garde la main sur les décisions.

Réussite : la personne sait en un coup d'œil où en est chaque projet, ce qui l'attend
(questions, fins de session), et peut laisser une IA avancer seule sans surprise.

## Positioning

- Tout reste sur l'ordinateur de la personne : pas de compte, pas d'abonnement, pas de serveur
  d'entreprise.
- Orchestra est branché à toutes les IA de code de la machine à la fois (MCP), au lieu d'être
  l'interface d'une seule.
- L'orchestration ménage l'abonnement de la personne : une IA s'arrête avant d'entamer la part
  qu'elle garde pour elle, et reprend quand l'abonnement repart à zéro.

## Operating Context

- À côté d'un terminal et d'un éditeur de code, souvent sur un écran partagé avec eux ;
  sessions courtes et fréquentes (déduit).
- Pages faites de blocs et bases de données (tableau, Kanban, liste) pour les notes du projet ;
  un terminal intégré et les sessions en direct dans un volet latéral.
- Boîte de réception pour les questions des IA, avec une « analyse du répondeur » qui
  recommande une option ; messagerie (bot Telegram ou Discord) pour répondre de loin.
- Raccourcis clavier partout (onglets, recherche ⌘K, zoom) ; thème clair, sombre ou système.

## Capabilities and Constraints

- Interface entièrement en français, avec une traduction anglaise (`tr!`) ; les textes sont
  écrits en phrases simples, sans pluriels « (s) » ni jargon.
- Rendu immédiat egui : pas de CSS, pas de navigateur. Les couleurs, tailles et boutons
  communs sont dans `src/app/style.rs` et `Tone` (`src/app.rs`) ; un écran ne doit pas
  inventer ses propres valeurs.
- Fenêtre de 1320 × 860 par défaut, 640 × 480 au minimum, zoom de 0,5 à 4,9 : tout écran doit
  tenir dans la petite fenêtre.
- Les IA n'ont jamais plus de droits que ce que la personne a validé (outils, skills,
  commandes) ; toute action irréversible demande un second geste.
- Les vérifications d'écran se font par captures (`take_screenshot`, `ORCHESTRA_DRIVE`) et
  par tests egui_kittest.

## Brand Commitments

- Le nom **Orchestra** et son icône : un anneau violet plat portant le texte
  « Un anneau pour les gouverner tous », sur fond transparent (`assets/icon.png` et les autres
  fichiers de `assets/`, fournis tels quels par la personne : aucun script ne les refait).
- Le **violet** de l'icône est la couleur propre d'Orchestra (barre latérale) ; le bleu reste
  la couleur d'action.
- Ton : vouvoiement, phrases courtes et concrètes, qui disent ce qui se passe et quoi faire ;
  pas de promesse ni de marketing dans l'app.
- Licence AGPL-3.0-or-later.

## Evidence on Hand

- Captures d'écran réelles : `docs/captures/` (accueil, projet, orchestration, boîte de
  réception, page, base de données).
- Audit des écrans : `docs/audit-pages.md` (20/11/2026).
- Fiche des règles (tailles, raccourcis, couleurs) : `MECHANICS.md`.
- Aucun témoignage, chiffre d'usage ni client à citer : ne pas en inventer.

## Product Principles

1. **La personne décide, les IA avancent.** Ce qui attend la personne (questions, fins de
   session, validations) passe devant tout le reste, et rien ne se fait dans son dos.
2. **Un coup d'œil suffit.** L'état d'un projet se lit sans ouvrir de détail ; le détail
   s'ouvre au clic.
3. **Local et transparent.** Montrer ce qu'une IA ou un skill va faire avant qu'il le fasse,
   et garder les données sur la machine.
4. **Des mots de tous les jours.** Un débutant comprend chaque libellé sans connaître git ni
   les IA.

## Accessibility & Inclusion

- Les boutons communs s'annoncent aux lecteurs d'écran par leur texte
  (`WidgetInfo::labeled`), et les tests les retrouvent ainsi.
- Zoom de toute l'interface (⌘+ / ⌘-), thème clair et sombre.
- Le sens ne repose jamais sur la couleur seule (déduit) : un statut a toujours un mot
  (« À répondre », « En cours »).
