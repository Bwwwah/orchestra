# Page projet : trois pistes à comparer

Suite de la [deuxième critique](page-projet-2.md), le 12/12/2026. Question posée : quelle
structure donne du relief à la page projet, avec moins de hauteur et moins de mots ?

Les trois pistes sont dessinées dans l'app, sur la vraie page et avec le même projet de test
([projet-test.json](projet-test.json)). C'est un prototype à jeter : on peut regarder, mais rien
n'est enregistré et les boutons ne font rien.

## Les captures

Elles sont dans [pistes/](pistes/), réduites à 1320 pixels de large, au zoom de 110 %. La page
actuelle, pour comparer : [haut](avant-2/projet-haut.png), [tâches](avant-2/projet-taches.png),
[bas](avant-2/projet-bas.png).

| Piste | Sombre, 1200 × 782 | Clair, 1200 × 782 | Sombre, 1555 × 909 | Sombre, 582 × 436 |
|---|---|---|---|---|
| **A · Grille** | [haut](pistes/sombre-grille.png), [bas](pistes/sombre-grille-bas.png) | [haut](pistes/clair-grille.png) | [haut](pistes/large-grille.png) | [haut](pistes/petite-grille.png) |
| **B · Colonnes** | [page entière](pistes/sombre-colonnes.png) | [page entière](pistes/clair-colonnes.png) | [page entière](pistes/large-colonnes.png) | [haut](pistes/petite-colonnes.png) |
| **C · En-tête riche** | [haut](pistes/sombre-entete.png), [bas](pistes/sombre-entete-bas.png) | [haut](pistes/clair-entete.png) | [haut](pistes/large-entete.png) | [haut](pistes/petite-entete.png) |

## Ce que chacune propose

**A · Grille.** Tout est une tuile. L'anneau d'avancement et les questions en haut, puis une tuile
par thème avec sa barre et ses tâches, puis l'état des lieux et les sessions.
*Pour :* on voit tout de suite quel thème avance. *Contre :* les titres de tâche passent sur deux
lignes ou sont coupés, des tuiles restent à moitié vides, et beaucoup de cadres se valent. Avec
quinze thèmes, la grille redevient très haute.

**B · Colonnes.** Le travail à gauche, à plat : les questions, puis les tâches. À droite, un
panneau sur toute la hauteur dit où en est le projet et qui y travaille.
*Pour :* la seule piste qui tient en un écran ; chaque chose a une place fixe. *Contre :* la plus
classique, elle ressemble à d'autres outils de suivi ; le panneau prend un tiers de la largeur.

**C · En-tête riche.** Un bandeau dessine le projet comme une partition : une barre par tâche,
rangée par thème. Haute et verte, elle est faite ; moyenne et bleue, en cours ; basse, à faire.
Dessous, la tâche en cours et l'IA qui a travaillé en dernier.
*Pour :* la seule forme qui n'appartient qu'à Orchestra ; les titres de tâche tiennent en entier.
*Contre :* les sections restent empilées, et l'état des lieux passe sous le premier écran.

## Les mesures

| Consigne | Aujourd'hui | A | B | C |
|---|---|---|---|---|
| Hauteur, fenêtre par défaut | environ 1 830 points | 863 | 680 | 894 |
| En écrans de 703 points (1,3 au plus) | 2,6 | 1,23 | 0,97 | 1,27 |
| Mots d'interface (80 au plus) | 166 | 53 | 43 | 52 |
| Tâches visibles sans défiler (3 au moins) | 0 | 8 | 8 | 8 |
| Avancement et première question sans défiler | question seule | oui | oui | oui |
| Dernière session sans défiler | non | oui | oui | l'IA et l'heure, sans le titre |
| Hauteur, petite fenêtre | non mesurée | 1 703 | 1 213 | 1 241 |

Les hauteurs viennent du prototype lui-même. Les mots sont comptés à la main, nombres et dates
compris ; un nom de thème répété compte comme un mot d'interface.

## Les composants et leurs autres usages

| Composant | Pistes | Où il servirait aussi |
|---|---|---|
| Anneau d'avancement | A, B | Cartes de Projets, Accueil |
| Partition (une barre par tâche) | C | Cartes de Projets en petit, Orchestration |
| Ligne de question, une seule ouverte | A, B, C | Boîte de réception |
| Ligne de session (IA, titre, âge) | A, B, C | Orchestration |
| Champ d'une ligne avec sa flèche | A, B, C | Discussion, question rapide |

## Recommandation

**B, avec la partition de C en haut de la colonne de gauche, à la place de l'anneau.** B règle la
hauteur et la largeur, les deux défauts de structure (G1, G2). La partition apporte ce qui manque à
B : une forme propre à Orchestra. Cela ajouterait une soixantaine de points, soit environ 1,05
écran. Ce mélange n'a pas été dessiné : c'est une estimation.

## Ce que le prototype ne montre pas

- Les rapports, la discussion, les versions, les membres et les notes de la personne. La page de
  test n'en a pas ; la proposition reste de mettre les notes en pleine largeur dessous.
- Une session en cours et un projet Git.
- La barre de page dans la petite fenêtre : le nom et « Conversation » se superposent toujours
  (G13). C'est un défaut de la barre, à corriger avec la piste choisie.
- Seul le haut de la petite fenêtre est en capture ; le thème clair n'y a pas été essayé.

## La piste choisie

La recommandation : B, avec la partition de C. Elle est appliquée le 12/12/2026 et le prototype est
supprimé. Les sections de droite sont dans `src/app/projects/panel.rs`, les composants réutilisables
dans `src/app/parts.rs`. Mesures sur le même projet de test, dans la fenêtre par défaut :

| Consigne | Avant | Après |
|---|---|---|
| Hauteur en écrans (1,3 au plus) | 2,6 | environ 1,1 |
| Mots d'interface (80 au plus) | 166 | 57 |
| Tâches visibles sans défiler (3 au moins) | 0 | 5 |
| Avancement, première question et dernière session sans défiler | question seule | oui |

Les mots sont comptés à la main sur la capture, comme plus haut.
