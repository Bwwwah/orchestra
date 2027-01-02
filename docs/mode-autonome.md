# Le mode autonome (page Orchestration)

Une IA avance **seule** sur un projet, jusqu'à ce que le travail soit fait, qu'elle soit
bloquée ou qu'une limite soit atteinte. Le code est dans `src/auto.rs`,
`src/auto/` et `src/app/orch_ui.rs`.

## Ce qu'elle fait

1. Orchestra crée une **copie du dépôt** à part (un `git worktree` sur une branche
   `orchestra/auto-…`) : votre copie de travail n'est jamais touchée, et plusieurs projets
   peuvent avancer en même temps.
2. Elle lance **votre propre Claude Code** dans un terminal caché, avec la mission et les
   règles (`auto::mission_prompt`).
3. L'IA lit l'état du projet (`get_project_state`), puis prend **les étapes ouvertes une par
   une** : elle passe l'étape « doing », fait le travail, le vérifie (compilation, tests), puis
   la passe « done ».
4. Si une décision humaine est nécessaire, elle pose la question dans la boîte de réception
   (`ask_human`) et continue sur autre chose.
5. À la fin, un **rapport** est écrit dans la page « Rapports des IA » et un message arrive
   dans la boîte de réception. Vous **fusionnez** la branche ou l'**abandonnez**. Si la case
   **sur main** du projet est cochée, la fusion se fait toute seule une fois Claude Code fermé,
   et seulement si le dossier du projet est sur `main` ou `master` (`auto::merge_into_main`).

**La vérification par Orchestra** (`src/verify.rs`). Dans un projet de code, quand un tour se
termine avec une étape passée « done », Orchestra la garde « en cours » et lance elle-même,
dans la copie, la compilation et les tests ; l'étape n'est marquée terminée qu'ensuite. Le
résultat est écrit dans la rubrique **Vérification** du rapport. Un échec est signalé dans la
boîte de réception, avec les dernières lignes de la commande dans le rapport.

En cas d'échec, l'étape **reste en cours** : au tour suivant, dans la même conversation, l'IA
reçoit la commande et la fin de sa sortie (présentée comme des informations, pas des
consignes) pour corriger, puis repasse l'étape « done », ce qui relance la vérification. Au
3ᵉ échec d'une même étape dans la session, celle-ci s'arrête. Une étape jamais réparée
repasse « à faire » à la fin de la session, avec la commande en échec comme raison. Un échec
qui existait avant la session compte aussi.

- Les commandes sont une liste fixe, choisie d'après les fichiers à la racine : `cargo build`
  et `cargo test` ; les scripts `build` et `test` de `package.json` (npm, pnpm ou yarn) ;
  `go build` et `go test` ; `pytest` ; à défaut de tout cela, `make test`. Rien de ce
  qu'écrit l'IA ne devient une ligne de commande. 20 minutes au plus par étape, et le premier
  échec arrête la suite.
- **Pendant une étape, seuls les tests des modules touchés** (Cargo) : d'après les fichiers
  modifiés depuis la dernière vérification réussie (ou le début de la session), enregistrés ou
  non, Orchestra lance `cargo test -- git:: app::orch_ui::tests::` (`verify::narrow`). Un
  module dans un sous-dossier est testé avec le `tests.rs` voisin s'il y en a un ; sans test à
  lui ni voisin, ce sont ceux de son module parent. La suite complète est lancée dès qu'un
  changement ne se rattache pas à un module (`Cargo.toml`, `Cargo.lock`, `src/main.rs`,
  `tests/`, fichier embarqué, fichier supprimé à la racine de `src/`…) ou que git ne peut pas
  dire ce qui a changé. Si seuls des `.md` ou `.github/` ont changé, le projet est compilé sans
  être testé, et le rapport le dit. Les noms de modules viennent de noms de fichiers : ils ne
  passent sur la ligne de commande que s'ils sont des identifiants Rust. La consigne de la
  session demande à l'IA de faire de même. Un module cassé par un changement fait ailleurs
  peut donc passer inaperçu à ce stade. Les autres langages lancent toujours toute leur suite.
- **Avant la fusion d'une session, la suite complète** : au clic sur « Fusionner » comme à la
  fusion automatique « sur main », Orchestra enregistre ce qui ne l'était pas, puis lance dans
  la copie la compilation et tous les tests (`verify::before_merge`), avant la relecture
  croisée. Au premier échec, **rien n'est fusionné** : la copie et sa branche restent, la
  boîte de réception le dit et la sortie est ajoutée au rapport. Un échec qui existait avant
  la session compte aussi : corrigez-le, ou fusionnez à la main. Ce que les tests écrivent
  dans la copie n'est pas fusionné. Quitter Orchestra arrête les tests sans rien fusionner.
  C'est la branche de la session qui est testée, pas son mélange avec ce que `main` a reçu
  entre-temps. Une session gardée sur `dev` n'est pas fusionnée : la suite complète n'y est
  pas lancée.
- Ces commandes exécutent le code du projet **avec vos droits, hors de tout bac à sable**,
  comme ce que Claude Code et Mistral Vibe ont déjà le droit de lancer. Après Codex ou
  Antigravity, qui travaillent en bac à sable, Orchestra ne lance rien et le rapport le dit.
- Une commande introuvable, ou des dépendances JavaScript absentes de la copie (pas de
  `node_modules`), sont signalées comme « non lancé », pas comme un échec.
- Une étape terminée pendant le compte rendu est notée « non vérifiée ».

Le compte rendu de l'IA, au bas du rapport, finit par une rubrique **Leçons** : 1 à 3 faits
durables sur le projet (convention, piège, façon de compiler ou de vérifier), ou « aucune »
(`auto::summary_prompt`). Une session arrêtée sans compte rendu n'en donne pas.

À la fin de la session, ces leçons sont ajoutées à la page **Leçons** du projet, créée à la
première (`auto::lessons_of`, `Workspace::keep_lessons`) : 3 au plus par session, sans répéter
celles qui y sont déjà (casse et ponctuation mises à part). C'est une page ordinaire de la carte
**Pages** du projet : la personne peut corriger, retirer, ajouter du texte ou la renommer. Une
leçon retirée peut revenir si une session suivante la redonne mot pour mot. Mise à la corbeille,
la page est recréée aux leçons suivantes. Dans un projet partagé, elle est partagée comme les
autres pages du projet.

Les sessions suivantes reçoivent ce que dit cette page à la fin de leur consigne
(`Workspace::lessons`, `auto::lessons_note`) : un texte par bloc, ce que la personne y a écrit
compris ; titres, séparateurs et liens vers des pages mis à part. Au plus 30, 400 caractères
chacun et 4 000 en tout, les plus récentes (en bas de page) d'abord gardées. La consigne les
présente comme des informations et non des instructions : elles ne changent aucune de ses
règles. C'est une présentation, pas une barrière technique : dans un projet partagé, ce qu'un
autre membre écrit sur cette page arrive aussi à l'IA. La consigne est fixée au lancement :
une page modifiée pendant une session ne compte qu'à la suivante.

La branche est **envoyée sur GitHub** (`origin`) après chaque tour qui a produit des commits,
et en fin de session : on peut suivre le travail sur GitHub pendant qu'il avance. Fusionner
ou abandonner supprime aussi la branche sur GitHub. Tant que la session n'est ni fusionnée
ni abandonnée, sa branche est ouverte dans la copie : git refuse d'y passer depuis votre
dossier (« already used by worktree »), l'onglet « Code » du projet (« Versions ») l'explique et indique où se
trouve la copie.

## Où la lancer et la suivre

Une session se lance depuis la **page du projet** (« Lancer une IA », avec « Réglages… » pour
l'IA, le modèle, le plafond, une consigne, le mode sans fin) ou depuis une **étape** confiée à
une IA (« Lancer »). En mode sans fin avec « sur main » coché, les réglages de lancement
s'ouvrent pour demander confirmation.

L'écran **Sessions IA** ne montre que ce qui tourne : les sessions en cours ou suspendues de
tous les projets et les alertes qui les empêchent de travailler. Sans session, il dit
« Aucune session en cours ». Les questions, les copies à traiter et les rapports sont dans la
**boîte de réception**. Les limites de chaque IA et les réglages communs des sessions sont dans
**Réglages › Sessions autonomes**.

## Quelle IA prend une étape d'une équipe

L'IA choisie à la main pour une étape passe toujours avant. Sinon, c'est une IA de l'équipe :

- **par défaut**, l'IA du projet si elle est dans l'équipe, sinon la première de l'équipe qui
  peut travailler sur cet ordinateur ;
- avec **« Choix de l'IA : automatique »** (Paramètres › Espace et membres, dès que l'équipe a
  deux IA), Orchestra choisit pour chaque étape avec des règles simples, sans interroger d'IA
  (`src/team_ai/pick.rs`).

Seules les IA de l'équipe, branchées ici et autorisées dans l'espace, sont comparées. Chaque
règle garde celles qui conviennent ; une règle qui n'en garderait aucune est sautée :

1. l'étape a des images à regarder (jointes, maquette à suivre, équipe Design) : les IA qui les
   voient, donc pas Mistral Vibe ;
2. celles qui sont sous leur limite de 5 h et hors de la réserve de la semaine ;
3. celles qui ont un modèle assez capable pour la difficulté de l'étape (`catalog::estimate`) ;
4. celles qui ont au moins 10 points de marge avant leur limite ;
5. le modèle le moins cher qui convient et, à prix égal, la plus grande marge.

Si toutes celles qui conviennent sont à leur limite, l'une d'elles est nommée quand même et la
session ne part pas : la raison est dite, et une autre IA peut être choisie à la main.

L'IA prévue et sa raison se lisent dans « Mes tâches » et dans le détail de l'étape, où elle se
change. Le choix est fait au lancement ou à l'ajout dans la file, qui garde ensuite cette IA.
Une session lancée sur tout le projet garde toutes les étapes de l'équipe de son IA : le choix
n'est pas refait à chaque étape.

## Les skills d'une étape

Chaque étape a au plus 3 skills, choisis par l'IA qui trie la demande ou, à défaut, par des
règles simples quand une session prend l'étape (`src/skills/assign.rs`). La session n'a que
ceux-là : la consigne ou la réponse de `update_step` les nomme avec leur raison, et `use_skill`
refuse les autres. La liste change quand la session passe à une autre étape, et un skill retiré
ou éteint entre-temps est refusé aussitôt. Une session lancée sur tout le projet a tous les
skills utilisables du projet tant qu'elle n'a pris aucune étape.

L'interrupteur d'un skill a un seul sens : utilisable ou non dans ce projet, avec la personne comme
en session autonome. Une session lit un skill allumé dans son projet si l'un de ces cas est vrai :

- la personne l'a allumé elle-même dans ce projet : ce que le contrôle a relevé et un auteur
  inconnu lui sont montrés avant, et son clic vaut accord (`consent::switched_on`) ;
- elle a cliqué « Autoriser », dans la boîte de réception ou dans Réglages › Skills ;
- le projet est en Automatique, l'auteur est connu et le contrôle n'a rien relevé.

Un « Non » l'emporte toujours, un danger n'est jamais lu par une IA seule, et l'accord ne donne que
les consignes du skill, jamais ses outils. Un skill allumé avant cette règle, ou allumé pour tous
les projets, attend encore « Autoriser » s'il en a besoin ; sa carte le dit. Les accords donnés avec
l'ancienne case (« quand une IA travaille seule », pour tous les projets et avec les outils) restent
valables : le menu « ⋯ » du skill permet de les retirer.

Dans le détail d'une tâche, la carte « Skills » permet d'en retirer ou d'en ajouter, parmi ceux du
projet. Le choix de la personne n'est alors plus jamais refait, même si la tâche change d'équipe ou
si le projet est en Manuel, jusqu'à « Laisser l'IA choisir ». Il ne donne aucun droit : un skill
qui attend un accord reste refusé tant que la personne ne l'a pas donné.

Les skills vraiment chargés sont comptés, une fois par session et par étape : Réglages › Skills
les ajoute à ses « fois ce mois-ci », et « Session en direct » dit lesquels sont chargés. Une IA
ouverte à la main (Antigravity…) ne reçoit pas `use_skill` : le détail de l'étape le dit.

## Les étapes : la matière première

Le mode autonome ne fait que les étapes du projet : leur qualité décide de celle du travail.
« Suggérer des tâches » (onglet « Tâches » d'un projet) demande à une IA de lire **le code** —
pas seulement le README — et de proposer 4 à 8 étapes, chacune :

- dans un domaine : **Fonctionnalité**, **Technique** (bug probable, fragilité, tests
  manquants, lenteur, duplication) ou **Sécurité** (secrets, entrées non validées, commandes
  shell construites à partir d'entrées, permissions, dépendances) ;
- faisable et vérifiable par une IA seule en une session ;
- précise : elle nomme le fichier, le module ou la fonction concernés.

Sont écartées : les étapes vagues, la doc, les tâches de routine (commit, push, publier) et
ce qui demande un accès ou une décision humaine. Vous cochez celles à garder ; rien n'est
ajouté sans votre clic. Le texte de la consigne est dans `sync::ask_tasks`.

## Les limites

Chaque IA a les siennes, sur son propre abonnement : **Paramètres › Sessions autonomes**,
rubrique « Limites de chaque IA ». Ce qui n'y est pas réglé suit les valeurs communes, au même
endroit (« Pour toutes les sessions »). Avec plusieurs comptes d'une même IA, ces limites
s'appliquent à chaque compte séparément : une session est comparée aux chiffres du compte sur
lequel elle tourne, et un compte arrivé à sa limite n'arrête pas les sessions d'un autre.

| Réglage | Par défaut | Effet |
|---|---|---|
| Limite globale | 60 % | part de la fenêtre de 5 h de l'abonnement, tous projets confondus |
| Réserve minimum | 5 % | part de la semaine gardée pour vous, demandée une fois en tête de Paramètres › Sessions autonomes : les sessions s'arrêtent avant de l'entamer |
| Arrêt à | usage actuel + 20 % | plafond de la fenêtre de 5 h propre à chaque projet, dans ses réglages de lancement ; jamais au-delà de la limite globale |
| Échanges au plus par session | 50 | nombre de tours d'une session (`--max-turns`) |
| Enregistrements autorisés (commits) | non | l'IA peut faire des commits sur sa branche ; Orchestra envoie la branche sur GitHub après chaque tour et en fin de session |
| Rapport du jour | 19 h | heure du bilan de la journée, dès qu'une session a fini dans la journée (même un seul projet, même si d'autres sessions tournent encore) |

L'utilisation est relevée par la ligne d'état de Claude Code (`orchestra statusline`, voir
`src/usage.rs`). Si elle ne peut pas être mesurée, la session s'arrête par prudence.

Claude Code ne donne ses chiffres qu'après une réponse. Le tableau de bord, « Sessions IA » et
« Mes tâches » disent donc la même chose (`src/app/orch_ui/measure.rs`) :

| Ce qui s'affiche | Quand |
|---|---|
| Pas encore utilisé | aucune fenêtre en cours, aucune session |
| Mesure en cours… | une session est lancée, Claude n'a pas encore répondu |
| le chiffre | dès qu'il est lu |
| une alerte, avec la dernière valeur connue et son âge | Claude a répondu et aucun chiffre n'arrive depuis 2 minutes |

« Réparer » vérifie que la ligne d'état de Claude Code mène à Orchestra et propose de la
rebrancher ; « Masquer pour aujourd'hui » vaut pour ce compte, jusqu'à minuit. Cet affichage ne
change rien aux arrêts : plafonds et arrêt faute de mesure suivent leurs propres règles.

## La reprise automatique

Une session arrêtée par la limite globale, la réserve de la semaine ou **la limite de
l'abonnement elle-même** (le message « usage limit reached » / « You've hit your limit ·
resets 3pm » de Claude Code, lu dans le fichier de session ou à l'écran) repart seule, avec
la même mission, une minute après la remise à zéro du quota — si « Reprise automatique » est
cochée dans les réglages. L'heure de remise à zéro est lue dans le message de Claude Code
(`auto::limit_reset`), sinon dans les chiffres de la ligne d'état ; inconnue, Orchestra
réessaie dans une heure.

Avec plusieurs comptes d'une même IA, elle repart **sur le compte qui a été arrêté, jamais sur
un autre** (`resumes_on_its_account`). Si vous avez choisi un autre compte pour le projet
entre-temps, elle ne repart pas seule : sa carte et la boîte de réception le disent, et c'est à
vous de la relancer.

## La veille des failles (CVE)

La veille se règle **projet par projet**, dans l'onglet « Code » du projet :

1. Ouvrez le projet (barre latérale → Projets, puis le projet).
2. Ouvrez l'onglet **« Code »**, puis **« Failles »**, à côté de « Versions » et de
   « Relecture ». L'onglet n'apparaît que pour un projet de code (dossier renseigné, dépôt git
   ou type « code » choisi dans les réglages du projet) ; il dit en rouge combien de failles sont
   connues.
3. Cochez **« Veille automatique (une fois par jour) »** en bas de la carte.

Tant qu'Orchestra est ouvert, les dépendances sont alors vérifiées une fois par jour
(`cargo audit` pour `Cargo.lock`, `npm audit` pour `package-lock.json`, à la racine du
dossier ; `cargo install cargo-audit` s'il manque). Une faille élevée ou critique pas encore
traitée ajoute ses étapes « Veille CVE : corriger … » et lance seule une session de
correction sur une branche à part (`orchestra/auto-fix-…`) ; rien n'arrive sur `main` sans
votre fusion. Sans la case cochée, « Vérifier maintenant » lance un contrôle à la main et
« Corriger dans une branche fix » la correction. Le réglage vaut pour cet ordinateur seulement.
