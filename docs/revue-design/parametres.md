# Revue design : les onglets des paramètres

Critique impeccable (`critique`) de toute la fenêtre Paramètres : la navigation et la recherche
(`settings_window`), les contrôles communs (`row`, `dropdown`, `switch`, `field`, `button`) et
les neuf onglets : Préférences, Raccourcis clavier, Général (`tab_general`, `update_settings`,
`third_party`, zone de danger), Barre latérale, Importer et exporter, IA (MCP) (`tab_ai`,
`ai_list`, `task_ai_settings`, `text_model_settings`, `small_tasks_settings`,
`session_settings`, `calibration_settings`, `craft_settings`), Skills (déjà revu dans
[skills.md](skills.md), regardé ici seulement pour sa place dans la fenêtre), Collaboration
(`tab_collab`, `live_settings`, `server_settings`) et Messagerie (`tab_messaging`). Faite le
08/12/2026 sur la branche `orchestra/auto-orchestra-20261208-004102`.

Méthode : revue de conception seule (détecteur non applicable : Orchestra est une app egui
native, sans balisage web). Une seule IA, sans sous-agent : aucun n'était disponible dans la
session.

Ce qui a été regardé : une copie isolée (`ORCHESTRA_DRIVE`, `ORCHESTRA_NO_SESSIONS`, dossier
personnel et données dans un dossier temporaire, fichier de test `workspace-v0.8.6.json`),
thème sombre, fenêtre de 1200 × 782 points, zoom 110 %. Avec `ORCHESTRA_NO_SESSIONS`, la liste
des IA reste sur « Recherche des IA installées… » : les lignes des IA, leurs limites, la
connexion à un compte et les quotas n'ont pas été vus à l'écran. Captures « avant » :
[Préférences](avant/parametres-preferences.png), [Raccourcis
clavier](avant/parametres-raccourcis.png), [Général, haut](avant/parametres-general.png) et
[bas](avant/parametres-general-bas.png), [Importer et exporter](avant/parametres-importer.png),
[IA, haut](avant/parametres-ia-haut.png), [IA, sessions
autonomes](avant/parametres-ia-sessions.png), [IA, apps Craft](avant/parametres-ia-craft.png),
[Collaboration](avant/parametres-collaboration.png), [Messagerie](avant/parametres-messagerie.png),
[la recherche « langue »](avant/parametres-recherche.png). Ni le thème clair, ni la fenêtre
étroite (moins de 720 points), ni un espace d'équipe, ni le partage en direct en marche, ni un
bot enregistré n'ont été vus à l'écran : les constats qui les concernent viennent du code.

## Note de santé (heuristiques de Nielsen)

| # | Heuristique | Note | Problème principal (et ce qui vaut le point suivant) |
|---|---|---|---|
| 1 | Visibilité de l'état du système | 3 | Les IA, les mises à jour et l'essai du bot disent où ils en sont ; le zoom affiche « 100 % » pour tout zoom hors de sa liste (F10) → 4 |
| 2 | Langage du monde réel | 2 | « IA (MCP) », « Commits autorisés », « Tours au plus », bloc JSON, noms d'outils MCP, « SHA256SUMS », « ORCHESTRA_DIR », « workspace.json », « Notion » (F6, F8) → 3 |
| 3 | Contrôle et liberté | 3 | Zone de danger confirmée, restauration qui garde l'état d'avant, « Annuler » partout ; le changement d'IA ou de service de messagerie efface le brouillon sans le dire → 4 |
| 4 | Cohérence et standards | 2 | « Général » mêle l'espace et l'application (F3) ; contrôles décalés au-dessus de leur texte (F4) ; réglages numériques au look egui par défaut (F9) ; « Conversation » et « Vérifier » ont plusieurs sens (F13) → 3 |
| 5 | Prévention des erreurs | 3 | Nom à taper avant une suppression, interrupteurs grisés tant qu'il manque quelque chose ; import par chemin tapé à la main (F5) ; identifiant du bot modifiable avant le jeton (F14) → 4 |
| 6 | Reconnaître plutôt que se souvenir | 2 | La recherche ne trouve que des noms d'onglets (F1) ; les réglages des sessions autonomes sont au troisième écran de l'onglet IA (F2) → 3 |
| 7 | Souplesse et efficacité | 2 | Recherche sans réglages (F1) ; pas de ⌘, pour ouvrir les paramètres, ⌘K absent de la liste des raccourcis (F7) → 3 |
| 8 | Esthétique et minimalisme | 2 | Onglet IA de huit écrans et treize sections (F2) ; paragraphes de 400 à 750 caractères en gris clair (F12) ; lignes sans réglage (F16) → 3 |
| 9 | Reconnaître et réparer les erreurs | 3 | Les refus disent pourquoi (règles d'outil ignorées, échec du bot, dossier introuvable) ; l'import affiche l'erreur brute du système (« Lecture impossible : No such file or directory ») (F5) → 4 |
| 10 | Aide et documentation | 3 | Chaque réglage est expliqué ; trop, au même poids que les réglages, et les renvois vers d'autres écrans ne sont pas des liens (F12, F15) → 4 |
| **Total** | | **25/40** | **Acceptable** |

## Le dessin est-il propre à Orchestra ?

**Non, sauf par endroits.** La fenêtre reprend fidèlement un modèle de paramètres connu
(colonne de navigation grise, titre de 30 points, sections soulignées, une ligne « titre,
description, contrôle à droite »), jusqu'à citer Notion dans un sous-titre (« Les raccourcis
du menu de Notion »). Ce modèle va bien aux préférences simples, et une personne s'y retrouve
tout de suite. Mais ce qui fait Orchestra (les IA branchées, la part de l'abonnement gardée
pour soi, les limites des sessions autonomes, ce qu'une IA a le droit de faire) est rangé dans
un seul onglet « IA (MCP) », sur le même gabarit que « Thème », sous des titres comme
« Tours au plus » ou « Commits autorisés ». Les rares moments propres au produit, la carte
« Quelle part de vos abonnements garder pour vous ? » et les barres de limite sous chaque IA,
arrivent au troisième écran de cet onglet.

Détecteur automatique : non applicable (app native egui). Aucune surimpression.

## Impression générale

Une fenêtre soignée et calme, qui se perd dès qu'on cherche quelque chose de précis. Les
petits onglets (Préférences, Barre latérale, Messagerie) sont clairs. L'onglet IA est le cœur
d'Orchestra et c'en est le tiroir : treize sections, du choix de l'IA qui remplit un projet au
bloc JSON pour un autre client MCP, en passant par la calibration et les apps Craft. Et la
recherche, qui devrait servir de raccourci, ne connaît que les noms des onglets : « langue »,
« thème », « sauvegarde » ou « clé API » donnent « Aucun paramètre trouvé ». La plus grande
chance : faire de la recherche un vrai index des réglages, et sortir les sessions autonomes
de l'onglet IA dans un onglet à elles.

## Ce qui marche

- **La zone de danger fait bien son travail.** Encadrée de rouge, en bas de Général ; supprimer
  un espace demande de taper son nom, « Tout débrancher de cet ordinateur… » liste ses quatre
  conséquences avant le bouton de confirmation rouge, et une restauration met d'abord l'état
  actuel de côté, en tête de la même liste, pour revenir en arrière.
- **Les interrupteurs bloqués disent ce qui manque.** « Passer par le bot Telegram » reste grisé
  avec « Enregistrez d'abord le jeton du bot. », puis « Enregistrez d'abord où le bot écrit. » ;
  les règles d'outil trop larges sont « Ignorées, trop larges… : donnez une commande précise,
  ex. Bash(git log:*) ».
- **Les secrets sont traités avec soin et le disent.** Clés API et jeton du bot : champ masqué,
  « Gardé dans le trousseau, jamais dans vos données », puis « Un jeton est enregistré. Il n'est
  envoyé qu'à Telegram. » avec un seul bouton pour le retirer.

## Problèmes prioritaires

**[F1 · P1] La recherche des paramètres ne trouve que les noms des onglets.**
Le filtre (`settings_window`) compare la saisie au nom de l'onglet, au nom de son groupe et à
quelques mots ajoutés pour Messagerie et Skills. « langue », « thème », « zoom »,
« sauvegarde », « clé API », « port », « limite » ou « commit » donnent « Aucun paramètre
trouvé », alors que ces réglages existent. La personne qui cherche « limite » ne peut pas
deviner qu'elle est dans « IA (MCP) », au troisième écran.
*Correction :* chercher aussi dans les titres et les descriptions des lignes de chaque onglet
(un index tenu à côté des onglets, comme `words()`, ou relevé au dessin). Montrer sous chaque
onglet trouvé le nom du réglage (« IA › Limite par défaut ») ; un clic ouvre l'onglet et fait
défiler jusqu'à la ligne.
*Commande :* `harden`.

**[F2 · P1] L'onglet IA (MCP) range treize sections sur huit écrans.**
Dans l'ordre : Vos IA, Au démarrage, Vérifier à nouveau, Assistants (trois menus et deux
paragraphes), Modèle par API, Petites tâches, Sessions autonomes (carte de la réserve, limite,
commits, pause, reprise, bilan, tours, commandes), Calibration, Abonnement ou clé API,
Abonnement Claude, Quota des autres IA, Économies RTK, Apps Craft (onze apps), Autre client
MCP (commande et bloc JSON) et « Ce que l'assistant peut faire ». Les réglages des sessions
autonomes, qui décident quand une IA s'arrête et ce qu'elle peut enregistrer, sont au même
niveau que le bloc JSON, et arrivent après les assistants. La recherche ne les trouve pas
(F1).
*Correction :* trois onglets dans « Fonctionnalités » : « IA » (vos IA, abonnement ou clé,
au démarrage), « Sessions autonomes » (réserve, limite, pause, reprise, commits, commandes,
bilan, calibration) et « Assistants » (remplir, suggérer, conversation, modèle par API, petites
tâches). Les apps Craft et « Autre client MCP » dans un bloc « Avancé » replié en bas de « IA ».
*Commande :* `layout`.

**[F3 · P1] « Général » range l'application sous « Espace de travail ».**
L'onglet est dans le groupe « Espace de travail » et son sous-titre dit « Le nom de votre
espace et l'endroit où il est enregistré ». On y trouve aussi les Mises à jour (version
d'Orchestra, dépôt GitHub), les Licences tierces et « Avant de désinstaller », qui débranche
Orchestra de toutes les IA de l'ordinateur pour tous les espaces. Le geste le plus large de
toute l'app est rangé sous un espace, à côté de « Supprimer l'espace ».
*Correction :* un onglet « À propos » dans le groupe « Application » (version, mises à jour,
notes de version, licences, « Avant de désinstaller » dans sa propre zone de danger). Général
garde le nom, les données, les sauvegardes et « Supprimer l'espace ».
*Commande :* `layout`.

**[F4 · P2] Chaque contrôle est décalé au-dessus de son texte.**
Dans `row`, le contrôle est posé en premier dans une rangée de droite à gauche centrée, avant
que le bloc de texte (avec ses 8 points de marge en haut) ne donne sa hauteur : le menu
« Sombre », l'interrupteur « Rouvrir les onglets » ou le bouton « Restaurer… » sont alignés
sur le haut de la ligne, environ 30 points au-dessus du titre. Sur un écran de huit lignes,
l'œil va chercher le contrôle d'une ligne dans celle d'avant.
*Correction :* centrer le contrôle sur le bloc de texte (mesurer le texte d'abord, ou
aligner le contrôle sur la ligne du titre avec la même marge de 8 points).
*Commande :* `layout`.

**[F5 · P2] Importer et exporter demandent de taper un chemin.**
« Exporter » écrit dans le chemin du champ posé sous le bouton ; « Importer » lit le chemin
tapé dans un autre champ (« /chemin/vers/note.md »). Il n'y a ni « Parcourir… » ni sélecteur
de fichier, alors que « Changer de dossier » en a un (`folder_picker`). Un clic sur
« Importer » avec le champ vide affiche l'erreur brute du système. Pour une personne non
développeuse, taper un chemin est un mur.
*Correction :* « Choisir un fichier… » (sélecteur, filtre .md) pour importer et « Choisir un
dossier… » pour exporter, le chemin choisi affiché en encre secondaire sous la ligne ;
« Importer » grisé tant que rien n'est choisi.
*Commande :* `onboard`.

## Signaux d'alerte par profil

**Alex (expert pressé).** Il veut baisser la limite des sessions autonomes. Il ouvre
Paramètres (aucun ⌘, : il passe par la barre latérale), tape « limite » : « Aucun paramètre
trouvé » (F1). Il ouvre « IA (MCP) », fait défiler trois écrans, trouve « 60 % » dans une
case qui change de valeur quand il la glisse au lieu de la taper (F9).

**Sam (clavier et lecteur d'écran).** Les boutons (« Exporter », « Vérifier », « Copier »),
les interrupteurs et les menus des paramètres n'ont pas de nom pour le lecteur d'écran :
`button`, `switch` et `dropdown` ne posent pas `widget_info`, seuls « Annuler » et les boutons
rouges le font (F11). Dans la fenêtre étroite, la navigation devient des icônes seules, dont le
nom n'est qu'une infobulle au survol (F22).

**La personne qui fait travailler des IA (premier public).** Elle cherche ce que fait « Tours
au plus » et « Commits autorisés » (« Sur leur branche, envoyée sur GitHub par Orchestra »)
sans savoir ce qu'est un tour ni si un commit est envoyé tout de suite (F8). La carte de la
réserve lui dit « Réglable ensuite pour chaque IA, sous son nom plus haut », trois écrans plus
haut (F17).

**Une personne non développeuse (public déduit).** Elle veut importer une note : il faut
taper « /chemin/vers/note.md » (F5). Dans IA (MCP), elle lit « MCP », un bloc JSON,
« list_pages, search_pages », « SHA-256 », « SHA256SUMS » (F8). Dans Collaboration, il n'y a
rien à régler : deux phrases grises la renvoient vers « Inviter » en haut d'une page et vers
le menu des espaces (F15).

## Charge cognitive

Quatre points sur huit échouent (charge moyenne à élevée) : **hiérarchie** (dans l'onglet IA,
les limites des sessions autonomes ont le poids du bloc JSON), **regroupement par quatre au
plus** (treize sections dans un onglet, sept réglages d'affilée sous « Sessions autonomes »),
**révélation progressive** (paragraphes d'explication toujours ouverts, onze apps Craft
listées même absentes) et **mémoire de travail** (« sous son nom plus haut », « Le modèle
ci-dessous », « choisi plus haut pour ce découpage » obligent à se souvenir d'un autre endroit
de la page). Passent : un seul objet par onglet dans les petits onglets, regroupement visuel
par sections, peu de choix par décision (menus de trois à cinq choix), un seul geste à la fois
dans les confirmations.

## Parcours émotionnel

Le début rassure : Préférences tient sur un écran, les mots sont simples. Le creux vient dans
IA (MCP), le seul onglet où la personne vient régler quelque chose d'important (combien ses
IA peuvent dépenser) : elle tombe sur des paragraphes gris et des sections techniques avant de
trouver les limites. La fin d'un réglage ne dit rien : rien ne confirme qu'une limite ou un
interrupteur est enregistré (c'est l'usage dans des paramètres, mais la limite des sessions
autonomes mériterait une phrase : « Les sessions s'arrêteront à 50 % de la fenêtre de 5 h »).

## Remarques mineures

- **F6 · P2** Le sous-titre de Raccourcis clavier dit « Les raccourcis du menu de Notion, et
  ceux de l'éditeur ». Orchestra n'est pas Notion. « Les raccourcis des onglets, des pages et
  des blocs ».
- **F7 · P2** Raccourcis écrits « Cmd/Ctrl + T » sur macOS au lieu de « ⌘ T » ; ⌘K (recherche,
  cité dans PRODUCT.md) n'est pas dans la liste, et aucun raccourci n'ouvre les paramètres (⌘,
  est l'usage sur macOS). Les symboles de la plateforme, ⌘K à côté de ⌘P, et ⌘, pour les
  paramètres.
- **F8 · P2** Jargon dans des libellés visibles : « IA (MCP) », « Commande du serveur MCP »,
  « Bloc de configuration » et son JSON, noms d'outils (« list_pages, search_pages »,
  « create_page, append_to_page… »), « Commits autorisés », « Tours au plus », « SHA-256 » et
  « SHA256SUMS », « ORCHESTRA_DIR », « workspace.json », « propriétaire/dépôt », « gh »,
  « BUSL-1.1 ». « IA », « Enregistrements autorisés », « Échanges au plus par session »,
  « vérifié avant d'être gardé » ; noms d'outils et JSON dans le bloc « Avancé » (F2).
- **F9 · P2** Les réglages numériques (« 60 % », « 19 h », « 50 ») sont des `DragValue` d'egui
  : cadre et police différents des champs (`field`), la valeur change si on glisse dessus. Un
  menu de valeurs (`dropdown` : 40, 50, 60, 70, 80 % ; heures de 0 à 23) ou un `field` avec
  sa coche de validation.
- **F10 · P2** Le menu du zoom s'arrête à 200 % alors que la description dit « de 50 % à
  490 % » ; un zoom hors de la liste (250 % au clavier) s'affiche « 100 % »
  (`unwrap_or(4)`). Montrer le zoom réel en premier choix quand il n'est pas dans la liste.
- **F11 · P2** `button`, `switch` et `dropdown` des paramètres ne s'annoncent pas aux
  lecteurs d'écran (pas de `widget_info`), contrairement à ce que dit PRODUCT.md ; un
  interrupteur ne dit ni son nom ni son état. Leur poser `WidgetInfo::labeled` (bouton),
  `selected` (interrupteur, avec le titre de la ligne).
- **F12 · P2** Paragraphes d'explication longs en gris tertiaire de 12,5 points : sous
  Assistants (deux paragraphes, environ 750 caractères), Service du modèle par API (environ
  480), Apps Craft (environ 400), Commandes autorisées, Partage en direct (environ 600). Une
  phrase sous le réglage, le reste dans « En savoir plus » replié.
- **F13 · P2** Mêmes mots, sens différents : « Conversation » est l'assistant de discussion
  (IA › Assistants) et l'identifiant Telegram (Messagerie) ; « Vérifier » cherche une mise à
  jour (Général) et relit les IA installées (IA). « Où le bot vous écrit » en Messagerie,
  « Chercher une mise à jour » et « Chercher les IA » sur les boutons.
- **F14 · P2** Messagerie : le champ « Conversation » et son « Enregistrer » sont actifs avant
  qu'un jeton soit enregistré ; les deux champs vides n'ont pas d'exemple. Le griser jusqu'au
  jeton avec « Enregistrez d'abord le jeton du bot. », et des exemples (« 123456:ABC… »,
  « 123456789 »).
- **F15 · P2** Collaboration n'a presque rien à régler : « Votre nom », puis deux phrases
  grises qui renvoient vers « Inviter » (en haut d'une page) et « Rejoindre » (menu des
  espaces), et la mise en garde « ce serveur ne chiffre pas la connexion » en gris tertiaire,
  sous le bouton « Démarrer le serveur ». Des boutons « Inviter… » et « Rejoindre un
  espace… » qui ouvrent les fenêtres ; la mise en garde avant le bouton, avec un point orange
  (comme pour le menu des espaces).
- **F16 · P2** Des lignes sans réglage, au gabarit d'un réglage : « Sans compte ni
  abonnement » (Préférences › Vos données), les cinq lignes de « Ce que l'assistant peut
  faire », « Largeur » qui dit de glisser le bord. Une phrase en bas de page, ou rien ; et la
  section « Préférences » qui répète le titre de l'onglet devient « Apparence ».
- **F17 · P2** La carte de la réserve (« Quelle part de vos abonnements garder pour vous ? »)
  est au milieu de l'onglet IA, sous les sessions autonomes, et dit « Réglable ensuite pour
  chaque IA, sous son nom plus haut » même quand aucune IA n'est listée. En tête de l'onglet
  « Sessions autonomes » (F2), sans renvoi vers un autre endroit.
- **F18 · P3** « Choisissez l'apparence et le comportement de Orchestra » : « d'Orchestra ».
- **F19 · P3** « Relancer le tuto » : « Revoir le tutoriel ».
- **F20 · P3** Icône « ? » (aide) pour Raccourcis clavier, flèche de téléchargement seule
  pour Importer et exporter : une icône de clavier, une double flèche.
- **F21 · P3** « Commandes autorisées » est un `ui.collapsing` d'egui (triangle, autre police)
  au milieu de lignes au gabarit de l'app ; le chevron des lignes de skills
  (`skill_line`) existe déjà.
- **F22 · P3** Sous 720 points de large, la recherche disparaît (`settings_search.clear()`) et
  la navigation devient des icônes sans nom visible. Garder la recherche au-dessus du contenu,
  et les noms des onglets dans un menu déroulant. (vu dans le code)
- **F23 · P3** Le chemin complet du dossier des données s'affiche dans la description de la
  ligne, au-dessus de son explication ; sur une capture, il montre le nom du compte de la
  personne sur l'ordinateur. Le nom du dossier seul, le chemin entier avec « Copier le chemin ».

## Questions à se poser

- Les paramètres d'Orchestra doivent-ils suivre le gabarit des préférences d'un éditeur, ou
  l'onglet des sessions autonomes peut-il ressembler au pupitre (une barre par IA, sa limite
  à glisser, ce qui se passera) ?
- Une personne non développeuse a-t-elle besoin de voir « Autre client MCP » et le bloc JSON,
  ou un bouton « Brancher une autre app… » suffirait-il ?
- Collaboration mérite-t-il un onglet s'il ne fait que renvoyer ailleurs ?

## Tous les constats

| ID | P | H | Où | Quoi | Correction |
|---|---|---|---|---|---|
| F1 | P1 | 6, 7 | `settings_window` (filtre de recherche) | Recherche limitée aux noms d'onglets | Index des titres et descriptions, défilement jusqu'à la ligne |
| F2 | P1 | 8, 6 | `tab_ai` | Treize sections sur huit écrans ; sessions autonomes enfouies | Onglets IA, Sessions autonomes, Assistants ; « Avancé » replié |
| F3 | P1 | 4, 2 | `tab_general`, `groups()` | Mises à jour, licences et désinstallation sous « Espace de travail » | Onglet « À propos » dans « Application » |
| F4 | P2 | 8, 4 | `row` | Contrôle aligné sur le haut, au-dessus du titre | Centrer sur le bloc de texte |
| F5 | P2 | 5, 9 | `tab_import_export` | Chemins tapés à la main, erreur brute | Sélecteurs de fichier et de dossier |
| F6 | P2 | 2 | `tab_shortcuts` | « menu de Notion » | Sous-titre sans Notion |
| F7 | P2 | 7, 4 | `tab_shortcuts`, `app.rs` | « Cmd/Ctrl », ⌘K absent, pas de ⌘, | Symboles de la plateforme, ⌘K, ⌘, |
| F8 | P2 | 2 | IA, Général, Apps Craft | MCP, JSON, outils, commits, tours, SHA, variables | Mots simples ; technique dans « Avancé » |
| F9 | P2 | 4 | `session_settings` | `DragValue` au look egui | Menus de valeurs ou `field` |
| F10 | P2 | 1 | `tab_preferences` (zoom) | Liste jusqu'à 200 %, « 100 % » affiché hors liste | Zoom réel affiché |
| F11 | P2 | 4 | `button`, `switch`, `dropdown` | Sans nom pour le lecteur d'écran | `widget_info` |
| F12 | P2 | 8, 10 | Assistants, Modèle par API, Craft, Live | Paragraphes de 400 à 750 caractères | Une phrase ; « En savoir plus » |
| F13 | P2 | 4 | Messagerie, IA, Général | « Conversation », « Vérifier » à deux sens | Libellés distincts |
| F14 | P2 | 5 | `bot_chat_rows` | Identifiant modifiable avant le jeton, champs sans exemple | Grisé jusqu'au jeton, exemples |
| F15 | P2 | 6, 5 | `tab_collab`, `server_settings` | Renvois en gris, mise en garde après le bouton | Boutons « Inviter… », « Rejoindre… » ; mise en garde avant |
| F16 | P2 | 8 | Préférences, IA, Barre latérale | Lignes d'information au gabarit d'un réglage ; section qui répète le titre | Une phrase ou rien ; « Apparence » |
| F17 | P2 | 6, 1 | `reserve_card` | Carte au milieu, renvoi « plus haut » sans IA | En tête de « Sessions autonomes » |
| F18 | P3 | 2 | `tab_preferences` | « de Orchestra » | « d'Orchestra » |
| F19 | P3 | 2 | `tab_preferences` | « Relancer le tuto » | « Revoir le tutoriel » |
| F20 | P3 | 6 | `SettingsTab::icon` | Icônes « ? » et téléchargement | Clavier, double flèche |
| F21 | P3 | 4 | `session_settings` | `ui.collapsing` d'egui | Chevron de l'app |
| F22 | P3 | 6, 7 | `settings_window` (compact) | Recherche retirée, icônes seules | Recherche gardée, menu des onglets |
| F23 | P3 | 8 | `tab_general` (données) | Chemin complet dans la description | Nom du dossier, chemin à la copie |

Total : 3 P1, 14 P2, 6 P3.

## Suite donnée (08/12/2026)

Appliqué : les 3 P1 et les 14 P2 (option B, proposée à la personne et faute de réponse). Les P3
(F18 à F23) restent pour l'étape de finition.

Captures « après » (08/12/2026, finition comprise, même copie isolée, même fenêtre et même
zoom que les captures « avant ») : [Préférences](apres/parametres-preferences.png),
[Raccourcis clavier](apres/parametres-raccourcis.png), [À propos](apres/parametres-a-propos.png)
(ce qui était en bas de « Général »), [Général](apres/parametres-general.png), [Importer et
exporter](apres/parametres-importer.png), [IA](apres/parametres-ia.png), [IA, « Avancé »
ouvert](apres/parametres-ia-avance.png) (apps Craft), [Sessions
autonomes](apres/parametres-sessions.png), [Assistants](apres/parametres-assistants.png),
[Collaboration](apres/parametres-collaboration.png), [Messagerie](apres/parametres-messagerie.png),
[recherche « langue »](apres/parametres-recherche.png) et [après un clic sur le
résultat](apres/parametres-recherche-clic.png). Les captures « avant » des Paramètres ont été
ramenées à 1320 × 860 pixels, comme les autres (elles faisaient 17 Mo chacune).

- **F1** : la recherche lit un index des réglages (`SettingsTab::index`), sans accents ni
  majuscules, tous les mots devant se trouver ; sous chaque onglet trouvé, les réglages trouvés ;
  un clic ouvre l'onglet, fait défiler jusqu'à la ligne et la teinte un instant. Un test vérifie
  que chaque titre de l'index est bien dessiné sur sa page.
- **F2, F17** : « IA » (vos IA, au démarrage, abonnement ou clé, quotas, « Avancé » replié avec
  les apps Craft et « Autre client MCP »), « Sessions autonomes » (la carte de la réserve en
  tête, « Limites de chaque IA », « Pour toutes les sessions », calibration), « Assistants »
  (qui fait quoi, modèle par API, petites tâches).
- **F3** : onglet « À propos » dans « Application » (mises à jour, licences, « Avant de
  désinstaller » dans sa zone de danger) ; Général n'a de zone de danger que hors de « Mon
  espace ».
- **F4** : `row` place le texte et le contrôle dans des rectangles calculés ; le contrôle est
  centré sur le bloc de texte.
- **F5** : « Choisir un dossier… » pour l'export, « Choisir un fichier… » (.md, .markdown, .txt)
  pour l'import, chemin choisi affiché dessous, « Importer » grisé sans fichier.
- **F6, F7** : sous-titre sans Notion ; symboles ⌘ ⇧ ⌥ ⌃ sur macOS, ⌘K ou ⌘P pour rechercher,
  ⌘, ouvre les paramètres.
- **F8** : « IA », « Enregistrements autorisés », « Échanges au plus par session », plus de
  workspace.json, propriétaire/dépôt, gh, SHA256SUMS ni BUSL-1.1 à l'écran ; la liste des
  outils MCP devient une phrase dans « Avancé ».
- **F9** : limite, heure du bilan et échanges sont des menus de valeurs (`number_choice`), la
  valeur actuelle ajoutée si elle n'est pas dans la liste ; les commandes autorisées sont un
  `field`.
- **F10** : un zoom hors de la liste s'affiche tel quel dans le menu.
- **F11** : boutons, interrupteurs (nom et état) et menus (nom et valeur) s'annoncent au
  lecteur d'écran, avec le titre de leur ligne.
- **F12** : une phrase, le reste sous « En savoir plus » (assistants, modèle par API, apps
  Craft, commandes autorisées, partage en direct).
- **F13** : « Discussion » pour l'assistant, « Où le bot vous écrit » en Messagerie,
  « Chercher une mise à jour » et « Chercher les IA ».
- **F14** : l'identifiant du bot est grisé tant qu'aucun jeton n'est enregistré, et les champs
  ont un exemple.
- **F15** : « Choisir un projet… » (ou « Gérer les membres… » pour l'administrateur d'un espace
  d'équipe) et « Rejoindre un espace… » ; la mise en garde du serveur d'équipe, avec un point
  orange, avant son bouton.
- **F16** : « Apparence » au lieu de « Préférences » ; « Sans compte ni abonnement » devient une
  phrase en bas de page ; les cinq lignes « Ce que l'assistant peut faire », une phrase.

## Finition (`polish`, 08/12/2026)

Les P3 restants, vus dans une copie isolée à 1200 × 800 et à 680 × 560 :

- **F18** : « d'Orchestra ». **F19** : « Revoir le tutoriel ».
- **F20** : icône de clavier pour Raccourcis clavier, double flèche (`Icon::Transfer`) pour
  Importer et exporter.
- **F21** : déjà réglé par le passage précédent (« Commandes autorisées » est une ligne au
  gabarit de l'app).
- **F22** : sous 720 points, une loupe en tête de la colonne d'icônes ouvre la recherche sur
  toute la fenêtre, avec les noms des onglets ; choisir un résultat rend la page, défilée
  jusqu'au réglage. Le contenu des onglets passe dans `settings_content`.
- **F23** : le dossier des données dit d'abord ce qu'il contient, puis son chemin depuis le
  dossier personnel (« ~/… », sans le nom du compte) ; « Copier le chemin » donne le chemin
  entier.
- Vu en plus : « workspace.json » restait sous « Sauvegardes » (« le fichier de vos pages »).

## Notes de l'exécution

- Cible : `src/app/settings.rs` et les sections des paramètres rangées ailleurs
  (`update_ui.rs`, `craft_ui.rs`, `orch_ui/overview.rs`, `orch_ui/calibrate.rs`,
  `host_ui.rs`, `messaging_ui.rs`). Pas de liste d'exclusions (`.impeccable/critique/ignore.md`
  absent).
- Revue seule, en un seul contexte ; détecteur et surimpression non applicables (app native).
- Le lanceur `impeccable` n'est pas installé dans le dépôt (skill servi par `use_skill`) : pas
  d'instantané dans `.impeccable/critique/`, pas de tendance. Ce fichier et la page « Revue
  design » d'Orchestra en tiennent lieu.
- La capture du bas de l'onglet IA (« Autre client MCP ») n'est pas versionnée : elle montre le
  chemin complet du programme sur cet ordinateur.
- Copie de test arrêtée après les captures. Dossier personnel (`HOME`) et données dans un
  dossier temporaire : aucune IA de l'ordinateur n'a été branchée ni changée
  (`ORCHESTRA_NO_SESSIONS`), aucun réglage n'a été modifié.
