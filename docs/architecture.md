# Architecture

Orchestra est un seul binaire Rust : la fenêtre ([egui](https://github.com/emilk/egui) /
eframe), le serveur MCP (`orchestra mcp`) et les commandes en ligne. Tous lisent et écrivent
le même fichier `workspace.json` ; la fenêtre le relit quand il change sur le disque (une IA
vient d'écrire par MCP, une synchronisation est passée).

```text
            ┌──────────────┐     stdio (JSON-RPC)    ┌──────────────┐
  IA  ◀────▶│ orchestra mcp│────────┐                │  la fenêtre  │
            └──────────────┘        ▼                └──────┬───────┘
                              workspace.json ◀──────────────┘
                                    ▲
                 en direct ───┘   (collab.rs, live.rs)
```

## Les données — `model.rs`, `project.rs`, `store.rs`

- Un **espace de travail** (`Workspace`) = des pages imbriquées (`parent`), chacune faite de
  blocs ordonnés, avec au plus une base de données.
- Une page peut porter un **projet** (`Page::project`, voir `project.rs`) : dossier du code,
  statut, état des lieux (`done` / `in_progress` / `blockers`), étapes, sessions liées. Un
  projet se sauve, se synchronise et s'exporte comme n'importe quelle page.
- `project/groups.rs` : une demande découpée en sous-tâches (`Project::groups`). Une sous-tâche est
  une étape qui nomme son groupe (`Step::group_id`) et celles à finir avant elle (`Step::after`) ;
  le groupe n'est pas une étape. Un groupe ou une sous-tâche inconnus, et un ordre en boucle, sont
  ignorés. Tant que celles d'avant ne sont pas finies (`Project::waiting_on`), aucune session ne la
  prend ; la dernière finie du groupe attend la fusion (`Project::finish_subtask`), et la boîte de
  réception dit quelle équipe prend le relais (`Workspace::notify_relays`, `teams.rs`). Une étape
  sans groupe est finie dès que son équipe l'a finie (`teams::finish`) ; renvoyée par la Sécurité
  puis refaite, elle attend la fusion. `Project::team_route`, l'ancien parcours commun à toutes les
  étapes, n'est plus suivi : il est gardé pour les étapes qui l'avaient fait. Une nouvelle
  fonctionnalité dont on débat d'abord est un groupe sans sous-tâche (`Project::debated`), qui garde
  la proposition de l'IA (`TaskGroup::plan`) jusqu'à l'ajout de ses sous-tâches. Débat accepté :
  l'IA refait le découpage avec la synthèse (`GroupPlan::decided`), à valider ; abandonné : le
  groupe est fermé (`TaskGroup::closed`, `Project::dropped`) et peut être rouvert.
- La **boîte de réception** (`Workspace::inbox`) et les **sessions autonomes**
  (`Workspace::runs`) vivent aussi dans l'espace de travail.
- `debate.rs` : les débats sur une proposition (`Workspace::debates`) : deux rôles opposés, leurs
  arguments tour par tour, la synthèse, la décision, et la fusion de deux copies ; `debate/ask.rs` :
  ce qui est demandé aux IA d'un débat et la lecture de la synthèse ; `debate/start.rs` : d'où vient
  un débat (une idée de la base « Idées de fonctionnalités », reconnue à son nom, une question de la
  boîte de réception, une nouvelle tâche, ou « /débat » dans la discussion) et le statut de l'idée, qui suit la décision ;
  `debate/share.rs` : leur partage entre les membres d'un espace d'équipe
- `changes.rs` : ce qu'une session a changé dans sa copie, fichier par fichier et ligne par ligne ;
  `changes/comments.rs` : les commentaires de la personne sur ces lignes
  (`Workspace::diff_comments`), qui retrouvent leur ligne quand l'IA modifie encore le fichier ;
  « Envoyer à … » les donne à l'IA en un seul message, tout de suite pendant un tour, sinon avec
  la consigne du tour suivant (`Tick::comments_note`), et l'IA répond avec `resolve_comment`
- `mockups.rs` : les maquettes livrées par l'équipe Design (images et fiches) : contrôle, copie dans
  le dossier de l'espace, consigne donnée à la session
- `compare.rs` : la comparaison de l'écran réalisé à la maquette choisie, par l'équipe Tests :
  consigne, contrôle, captures gardées dans le dossier de l'espace ; `project/compared.rs` : ce qui
  en reste avec l'étape
- `task_images.rs` : les images jointes à une tâche : contrôle, copie dans `task-images/` du dossier
  de l'espace, remise à la session, effacement ; `project/images.rs` : leurs noms, gardés avec
  l'étape ; `app/projects/task_pictures.rs` : les joindre et les voir
- `store.rs` : emplacement des données (`$ORCHESTRA_DIR`), chargement, enregistrement
  atomique, export / import Markdown.
- `data_folder.rs` : le dossier des données choisi dans les réglages, appliqué au lancement
  de la fenêtre (copie dans un dossier vide ; l'ancien n'est jamais effacé). Il attend le
  lancement suivant tant qu'une autre fenêtre est ouverte.

## Plusieurs fenêtres — `windows.rs`, `app/windows_ui.rs`

Chaque fenêtre est un programme Orchestra à part, sur son propre espace
(`orchestra ouvrir --espace <id>`, lancé par « Ouvrir dans une nouvelle fenêtre »).

- Une fenêtre tient `window.lock` dans le dossier de l'espace qu'elle montre : un espace n'est
  ouvert qu'une fois. Redemandé, sa fenêtre passe devant (`window.front`).
- La première ouverte tient aussi `main-window.lock` : elle seule fait tourner le bot de
  messagerie, le direct, le serveur d'espace, la recherche de mise à jour, le branchement des IA et
  le ménage des copies de travail. Quand elle se ferme, une autre prend le relais.
- Une fenêtre ouverte à côté ne change ni l'espace ni les terminaux qui reviennent au prochain
  lancement.
- `espaces.json` se change avec `space::edit`, et les petits fichiers communs sous
  `store::lock_file` : relire, changer, écrire, sans qu'un autre programme passe au milieu.
- Les réglages de la personne vivent dans `Mon espace`. Chaque fenêtre y écrit ce qu'elle a changé
  et reprend ce que les autres ont changé, réglage par réglage (`store::merge_settings`).
- La file de lancement, les conversations et l'historique sont propres à chaque espace. Les limites
  des abonnements portent sur l'utilisation réelle du compte, donc elles valent pour toutes les
  fenêtres ensemble.

## La fenêtre — `app.rs` et `app/`

`app.rs` tient l'état (`NotesApp`), la boucle par image et l'éditeur de blocs. Le reste est
découpé par zone :

| Module | Rôle |
|---|---|
| `app/space_rail.rs`, `app/nav_column.rs` | à gauche de la fenêtre : la barre des espaces, puis la colonne de navigation |
| `app/design_team.rs` | l'écran qui prépare l'équipe Design : apps de dessin, IA, skills, nombre de maquettes (`Team::mockups`) |
| `app/mockup_choice.rs` | le choix d'une maquette : l'écran qui les compare, sa forme courte dans la boîte de réception, et ce que chaque clic change dans le projet ; `mockup_choice/made.rs` : la maquette et l'écran réalisé côte à côte, avant la fusion |
| `app/chrome.rs` | bande du haut (Retour, Suivant), en-tête de page |
| `app/places.rs` | l'historique des écrans, l'écran rouvert au démarrage |
| `app/morning.rs` | l'accueil, « Tableau du matin » ; son champ pour demander à l'IA est dessiné par `app/ask_ui.rs` (`card`) |
| `app/projects.rs`, `app/projects/` | « Projets » (`choice.rs`), la page d'un projet et ses onglets : « Tâches », dont les terminées (`finished_tasks.rs`), et « Code », qui réunit Versions, Failles et Relecture (`code_tab.rs`) ; ses réglages (`settings_panel.rs`), où sont ses membres et ses skills (`settings_panel/people.rs`) |
| `app/ai_fill.rs` | « Remplir avec l'IA », « Suggérer des étapes », texte → étapes |
| `app/ai_ui.rs` | les IA installées / branchées, l'utilisation de l'abonnement |
| `app/accounts_ui.rs` | les comptes ajoutés à une IA, dans Paramètres › IA : ajout, connexion, compte par défaut ; le compte d'un projet, dans son menu « … » |
| `app/orch_ui.rs`, `app/orch_ui/` | « Sessions IA » (`board.rs`), « Session en direct » (`board/follow.rs`) et la boîte de réception (`inbox/`) |
| `app/versions.rs` | enregistrer, envoyer, publier, état des Actions GitHub |
| `app/notices.rs` | messages de l'application : boîte de réception et fenêtres d'erreur |
| `app/dock.rs` | le nombre sur l'icône de l'app, sur Mac : ce qui est « À traiter » |
| `app/term_ui.rs` | le terminal intégré (dock en bas) |
| `app/settings.rs`, `app/settings/` | l'écran des réglages, un fichier par onglet |
| `app/skills_ui.rs`, `app/skills_ui/` | la section Skills des Réglages, un projet à la fois ; qui choisit les skills d'un projet (`Project::skill_picker`) et la reprise de l'ancien réglage sont dans `skills/picker.rs` |
| `app/ai_bubble.rs` | la bulle IA, en bas à droite des écrans qui n'ont pas leur propre champ pour demander à l'IA |
| `app/search.rs`, `app/slash.rs`, `app/database.rs`, `app/rich.rs` | recherche, menu `/`, bases, texte riche |
| `app/live_ui.rs`, `app/side.rs` | travail en direct, panneau latéral d'une page : discussion du projet, sessions de l'IA lues en direct, ou, hors d'un projet, conversation avec l'IA (`app/conversation.rs`) |
| `app/team_talk.rs` | le volet « Discussion », sur tous les écrans : canaux de l'espace, cartes d'étape, mention d'une IA (demande en lecture seule, réponse publiée dans le canal), `/tâche` |
| `app/debate_ui.rs` | un débat ouvert, en deux colonnes (une par rôle), sa synthèse et ce que la personne en fait ; la liste des débats est un filtre de « Demander à l'IA » (`app/ask_ui/debates.rs`) |
| `app/debate_tasks.rs` | ce qu'un débat tranché fait de la tâche dont il parle : les sous-tâches proposées d'après la synthèse, et le message qui les annonce |
| `app/ask_ui.rs`, `app/ask_ui/` | l'écran « Demander à l'IA » : les conversations de tous les projets et la conversation ouverte ; le même en deuxième onglet de la page d'un projet, sur ce projet seul (`ask_tab`, `AskUi::scope`), dessiné par-dessus la place que `project_panel` lui laisse (`Cx::ask_room`) ; le choix de l'IA et du modèle (`ai.rs`) ; le projet d'une nouvelle question (`Data::target` : choisi à la main, nommé dans le texte, filtre, dernier utilisé, ou aucun) et ce que l'IA lira. Sans projet, ou sans son dossier sur cet ordinateur, l'IA travaille dans un dossier vide, sans outil (`sync/page.rs`). Sous une réponse, les tâches proposées (`proposal.rs`), puis le dessin ou le débat (`onward.rs`). Au-dessus de la liste, deux filtres : « Toutes » (les questions) et « Débats » (`debates.rs` : tous les débats de l'espace, d'où qu'ils viennent, et « Nouveau débat »), rouvert par le lieu enregistré « debates » (`places.rs`) |
| `app/chat_history.rs` | les conversations avec l'IA et ce qu'elles ont donné (`conversations.json`, sur cet ordinateur seulement), les mêmes dans l'écran et dans l'onglet d'un projet ; les demandes et leurs réponses passent par `app/ai_fill.rs` (`ai_tick`), quel que soit l'écran affiché |
| `app/side_chat.rs`, `sync/talk.rs` | la reprise, une seule fois, des anciennes conversations du volet (`conversations/<projet>.json`, laissées telles quelles), et la réponse à une conversation sans session d'IA à reprendre : l'échange est renvoyé avec le message |
| `app/icons.rs` | les icônes, dessinées en traits (pas de police d'icônes) |

Le travail long (appel d'une IA, `git`, téléchargement) tourne dans un fil à part ; la fenêtre
relève le résultat à chaque image dans une fonction `…_tick`.

## Les IA

| Module | Rôle |
|---|---|
| `mcp.rs` | le serveur MCP : outils pages, bases, projets, étapes, `ask_human` |
| `setup.rs` | branchement automatique aux IA trouvées sur la machine |
| `accounts.rs` | plusieurs comptes par IA, un dossier de configuration chacun (voir [ia-et-mcp.md](ia-et-mcp.md#plusieurs-comptes-par-ia)) |
| `sync.rs` | appels « sans tête » à Claude Code / Codex, en lecture seule : état des lieux, étapes proposées, regard extérieur |
| `sync/openai.rs`, `sync/brief.rs` | un modèle compatible OpenAI (Ollama, Mistral…) et le résumé du projet qu'il reçoit, faute d'outils |
| `auto.rs`, `auto/` | le mode autonome (voir [mode-autonome.md](mode-autonome.md)) : les IA et leurs commandes, puis un fichier par partie (`rules`, `copies`, `reader`, `prompts`, `limits`, `report`, `dates`) |
| `preflight.rs`, `preflight/known.rs` | le contrôle de sécurité au début d'une session, et les points déjà signalés ou acceptés, par projet (`security-known.json`, sur cet ordinateur seulement, avec une empreinte et jamais la ligne) |
| `attention.rs` | « À traiter » : la règle qui dit quels messages attendent une action de la personne (voir [notifications.md](notifications.md)) ; `app/orch_ui/inbox/settle.rs` voit ceux qui se règlent ailleurs |
| `activity.rs` | « Activité » : une ligne par session, et ce qui en est effacé (30 jours, 500 messages) ; `app/orch_ui/inbox/story.rs` dessine la ligne et le déroulé d'une session |
| `start_asks.rs` | ce que le début d'une session demande dans la boîte de réception (module « Apps Craft », skills d'équipe à autoriser), la proposition unique des apps de l'équipe Design, et ce qui a déjà été dit ou refusé (`start-asks.json`, sur cet ordinateur seulement) |
| `skills/assign.rs` | les skills d'une tâche (3 au plus, avec leur raison), choisis par l'IA, par des règles ou par la personne, et ce qui en est dit à la session qui la prend |
| `skills/shelf.rs` | où en est chaque skill pour les sessions d'un projet (utilisable, attend un accord, plus sûr…), montré dans le détail d'une tâche (`app/projects/task_skills.rs`) |
| `skills/consent.rs` | « Autoriser le skill … ? » : ce qui a été demandé et répondu pour chaque projet, un skill allumé par la personne valant accord (`skill-consents.json`, sur cet ordinateur seulement ; seuls les clics de la personne y répondent) |
| `skills/loads.rs` | les skills vraiment chargés par les sessions autonomes (`skill-loads.jsonl`, sur cet ordinateur seulement) |
| `sessions.rs` | lecture en direct des fichiers de session de Claude Code et Codex |
| `usage.rs` | utilisation de l'abonnement Claude, via la ligne d'état |
| `terminal.rs` | pseudo-terminal (portable-pty + vt100) |

## Le reste

| Module | Rôle |
|---|---|
| `docs.rs` | README, `docs/`, `CLAUDE.md`, CHANGELOG d'un projet repris en pages, tenus à jour |
| `templates.rs` | les modèles de projet (code, étudiant, équipe, événement) : modules et pages de départ |
| `git.rs` | `git` et `gh` de la personne ; l'application ne manipule jamais de jeton |
| `git/owner.rs` | à qui appartient un nouveau dépôt GitHub : le compte personnel ou une de ses organisations |
| `git/account.rs` | le compte GitHub de chaque projet : dossier de réglages `gh`, réglages git, accès avant un envoi |
| `collab.rs` | fusion de copies de l'espace, page par page puis bloc par bloc |
| `live.rs`, `secure.rs` | travail en direct sur TCP, chiffré (SPAKE2 + ChaCha20-Poly1305) |
| `update.rs` | mise à jour automatique depuis les publications GitHub |
| `i18n.rs` | `tr!` / `trf!` : chaque texte en français et en anglais |
| `shot.rs` | aide au développement : la fenêtre s'enregistre en image (`ORCHESTRA_SHOT`) |

## Conventions

- Chaque texte visible passe par `crate::tr!("français", "english")` (ou `trf!` avec des
  arguments).
- Les messages pour la personne passent par `self.ack`, `self.info` ou `self.fail`
  (voir [notifications.md](notifications.md)), jamais par une barre d'état.
- Pas de symbole Unicode décoratif dans les boutons : une icône de `app/icons.rs`, ou rien.
