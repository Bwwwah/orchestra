# Revue design : la page projet, deuxième critique

Method: design review only (detector not applicable, native platform).

Critique impeccable (`critique`, avec la grille de `layout`) du 12/12/2026, après la première
passe ([page-projet.md](page-projet.md)) et le retour de la personne : page peu différenciée,
trop verticale et compacte, sans relief, verbeuse. Elle ne porte que sur trois sujets :
**la hiérarchie visuelle, la largeur, le texte en trop**. Les constats sont numérotés G1 à G14
pour ne pas se mélanger aux F1 à F16 de la première critique. Aucun code n'a été modifié.

Ce qui a été regardé : un projet réaliste ([projet-test.json](projet-test.json) : 11 tâches en
5 thèmes, 2 questions, 3 sessions de 2 IA, 2 décisions), dans une copie isolée, au zoom de
110 %. Captures, toutes réduites à 1320 pixels de large :

| Fenêtre (en points, au zoom de 110 %) | Captures |
|---|---|
| 1200 × 782, sombre (taille par défaut) | [haut](avant-2/projet-haut.png), [tâches](avant-2/projet-taches.png), [bas](avant-2/projet-bas.png) |
| 1200 × 782, clair | [haut](avant-2/projet-clair.png) |
| 1555 × 909, sombre | [haut](avant-2/projet-large.png) |
| 582 × 436, sombre (fenêtre minimale de 640 × 480) | [haut](avant-2/projet-petite.png), [question rapide](avant-2/projet-petite-question.png) |

Limite : aucune IA n'est branchée dans la copie de test. « Lancer une IA » y est donc grisé, avec
sa phrase d'explication. Ni une session en cours ni un projet Git n'ont été vus à l'écran.

## Les mesures

| Mesure | Aujourd'hui | Ce que cela veut dire |
|---|---|---|
| Hauteur de la page | environ 1 830 points, soit 2,6 écrans | Il faut faire défiler deux fois pour voir les sessions |
| Première tâche | à environ 1 040 points du haut | Aucune tâche sur le premier écran, ni sur la fenêtre large |
| Deux questions sans réponse | environ 350 points, la moitié de l'écran | L'urgent chasse tout le reste |
| Largeur utilisée, fenêtre par défaut | 760 points sur 930 (81 %) | Une seule colonne |
| Largeur utilisée, fenêtre de 1555 | 760 points sur 1 290 (59 %) | 530 points vides, et toujours 2 écrans de haut |
| Mots de l'interface | 166 | Plus que les 151 mots écrits par la personne et ses IA |

Les mots sont comptés à la main sur les captures du projet de test, sans la barre latérale ni la
barre de page.

## Note de santé (heuristiques de Nielsen)

| # | Heuristique | Note | Problème principal (et ce qui vaut le point suivant) |
|---|---|---|---|
| 1 | Visibilité de l'état du système | 3 | L'avancement est un texte gris de 12,5 points (G5) → 4 |
| 2 | Langage du monde réel | 3 | « notée par l'IA » ne dit rien à un débutant (G10) → 4 |
| 3 | Contrôle et liberté | 3 | Rien de neuf par rapport à la première critique |
| 4 | Cohérence et standards | 2 | Trois styles de section sur une page (G3, G4) → 3 |
| 5 | Prévention des erreurs | 3 | Rien de neuf |
| 6 | Reconnaître plutôt que se souvenir | 3 | Les tâches et les sessions ne se voient qu'en défilant (G1) → 4 |
| 7 | Souplesse et efficacité | 3 | Répondre à deux questions et voir les tâches : trois écrans (G1, G6) → 4 |
| 8 | Esthétique et minimalisme | 1 | Même poids partout, plus de mots d'interface que de contenu (G2, G3, G7) → 2 |
| 9 | Reconnaître et réparer les erreurs | 3 | Le bouton grisé explique, mais n'emmène pas au réglage (G8) → 4 |
| 10 | Aide et documentation | 3 | L'aide est partout, même quand on ne la demande pas (G7) → 4 |
| **Total** | | **27/40** | **Acceptable** |

Le total monte de 25 à 27 grâce aux corrections F1 à F16, mais l'heuristique 8, celle dont la
personne parle, descend de 2 à 1 : ce projet plus rempli montre ce que le petit « Projet
exemple » cachait.

## Le dessin est-il propre à Orchestra ?

**Non, toujours pas.** Cachez les mots : il reste un grand emoji, un titre de 40 points et une
colonne de listes. C'est une page de Notion. Ce qui n'appartient qu'à Orchestra (des IA qui
travaillent, une part du projet faite, une question en attente) n'a aucune forme à elle : tout est
écrit, rien n'est dessiné. « 3 sur 11 faites » est la donnée la plus utile de la page et c'est l'un
de ses textes les plus pâles.

## Impression générale

La première passe a mis les bonnes choses dans le bon ordre, mais dans la même colonne, au même
poids. **Plus on range verticalement, plus la page s'allonge.** Le défaut est dans la structure :
il ne se corrige ni par des espaces ni par des couleurs. La plus grande chance est de mettre côte à
côte ce qui se lit ensemble : où en est le projet, ce qui reste à faire, qui y travaille.

## Ce qui marche, à garder

- **La bande orange des questions** est la seule surface qui se détache, en clair comme en
  sombre. Elle prouve qu'un fond teinté et un bord suffisent : pas besoin d'ombres.
- **L'état des lieux replié** : une ligne par rubrique et « +2 ». C'est la bonne densité, celle
  que les autres sections devraient avoir.
- **Le rond bleu de la tâche en cours** se repère sans lire.

## Problèmes prioritaires

**[G1 · P1] Une seule colonne, quelle que soit la largeur.**
La page garde 760 points de large dans une fenêtre de 1200 comme de 1555. Le titre de tâche le plus
long occupe les deux tiers de sa ligne, la plupart moins de la moitié. Il faut 2,6 écrans pour un
projet de taille moyenne. « Pleine largeur » ne règle rien : elle allonge les lignes sans rien
mettre à côté. *Cause :* chaque section est un bloc du texte de la page, et le texte n'a pas de
blocs en colonnes. La fonction `columns` (`projects.rs:1820`) sait ranger des cartes côte à côte,
mais elle n'est appelée qu'en « Lecture seule », et avec une seule colonne.
*Correction :* deux zones dès que la page offre environ 900 points (fenêtre par défaut) : une
principale (questions, tâches) et une latérale d'environ 300 points (état des lieux, sessions).
Une seule colonne en dessous. *Commande :* `layout`.

**[G2 · P1] Le regard n'a pas de point d'arrivée.**
Plissez les yeux : on voit l'emoji, le titre, la bande orange, puis une trame grise régulière. Les
titres de section (12,5 points, encre seconde) sont plus petits et plus pâles que les lignes
qu'ils annoncent (14 points, encre pleine). « Tâches », le cœur de la page, pèse autant que
« Rapports », qui est vide. *Correction :* trois niveaux, pas plus. Un : l'avancement et ce qui
attend. Deux : les tâches, avec un titre de 16 points (`HEADING`). Trois : le reste, en petit, dans
la zone latérale. *Commande :* `layout`, puis `typeset`.

**[G3 · P1] Les sections n'ont ni surface ni bord.**
C'est voulu par le code : `as_sections` (`projects.rs:744`) retire le fond, le bord et l'ombre des
cartes sur cette page seulement, et le test `the_project_page_sections_have_no_frame` le vérifie.
DESIGN.md l'écrit aussi (« les sections ne sont plus des cartes »). L'accueil et les autres écrans
ont gardé leurs cartes : la page la plus importante est la plus plate. *Correction :* rendre une
surface aux zones de niveau un et deux (papier second, bord de 1 px, coin de 12), et laisser le
niveau trois à plat. Pas une carte par section : sept cadres égaux seraient aussi monotones que
sept sections sans cadre. Changer la règle de DESIGN.md et le test dans le même commit.
*Commande :* `bolder`.

**[G6 · P1] Deux questions prennent la moitié de l'écran.**
Chaque question répète la puce « À répondre », un champ de deux lignes, un bouton grisé et
« ⌘ Entrée pour envoyer » : environ 160 points. À quatre questions, plus rien d'autre n'est
visible. *Correction :* une ligne par question ; seule la première est ouverte, avec un champ
d'une ligne et une flèche d'envoi. Les autres s'ouvrent au clic. La puce disparaît : la bande
orange et son titre le disent déjà. *Commande :* `distill`.

**[G7 · P1] L'interface parle plus que le projet.**
166 mots d'interface pour 151 mots de contenu. Le détail et la cible sont dans « Le texte en
trop ». *Commande :* `distill`, puis `clarify`.

**[G13 · P1] Dans la petite fenêtre, deux défauts bloquent la lecture.**
Le nom du projet et « Conversation » s'écrivent l'un sur l'autre dans la barre de page, et la
question rapide sort de la fenêtre (« Avis d'abo… »). PRODUCT.md veut que tout tienne en 640 × 480.
*Cause :* le fil d'Ariane n'est pas coupé (`chrome.rs:1353`) et les boutons sont posés depuis la
droite ; la question rapide réserve 180 points quoi qu'il arrive (`projects.rs:8133`).
*Correction :* couper le nom avec « … » et passer « Conversation » et « Inviter » en icônes
nommées ; ne garder que la flèche d'envoi dans la question rapide. *Commande :* `adapt`.

## Le texte en trop

Règle proposée : **un mot reste s'il change ce que la personne va faire ; sinon il va au survol,
dans un menu, ou disparaît.** Le lecteur d'écran garde le libellé complet.

| Aujourd'hui | Proposé | Où va le reste |
|---|---|---|
| « Lancer une IA » grisé + « Pour lancer une IA, branchez d'abord Claude Code (Paramètres › IA). » | Un bouton actif « Brancher une IA » | Le bouton ouvre Paramètres › IA |
| « 2 questions vous attendent » + 2 puces « À répondre » | « 2 questions » | La bande orange le dit déjà |
| « Répondre à l'IA… », « Répondre », « ⌘ Entrée pour envoyer » (× 2) | « Répondre… » et une flèche | Raccourci au survol de la flèche |
| « Question rapide à l'IA, ex. « telle fonctionnalité… » », « Demander → », « Avis d'abord » | « Demander à l'IA… » et une flèche | « Avis d'abord » dans un menu de la flèche |
| « 3 sur 11 faites » | Une barre ou un anneau, et « 3/11 » | Phrase complète pour le lecteur d'écran |
| « Filtrer », « Suggérer des tâches », « Depuis un texte » | Un entonnoir ; un menu sur « + » | Libellés dans le menu |
| « Voir plus » sous l'état des lieux | Rien | Un clic sur « +2 » ouvre la rubrique |
| Cadres « Claude Code 2 » et « Codex 1 », puis la même puce sur chaque ligne | La puce seule | Rien à reprendre |
| « notée par l'IA · il y a 18 h » | « 18 h » | Au survol |
| « Cliquer sur une session pour la reprendre. », « Effacer l'historique » | Rien | Au survol ; menu « … » des sessions |
| « Rapports » vide, « Discussion » vide et leurs phrases | Un bouton « Discussion » ; « Rapports » dès le premier rapport | Rien à reprendre |

Avec ces coupes, le même écran passe de **166 à 51 mots d'interface** (− 69 %), au-delà du
« moitié moins » demandé. Aucun mot du projet lui-même n'est coupé.

Attention à F11 : « 1 sur 4 faites » avait remplacé « 1 / 4 » parce que le nombre n'avait pas
d'unité. « 3/11 » ne revient que **collé à une barre ou à un anneau**, qui donne cette unité.

## Signaux d'alerte par profil

**Alex (expert pressé).** Il vient répondre et voir si l'IA avance. Il répond à deux questions, puis
défile d'un écran et demi pour la tâche en cours et de deux écrans pour la session. L'explication
« Cliquer sur une session pour la reprendre. » reste affichée à sa centième visite.

**Sam (vue basse, clavier, lecteur d'écran).** L'encre tertiaire est sous le seuil de 4,5 pour 1 :
environ 2,7 en clair et 4,1 en sombre (calculé sur les couleurs de DESIGN.md). Or elle porte les
dates, le compteur des tâches et presque toutes les actions discrètes (G11).

**La personne qui fait travailler des IA (PRODUCT.md).** Elle pose Orchestra à côté d'un terminal.
En fenêtre étroite, la barre de page devient illisible (G13).

## Charge cognitive

Quatre points sur huit échouent (charge élevée) : **un seul objet d'attention**, **hiérarchie
visuelle**, **regroupement** (une tâche, sa session et sa question sont dans trois sections
éloignées) et **peu de choix** (autour des tâches : filtrer, nouvelle tâche, suggérer, depuis un
texte, plus les actions de chaque ligne).

## Tous les constats

| ID | P | H | Où | Quoi | Correction |
|---|---|---|---|---|---|
| G1 | P1 | 6, 7 | `projects.rs::project_panel`, texte de la page | Une colonne de 760 points à toutes les largeurs | Deux zones dès 900 points environ |
| G2 | P1 | 8 | `card_title`, titres de section | Titres plus pâles que leur contenu, tous égaux | Trois niveaux ; « Tâches » en 16 points |
| G3 | P1 | 8, 4 | `as_sections`, `card` | Aucune surface sur cette page | Surface pour les niveaux un et deux |
| G4 | P2 | 4 | Sessions IA | Cadres autour des IA alors que les sections n'en ont pas : le détail ressort plus que l'ensemble | Retirer ces cadres |
| G5 | P2 | 1 | Titre « Tâches » | L'avancement est un texte pâle | Barre ou anneau en tête de page |
| G6 | P1 | 8, 7 | `waiting_band`, `question_list` | Environ 160 points par question | Une ligne ; une seule ouverte |
| G7 | P1 | 8, 10 | Toute la page | 166 mots d'interface | 51 mots (tableau ci-dessus) |
| G8 | P2 | 9 | `launch_button`, `launch_block_line` | Bouton mort et phrase à suivre soi-même | Bouton actif qui mène au réglage |
| G9 | P2 | 8 | En-tête | Emoji, titre, statut et phrase sur environ 190 points, avec un grand vide à droite | Tout sur une ligne : icône, titre, statut, avancement, bouton |
| G10 | P2 | 2, 8 | `sessions_card` | L'IA nommée deux fois par ligne ; « notée par l'IA » | La puce seule, le reste au survol |
| G11 | P2 | 8 | Encre tertiaire (`Tone`) | Contraste d'environ 2,7 en clair, 4,1 en sombre | Encre seconde pour ce qui se lit ou se clique, à foncer un peu en clair (4,3 aujourd'hui) |
| G12 | P3 | 8 | `reports_section`, `discussion_section` | Deux sections vides gardent titre, phrase et trait | Rien tant que c'est vide |
| G13 | P1 | 8 | `chrome.rs::page_top_bar`, `quick_question` | Textes superposés et champ coupé en petite fenêtre | Couper le nom, passer en icônes |
| G14 | P3 | 8 | Liste des tâches | Un titre de thème pour une seule tâche (Export, Tests, Docs) : environ 400 points pour 8 tâches | Le thème en petit au bout de la ligne s'il n'a qu'une tâche |

Total : 6 P1, 6 P2, 2 P3.

## Consignes pour les trois pistes

Ce que chaque piste (grille, colonnes, en-tête riche) doit montrer, avec
[projet-test.json](projet-test.json) et les mêmes fenêtres, pour qu'on puisse les comparer :

1. Sur le premier écran par défaut : l'avancement, la première question, **au moins trois tâches**
   et la dernière session.
2. La page du projet de test en **1,3 écran au plus** (2,6 aujourd'hui).
3. **80 mots d'interface au plus** (166 aujourd'hui).
4. Une seule colonne propre dans la petite fenêtre, et les deux thèmes.
5. Un composant dédié seulement s'il sert ailleurs : l'avancement irait aussi sur les cartes de
   Projets, la ligne de question dans la Boîte de réception, la ligne de session dans
   Orchestration.

**La difficulté à trancher dans ces pistes :** les sections sont aujourd'hui des blocs que la
personne peut déplacer, supprimer et entourer de ses notes. Une mise en page en zones doit dire ce
que devient cet ordre. Proposition : Orchestra range lui-même les blocs vivants dans les deux
zones, en gardant leur ordre dans chacune ; les notes restent en pleine largeur dessous ; un bloc
retiré reste retiré.

## Questions à se poser

- Si la page ne pouvait montrer que cinq choses, lesquelles ? Rapports et Discussion n'en seraient
  sans doute pas.
- L'emoji et le titre de 40 points servent-ils encore, alors que le nom est déjà dans l'onglet, la
  barre de page et la barre latérale ?
- La question rapide doit-elle rester sur la page, alors que « Conversation » est en haut à droite ?

Questions skipped: delegated run. La session est autonome et le choix appartient à l'étape
suivante, où la personne compare les trois pistes en captures.

## Notes de l'exécution

- Cible : `src/app/projects.rs` et ce qu'elle affiche. Aucune liste d'exclusions.
- Une seule IA, sans sous-agent : la méthode prévue pour une app native.
- Lanceur `impeccable` absent du dépôt (skill servi par `use_skill`) : contexte lu directement dans
  PRODUCT.md et DESIGN.md, pas d'instantané dans `.impeccable/critique/`, pas de tendance.
- Hauteurs et largeurs relevées sur les captures, à quelques points près.
- Les quatre copies de test ont été arrêtées ; leurs données étaient dans un dossier temporaire.

## Suite donnée (12/12/2026)

La piste choisie ([page-projet-pistes.md](page-projet-pistes.md)) est appliquée. Les captures
« après » sont dans [apres-2/](apres-2/) : même projet de test, mêmes fenêtres, même zoom et même
taille d'image que les « avant ». Les âges affichés diffèrent (« 18 h », « 1 j ») parce que les
captures n'ont pas été prises le même jour.

| Fenêtre (en points) | Avant | Après |
|---|---|---|
| 1200 × 782, sombre, haut | [avant](avant-2/projet-haut.png) | [après](apres-2/projet-haut.png) |
| 1200 × 782, sombre, bas | [tâches](avant-2/projet-taches.png), [bas](avant-2/projet-bas.png) | [après](apres-2/projet-bas.png) : un seul défilement suffit |
| 1200 × 782, clair | [avant](avant-2/projet-clair.png) | [après](apres-2/projet-clair.png) |
| 1555 × 909, sombre | [avant](avant-2/projet-large.png) | [après](apres-2/projet-large.png) : toutes les tâches et les sessions se voient sans défiler |
| 582 × 436, sombre, haut | [avant](avant-2/projet-petite.png) | [après](apres-2/projet-petite.png) |
| 582 × 436, sombre, question à l'IA | [avant](avant-2/projet-petite-question.png) | [après](apres-2/projet-petite-question.png) |

Ce que les captures montrent :

- **G1, G2, G3, G5** : deux zones, l'avancement en une barre par tâche avec « 3/11 », « Tâches » en
  grand titre, et un fond propre au panneau de droite. Les tâches restent à plat, sans cadre.
- **G4, G10, G12, G14** : une puce d'IA par session et plus de cadre autour, aucune section vide,
  le thème au bout de la ligne quand il n'a qu'une tâche.
- **G6, G7, G8** : une seule question ouverte, une flèche pour envoyer, « Brancher une IA » actif.
- **G9** : l'icône et le nom sur une ligne ; le statut et le bouton restent sur la ligne d'après.
- **G13** : le nom est coupé par « … », « Conversation » et « Inviter » sont en icônes, et le champ
  de question tient dans la fenêtre.

Ce qui reste visible :

- Dans la fenêtre par défaut, le titre de tâche le plus long et un titre de session sont coupés.
- Dans la petite fenêtre, aucune tâche n'est sur le premier écran, la deuxième question est coupée
  jusqu'au clic et trois thèmes n'ont pas leur nom sous leur barre.
- Le contraste (G11) n'a pas été mesuré sur ces captures. Ni une session en cours ni un projet Git
  n'ont été vus.
