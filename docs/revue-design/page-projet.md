# Revue design : la page projet

Critique impeccable (`critique`) de la page d'un projet (`src/app/projects.rs`,
`src/app/projects/tasks.rs`, liste des questions dans `src/app/orch_ui/inbox.rs`), faite le
07/12/2026 sur la branche `orchestra/auto-orchestra-20261207-195305`.

Méthode : revue de conception seule (détecteur non applicable : Orchestra est une app egui
native, sans balisage web). Une seule IA, sans sous-agent : aucun n'était disponible dans la
session.

Ce qui a été regardé : le « Projet exemple » de `tests/fixtures/workspace-v0.8.6.json`, dans
une copie isolée (`ORCHESTRA_DRIVE`), thème sombre, fenêtre de 1200 × 782 points. Captures
« avant » : [haut de page](avant/projet-haut.png), [bas de page](avant/projet-bas.png),
[menu « … »](avant/projet-menu.png). Ni le thème clair ni la fenêtre minimale (640 × 480)
n'ont été vus.

## Note de santé (heuristiques de Nielsen)

| # | Heuristique | Note | Problème principal (et ce qui vaut le point suivant) |
|---|---|---|---|
| 1 | Visibilité de l'état du système | 3 | Le rond creux d'une session n'a pas de mot (F10). |
| 2 | Langage du monde réel | 2 | « Shell », « Cadrer », « claude-code » (F6, F11) → 3 |
| 3 | Contrôle et liberté | 3 | Une question se supprime d'un clic, sans retour (F2) → 4 |
| 4 | Cohérence et standards | 2 | Orange pour « En pause », rouge pour la priorité haute, plusieurs bleus (F4, F5, F12) → 3 |
| 5 | Prévention des erreurs | 2 | La croix grise supprime la question sans confirmation (F2) → 3 |
| 6 | Reconnaître plutôt que se souvenir | 2 | « Lancer une IA » caché dans « … », flèches de priorité sans mot (F3, F9) → 3 |
| 7 | Souplesse et efficacité | 3 | ⌘ Entrée, filtre, blocs déplaçables ; rien pour répondre au clavier depuis le haut (F1) → 4 |
| 8 | Esthétique et minimalisme | 2 | Sept sections de même poids, un grand vide sous la question rapide (F7, F8, F1) → 3 |
| 9 | Reconnaître et réparer les erreurs | 3 | « branchez d'abord Claude Code (Paramètres › IA) » dit quoi faire ; « Remplir avec l'IA » grisé sans raison (F16) → 4 |
| 10 | Aide et documentation | 3 | Exemples dans les champs et infobulles ; « Cadrer » ne s'explique qu'au survol (F6) → 4 |
| **Total** | | **25/40** | **Acceptable** |

## Le dessin est-il propre à Orchestra ?

**Le contenu, oui ; la composition, non.** L'état des lieux en trois lignes (Fait, En cours,
Bloquant), les questions des IA, les sessions avec la puce de leur outil, l'avertissement
« Peut-être périmé » : aucun autre produit n'a ces blocs. Mais l'écran est arrangé comme une
page de Notion : grande icône emoji, titre de 40 px, fil d'Ariane, poignées de blocs, une
colonne où chaque section a le même poids. La métaphore du « pupitre du chef » ne se voit pas :
rien ne dit d'un coup d'œil qui joue en ce moment, ni ce qui attend le chef. Le seul signal en
haut est un point orange dans la barre latérale.

Détecteur automatique : non applicable (app native egui). Aucune surimpression.

## Impression générale

La page est soignée, calme et lisible ; les jetons de DESIGN.md sont bien tenus (gris, lignes
fines, demi-gras). Le problème est l'ordre : ce qui attend la personne est tout en bas, et
l'action principale du projet (lancer une IA) est dans un menu. La plus grande chance : faire du
haut de page un vrai pupitre (ce qui attend, qui travaille, le bouton pour lancer).

## Ce qui marche

- **L'état des lieux en trois lignes.** Libellés à gauche en encre seconde, faits en encre
  pleine : il se lit en deux secondes, et « Peut-être périmé : 1 étape ajoutée depuis son
  écriture » prévient honnêtement que le texte peut dater.
- **Les confirmations là où ça compte.** « Effacer l'historique » demande un second clic en
  rouge et dit que les fichiers restent ; « Lancer une IA » grisé dit pourquoi et où brancher
  l'IA.
- **La retenue des couleurs.** Fond neutre, une seule ligne de 1 px entre les sections, puce
  « À répondre » orange sur fond à 16 % : le peu de couleur qu'il y a se remarque.

## Problèmes prioritaires

**[F1 · P1] La question qui attend la personne est sous le pli.**
Dans le projet exemple, « Faut-il garder l'export CSV ? » arrive après l'état des lieux et toute
la liste des tâches : le premier écran n'en montre rien. Cela contredit le principe n° 1 de
PRODUCT.md (« ce qui attend la personne passe devant tout le reste »).
*Correction :* quand une question attend, la montrer juste sous la ligne du statut, avant la
question rapide : une bande « 1 question vous attend » avec la question et son champ de
réponse (ou un lien qui fait défiler jusqu'à elle). Sans question, rien ne s'affiche.
*Commande :* `layout`.

**[F2 · P1] Une question se supprime d'un seul clic, sans retour.**
La croix grise à droite de la date (`icons::delete_cross`, « Supprimer cette question ») retire
la question tout de suite. Elle est petite, collée à la date, et une IA peut attendre cette
réponse.
*Correction :* un second geste (la croix devient « Supprimer ? » en rouge, comme « Effacer
l'historique ») ou un « Annuler » quelques secondes après.
*Commande :* `harden`.

**[F3 · P1] « Lancer une IA » est caché dans le menu « … ».**
C'est l'action qui distingue Orchestra, et elle est au bout d'un « … » isolé à l'extrême droite
de la ligne du statut, à environ 1 000 px de la pastille. On ne la trouve qu'en ouvrant le menu,
et son explication (« branchez d'abord Claude Code ») aussi.
*Correction :* un bouton principal « Lancer une IA » sur la ligne du statut, le seul bleu de
l'écran ; grisé, il dit sa raison sur une ligne en dessous. Le menu garde « Réglages de
lancement… », « Remplir avec l'IA » et le dossier.
*Commande :* `layout`.

**[F4 · P2] Deux couleurs disent autre chose que leur sens.**
« En pause » a un point orange, l'orange qui veut dire « attend la personne » (même orange que
« À répondre » et que le point du projet dans la barre latérale). La priorité haute est une
flèche rouge, le rouge des erreurs et de l'irréversible.
*Correction :* « En pause » en gris (encre tertiaire) ; la flèche de priorité haute en encre,
sans couleur de signal.
*Commande :* `colorize`.

**[F5 · P2] Trop de bleus, et pas sur la bonne action.**
« Demander → » et « Suggérer des tâches → » sont bleus, alors que « Répondre » à l'IA qui attend
est un bouton secondaire gris. DESIGN.md veut un seul bouton principal par écran.
*Correction :* quand une question attend, « Répondre » est le bouton principal ; « Suggérer des
tâches » devient discret dès que le projet a des tâches.
*Commande :* `polish`.

## Signaux d'alerte par profil

**Alex (expert pressé).** Pour lancer une session : ouvrir « … », lire, cliquer. Pour répondre
à l'IA : faire défiler deux écrans. « Nouvelle session » demande deux listes (« Shell »,
« Modèle par défaut ») avant « Ouvrir ».

**Sam (clavier et lecteur d'écran).** La priorité n'est qu'une flèche ↑ ou ↓, son sens est
dans l'infobulle ; le rond creux d'une session n'a pas de mot ; la croix de suppression n'a
qu'une infobulle. La pastille de statut s'annonce bien (« Statut », valeur).

**La personne qui fait travailler des IA (PRODUCT.md, premier public).** Elle passe entre deux
sessions pour répondre et relancer. Les deux gestes qu'elle vient faire sont, l'un sous le pli
(F1), l'autre dans un menu (F3).

**Une étudiante qui n'est pas développeuse (public déduit).** « Shell », « Cadrer »,
« claude-code · il y a 1 j », « Sessions IA » et « Nouvelle session » (qui ouvre un terminal)
lui sont étrangers. Elle ne saura pas que « Cadrer » veut dire « demander un avis d'abord ».

## Charge cognitive

Trois points sur huit échouent (charge moyenne) : **un seul objet d'attention** (question
rapide, état des lieux et tâches se disputent le haut), **hiérarchie visuelle** (sept sections
au même poids), **peu de choix** (la barre de page a six actions, plus deux « … » à l'écran).
Le reste passe : décisions repliées, tâches groupées par thème, rien à retenir d'un écran à
l'autre.

## Parcours émotionnel

Le moment fort (répondre à une IA, la voir repartir) est au bout de la page ; la fin est la
discussion vide (« Pas encore de message »). Le haut de page rassure peu : on lit « En pause »
en orange, comme une alerte.

## Remarques mineures

- **F6 · P2** « Shell » → « Terminal » ; « Cadrer » → un libellé qui se comprend sans survol
  (« Avis d'abord ») ; afficher « Claude Code » au lieu de l'identifiant `claude-code` dans la
  signature de l'état des lieux.
- **F7 · P2** Sept sections de même poids dans une colonne ; « Nouvelle session », outil rare,
  est entre les questions et les sessions. Regrouper : ce qui vous attend, l'avancement (état,
  tâches), l'activité (sessions, rapports, discussion) ; faire de « Nouvelle session » une
  action du titre « Sessions IA ».
- **F8 · P2** Environ 60 px de vide entre la question rapide et « État des lieux », alors que
  l'icône, le titre et le statut prennent déjà 40 % du premier écran. Revenir au rythme de 12 px.
- **F9 · P2** Priorité en flèche seule ; la flèche ↓ d'« écrire le guide » est seule au bout de
  la ligne. Montrer seulement la priorité haute, avec le mot au survol et pour le lecteur d'écran.
- **F10 · P2** Le rond creux devant « Première session » ne dit pas si elle est finie, arrêtée ou
  en échec : ajouter le mot.
- **F11 · P3** « 1 / 4 » à côté de « Tâches », sans unité (le menu dit « 1/4 tâches ») :
  « 1 sur 4 faites ».
- **F12 · P3** « Écrire à l'équipe » a l'air d'un texte d'aide, pas d'une action.
- **F13 · P3** « Peut-être périmé… » est une phrase entière en orange ; un point orange et le
  texte en encre seconde suffiraient.
- **F14 · P3** « Modèle par défaut » paraît désactivé à côté de « Shell » : avec le terminal,
  le modèle ne sert à rien, il peut se cacher.
- **F15 · P3** Deux « … » à l'écran (barre de page et ligne du statut) avec des contenus
  différents.
- **F16 · P3** « Remplir avec l'IA » est grisé dans le menu sans dire pourquoi, alors que
  « Lancer une IA » le dit.

## Questions à se poser

- Et si le haut de la page projet était le pupitre : qui travaille, ce qui vous attend, et un
  seul bouton bleu ?
- La question rapide doit-elle rester la plus grande chose sous le titre, alors qu'on s'en sert
  moins que de la réponse aux IA ?
- La page projet doit-elle rester une page de blocs libres, ou un écran fixe avec des notes
  en dessous ?

## Tous les constats

| ID | P | H | Où | Quoi | Correction |
|---|---|---|---|---|---|
| F1 | P1 | 8, 1 | Bloc Activité, « Questions des IA » | La question qui attend est sous l'état des lieux et les tâches | Bande « 1 question vous attend » sous le statut |
| F2 | P1 | 5, 3 | `orch_ui/inbox.rs::question_list`, croix | Suppression d'un clic, sans confirmation | Second geste en rouge, ou « Annuler » |
| F3 | P1 | 6 | Ligne du statut, menu « … » | « Lancer une IA » caché dans le menu | Bouton principal visible, raison sous lui s'il est grisé |
| F4 | P2 | 4 | `status_color`, `tasks.rs` `RowTag::Priority` | Orange pour « En pause », rouge pour la priorité haute | Gris pour la pause, encre pour la priorité |
| F5 | P2 | 4 | Question rapide, tâches, « Répondre » | Plusieurs bleus ; « Répondre » secondaire | « Répondre » principal quand une question attend |
| F6 | P2 | 2, 10 | « Nouvelle session », question rapide, état des lieux | « Shell », « Cadrer », `claude-code` | « Terminal », libellé clair, nom de l'outil |
| F7 | P2 | 8 | Ordre des sections | Sept sections au même poids | Trois groupes ; « Nouvelle session » dans « Sessions IA » |
| F8 | P2 | 8 | Sous la question rapide | Grand vide | Rythme de 12 px |
| F9 | P2 | 6 | Lignes de tâches | Priorité en flèche seule | Seulement la haute, mot au survol et pour le lecteur d'écran |
| F10 | P2 | 1 | « Sessions IA » | Rond creux sans mot | Mot du statut |
| F11 | P3 | 2 | Titre « Tâches » | « 1 / 4 » sans unité | « 1 sur 4 faites » |
| F12 | P3 | 4 | « Discussion » | « Écrire à l'équipe » ressemble à une aide | Style de bouton discret ou champ |
| F13 | P3 | 4 | État des lieux | Phrase entière en orange | Point orange, texte en encre seconde |
| F14 | P3 | 4 | « Nouvelle session » | « Modèle par défaut » paraît désactivé | Cacher le modèle pour le terminal |
| F15 | P3 | 4 | Barre de page, ligne du statut | Deux « … » différents | Nommer ou fusionner |
| F16 | P3 | 9 | Menu « … » | « Remplir avec l'IA » grisé sans raison | Dire pourquoi |

Total : 3 P1, 7 P2, 6 P3.

## Suite donnée (07/12/2026)

Appliqués : les 3 P1 et les 7 premiers P2 (F1 à F10, option B de la question posée à la
personne, faute de réponse). Les P3 (F11 à F16) restent pour la finition (`polish`).

Captures « après » (08/12/2026, finition comprise, même fichier de test et même fenêtre que
les captures « avant ») : [haut de la page](apres/projet-haut.png), [bas de la
page](apres/projet-bas.png), [menu « … » du projet](apres/projet-menu.png).

- **F1** : quand une IA attend, une bande « 1 question vous attend » (bord orange fin) se
  place sous la ligne du statut, avant la question rapide, avec la question et son champ de
  réponse. Les questions déjà répondues restent dans le bloc Activité.
- **F2** : la croix d'une question devient « Supprimer ? » en rouge pendant 4 s ; seul ce
  second clic supprime.
- **F3** : « Lancer une IA » est un bouton de la ligne du statut, à gauche du « … » ; grisé,
  sa raison s'écrit dessous. « IA au travail · Suivre » prend sa place pendant une session.
- **F4** : « En pause » a un point gris ; la flèche de priorité haute est en encre.
- **F5** : « Répondre » est le bouton principal ; quand une question attend, « Lancer une
  IA » passe en secondaire. « Suggérer des tâches » est discret dès qu'il y a des tâches.
- **F6** : « Shell » → « Terminal », « Cadrer » → « Avis d'abord », « claude-code » →
  « Claude Code » dans la signature de l'état des lieux.
- **F7** : « Nouvelle session » n'est plus une section : « + Nouvelle session » dans le
  titre « Sessions IA » déplie la ligne de lancement.
- **F8** : le vide sous la question rapide passe d'environ 60 à 30 points (12 points du bloc et son titre).
- **F9** : seule la priorité haute s'affiche (↑), nommée « Priorité haute » pour le lecteur
  d'écran et au survol.
- **F10** : chaque session dit « en cours » (vert), « terminée » ou « notée par l'IA »
  (rond creux) devant sa date.

## Finition (`polish`, 08/12/2026)

Les P3 restants, vus dans une copie isolée (thème sombre, 1200 × 800) :

- **F11** : « 1 sur 4 faites » à côté de « Tâches » (rien sans tâche) ; « 1 sur 4 tâches
  faites » dans le menu « … » et sur les cartes de projet.
- **F12** : « Écrire à l'équipe… » et « Ouvrir la discussion… » sont des boutons
  secondaires, alignés sur la colonne.
- **F13** : « Peut-être périmé… » : un point orange, le texte en encre seconde (même ligne
  que la mise en garde du menu des espaces, `spaces_ui::dot_line`).
- **F14** : le choix du modèle disparaît quand on ouvre un simple terminal.
- **F15** : le « … » de la barre de page s'appelle « Options de la page » (infobulle et
  lecteur d'écran) ; celui de l'en-tête reste « Actions du projet ».
- **F16** : sous « Remplir avec l'IA » grisé, sa raison en une ligne.
- Vu en plus : la question rapide s'arrêtait 12 points avant le bord droit des sections ;
  elle prend toute la largeur.

## Notes de l'exécution

- Cible : `src/app/projects.rs` (page projet). Pas de liste d'exclusions
  (`.impeccable/critique/ignore.md` absent).
- Revue seule, en un seul contexte ; détecteur et surimpression non applicables (app native).
- Le lanceur `impeccable` n'est pas installé dans le dépôt (skill servi par `use_skill`) : pas
  d'instantané dans `.impeccable/critique/`, pas de tendance. Ce fichier et la page « Revue
  design » d'Orchestra en tiennent lieu.
- Copie de test arrêtée après les captures ; données de test dans un dossier temporaire.

## Retour de la personne (11/12/2026)

Après la première passe (F1 à F16), la page projet ne convient toujours pas :

- **Peu différenciée** : elle ressemble encore à une page de blocs ordinaire ; on ne
  reconnaît pas Orchestra au premier coup d'œil.
- **Trop verticale et compacte** : tout est empilé sur une colonne, serré, alors que la
  fenêtre a de la place en largeur.
- **Sans relief** : les sections ont toutes le même aspect, sans carte, contraste ni niveau
  visuel pour distinguer l'important.
- **Verbeuse** : trop de texte visible (phrases d'aide, raisons, libellés longs).

Décidé le 11/12/2026 : les composants personnalisés sont permis quand les blocs existants ne
suffisent pas, à condition d'être réutilisables (un module, plusieurs écrans).

Critique faite le 12/12/2026 : [page-projet-2.md](page-projet-2.md).

Suite prévue : critique centrée sur la hiérarchie visuelle, la mise en page horizontale et le
texte en trop ; trois pistes en captures (grille, colonnes, en-tête riche) ; la piste choisie
appliquée avec au moins deux fois moins de texte visible ; captures avant et après.
