# Revue design : la section Skills des paramètres

Critique impeccable (`critique`) de Paramètres › IA (MCP) › Skills (`src/app/skills_ui.rs` :
`skills_settings`, `skill_from_github`, `skill_packs`, `skill_selection`, `skill_pack_rows`,
`skill_from_catalog`, `skill_preview`, `added_skill_status`, `switch_menu`,
`danger_confirmation`, `autonomous_toggle`, `autonomous_confirmation`, `removal_confirmation`),
faite le 07/12/2026 sur la branche `orchestra/auto-orchestra-20261207-195305`.

Méthode : revue de conception seule (détecteur non applicable : Orchestra est une app egui
native, sans balisage web). Une seule IA, sans sous-agent : aucun n'était disponible dans la
session.

Ce qui a été regardé : une copie isolée (`ORCHESTRA_DRIVE`, `ORCHESTRA_NO_SESSIONS`, dossier
personnel et données dans un dossier temporaire, fichier de test `workspace-v0.8.6.json`),
thème sombre, fenêtre de 1200 × 782 points. Skills fictifs : deux pour Claude Code et un pour
Codex (dans le dossier personnel temporaire), trois dans Orchestra : « pdf-outils » (depuis un
dépôt, avec un script et des outils autorisés), « deploiement » (un `curl … | sh` que le scan
classe en danger) et « notes-reunion » (copie d'un dossier). Captures « avant » : [le haut de
la section et les packs](avant/skills-haut.png), [sélection, skills.sh et
GitHub](avant/skills-ajout.png), [les skills ajoutés à Orchestra](avant/skills-ajoutes.png),
[le menu « Activer ▾ »](avant/skills-menu-activer.png), [la confirmation d'un skill
dangereux](avant/skills-danger.png), [la confirmation « session autonome » et les skills de
l'ordinateur](avant/skills-autonome.png). Ni le thème clair, ni la fenêtre minimale, ni l'aperçu
d'un skill avant ajout (récupération réseau), ni une mise à jour, ni un résultat de skills.sh,
ni la confirmation de retrait n'ont été vus à l'écran : les constats qui les concernent
viennent du code.

## Note de santé (heuristiques de Nielsen)

| # | Heuristique | Note | Problème principal (et ce qui vaut le point suivant) |
|---|---|---|---|
| 1 | Visibilité de l'état du système | 3 | Chaque skill dit s'il est activé et ce que dit le scan ; la case « session autonome » se coche avant la validation (F8), « vérification impossible » répété sur chaque ligne sans raison (F5) → 4 |
| 2 | Langage du monde réel | 2 | « scan », « commit », « @ a1b2c3d », « SKILL.md », « use_skill », « sessions prudentes », « Bash(python3 …:*) », « Hooks » (F10) → 3 |
| 3 | Contrôle et liberté | 3 | « Annuler » partout et rien n'est ajouté sans aperçu ; dans « Activer ▾ », cliquer une ligne déjà activée désactive sans le dire (F11) → 4 |
| 4 | Cohérence et standards | 2 | Deux listes de skills aux lignes différentes, titrées l'une par l'origine, l'autre par la portée (F2) ; « Activer quand même » et « Retirer » en boutons neutres (F7) ; pluriels « (s) » (F16) → 3 |
| 5 | Prévention des erreurs | 3 | Danger confirmé, validation pour les sessions autonomes, aperçu avant ajout ; le bouton qui passe outre un danger a l'air d'un bouton ordinaire (F7) → 4 |
| 6 | Reconnaître plutôt que se souvenir | 2 | Les skills installés sont trois écrans plus bas que l'ajout (F1) ; ce que le scan a trouvé et pourquoi une case est grisée ne se lisent qu'au survol (F6, F9) → 3 |
| 7 | Souplesse et efficacité | 2 | Ni filtre ni recherche dans les skills ; la recherche des paramètres ne trouve pas la section (F13) ; détails au survol seulement, hors de portée du clavier (F14) → 3 |
| 8 | Esthétique et minimalisme | 1 | Quatre écrans ; six paragraphes de 250 à 450 caractères qui répètent les mêmes garanties (F3) ; quatre lignes d'état grises par skill (F4) ; packs permanents avec 27 noms de skills (F12) → 2 |
| 9 | Reconnaître et réparer les erreurs | 3 | Les refus d'activation disent pourquoi et quoi faire (`refused_note`) ; « nouvelle version : vérification impossible » ne dit ni pourquoi ni quoi faire sur la ligne (F5) → 4 |
| 10 | Aide et documentation | 3 | Tout est expliqué, au survol et en clair ; trop, et au même endroit que les commandes (F3) → 4 |
| **Total** | | **24/40** | **Acceptable** |

## Le dessin est-il propre à Orchestra ?

**Le fond, oui ; la forme, non.** Ce que seul Orchestra fait est là, et bien fait : un skill
n'est lu par aucune IA tant qu'il n'est pas activé, on voit ses fichiers et ce qu'il peut
exécuter avant de l'ajouter, un danger trouvé par le scan demande une confirmation, et un
skill n'entre dans une session autonome qu'après une validation qui montre ses outils. C'est
le principe « Local et transparent » de PRODUCT.md. Mais la forme est celle d'une page de
réglages générique, étirée : une colonne de lignes « titre, paragraphe, bouton à droite »,
cinq fois pour cinq façons d'ajouter, puis deux listes. Rien ne fait de la liste des skills
l'objet de la page ; un gestionnaire d'extensions de n'importe quel éditeur l'aurait mise en
premier, avec un interrupteur par ligne.

Détecteur automatique : non applicable (app native egui). Aucune surimpression.

## Impression générale

La section protège bien et se lit mal. Les garanties de sécurité sont solides et dites en
phrases claires, mais elles sont redites à chaque bloc et poussent la liste des skills tout en
bas : pour savoir quels skills sont activés, il faut faire défiler trois écrans d'ajout (packs,
sélection, skills.sh, GitHub, dossier). Chaque skill ajouté porte quatre lignes grises à droite
(activation, origine et commit, nouvelle version, scan), deux boutons et une case dessous ;
la description se tasse dans la moitié gauche. La plus grande chance : renverser la page.
D'abord « Vos skills », une ligne chacun (nom, description courte, badge du scan,
interrupteur), le détail au clic ; puis un seul bouton « Ajouter un skill » qui ouvre une
fenêtre avec le catalogue, l'adresse GitHub et le dossier ; les packs en suggestions repliées.

## Ce qui marche

- **Rien ne se fait sans aperçu.** Un skill récupéré ou copié est montré avec ses fichiers,
  ce qu'il peut exécuter (scripts, commandes au chargement, outils autorisés, hooks) et le
  scan, avant « Ajouter » ; il n'est lu par aucune IA tant qu'il n'est pas activé.
- **Les confirmations disent ce qui va se passer.** Celle d'un danger cite les lignes trouvées
  (« Télécharge un script et le lance — SKILL.md:10 · curl … | sh ») ; celle des sessions
  autonomes liste les outils et met en rouge un `Bash` sans limite (« n'importe quelle
  commande ») ; celle du retrait nomme les IA qui perdent le skill.
- **Les refus et les résultats sont des phrases.** « « deploiement » est désactivé pour le
  projet « Site », mais il reste activé pour tous les projets : les IA le lisent encore dans
  celui-ci. » : la personne sait où elle en est et quoi faire.

## Problèmes prioritaires

**[F1 · P1] Les skills installés sont tout en bas, après trois écrans d'ajout.**
L'ordre est : une phrase d'introduction, « Packs de skills » (4 packs), « Sélection du
catalogue », « Rechercher dans skills.sh », « Ajouter depuis GitHub », « Ajouter depuis un
dossier », puis « Ajoutés à Orchestra » et enfin les skills de l'ordinateur (« Tous les
projets », « Projet « … » »). À 1200 × 782, la liste commence au quatrième écran de la
section, elle-même sous les clés API et l'abonnement Claude. La question la plus fréquente
(« qu'est-ce qui est activé ? ») demande le plus de défilement.
*Correction :* « Vos skills » en premier, juste sous le titre ; « Ajouter un skill » en
bouton à côté du titre ; les packs en suggestions repliées sous la liste.
*Commande :* `layout`.

**[F2 · P1] Deux listes de skills, rangées par deux critères différents.**
« Ajoutés à Orchestra (3) » range par origine ; « Tous les projets (3) » et « Projet « … » »
rangent par portée. Les lignes ne se ressemblent pas : à droite, deux boutons et quatre lignes
d'état d'un côté, un seul nom d'IA gris de l'autre (« Claude Code »), sans aucune action.
« Tous les projets » est aussi une ligne du menu « Activer ▾ », où il veut dire autre chose
(activé partout). Rien n'explique pourquoi un skill est dans une liste plutôt que l'autre.
*Correction :* une seule liste, une ligne par skill ; d'où il vient (« Orchestra », « Claude
Code », « projet Site ») en étiquette discrète ; les skills que l'IA a installés elle-même
avec un interrupteur grisé et « géré par Claude Code ».
*Commande :* `distill`.

**[F3 · P2] Six paragraphes de garanties, redites à chaque bloc.**
« Ajouter depuis GitHub » (≈ 410 caractères), « Ajouter depuis un dossier » (≈ 330), « skills.sh »
(≈ 330), packs (≈ 200), sélection (≈ 200), introduction (≈ 220). « Il n'est lu par aucune IA
tant qu'il n'est pas activé » revient trois fois, « rien n'est récupéré avant votre clic » deux
fois, « vous voyez ses fichiers et ce qu'il peut exécuter avant de l'ajouter » deux fois. Les
détails de commit (« au commit indiqué dans l'adresse, sinon au dernier commit de la branche
principale ») sont dits avant même que la personne ait tapé une adresse.
*Correction :* un seul bouton « Ajouter un skill » qui ouvre une fenêtre (Catalogue, Adresse
GitHub, Dossier), et une seule phrase de garantie en bas de la fenêtre : « Vous verrez ses
fichiers et ce qu'il peut lancer avant de l'ajouter. Aucune IA ne le lit tant que vous ne
l'activez pas. » Le détail des commits dans l'aperçu.
*Commande :* `distill`.

**[F4 · P2] Une ligne de skill porte quatre lignes d'état, deux boutons et une case.**
À droite : « pas encore activé », « exemple/skills @ 3f9a1c2 », « nouvelle version :
vérification impossible », « scan : rien de suspect », puis « Retirer… » et « Activer ▾ » ;
dessous, « Utilisable en session autonome ». La description se replie sur deux lignes dans la
moitié gauche. Trois skills prennent un écran entier.
*Correction :* une ligne : nom en demi-gras, description sur une ligne en encre secondaire,
badge du scan, interrupteur « activé » à droite. Origine, commit, nouvelle version,
utilisation, session autonome et « Retirer » passent dans un panneau de détail ouvert au clic
sur la ligne.
*Commande :* `layout`.

**[F7 · P2] Passer outre un danger a l'air d'un geste ordinaire.**
« Activer quand même », sous un cadre rouge qui annonce « Télécharge un script et le lance »,
est un bouton secondaire identique à « Annuler » posé juste à côté. « Retirer « nom » », qui
retire le skill de toutes les IA et supprime la copie d'Orchestra, est aussi un bouton neutre. DESIGN.md demande le rouge pour une action dangereuse ou qu'on ne
peut pas défaire.
*Correction :* « Activer quand même » et « Retirer » en bouton rouge (danger-red), « Annuler »
en bouton secondaire à gauche, focus clavier sur « Annuler ».
*Commande :* `harden`.

## Signaux d'alerte par profil

**Alex (expert pressé).** Il veut couper un skill qui gêne Claude Code. Il ouvre Paramètres ›
IA, ne trouve pas « skills » avec la recherche des paramètres (F13), descend quatre écrans,
trouve sa ligne dans « Tous les projets » : aucun bouton, aucun interrupteur (F2). Pour un
skill d'Orchestra, il passe par « Activer ▾ », puis clique « Tous les projets », qui désactive
sans le dire (F11).

**Sam (clavier et lecteur d'écran).** Ce que le scan a trouvé, les chemins des liens, la
raison d'une case grisée et le sens de « utilisé 3 fois » ne sont que des infobulles de survol
(F6, F9, F14) : au clavier, il n'y a aucun moyen de les lire. Le badge du scan est une couleur
sur un texte (« scan : rien de suspect » en vert), lu sans hiérarchie après trois autres
lignes.

**La personne qui fait travailler des IA (PRODUCT.md, premier public).** Elle veut qu'une
session autonome utilise « pdf-outils ». Elle coche la case : la coche apparaît avant qu'elle
ait validé (F8), puis une carte parle de « use_skill », de « sessions prudentes » et de
« Bash(python3 scripts/extract.py:*) » (F10). Si elle fait défiler sans cliquer « Rendre
utilisable », la case reste cochée à l'écran alors que rien n'est validé.

**Une personne non développeuse (PRODUCT.md, public déduit).** « scan », « commit »,
« @ a1b2c3d », « SKILL.md », « branche principale », « hooks », « dépôt » : elle comprend
qu'il s'agit de sécurité, mais pas ce qu'elle doit vérifier ni si le skill est sûr (F10).
Elle ajoute un pack pour essayer, puis ne retrouve pas ses skills, trois écrans plus bas
(F1).

## Charge cognitive

Cinq points sur huit échouent (charge élevée) : **un seul objet d'attention** (cinq moyens
d'ajouter avant la liste), **regroupement par quatre au plus** (packs, sélection et lignes
d'état de cinq éléments ou plus), **hiérarchie** (tout est en titre demi-gras et paragraphe
gris, la liste des skills n'a pas plus de poids que « Ajouter depuis un dossier »),
**révélation progressive** (tout est ouvert en permanence, y compris 27 noms de skills d'un
pack) et **peu de choix** (douze boutons visibles dans la partie ajout : quatre « Voir et
ajouter… », la sélection, « Rechercher », « Ajouter », « Choisir un dossier… »). Passent : une
chose à la fois dans les confirmations, regroupement des confirmations sous leur skill, rien
à retenir d'un écran à l'autre.

## Parcours émotionnel

Le moment fort est la confirmation : on voit précisément ce qu'un skill va lancer, en rouge
quand c'est grave, et on se sent protégé. Le creux vient avant : arriver dans la section, c'est
tomber sur des packs et des paragraphes ; chercher ses skills, c'est défiler. Et la fin d'un
ajout ne rassure pas assez : la phrase de résultat s'affiche près du bloc d'où l'on a ajouté
(par exemple sous un pack, en haut), loin du skill ajouté, tout en bas.

## Remarques mineures

- **F5 · P2** Quand la recherche de nouvelles versions échoue (pas de réseau, dépôt
  introuvable), chaque skill affiche « nouvelle version : vérification impossible », la raison
  au survol seulement. Une phrase au-dessus de la liste (« Impossible de vérifier les
  nouvelles versions : … · Réessayer »), rien sur les lignes.
- **F6 · P2** Le scan est une ligne de texte colorée (« scan : 1 danger, 2 points à
  vérifier » en rouge, « scan : rien de suspect » en vert sur chaque ligne saine), et ce qu'il
  a trouvé n'est qu'au survol. Un badge à mot (« Sûr », « À vérifier », « Bloqué ») et les
  constats dans le panneau de détail ; pas de vert pour « rien à signaler ».
- **F8 · P2** « Utilisable en session autonome » se coche dès le clic (`ticked = validated ||
  asking`), avant « Rendre utilisable ». Laisser la case vide jusqu'à la validation, ou
  remplacer la case par un lien « Proposer aux sessions autonomes… ».
- **F9 · P2** La case d'un skill dangereux est grisée sans un mot ; la raison n'est que dans
  l'infobulle de la case désactivée. Écrire à côté : « bloqué : le scan a trouvé un danger ».
- **F10 · P2** Jargon : « scan », « commit », « @ a1b2c3d », « SKILL.md », « branche
  principale », « hooks », « use_skill » (« chargé avec use_skill »), « sessions
  prudentes », règles d'outil brutes (« Bash(python3 scripts/extract.py:*) »). « Vérification
  de sécurité », « version du 12/11 », « proposé aux sessions autonomes », règle traduite
  (« lancer python3 scripts/extract.py ») avec la règle brute en encre tertiaire.
- **F11 · P2** Dans « Activer ▾ », chaque ligne bascule : cliquer « Tous les projets » quand
  il est déjà activé le désactive, sans le mot « Désactiver » ; seule la coche le dit. Le
  bouton change de mot (« Activer ▾ » / « Activé ▾ ») mais pas d'allure. « Activer pour tous
  les projets » / « Désactiver pour tous les projets », et l'activation pour un projet depuis
  la page du projet.
- **F12 · P2** Les packs et la sélection sont une section permanente : quatre packs, chacun
  avec sa description, la liste complète de ses skills (27 noms pour un pack) et ses dépôts,
  puis la sélection. Les replier sous la liste en « Suggestions », une ligne par pack, les
  noms des skills dans l'aperçu.
- **F13 · P2** La section est la dernière de l'onglet « IA (MCP) », sous les clés API et
  l'abonnement Claude, et la recherche des paramètres ne la trouve pas. Un onglet « Skills »
  dans Fonctionnalités, ou au moins une entrée de recherche.
- **F14 · P2** Lignes et boutons sans infobulle accessible : chemins des liens, constats du
  scan, raison d'une case grisée, compte d'utilisation ne sont lisibles qu'à la souris. Les
  mettre dans le panneau de détail, atteignable au clavier.
- **F15 · P3** « Retirer… » est à gauche de « Activer ▾ », de même poids : le geste
  destructeur est le plus près du contenu. Le passer dans le panneau de détail.
- **F16 · P3** Pluriels « (s) », contraires à PRODUCT.md : « Changements depuis sa copie :
  {n} fichier(s) », « {n} fichier(s) · … », « … et {n} autre(s) ». (vu dans le code)
- **F17 · P3** L'état vide (« Aucun skill installé pour l'instant. ») arrive après toute la
  partie ajout, sans renvoyer vers les suggestions. « Aucun skill pour l'instant. Commencez
  par une suggestion ou « Ajouter un skill ». » en haut. (vu dans le code)
- **F18 · P3** Un skill copié d'un dossier montre son chemin complet sur la ligne (« copie de
  /Users/…/notes-reunion », jusqu'à 48 caractères) : long et personnel sur une capture.
  « copie d'un dossier », le chemin dans le détail.

## Questions à se poser

- La page doit-elle servir d'abord à gérer ses skills ou à en trouver de nouveaux ? Si c'est
  à gérer, l'ajout tient dans une fenêtre.
- Faut-il montrer les skills installés par Claude Code ou Codex eux-mêmes, si Orchestra ne
  peut rien en faire ? Ou seulement les compter (« 3 autres skills, gérés par vos IA ») ?
- Le scan doit-il être visible tant qu'il ne trouve rien ? Un skill sain pourrait n'avoir
  aucun badge, et seuls « À vérifier » et « Bloqué » se verraient.

## Tous les constats

| ID | P | H | Où | Quoi | Correction |
|---|---|---|---|---|---|
| F1 | P1 | 6, 8 | `skills_settings`, `skill_from_github` | Skills installés après trois écrans d'ajout | « Vos skills » d'abord ; ajout derrière un bouton |
| F2 | P1 | 4, 2 | `skills_settings` (groupes), « Ajoutés à Orchestra » | Deux listes, rangées par origine et par portée, lignes différentes | Une liste, origine en étiquette |
| F3 | P2 | 8, 10 | `row` de GitHub, dossier, skills.sh, packs, sélection | Six paragraphes, garanties redites | Fenêtre « Ajouter un skill », une phrase de garantie |
| F4 | P2 | 8 | `added_skill_status` | Quatre lignes d'état, deux boutons et une case par skill | Ligne simple ; détail au clic |
| F5 | P2 | 9, 8 | `update_label` | « vérification impossible » sur chaque ligne | Une phrase au-dessus de la liste |
| F6 | P2 | 6, 8 | `added_skill_status` (scan) | Scan en texte coloré, constats au survol, vert partout | Badge à mot ; constats dans le détail |
| F7 | P2 | 5, 4 | `danger_confirmation`, `removal_confirmation` | « Activer quand même » et « Retirer » en boutons neutres | Boutons rouges, « Annuler » d'abord |
| F8 | P2 | 1, 5 | `autonomous_toggle` | Case cochée avant la validation | Vide jusqu'à « Rendre utilisable » |
| F9 | P2 | 6, 9 | `autonomous_toggle` (danger) | Case grisée sans raison visible | « bloqué : le scan a trouvé un danger » |
| F10 | P2 | 2 | Lignes, aperçu, confirmations | scan, commit, SKILL.md, use_skill, sessions prudentes, règles brutes | Mots simples, règle brute en tertiaire |
| F11 | P2 | 3, 4 | `switch_menu` | Une ligne déjà activée désactive sans le dire | « Activer / Désactiver pour… » |
| F12 | P2 | 8 | `skill_packs`, `skill_selection` | Packs et sélection permanents, 27 noms | Suggestions repliées sous la liste |
| F13 | P2 | 7, 6 | Onglet IA (MCP) | Section enfouie, absente de la recherche | Onglet ou entrée de recherche |
| F14 | P2 | 7 | Infobulles de survol | Détails hors de portée du clavier | Panneau de détail |
| F15 | P3 | 4 | Ligne d'un skill d'Orchestra | « Retirer… » avant « Activer ▾ », même poids | Dans le détail |
| F16 | P3 | 4 | `skill_preview`, `scan_lines`, `autonomous_confirmation` | Pluriels « (s) » | Accord selon le nombre |
| F17 | P3 | 8 | `skills_settings` (vide) | État vide en bas, sans piste | En haut, avec les suggestions |
| F18 | P3 | 8 | `skill_fetched_where` | Chemin complet sur la ligne | « copie d'un dossier » ; chemin dans le détail |

Total : 2 P1, 12 P2, 4 P3.

## Ce que couvrent les étapes suivantes

Les étapes déjà ouvertes du projet en traitent une bonne part : lignes simples avec
interrupteur (F4, F15), un seul bouton « Ajouter un skill » (F3), panneau de détail (F6, F14,
F18), badge du scan (F6), packs repliés en suggestions (F12), activation depuis la page projet
(F11). L'étape « appliquer les recommandations » reste pour F1, F2, F5, F7 à F11, F13, F16 et
F17.

## Suite donnée (08/12/2026)

Appliqués, selon la réponse de la personne (les 2 majeurs et tous les moyens restants, onglet
compris ; les mineurs F16 et F17 restent) :

Captures « après » (08/12/2026, mêmes skills fictifs, copiés directement dans le dossier de
données de test car l'ajout par dossier passe maintenant par un sélecteur du système) :
[l'onglet Skills](apres/skills-haut.png) (avec la phrase d'échec de la recherche de nouvelles
versions, le dépôt fictif étant injoignable), [la fenêtre « Ajouter un
skill »](apres/skills-ajout.png), [le détail d'un skill bloqué](apres/skills-detail.png), [la
confirmation d'un danger](apres/skills-danger.png), [le menu « Pour un
projet »](apres/skills-menu-projet.png), [la confirmation « session
autonome »](apres/skills-autonome.png).

- F1 : la section est un onglet ; « Vos skills (n) » vient juste sous le titre, avec « Ajouter
  un skill… » à sa droite ; les packs suggérés restent repliés sous la liste.
- F2 : une seule liste. Les skills d'Orchestra d'abord, puis ceux que les IA lisent dans leurs
  propres dossiers, sur les mêmes lignes, avec l'interrupteur grisé et « géré par Claude Code »
  (et « · projet « Site » » pour un skill de projet).
- F5 : un échec de la recherche de nouvelles versions tient en une phrase au-dessus de la liste,
  avec « Réessayer » (raison entière au survol) ; plus rien sur les lignes.
- F7 : « Activer quand même » et « Retirer « nom » » sont des boutons rouges, après « Annuler »,
  qui prend le focus clavier quand rien d'autre ne l'a.
- F8 : la case « Utilisable en session autonome » ne se coche qu'une fois la validation faite.
- F9 : la case grisée d'un skill bloqué dit à côté « bloqué : la vérification de sécurité a
  trouvé un danger ».
- F10 : « scan » devient « vérification de sécurité » ; « commit » et « @ » deviennent
  « version » ; plus de « use_skill », de « sessions prudentes » ni de « SKILL.md » ; « Hooks »
  devient « Déclencheurs » ; les règles d'outil sont dites en mots (« lancer « python3
  scripts/extract.py … » »), la règle brute à côté en gris clair.
- F11 : chaque ligne du menu « Pour un projet ▾ » dit ce qu'un clic fait (« Activer pour tous
  les projets », « Désactiver pour tous les projets », « activer » ou « désactiver » à côté de
  chaque projet).
- F13 : onglet « Skills » dans Fonctionnalités (Paramètres › Skills), que la recherche des
  paramètres trouve aussi par « skill », « catalogue », « github » ou « sécurité ».

## Notes de l'exécution

- Cible : `src/app/skills_ui.rs` (section Skills de Paramètres › IA). Pas de liste
  d'exclusions (`.impeccable/critique/ignore.md` absent).
- Revue seule, en un seul contexte ; détecteur et surimpression non applicables (app native).
- Le lanceur `impeccable` n'est pas installé dans le dépôt (skill servi par `use_skill`) : pas
  d'instantané dans `.impeccable/critique/`, pas de tendance. Ce fichier et la page « Revue
  design » d'Orchestra en tiennent lieu.
- Copie de test arrêtée après les captures. Dossier personnel (`HOME`) et données dans un
  dossier temporaire : aucun skill ni réglage d'une IA de l'ordinateur n'a été lu ni changé.
  Les confirmations ouvertes ont été annulées ; rien n'a été activé.
