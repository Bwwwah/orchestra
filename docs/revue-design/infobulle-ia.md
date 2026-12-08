# Revue design : l'infobulle de consommation des IA

Critique impeccable (`critique`) du bloc de consommation en bas de la barre latérale et de
ses infobulles (`src/app/ai_ui.rs` : `usage_widget`, `claude_usage_tile`, `other_usage_tile`,
`usage_row`, `row_figures`, `row_figure`, `rtk_explanation`, `vibe_details`,
`vibe_budget_note`), faite le 07/12/2026 sur la branche
`orchestra/auto-orchestra-20261207-195305`.

Méthode : revue de conception seule (détecteur non applicable : Orchestra est une app egui
native, sans balisage web). Une seule IA, sans sous-agent : aucun n'était disponible dans la
session.

Ce qui a été regardé : une copie isolée (`ORCHESTRA_DRIVE`, fichier de test
`workspace-v0.8.6.json`), thème sombre, fenêtre de 1200 × 782 points. Claude avec des chiffres
fictifs (5 h à 78 %, semaine à 41 %) ; Codex, Mistral Vibe et GitHub Copilot avec les relevés
réels de cet ordinateur, après « Vérifier » dans Paramètres › IA. Captures « avant » : [le
bloc à quatre IA](avant/ia-bloc.png), [infobulle de Claude](avant/ia-infobulle-claude.png),
[infobulle de Codex](avant/ia-infobulle-codex.png), [infobulle de
Copilot](avant/ia-infobulle-copilot.png). L'infobulle de Mistral a été vue mais pas gardée
(elle nomme le forfait de la personne). Ni le thème clair, ni la fenêtre minimale, ni une barre
latérale étroite, ni Claude non suivi (« Afficher »), ni la ligne RTK, ni Antigravity (« non
lisible »), ni un relevé en échec n'ont été vus à l'écran : les constats qui les concernent
viennent du code.

## Note de santé (heuristiques de Nielsen)

| # | Heuristique | Note | Problème principal (et ce qui vaut le point suivant) |
|---|---|---|---|
| 1 | Visibilité de l'état du système | 2 | Les chiffres se lisent d'un coup d'œil, mais rien ne dit que les sessions autonomes sont arrêtées par la limite (F1) ; un vieux relevé a le même air qu'un frais (F12) → 3 |
| 2 | Langage du monde réel | 2 | « Session (5 h) » croise les sessions d'IA d'Orchestra ; « jetons », « ligne d'état », formule RTK (F6, F10, F11) → 3 |
| 3 | Contrôle et liberté | 3 | Tout est en lecture ; le clic ouvre Paramètres › IA sans l'annoncer (F8) → 4 |
| 4 | Cohérence et standards | 2 | Deux infobulles différentes (barres et 440 points pour Claude, texte sur 230 pour les autres), deux formats de ligne, noms qui changent entre la ligne et l'infobulle (F3, F4, F5) → 3 |
| 5 | Prévention des erreurs | 3 | « Afficher » change la ligne d'état de Claude Code en un clic, expliqué en jargon (F10) → 4 |
| 6 | Reconnaître plutôt que se souvenir | 2 | Les limites des sessions autonomes (60 % sur 5 h, réserve de la semaine) sont à retenir depuis les Paramètres : la barre ne les montre pas (F1) → 3 |
| 7 | Souplesse et efficacité | 2 | Le détail ne s'ouvre qu'au survol : ni clavier, ni moyen de le garder ouvert (F9) → 3 |
| 8 | Esthétique et minimalisme | 2 | L'heure de remise à zéro dite trois fois, « 22 % restant » à côté de « 78 % », infobulle de Claude qui couvre les autres lignes (F2, F7) → 3 |
| 9 | Reconnaître et réparer les erreurs | 3 | Copilot « non lu » et le budget de Mistral disent pourquoi ; la ligne de Mistral renvoie au survol (« (survol) ») (F14) → 4 |
| 10 | Aide et documentation | 3 | Chaque infobulle dit d'où viennent les chiffres ; l'explication RTK est un paragraphe de 600 caractères (F11) → 4 |
| **Total** | | **25/40** | **Acceptable** |

## Le dessin est-il propre à Orchestra ?

**Le bloc, oui ; l'infobulle, non.** Le bloc fermé est bien à Orchestra : une ligne par IA
branchée, sa marque, son nom et ses chiffres, d'une hauteur fixe qui ne pousse pas la barre
latérale. C'est le « coup d'œil » que PRODUCT.md promet. L'infobulle, elle, est un compteur
d'abonnement comme celui de n'importe quel outil : des pourcentages, des barres et des
heures. Ce que seul Orchestra sait n'y est pas : **où ses sessions autonomes s'arrêtent**
(60 % de la fenêtre de 5 h, la réserve de la semaine gardée pour la personne), et **si elles
sont arrêtées en ce moment**. C'est pourtant la promesse de positionnement : « une IA s'arrête
avant d'entamer la part qu'elle garde pour elle ».

Détecteur automatique : non applicable (app native egui). Aucune surimpression.

## Impression générale

Le bloc fermé marche : quatre IA en quatre lignes de 26 points, des chiffres colorés seulement
par leur niveau. L'infobulle déçoit : celle de Claude est un grand panneau de 440 points qui
déborde sur la page et cache les trois autres lignes, avec la même heure de remise à zéro dite
trois fois ; celles des autres IA sont des lignes de texte sans barre. Le plus grand manque :
avec Claude à 78 % sur 5 h, les sessions autonomes sont déjà arrêtées (limite par défaut à
60 %), et rien ne le dit, ni dans la ligne ni dans l'infobulle. La plus grande chance : une
seule infobulle pour toutes les IA, une ligne par fenêtre, avec la limite marquée sur la barre
et une phrase qui dit ce que font les sessions autonomes.

## Ce qui marche

- **Le bloc à hauteur fixe.** Une ligne par IA, marque, nom court, chiffres à droite. Il garde
  la même hauteur quel que soit le relevé, et passe à un seul chiffre avec sa barre quand la
  barre latérale est trop étroite pour deux (`row_figures`).
- **La couleur suit le niveau.** Orange dès 70 %, rouge dès 90 %, et seulement sur le chiffre :
  la règle « une couleur, un sens » de DESIGN.md est tenue.
- **Chaque chiffre dit d'où il vient.** « Relevé par Claude Code il y a 2 min », « Relevé par
  GitHub », et un relevé qui échoue dit pourquoi (Copilot « non lu », budget de Mistral non lu
  avec la raison).

## Problèmes prioritaires

**[F1 · P1] Rien ne dit que les sessions autonomes sont arrêtées par la limite.**
Les sessions autonomes de Claude s'arrêtent à 60 % de la fenêtre de 5 h (`five_limit`, réglage
par défaut) et avant la réserve de la semaine (`week_limit_of`, 95 % par défaut). Avec 78 %,
elles ne repartiront qu'à 22:34, mais la ligne affiche « 5 h 78 % » en orange sans un mot, et
l'infobulle ne parle que de l'abonnement. La personne qui laisse une IA avancer seule ne sait
pas pourquoi rien ne bouge.
*Correction :* sur la barre de chaque fenêtre, un trait fin à la limite des sessions
autonomes ; sous la barre, une phrase : « Sessions autonomes en pause jusqu'à 22:34 (limite
de 60 %) » ou « Les sessions autonomes s'arrêtent à 60 % ». Dans la ligne, le chiffre garde sa
couleur et prend une petite icône de pause quand la limite est atteinte.
*Commande :* `clarify`.

**[F2 · P2] L'heure de remise à zéro est dite trois fois.**
Dans l'infobulle de Claude : « 22 % restant · repart à zéro à 22:34 », puis « Fenêtre de 5 h :
repart dans 1 h 57 ». Pour Codex, Mistral et Copilot : « Mois : 7 % · repart à zéro le 22/12 à
13:39 », puis « repart dans 14 j 17 h ». Deux formats d'heure pour le même instant, et
« 22 % restant » qui répète « 78 % ».
*Correction :* une ligne par fenêtre : « 78 % utilisés · repart à zéro dans 1 h 57 » (l'heure
exacte en encre tertiaire, ou à la place quand c'est dans plus d'un jour). Retirer « % restant »
et la ligne « Fenêtre de 5 h ».
*Commande :* `distill`.

**[F3 · P2] Deux infobulles différentes pour la même chose.**
Claude a un titre, une ligne par fenêtre avec son pourcentage coloré à droite, une barre et une
ligne grise ; l'infobulle fait 440 points de large, parce que la barre prend toute la largeur
disponible. Codex, Mistral et Copilot ont une ligne de texte par fenêtre, sans barre ni couleur,
sur 230 points. On ne compare pas deux IA d'un coup d'œil.
*Correction :* une seule fonction de détail pour toutes les IA (titre, une ligne par fenêtre
avec barre et pourcentage, la ligne de F1, la source), d'une largeur fixe de 260 points.
*Commande :* `polish`.

**[F4 · P2] Deux formats de ligne dans le même bloc.**
Claude : « 5 h 78 % · sem. 41 % » ; les autres : « Mois ▬ 7 % » avec une barre. « sem. » en
minuscule abrégée, « Mois » avec une majuscule. Une IA qui donne deux fenêtres change de format
d'un relevé à l'autre.
*Correction :* un seul format : la fenêtre qui compte (5 h, sinon le mois), sa barre et son
chiffre ; la semaine dans l'infobulle. Ou les deux chiffres partout ; jamais les deux formats
côte à côte. Même casse partout.
*Commande :* `polish`.

**[F6 · P2] « Session (5 h) » se confond avec les sessions d'IA.**
Dans Orchestra, une « session » est une session d'IA (autonome ou au terminal). L'infobulle
appelle « Session (5 h) » la fenêtre de l'abonnement, et la limite des sessions autonomes
porte justement sur elle. La personne lit « Session 78 % » comme l'avancement d'une session.
*Correction :* « Sur 5 heures » et « Sur 7 jours » (« Sur le mois » pour un budget), aussi
dans la ligne (« 5 h », « 7 j »).
*Commande :* `clarify`.

## Signaux d'alerte par profil

**Alex (expert pressé).** Il veut savoir s'il peut lancer une session autonome. Il survole
Claude, lit trois heures de remise à zéro, ne trouve pas sa limite de 60 % et doit ouvrir
Orchestration ou Paramètres pour savoir si la session partira (F1). L'infobulle de Claude
cache les lignes de Codex et Copilot, qu'il voulait comparer (F7).

**Sam (clavier et lecteur d'écran).** Les lignes sont dessinées par `usage_row` avec
`Sense::click`, sans `widget_info` : le lecteur d'écran annonce un bouton sans nom, quatre
fois. Le détail n'existe qu'au survol de la souris : aucun moyen de l'atteindre au clavier
(F9).

**La personne qui fait travailler des IA (PRODUCT.md, premier public).** Elle a laissé une
session autonome tourner. La ligne dit « 78 % » en orange, l'infobulle « 22 % restant » : elle
croit qu'il reste de la place, alors que les sessions sont arrêtées à 60 % (F1).

**Une personne non développeuse (PRODUCT.md, public déduit).** « Jetons utilisés : 0 sur
24 h », « ligne d'état de Claude Code », « Aucun jeton n'est lu », « jetons consommés, cache
compris » : quatre sens du mot « jeton » ou du jargon d'IA, sans explication (F10, F11, F15).

## Charge cognitive

Deux points sur huit échouent (charge moyenne) : **regroupement par quatre au plus** (l'infobulle
de Claude aligne huit lignes : titre, deux fenêtres de trois lignes, la fenêtre de 5 h, la
source) et **rien à retenir** (les limites des sessions autonomes sont réglées ailleurs et à
garder en tête). Passent : un seul objet d'attention, regroupement par fenêtre, hiérarchie
(titre, puis chiffre coloré), une chose à la fois, peu de choix, détail montré au survol.

## Parcours émotionnel

Le moment fort est discret et juste : un coup d'œil en bas de la barre latérale, quatre
chiffres, aucun en rouge. Le creux arrive quand une session autonome ne part pas ou s'arrête :
l'endroit qui parle de consommation ne dit pas que c'est la limite, et la personne cherche
ailleurs. Rien ne rassure au moment où ça compte (« vos sessions reprendront à 22:34 »).

## Remarques mineures

- **F5 · P2** Les noms changent entre la ligne et l'infobulle : « Mistral » devient
  « Abonnement Mistral Vibe » (forfait « Le Chat Free », qui n'est pas un abonnement payé),
  « Copilot » devient « Abonnement GitHub Copilot CLI ». Titre : le nom de l'IA, puis le
  forfait quand il est connu (« Mistral Vibe · Le Chat Free »).
- **F7 · P2** L'infobulle s'ouvre sous le pointeur et couvre les autres lignes du bloc ; celle
  de Claude (440 points) déborde largement sur la page. Largeur fixe (F3), et l'ouvrir à droite
  de la barre latérale.
- **F8 · P2** Cliquer une ligne ouvre Paramètres › IA ; seul le pointeur en main le laisse
  deviner. Dernière ligne de l'infobulle, en encre tertiaire : « Cliquer pour les réglages de
  l'IA ».
- **F9 · P2** Lignes sans nom pour le lecteur d'écran et détail atteignable seulement à la
  souris. `widget_info` avec « Claude, 78 % sur 5 heures, 41 % sur 7 jours » ; le texte de
  l'infobulle dans la description.
- **F10 · P2** Claude non suivi : « Afficher » en bleu change en un clic la ligne d'état de
  Claude Code (ses réglages), et l'infobulle l'explique en jargon (« Orchestra devient la
  ligne d'état de Claude Code ; la vôtre continue de s'afficher. Aucun jeton n'est lu. »).
  Dire en mots simples ce qui change et comment l'annuler : « Orchestra lit les chiffres que
  Claude Code affiche en bas de son écran. Votre affichage ne change pas ; vous pouvez
  l'arrêter dans Paramètres › IA. » (vu dans le code)
- **F11 · P2** L'explication RTK est un paragraphe de 600 caractères en 11,5 points, avec une
  formule (« jetons économisés ÷ (jetons consommés, cache compris + jetons économisés) »),
  sous chaque IA qui a la ligne RTK. Une phrase (« Estimation sur 7 jours des jetons évités par
  RTK dans les sessions autonomes. »), la formule dans Paramètres. (vu dans le code)
- **F12 · P3** Un relevé vieux de plusieurs heures s'affiche dans la ligne comme un relevé
  frais ; l'âge n'est que dans l'infobulle. Chiffre en encre tertiaire au-delà d'une heure, ou
  « il y a 3 h » dans l'infobulle en encre normale.
- **F13 · P3** Une IA dont le quota ne se lit pas (Antigravity) prend une ligne pour dire
  « non lisible ». La garder hors du bloc, ou la regrouper en une ligne « Antigravity : quota
  non lisible » dans Paramètres. (vu dans le code)
- **F14 · P3** La ligne de Mistral sans budget dit « pas de % : budget non lu (survol) » : une
  consigne entre parenthèses et deux abréviations. « budget non lu » suffit, la raison est dans
  l'infobulle. (vu dans le code)
- **F15 · P3** « Jetons utilisés : 0 sur 24 h, 0 sur 7 jours » : « jetons » non expliqué, et
  deux zéros affichés pour rien. Masquer à zéro ; « Utilisation : 12 k jetons aujourd'hui ».
- **F16 · P3** La marque de Claude (corail) est presque de la même teinte que l'orange de
  « 78 % » juste à côté, et celle de Mistral est orange : la marque d'une IA et l'alerte se
  confondent. Marques des IA en gris, ou chiffre sous 70 % en encre, pour que l'orange ne
  serve qu'à l'alerte.
- **F17 · P3** Le vert est mis sur chaque chiffre sous 70 % : quatre verts qui ne disent rien
  de plus que « rien à signaler ». Chiffre en encre sous 70 %, orange et rouge au-delà.

## Questions à se poser

- L'infobulle doit-elle parler de l'abonnement, ou de ce qu'Orchestra fait avec lui (« vos
  sessions autonomes peuvent encore utiliser 18 % ») ?
- Faut-il une ligne par IA branchée, ou seulement celles qu'une session autonome peut
  utiliser ?
- Si le bloc devenait cliquable vers un vrai panneau (toutes les IA, leurs limites, leurs
  sessions en cours), l'infobulle aurait-elle encore besoin des barres ?

## Tous les constats

| ID | P | H | Où | Quoi | Correction |
|---|---|---|---|---|---|
| F1 | P1 | 1, 6 | `claude_usage_tile`, `other_usage_tile` | Rien ne dit que les sessions autonomes sont arrêtées par la limite | Trait de limite sur la barre ; « Sessions autonomes en pause jusqu'à… » |
| F2 | P2 | 8 | Infobulles | Remise à zéro dite trois fois, deux formats ; « % restant » redondant | Une ligne par fenêtre |
| F3 | P2 | 4 | `claude_usage_tile` contre `other_usage_tile` | Deux mises en page, 440 contre 230 points | Une fonction de détail, largeur fixe |
| F4 | P2 | 4 | `row_figures`, `row_figure` | Deux formats de ligne ; « sem. » et « Mois » | Un format, une casse |
| F5 | P2 | 4, 2 | `quota_title` | Noms différents entre ligne et infobulle ; « Abonnement » d'un forfait gratuit | Nom de l'IA puis forfait |
| F6 | P2 | 2 | `usage::shown`, `label_for` | « Session (5 h) » confondue avec les sessions d'IA | « Sur 5 heures », « Sur 7 jours » |
| F7 | P2 | 8 | Position des infobulles | Couvre les autres lignes ; déborde sur la page | Largeur fixe, à droite de la barre latérale |
| F8 | P2 | 1, 6 | `usage_widget` (clic) | Le clic ouvre Paramètres › IA sans le dire | Ligne « Cliquer pour les réglages de l'IA » |
| F9 | P2 | 7, 4 | `usage_row` | Sans nom pour le lecteur d'écran ; détail à la souris seulement | `widget_info` avec les chiffres |
| F10 | P2 | 2, 5 | Claude non suivi | « Afficher » change Claude Code en un clic, expliqué en jargon | Mots simples, comment l'arrêter |
| F11 | P2 | 2, 8, 10 | `rtk_explanation` | 600 caractères et une formule | Une phrase ; la formule dans Paramètres |
| F12 | P3 | 1 | Ligne | Vieux relevé au même air qu'un frais | Chiffre grisé après une heure |
| F13 | P3 | 8 | `other_usage_tile` | Une ligne pour « non lisible » | Hors du bloc |
| F14 | P3 | 2, 9 | `vibe_no_pct_note` | « (survol) » et abréviations | « budget non lu » |
| F15 | P3 | 2, 8 | `vibe_details` | « jetons » et zéros affichés | Masquer à zéro, mot expliqué |
| F16 | P3 | 4 | `usage_row` | Marques corail et orange près de l'alerte orange | Marques en gris ou chiffres en encre |
| F17 | P3 | 8 | `level_color` | Vert sur tous les chiffres sous 70 % | Encre sous 70 % |

Total : 1 P1, 10 P2, 6 P3.

## Captures « après » (07/12/2026)

Prises après F1 à F11, avant la finition (le détail s'ouvre depuis 10 points plus à droite) :
[la ligne de Claude](apres/ia-bloc.png) (pause des sessions autonomes et chiffre à 78 %),
[l'infobulle](apres/ia-infobulle-claude.png) (une ligne par fenêtre, « Sur 5 heures », trait
de limite, « Sessions autonomes en pause jusqu'à 22:43 (limite de 60 %) »). Une seule
infobulle sert maintenant à toutes les IA : les captures « avant » de Codex et de Copilot
n'ont pas de pendant.

## Finition (`polish`, 08/12/2026)

- Le détail s'ouvrait 4 points sur le bord de la barre latérale : il s'ouvre maintenant
  10 points après (écart de 24 points depuis la ligne).
- Les P3 (F12 à F17) ne sont pas appliqués, comme la personne l'a demandé : ils restent
  notés ci-dessus.

## Notes de l'exécution

- Cible : `src/app/ai_ui.rs` (bloc de consommation et ses infobulles). Pas de liste
  d'exclusions (`.impeccable/critique/ignore.md` absent).
- Revue seule, en un seul contexte ; détecteur et surimpression non applicables (app native).
- Le lanceur `impeccable` n'est pas installé dans le dépôt (skill servi par `use_skill`) : pas
  d'instantané dans `.impeccable/critique/`, pas de tendance. Ce fichier et la page « Revue
  design » d'Orchestra en tiennent lieu.
- Copie de test arrêtée après les captures ; données de test dans un dossier temporaire.
  « Vérifier » dans Paramètres › IA lit les IA installées sans rien brancher. Aucun réglage de
  Claude Code ni d'une autre IA n'a été changé.
