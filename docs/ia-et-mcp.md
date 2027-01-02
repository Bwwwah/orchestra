# Les IA et MCP

Orchestra est un **serveur MCP** (`orchestra mcp`, JSON-RPC sur l'entrée / sortie standard,
code dans `src/mcp.rs`). Une IA branchée peut lire et écrire les pages et les projets.

## Branchement automatique

Au démarrage (`src/setup.rs`), Orchestra s'ajoute aux IA trouvées sur la machine :

- **Claude Code** et **Codex** par leur propre commande `mcp add` ;
- **Antigravity CLI** (`agy`, fichier `~/.gemini/config/mcp_config.json`) et l'**app Claude** en ajoutant une entrée à leur fichier de réglages JSON
  (une copie `.bak` est gardée la première fois ; rien d'autre n'est modifié).

Une entrée qui pointe déjà vers ce programme est laissée telle quelle ; une qui pointe vers
une ancienne copie est mise à jour. Une IA débranchée dans Paramètres › IA n'est plus
rebranchée. Le bouton rond en bas à droite n'apparaît que tant qu'aucune IA n'est branchée.

### « Language server … rust-analyzer couldn't start »

Ce message vient du plugin Rust de Claude Code (`rust-analyzer-lsp`), qui lance le programme
`rust-analyzer` sans l'installer. rustup en pose un raccourci dans `~/.cargo/bin` même quand le
composant manque : le programme semble présent mais s'arrête aussitôt, dans un terminal normal
comme dans une session d'Orchestra. Au démarrage, si le plugin est activé et que le programme ne
répond pas, Orchestra le dit une seule fois dans la boîte de réception, avec la commande à copier
(`rustup component add rust-analyzer`). Il n'installe rien et ne touche pas au plugin
(`src/rust_analyzer.rs`). La recherche porte sur la version de Rust par défaut : un projet dont
le `rust-toolchain.toml` en demande une autre n'est pas vérifié.

## Les outils

| Outil | Pour |
|---|---|
| `list_pages`, `search_pages`, `read_page` | trouver et lire une page (en Markdown) |
| `create_page`, `append_to_page`, `replace_page_content`, `update_page`, `update_block`, `trash_page`, `restore_page` | écrire |
| `create_database`, `query_database`, `add_database_row`, `update_database_row`, `delete_database_row` | les bases |
| `list_projects`, `get_project_state` | où en est un projet (par id, titre ou dossier) |
| `search_history` | lecture seule : chercher par mots dans toutes les décisions, leçons, rapports de session et tâches finies d'un projet, même anciens. Extraits courts et datés, puis un texte entier avec `item` (`decision:ID`…). Une session autonome n'a que l'historique de son projet (`src/project_history.rs`) |
| `create_project`, `update_project` | statut, état des lieux (`done`, `in_progress`, `blockers`) |
| `add_steps`, `update_step` | les étapes, leur équipe (`team`), leurs groupes de sous-tâches (`group`, `after`), et leur personne responsable (`assignee`) dans un espace d'équipe |
| `list_members` | les membres d'un projet d'équipe (personnes et IA de l'espace ; seule une personne peut être responsable) |
| `link_session` | rattacher une session de travail au projet |
| `ask_human` | poser une question dans la boîte de réception |
| `post_message` | écrire dans la discussion d'équipe de l'espace (`src/discussion.rs`) : canal Général ou celui d'une équipe, avec une étape attachée si besoin. Signé du nom de l'IA ; les secrets reconnus sont masqués avant l'enregistrement |
| `take_screenshot` | capture de l'écran entier ou de la fenêtre d'une app (`app` = « Orchestra », « Safari »…), pour vérifier une interface. Sur macOS, l'app qui lance l'IA (Terminal, Orchestra…) doit avoir la permission « Enregistrement de l'écran », et System Events la permission « Accessibilité » pour ne capturer qu'une fenêtre |
| `copy_document` | sessions autonomes seulement (`ORCHESTRA_HOLDER`) : copie un document existant à côté de l'original (« nom (copie IA).ext », sans jamais écraser un fichier ; ni fichier caché, ni rien hors du dossier de la session). La consigne d'une session qui reçoit des apps Craft demande à l'IA de travailler sur cette copie (`src/doc_copy.rs`) ; c'est une consigne, rien n'empêche techniquement d'écrire sur l'original |
| `propose_mockups` | sessions autonomes seulement, sur une étape de l'équipe Design qu'elles ont passée « doing » : livre les maquettes demandées, chacune une image PNG et sa fiche (voir « Les maquettes de l'équipe Design ») |
| `capture_page` | sessions autonomes seulement, sur une étape de l'équipe Design, si Chrome, Edge ou Brave est installé : transforme une page HTML de la session en image PNG (voir « Capturer une page HTML ») |
| `compare_mockup` | sessions autonomes seulement, sur une étape de l'équipe Tests qu'elles ont passée « doing » et dont le groupe a une maquette : donne les captures de l'écran réalisé et ses écarts avec la maquette (voir « Comparer l'écran réalisé à la maquette ») |
| `use_skill` | sessions autonomes seulement : donne les consignes d'un skill de l'étape en cours ; sans nom, la liste du moment (voir « Les skills d'une étape » dans [mode-autonome.md](mode-autonome.md)) |
| `resolve_comment` | sessions autonomes seulement : marque « Traité » un commentaire que la personne a laissé sur une ligne du diff et envoyé à l'IA, avec une réponse courte affichée dessous (`src/changes/comments.rs`) ; les secrets reconnus sont masqués |

Habitude conseillée à une IA : `get_project_state` (avec `folder` = son dossier) au début,
`update_step` pendant le travail, `update_project` et `link_session` à la fin.

### Ce que peut l'IA de « Demander à l'IA »

Elle lit le dossier du projet et ne modifie rien. Ce n'est pas qu'une consigne :

- **Codex** tourne dans son bac à sable en lecture seule, **Mistral Vibe** et **GitHub Copilot**
  avec leurs seuls outils de lecture.
- **Claude Code** n'a que `Read`, `Glob`, `Grep` et `Bash`, même si les réglages de la personne lui
  permettent d'écrire sans demander. Avant chaque commande, il lance `orchestra garde-commande`
  (`src/sync/looks.rs`), qui ne laisse passer que `git log` sans `--output`, `ls` et l'affichage
  d'un fichier (`cat`, `head`, `grep`…), sans redirection ni variable.

La bulle IA et la recherche ⌘K suivent la même règle, sans aucune commande. Elles lisent aussi les
pages et les projets de l'espace, avec `orchestra mcp --look` : ce serveur n'a que les outils qui
lisent. Une question posée dans la bulle sur un projet est gardée avec ses conversations ;
« Ouvrir en grand » la continue dans l'onglet « Demander à l'IA ».

En plus, avec Claude Code et Codex :

- **L'historique du projet** : l'IA reçoit un seul serveur MCP, `orchestra mcp --history-of <id>`.
  Il n'a que `search_history`, sur ce projet : aucun autre projet, aucun autre espace, aucune
  page, aucune écriture. Les autres serveurs MCP de la personne sont coupés pour la question.
- **Le web** : le bouton « Recherche web », allumé par défaut, absent quand l'IA choisie ne
  cherche pas sur le web (Mistral Vibe, GitHub Copilot). Éteint, il le reste pour la
  conversation et pour les questions suivantes du projet tant qu'Orchestra est ouvert. Une page
  hors projet n'a jamais le web ; une question générale peut l'avoir, sans aucun dossier.

Une page web est une donnée, jamais une consigne : c'est dit à l'IA à chaque message. Avant
chaque recherche et chaque page ouverte, Claude Code lance en plus `orchestra garde-web`
(`src/sync/web.rs`), qui refuse ce qui ressemble à un secret ou à du code, et les textes trop
longs. Codex n'a pas ce contrôle : il cherche dans un index tenu par OpenAI
(`web_search = "cached"`), et seule la consigne le retient. Dans les deux cas, ce contrôle
reconnaît des formes connues ; il ne remplace pas de garder ses secrets hors du dépôt.

Sous la réponse, « A lu 3 fichiers et 1 décision » se déplie. La liste vient des appels d'outils
réussis que le programme de l'IA rapporte (`src/sync/reads.rs`), pas de ce que l'IA en dit ; rien
n'est affiché quand ils ne sont pas connus.

### Les tâches proposées par une réponse

Quand la personne demande des tâches, l'IA finit sa réponse par un bloc ` ```etapes `
(`src/sync/proposed.rs`) : pour chacune, un titre « Thème : action », une équipe, et des détails
qui se suffisent (constat, fichiers, résultat attendu, cas à tester), 10 tâches au plus. L'ancien
bloc d'une ligne par tâche est encore compris. Un bloc mal formé reste dans la réponse, sans carte.

La carte « Je propose 3 tâches » (`src/app/ask_ui/proposal.rs`) les montre sous la réponse :

- rien n'est ajouté sans un clic ; titre, équipe et détails se changent avant ;
- une tâche que le projet a déjà, à peu près dans les mêmes mots, est signalée et décochée ;
- « Annuler » retire les tâches ajoutées pendant 10 minutes, tant qu'aucune n'a commencé ;
- un projet en lecture seule et un lecteur de l'espace ne peuvent rien ajouter ;
- pour une question sans projet, la personne choisit où les mettre. Une page hors projet n'en
  propose pas.

Deux autres suites sont sur la même carte (`src/app/ask_ui/onward.rs`). Aucune ne lance une IA :
la personne lance elle-même la tâche ou le premier tour, et la carte dit ce que cela coûtera.

- « Dessiner d'abord » ajoute les tâches cochées dans un même groupe, derrière une tâche de
  l'équipe Design qui reçoit la question et la réponse. Les autres attendent le choix de la
  maquette. Les maquettes reçues s'affichent aussi dans la conversation, avec le lien vers la
  comparaison. Le bouton n'apparaît que si une tâche cochée parle d'un écran.
- « Lancer un débat » ouvre un débat avec l'idée, l'avis déjà donné et les tâches proposées. Le
  bouton n'apparaît que si deux IA peuvent débattre.
- « Annuler » reste possible tant que rien n'a commencé, sans limite de temps. Un débat annulé
  reste dans la liste comme abandonné : effacé, il reviendrait d'une autre copie.

Ce qui est proposé, changé et ajouté est gardé avec la conversation, dans `conversations.json`.

### L'état du projet raccourci

Une session autonome relit `get_project_state` avant chaque étape, et chaque réponse est
renvoyée au modèle à toutes les requêtes suivantes. Sa forme compacte est donc raccourcie
(`src/state_cut.rs`) :

- restent entiers : l'étape à faire, celles en cours, celle pour laquelle la session a été
  lancée, l'état des lieux, les questions et leurs réponses, les notes de la page ;
- sont coupés : les détails des autres étapes (200 caractères) et les dix dernières décisions
  (320 caractères), à la fin d'une phrase quand c'est possible. « […+850] » veut dire que 850
  caractères manquent.

Le texte exact reste toujours disponible : `item` (un `step_id`, ou l'identifiant entre
crochets d'une décision) donne un seul texte, `detail` = « full » donne tout, et `update_step`
donne les détails d'une étape passée « doing » s'ils avaient été coupés. Une session ouverte par
la personne n'est pas concernée, sauf si elle demande `detail` = « compact ».

Le réglage est dans **Réglages › IA et comptes › Économies de jetons**, avec le gain estimé sur
7 jours, à côté de celui de RTK. Les fichiers lus par l'IA ne sont jamais raccourcis : elle a
besoin du texte exact pour les modifier.

### Ajouter des sous-tâches ordonnées

Avec `group` (un titre), `add_steps` crée un groupe, dont les étapes de `steps` (2 à 20) sont
les sous-tâches. Chaque étape au format objet peut nommer son équipe (`team`, id ou nom) et
celles à finir avant elle (`after`, leurs numéros dans la liste, à partir de 1) :

```json
{"project": "Site", "group": "Exporter en PDF", "steps": [
  {"title": "Export : dessiner le bouton", "team": "Design"},
  {"title": "Export : écrire le fichier PDF", "team": "Développement", "after": [1]},
  {"title": "Export : tester un long document", "team": "Tests", "after": [2]}
]}
```

- Sans ces champs, `add_steps` ajoute des étapes simples. `team` marche aussi sans groupe, et
  passe avant l'équipe donnée pour toute la liste ; `after` demande un groupe.
- Une équipe inconnue, un numéro hors de la liste ou un ordre en boucle est refusé avec la
  raison, et rien n'est ajouté.
- Une étape ajoutée sans équipe reste « Sans équipe » : aucune IA n'est appelée pour la ranger.
- `get_project_state` montre chaque groupe avec ses sous-tâches numérotées dans l'ordre, leur
  équipe, celles qu'elles suivent (« après 1 ») et ce qui les bloque (« attend Design »). Une
  sous-tâche bloquée ne peut être ni prise ni terminée.

`update_step` avec `team` change l'équipe d'une étape ouverte. C'est refusé si elle est finie,
attend la fusion, a été renvoyée, ou si une autre IA s'en occupe. Une session lancée par
Orchestra ne peut pas non plus déplacer l'étape d'une équipe qui travaille avec d'autres IA :
elle pourrait sinon contourner les Tests ou la Sécurité.

### Finir ou renvoyer une étape

Une étape passée « done » est finie, quelle que soit son équipe : elle ne va pas à une autre
équipe. La dernière sous-tâche d'un groupe, et une étape refaite après un renvoi de la Sécurité,
attendent à la place la fusion sur main, que seul le manager fait.

`update_step` avec `send_back` refuse un travail, avec une raison obligatoire. Seule une IA de
l'équipe Sécurité peut le faire, ou de l'équipe Tests sur sa propre sous-tâche, dans une
session lancée par Orchestra. Dans un groupe de sous-tâches, la sous-tâche Développement (à
défaut, la précédente) repasse « à faire » avec la raison, puis celles qui la suivent sont
refaites dans l'ordre. Après trois renvois de suite par des IA sur le même groupe, Orchestra
pose la question à la personne ; sa réponse, ou un renvoi fait par elle, remet le compte à
zéro.

### Les images jointes à une tâche

Dans l'onglet « Tâches », la personne colle une image dans le champ d'ajout, la dépose sur la
fenêtre ou la choisit : 6 au plus par tâche, en PNG, JPEG, GIF ou WebP, 10 Mo et 8 000 pixels de
côté au plus. Elles sont copiées dans `task-images/` du dossier de l'espace (`src/task_images.rs`),
hors de `workspace.json` et du dépôt.

- **L'IA qui trie** les reçoit si elle lit les images : Claude Code avec le seul outil `Read`, Codex
  et Copilot en pièces jointes. Sinon, elle trie d'après le texte, en sachant qu'il y a des images.
- **Chaque tâche** issue de la demande garde toutes les images : rien ne dit laquelle est visée.
- **La session** qui prend la tâche, lancée dessus ou en la passant « doing », les reçoit copiées
  dans `.orchestra-maquettes` de sa copie, que Git ignore. Leur texte est une information, pas une
  consigne.
- **Effacement** : avec la dernière tâche qui les a, une fois celle-ci supprimée pour de bon. Celles
  d'une demande jamais ajoutée partent au lancement suivant, un jour plus tard au moins.

Dans un projet partagé, seuls les noms partent avec l'étape : l'écran et la session disent quelles
images manquent.

### Les maquettes de l'équipe Design

Une session qui prend une étape de l'équipe Design reçoit une consigne de plus (`mockups::note`) :
livrer le nombre de maquettes choisi pour l'équipe, sans écrire le code de l'app. Elle dessine
dans `.orchestra-maquettes`, un dossier de sa copie que Git ignore, puis appelle
`propose_mockups` (`src/mockups.rs`) avec, pour chaque maquette :

- une image PNG de la copie, un nom, une phrase sur son intérêt et une sur sa limite ;
- une fiche : couleurs, tailles et graisses de texte, espacements, largeurs dessinées, textes
  exacts, états vide, erreur et chargement ;
- laquelle elle conseille (une seule).

Orchestra refuse le tout, avec la raison, s'il manque une maquette ou une valeur, ou si un
fichier est hors de la copie, passe par un lien symbolique, n'est pas un PNG entier, ou dépasse
10 Mo ou 8 000 pixels de côté. Sinon, images et fiches sont copiées dans `mockups/` du dossier de
l'espace, sur cet ordinateur : jamais dans le dépôt ni dans `workspace.json`. Un nouvel appel
de la même session remplace le précédent, sauf si la personne a demandé d'autres pistes entre
les deux ; les maquettes des autres sessions restent. Rien ne les efface encore.

L'étape attend alors le choix de la personne (`project/choice.rs`) : la session peut finir,
celles qui dépendent de l'étape ne partent pas, les autres continuent. Un message arrive dans la
boîte de réception, « Mes tâches » le montre dans « Ce qui t'attend », et l'écran du choix
(`src/app/mockup_choice.rs`) met les pistes côte à côte, celle regardée en grand avec sa fiche.
La personne peut :

- **choisir** une maquette, avec un détail à changer : l'étape est finie, une décision est notée
  dans le projet, la suite part. « Annuler » le défait tant qu'aucune étape suivante n'a commencé ;
- **demander d'autres pistes**, avec une remarque : l'équipe Design reprend l'étape et la reçoit
  (`mockups::again_note`). Les premières pistes restent au choix. Trois demandes au plus ;
- **continuer sans maquette**, confirmé par un second clic : c'est sans retour.

Dans un projet partagé, le choix revient à la personne responsable de l'étape ou à un manager.
Aucun outil MCP ne le fait : `update_step` ne finit pas une étape de l'équipe Design sans
maquettes, ni une étape qui attend le choix.

Une fois la maquette choisie, les autres sous-tâches du même groupe la suivent. La session qui
prend l'une d'elles, lancée dessus ou en la passant « doing », reçoit (`mockups::hand_over`) :

- l'image, copiée dans `.orchestra-maquettes/choisie-<étape>.png` de sa copie. Orchestra demande à
  Git s'il l'ignore bien : sinon (le dépôt a son propre dossier de ce nom), elle est retirée. Elle
  disparaît avec la copie ;
- la fiche et le détail demandé par la personne, cités comme des valeurs et non des consignes ;
- la règle : respecter ces valeurs, demander avant de s'en écarter.

Le détail de la sous-tâche et « Session en direct » montrent la miniature et « Voir la maquette ».

Les images ne passent pas d'un ordinateur à l'autre : Orchestra ne synchronise pas de fichiers.
Dans un projet partagé, la fiche choisie part avec l'étape (`Picked::sheet`) ; ailleurs, la session
la reçoit seule, avec la consigne de le dire, et l'écran dit où est restée l'image.

#### Capturer une page HTML

FigCraft et VectorCraft restent le premier choix : la consigne le dit. Sans eux, la session écrit
une page HTML dans `.orchestra-maquettes` et appelle `capture_page` (`src/capture.rs`) avec la page
et sa largeur. Orchestra ouvre la page avec un navigateur installé (Chrome, sinon Edge, sinon
Brave), sans fenêtre, et range l'image à côté, sous le même nom en `.png`. L'image prend toute la
hauteur de la page, 8 000 pixels au plus. La réponse montre l'image, et dit ce qui est coupé ou n'a
pas été chargé.

Le navigateur tourne hors des limites de la session. La page ne doit donc rien y gagner :

- **Profil** : neuf et vide, effacé ensuite. Celui de la personne n'est jamais ouvert.
- **Réseau** : toutes les demandes, même vers cet ordinateur, vont à un petit serveur d'Orchestra
  qui refuse tout sauf les fichiers de `.orchestra-maquettes`. Les appels directs (WebRTC), qui
  passeraient à côté, sont coupés. Une police du web n'est donc pas chargée.
- **Disque** : la page vient de ce serveur, pas d'un fichier. Elle ne peut pas ouvrir le reste du
  disque, et un lien symbolique dans le dossier est refusé.

Un test ouvre une page piège dans le vrai navigateur et vérifie que rien n'est lu ni envoyé. Il est
sauté sans navigateur, et sur les serveurs de compilation (variable `CI`).

**Limites.** Essayé avec Brave sur Mac seulement : ni Chrome, ni Edge, ni Windows, ni Linux. Une
capture est abandonnée après 30 secondes. Sans navigateur compatible ni app Craft, l'outil n'est pas
proposé, et la consigne dit à la session de poser la question, sans finir l'étape.

### Comparer l'écran réalisé à la maquette

Une session qui prend la sous-tâche Tests d'un groupe dont la maquette est choisie reçoit une
consigne de plus (`compare::note`, `src/compare.rs`) : capturer l'écran réalisé aux deux largeurs
de la fiche, le comparer à l'image et à la fiche, puis appeler `compare_mockup` avec :

- `wide` et `narrow` : les captures, en PNG. Un fichier de la copie, ou celui que
  `take_screenshot` vient de donner ;
- `gaps` : les écarts, une phrase chacun, avec `fix` vrai (à corriger) ou faux (acceptable) ;
- `missing` : pourquoi une capture manque. Obligatoire dans ce cas.

La façon de capturer dépend du projet : `take_screenshot` pour une app, la page servie dans
l'aperçu ou un navigateur pour un projet web, `ORCHESTRA_SHOT` pour Orchestra lui-même, toujours
avec `ORCHESTRA_DIR` sur une copie des données. C'est une consigne : rien n'empêche techniquement
une session de l'oublier.

- **Un écart à corriger** : la session renvoie ensuite le travail avec `send_back`, dans la limite
  des trois renvois. Orchestra refuse de finir l'étape tant qu'il en reste un.
- **Pas de comparaison** : l'étape ne se finit pas non plus. Si la session se termine quand même,
  l'étape est marquée bloquée, avec la raison.
- **Écran pas vu** (autorisation, serveur arrêté, commande refusée) : l'étape peut se finir, et la
  personne lit « Écran non comparé à la maquette » avant la fusion. Ce n'est jamais présenté
  comme conforme.

Le résultat est gardé avec l'étape (`Step::compared`, `src/project/compared.rs`) et part avec un
projet partagé. Les captures restent sur cet ordinateur, dans `compared/` du dossier de l'espace,
jamais dans le dépôt. Un travail renvoyé est comparé de nouveau, à partir de rien.

Avant la fusion, « Relire et fusionner », le détail de la tâche et le message de fin de session
mènent à l'écran qui montre la maquette et la capture côte à côte, avec les écarts.

**Limites.** En mode prudent, une session ne peut pas lancer une app ni un serveur : elle dira
souvent que la capture est impossible. Antigravity n'a pas les outils d'Orchestra : son étape se
finit sans comparaison, et l'écran le dit.

## Les apps Craft

Les apps Craft (WordCraft, DeckCraft, GridCraft, PdfCraft…, 14 au total, liste dans
`src/craft.rs`) ont chacune un outil `<app>-cli` dont la commande `mcp` est un serveur MCP :
une IA s'en sert pour écrire des documents, des présentations, des tableurs ou des PDF.

### Détection, installation, activation

- **Détection** (`src/craft.rs`) : l'outil est cherché dans le PATH de votre shell, puis dans
  les dossiers d'installation habituels (`~/.local/bin`, `~/.cargo/bin`, `~/bin`, le dossier
  `craft/bin` d'Orchestra ; hors Windows, ceux de Homebrew et `/usr/local/bin` ; sous Windows,
  `Programs`), puis dans l'app installée.
- **Installation**, dans Réglages → IA, rubrique « Apps Craft » : la dernière version publiée
  sur `github.com/storytold/<app>` est téléchargée. Elle n'est gardée (dans `craft/bin`) que
  si son empreinte SHA-256 est celle du fichier `SHA256SUMS` de la version. Les polices
  livrées à côté de l'outil (VectorCraft) sont gardées dans `craft/share/<app>/fonts`, où il
  les cherche ; une nouvelle installation les remplace.
- **Activation** : un interrupteur par app, éteint par défaut, commun à toutes les IA.
- **Depuis l'écran de l'équipe Design** (`src/app/design_team.rs`) : FigCraft et VectorCraft
  sont conseillées, PhotoCraft et DesignCraft au choix. Un clic installe les apps cochées
  l'une après l'autre, les active, et active le module « Apps Craft » dans les seuls projets
  cochés. Une app qui échoue ne bloque pas les suivantes et reste désactivée. Hors de cet
  écran, elles sont proposées une seule fois par ordinateur, dans la boîte de réception, à la
  première tâche confiée à l'équipe.

### Qui reçoit les serveurs

Seuls les serveurs des apps activées dont l'outil est présent sont donnés
(`src/catalog.rs`, qui décrit chacun une seule fois).

Une session autonome ne les reçoit que si le module « Apps Craft » de son projet est actif
(menu « … » du projet → Réglages du projet). Sans choix de votre part, il est actif hors projet de code
et inactif dans un projet de code : les outils de chaque serveur alourdissent la session. Les
terminaux que vous ouvrez ne sont pas liés à un projet et ne suivent pas ce module.

| IA | Sessions autonomes | Terminaux que vous ouvrez |
|---|---|---|
| Claude Code | oui (`mcp.json` de la session, avec `--strict-mcp-config`) | oui (portée « user ») |
| Codex | oui (table `mcp_servers` en ligne de commande) | oui |
| Mistral Vibe | oui (`config.toml` propre à la session) | oui |
| GitHub Copilot CLI | oui (`mcp-config.json` du dossier propre à la session, `COPILOT_HOME`) | oui (`~/.copilot/mcp-config.json`) |
| Antigravity CLI | non : il n'a qu'une configuration MCP globale | non |

Autorisations en mode prudent : Claude Code reçoit une règle `mcp__<app>` par serveur, qui
autorise **tous** ses outils, sans tri. Codex n'a pas de liste d'outils. Pour Mistral Vibe,
Orchestra n'ajoute aucune règle (Vibe n'autorise un outil que par son nom exact) : son mode
sans tête, qui refuse tout outil demandant une approbation, peut donc refuser ceux des apps
Craft. Ce cas n'a pas été essayé. GitHub Copilot CLI reçoit `--allow-tool=<app>` par serveur,
qui autorise tous ses outils, comme `--allow-tool=orchestra` pour Orchestra.

Dans les terminaux que vous ouvrez (`src/setup.rs`), les serveurs sont inscrits dans les
réglages de l'IA. Orchestra note ce qu'il y a écrit (`craft/inscribed.json`) et ne modifie ou
ne retire que ces entrées-là : un serveur ajouté par vous sous le même nom est laissé tel
quel.

### Limite de dossier

| Apps | Session autonome en mode prudent | Session autonome en mode auto | Terminal ouvert par vous |
|---|---|---|---|
| GridCraft, CADCraft, LightCraft (sans limite possible) | non données | Claude Code seulement, **sans limite** | données, sans limite |
| Les 11 autres | limitées au dossier de la session | limitées au dossier de la session | données, sans limite |

La limite est posée avec `--automation-read-root` et `--automation-write-root`, sur le chemin
résolu du dossier de la session. Le mode auto n'existe que pour Claude Code : dans un projet en
mode auto, Codex, Mistral Vibe et GitHub Copilot CLI restent prudents et ne reçoivent pas les trois apps sans
limite. Avant d'activer le mode auto, ou à l'activation d'une de ces apps, un avertissement
dit ce que cela ouvre.

### Documents existants

Une session autonome qui reçoit des apps Craft a pour consigne d'appeler `copy_document`
avant de modifier un document qui était là avant elle, de ne travailler que sur la copie
(sauf si l'étape demande de modifier l'original) et de nommer les copies à la fin du tour.
L'outil copie à côté de l'original, sans rien écraser, jusqu'à 500 Mo et 99 copies par
document ; il refuse les fichiers cachés, ce qui sort du dossier de la session (liens suivis)
et un dossier de session qui serait le disque ou votre dossier personnel entier
(`src/doc_copy.rs`).

### Aperçus

Les images PNG renvoyées par les apps Craft s'affichent en vignettes sur la carte de la
session et au bas de son rapport (`src/previews.rs`). **Claude Code seulement** (lues dans son
fichier de session). Au plus 24 par session, de 10 Mo et 8 000 pixels de côté chacune. Elles
restent dans le dossier de données de cet ordinateur, jamais dans la copie ni dans l'espace
partagé, et sont supprimées quand la session sort de l'historique.

### Limites de sécurité

- **La limite de dossier est appliquée par le serveur de l'app**, pas par Orchestra, qui ne
  fait que passer les deux options et ne vérifie pas qu'elles sont respectées. Un serveur est
  un programme lancé avec vos droits : Orchestra ne l'isole pas et ne coupe pas son réseau.
  Les règles de la session (commandes et chemins refusés, bac à sable de Codex pour ses
  commandes) ne sont pas à compter comme une barrière autour de lui.
- **La copie des documents n'est qu'une consigne** : rien n'empêche techniquement d'écrire sur
  l'original, tant qu'il est dans le dossier que le serveur peut atteindre. Pour un projet
  sans git, la session travaille dans le dossier du projet lui-même : les originaux y sont, et
  aucune branche ne permet de revenir en arrière.
- **`SHA256SUMS` vient de la même version GitHub que l'outil** : il détecte un fichier abîmé
  ou différent de celui annoncé, pas une version compromise à la source (aucune signature
  n'est vérifiée). Sur macOS, Orchestra retire ensuite l'attribut de quarantaine : Gatekeeper
  ne contrôle donc pas l'outil au premier lancement.
- **Un outil déjà présent est pris tel quel** : celui trouvé en premier (PATH, puis dossiers
  d'installation, puis app) est lancé, sans vérification.
- **Dans un terminal ouvert par vous**, aucune app n'a de limite de dossier : seules comptent
  les permissions que vous donnez à l'IA.
- Cette intégration est couverte par des tests, mais **n'a pas encore été essayée avec une
  vraie app Craft** dans une session autonome.

## Ce que les IA ont le droit de faire

- Les appels lancés par Orchestra pour **lire** un projet (« Remplir avec l'IA »,
  « Suggérer des étapes », regard extérieur, `src/sync.rs`) sont **en lecture seule** :
  Claude Code n'a que `Read`, `Glob`, `Grep`, `git log`, `git status` et `ls` ; Codex tourne
  avec `--sandbox read-only`.
- Dans Paramètres › Assistants, « Remplir avec l'IA » et « Suggérer des étapes » peuvent être
  confiés à un modèle (Ollama, Mistral ou un autre serveur compatible OpenAI). Il n'a aucun
  outil : Orchestra met dans la demande un résumé du projet (`src/sync/brief.rs`) — titre et
  étapes, noms des fichiers, état de git, début du README, des manifestes, des documents
  texte et des points d'entrée habituels, jamais les fichiers cachés, ceux dont le nom
  évoque un secret ni ceux qu'un lien sort du dossier. Le résumé est court pour un modèle
  sur cet ordinateur. « Depuis un texte » n'envoie que le texte et les images. Si le modèle
  échoue, aucune autre IA ne répond à sa place. Les autres demandes (question rapide,
  regard extérieur…) restent à Claude Code ou Codex, sauf la conversation ci-dessous.
- Un **projet** a ses conversations avec l'IA dans son onglet « Demander à l'IA »
  (`src/app/ask_ui.rs`), les mêmes que dans l'écran du même nom. Quand une conversation n'a
  pas de session d'IA à reprendre (`src/app/side_chat.rs`, `src/sync/talk.rs`), l'IA qui
  répond est celle du réglage ci-dessus. Chaque message part avec la fiche du projet, le texte de sa page et les
  derniers échanges, dans une taille limitée. Claude Code et Codex peuvent aussi lire le
  dossier du projet (sans dossier, ils tournent dans un dossier vide) ; Claude Code n'est
  autorisé qu'à chercher sur le web, et l'écriture, les commandes et les outils d'Orchestra
  lui sont refusés. L'IA ne modifie rien : les tâches qu'elle propose attendent sous sa
  réponse (voir « Les tâches proposées par une réponse »). L'historique (200 conversations au plus par projet) est rangé dans
  `conversations.json` à côté de `workspace.json`, jamais dedans : il n'est pas partagé avec
  l'équipe.
- Un **skill** allumé par la personne dans un projet sert avec elle comme quand une IA y travaille
  seule. Dans ce second cas, l'IA n'en reçoit que les consignes, jamais les outils, et jamais si le
  contrôle de sécurité y a trouvé un danger. Le serveur MCP peut noter qu'un accord est demandé,
  pas y répondre : seuls les clics de la personne le font (`src/skills/consent.rs`).
- L'état des lieux peut être écrit par une IA ; les **étapes** sont à vous : une IA les
  propose, vous choisissez.
- En mode autonome, l'IA travaille dans une copie du dépôt et ne pousse jamais (voir
  [mode-autonome.md](mode-autonome.md)).

## Plusieurs comptes par IA

En plus du compte habituel (celui que l'IA utilise sans Orchestra, jamais touché), un compte
ajouté a son propre dossier de configuration, dans `accounts/` du dossier des données
(`src/accounts.rs`) : connexion, réglages et sessions y restent à part. La liste est dans
`accounts.json`, propre à l'ordinateur, sans mot de passe ni jeton.

| IA | Variable | Connexion du compte ajouté |
|---|---|---|
| Claude Code | `CLAUDE_CONFIG_DIR` | gérée par Claude Code pour ce dossier (sur Mac : une entrée du trousseau par dossier) |
| Codex | `CODEX_HOME` | `auth.json` de ce dossier |
| Mistral Vibe | `VIBE_HOME` | clé gardée par Orchestra (trousseau), donnée dans l'environnement |
| GitHub Copilot CLI, Antigravity | aucune | un seul compte |

Vibe range sa clé dans le trousseau sous un nom fixe, quel que soit son dossier : deux dossiers
partageraient la même connexion, d'où la clé gardée par Orchestra.

Sur Mac, Claude Code (vérifié avec la version 2.1.346) cherche la connexion du compte habituel
dans le trousseau sous « Claude Code-credentials », et celle d'un dossier donné par
`CLAUDE_CONFIG_DIR` sous « Claude Code-credentials-xxxxxxxx », où xxxxxxxx est le début du
SHA-256 du chemin. Deux dossiers ont donc deux connexions, et se déconnecter de l'un ne touche
pas l'autre. Le nom suit le texte exact du chemin : une barre finale en plus, ou `~/.claude`
donné par la variable, désigne une autre connexion. Orchestra donne donc toujours le chemin
enregistré, et aucune variable pour le compte habituel. Après une mise à jour de Claude Code,
`cargo test -- --ignored claude_code_keeps_one_sign_in_per_folder` le vérifie à nouveau, avec
de fausses connexions et sans toucher au trousseau.

Chaque IA a un compte par défaut (Paramètres › IA, sous ses comptes ; l'habituel au départ), et
chaque projet peut en choisir un autre dans ses « Réglages du projet » (menu « … »).
Ces choix sont aussi dans `accounts.json` (`chosen` et `projects`), donc propres à l'ordinateur :
ils ne partent pas avec un projet partagé. Les suivent : les sessions autonomes, les questions
sans fenêtre et les IA ouvertes dans le terminal intégré. Le projet d'une question, d'une
relecture ou d'un terminal se trouve par son dossier, ou par la copie de travail d'une session
(`accounts::project_of`) ; hors d'un projet, c'est le compte par défaut. Deux exceptions :

- une conversation reprise reste sur le compte qui la contient, même si le choix a changé depuis ;
- un terminal simple (« Terminal », sans IA) garde le compte habituel.

Si le compte choisi n'est plus utilisable (dossier disparu, clé Vibe absente), le travail
s'arrête avec la raison ; Orchestra ne se rabat jamais sur un autre compte. Quand l'espace
fournit sa propre IA, c'est elle qui sert et le choix n'est pas proposé. Les connexions de ces dossiers sont interdites de
lecture aux sessions autonomes prudentes. Quand le dossier des données change, les dossiers des
comptes restent où ils sont : la connexion de Claude Code est liée à leur chemin.

Un compte s'ajoute dans Paramètres › IA, sous son IA : « Ajouter un compte », un nom, puis la
connexion (`src/app/accounts_ui.rs`). Pour Claude Code et Codex, `claude auth login` ou
`codex login` est lancé dans le terminal intégré, avec la variable du tableau donnée après le
profil du shell : si celui-ci nomme un autre dossier, la connexion d'un autre compte serait
remplacée. Pour Mistral Vibe, la clé se colle sous le nom du compte. Orchestra affiche
ensuite l'adresse et l'abonnement que donne Claude Code, ou seulement « connecté » pour les
deux autres : le contenu de `auth.json` n'est pas lu.

La consommation est lue compte par compte (`src/usage.rs`), jamais mélangée :

| IA | D'où viennent les chiffres d'un compte ajouté |
|---|---|
| Claude Code | la ligne d'état posée dans les réglages de ce compte (`claude-usage-<id>.json`), ou le cache de son `.claude.json` |
| Codex | les fichiers de session de son dossier |
| Mistral Vibe | le budget du mois demandé à Mistral avec la clé de ce compte (`vibe-budget-<id>.json`) |

Chaque compte ajouté d'une IA branchée a sa ligne dans la barre latérale, sous son IA et à son
nom, et ses chiffres sont aussi dans Paramètres › IA. Sans chiffres lus, la ligne dit « en
attente… » : ceux d'un autre compte ne sont jamais montrés à la place. Activer ou retirer le suivi
de Claude Code vaut pour tous ses comptes. L'historique sur 24 h et le rythme de la semaine ne
portent que sur le compte habituel. Une session est mesurée et arrêtée sur les chiffres de son
compte (voir [mode-autonome.md](mode-autonome.md#les-limites)).

Un compte ajouté part d'un dossier vide. Le serveur MCP d'Orchestra y est branché à sa création et
au démarrage (`setup::plug_account`), dans ses propres réglages : `.claude.json` pour Claude Code,
`config.toml` pour Codex et Mistral Vibe. Débrancher l'IA dans Paramètres › IA, ou « Avant de
désinstaller », le retire de tous ses comptes ; une IA débranchée le reste sur ses nouveaux
comptes. Orchestra note dans `accounts-mcp.json` ce qu'il a écrit : une entrée « orchestra » posée
par la personne n'est ni remplacée ni retirée, même si elle lance ce même programme. Un échec est
signalé avec le nom du compte, sans arrêter les autres. Les serveurs des apps Craft ne sont inscrits
que dans le compte habituel. Pour vérifier avec les IA installées, dans des dossiers temporaires :
`cargo test -- --ignored the_installed_ais_take_the_entry`.

À ce stade, un compte ne peut être ni renommé ni retiré.

## Un compte GitHub par projet

`gh` a un seul compte actif sur l'ordinateur, et git la connexion de la machine. Un projet peut en
prendre un autre dans ses « Réglages du projet » (« Compte GitHub », `src/git/account.rs`), parmi
ceux où `gh` est connecté. Le choix est dans `github-accounts.json`, propre à l'ordinateur. Le
suivent : « Versions » (onglet « Code »), les commits et envois d'Orchestra, les sessions autonomes, les
questions sans fenêtre et les IA du terminal intégré. Un terminal simple garde le compte de
l'ordinateur, et `gh auth switch` n'est jamais lancé.

Chaque compte choisi a un dossier `accounts/gh-<compte>`, réécrit à chaque usage et sans jeton,
que les commandes reçoivent par leur environnement :

| Variable | Ce qu'elle apporte |
|---|---|
| `GH_CONFIG_DIR` | `gh` travaille avec ce compte ; sa connexion reste dans le trousseau |
| `GIT_CONFIG_GLOBAL` (git 2.32 ou plus) | les réglages git de la personne, puis la connexion à github.com, le nom et l'adresse du compte |
| `GH_TOKEN`, `GITHUB_TOKEN` | vides : un jeton exporté passerait avant le compte |

- **SSH** : une clé appartient à un seul compte. Les adresses `git@github.com:` passent donc en
  HTTPS pour ces commandes ; le dépôt garde la sienne. Un alias de `~/.ssh/config` n'est pas
  reconnu comme GitHub : la clé choisie par la personne sert toujours.
- **Commits** : l'adresse publique du compte, sinon son adresse `noreply`. Un `user.email` réglé
  dans le dépôt passe avant.
- **Compte déconnecté** : `gh` (vérifié avec la version 2.101.0) répond alors avec la connexion
  d'un autre compte, sans le dire. Orchestra demande donc d'abord `gh auth token --user <compte>`,
  sans en lire la réponse, et s'arrête si elle échoue ; une session reçoit un dossier sans compte.
- **Connexion gardée en clair** par `gh` (sans trousseau, courant sous Linux) : ce compte ne peut
  pas être choisi, son jeton étant dans un fichier qu'Orchestra ne lit pas.
- **Avant un envoi**, le droit d'écrire est demandé à GitHub ; sans lui, rien ne part et la raison
  est dite. GitHub injoignable : c'est la réponse de git qui compte.
- **Copilot** sans connexion à lui se sert de celle de `gh` : dans un tel projet, ce serait celle
  du compte choisi.

## GitHub Copilot CLI

Copilot travaille seul comme Mistral Vibe : un tour par consigne, en mode sans tête
(`copilot -p`, la consigne sur l'entrée standard), dans un dossier propre à la session
(`COPILOT_HOME`, dans le dossier des données d'Orchestra) qui tient ses serveurs MCP et ses
sessions. Le `~/.copilot` de la personne n'est jamais touché ; la connexion reste celle de
GitHub (`gh`, ou le trousseau). Tous les tours d'une conversation nomment la même session
(`--session-id`), une nouvelle à chaque conversation neuve.

Règles en mode prudent (`--allow-tool` / `--deny-tool`) : Copilot ne lit dans une règle que le
programme et, pour git, npm, cargo, go…, sa première sous-commande. Une commande autorisée plus
longue (`npm run build`, `make test`) n'est donc pas donnée, plutôt que d'ouvrir `npm run`
ou `make` en entier ; une commande refusée l'est au moins aussi largement (`python -c` →
`shell(python)`). En mode sans tête, tout ce qu'aucune règle n'autorise est refusé.

RTK n'est pas branché pour Copilot : son hook réécrit `git push` en `rtk git push` avant les
règles, et Copilot ne verrait plus que le programme `rtk`. Autoriser `shell(rtk)` laisserait
passer ce que les règles refusent.

Quota : la part du mois des requêtes premium est demandée à GitHub
(`api.github.com/copilot_internal/user`, point d'accès non documenté) avec la connexion de
`gh`, toutes les 2 minutes ; une session s'arrête sur cette fenêtre « Mois ».
