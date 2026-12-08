# Revue design : le menu des espaces

Critique impeccable (`critique`) du menu des espaces, ouvert par « Mon espace ⌄ » en bas de
la barre latérale (`src/app/spaces_ui.rs` : `space_menu`, `this_space_menu`,
`new_space_rows`, `team_admin_window` ; la liste « Sur ce réseau » dans `src/app/lan_ui.rs`),
faite le 07/12/2026 sur la branche `orchestra/auto-orchestra-20261207-195305`.

Méthode : revue de conception seule (détecteur non applicable : Orchestra est une app egui
native, sans balisage web). Une seule IA, sans sous-agent : aucun n'était disponible dans la
session.

Ce qui a été regardé : une copie isolée (`ORCHESTRA_DRIVE`) avec trois espaces, « Mon
espace », un espace privé au nom long (« Cours de master, semestre d'hiver 2026 ») et un
espace d'équipe (« Équipe produit », serveur injoignable), thème sombre, fenêtre de 1200 × 782
points. Captures « avant » : [menu ouvert](avant/espaces-menu.png), [nouvel espace
partagé](avant/espaces-nouvel-espace.png), [« Cet espace » d'un espace
privé](avant/espaces-cet-espace.png). Ni le thème clair, ni la fenêtre minimale (640 × 480),
ni un espace d'équipe relié, ni la fenêtre « Administrer l'espace » n'ont été vus à l'écran :
les constats qui les concernent viennent du code.

## Note de santé (heuristiques de Nielsen)

| # | Heuristique | Note | Problème principal (et ce qui vaut le point suivant) |
|---|---|---|---|
| 1 | Visibilité de l'état du système | 3 | L'espace ouvert est coché et chaque espace dit « Privé » ou « Partagé » ; la recherche sur le réseau se lance sans le dire (F12) → 4 |
| 2 | Langage du monde réel | 2 | « serveur d'espace », « ne chiffre pas la connexion », `ws://…`, « session(s) » (F2, F16, F17) → 3 |
| 3 | Contrôle et liberté | 3 | Le brouillon d'un nouvel espace reste là après fermeture et changement d'espace (F9) → 4 |
| 4 | Cohérence et standards | 2 | « Réglages » ici, « Paramètres » dans la barre latérale ; « Partagé » en bleu d'action ; boutons egui par défaut (F3, F5, F7) → 3 |
| 5 | Prévention des erreurs | 2 | Cocher une IA interdit toutes les autres ; « IA de l'espace seulement » proposé là où l'espace n'en fournit pas (F1, F10) → 3 |
| 6 | Reconnaître plutôt que se souvenir | 2 | Champs sans libellé (le texte d'aide disparaît à la frappe), lignes sans nom pour le lecteur d'écran ; renommer, exporter et les IA cachés sous « Cet espace » (F6, F19, F4) → 3 |
| 7 | Souplesse et efficacité | 2 | Entrée envoie les champs ; aucun raccourci ni navigation au clavier pour changer d'espace (F18) → 3 |
| 8 | Esthétique et minimalisme | 2 | Six tâches dans un menu de 260 points, sans bouton principal (F4, F3) → 3 |
| 9 | Reconnaître et réparer les erreurs | 3 | « Collez le lien d'invitation en entier », refus du changement d'espace qui dit pourquoi ; erreur du serveur brute (F16) → 4 |
| 10 | Aide et documentation | 3 | Infobulles des badges et de l'export, phrase sous chaque choix ; « Rien de coché : toutes vos IA » est une règle à apprendre (F1) → 4 |
| **Total** | | **24/40** | **Acceptable** |

## Le dessin est-il propre à Orchestra ?

**À moitié.** La ligne d'un espace (nom, badge « Privé » ou « Partagé », coche) et la ligne
« 1 autre membre connecté » sous le sélecteur sont propres à Orchestra : elles disent tout de
suite qui voit quoi, ce qui compte pour un outil où des IA lisent les pages. Le reste est un
formulaire empilé dans un menu : deux champs gris presque identiques, des boutons texte
d'egui, des boutons radio et sept cases à cocher dans un sous-menu. Le geste principal
(passer d'un espace à l'autre) est bien en tête ; tout ce qui suit a le même poids et pourrait
être le menu de n'importe quel outil.

Détecteur automatique : non applicable (app native egui). Aucune surimpression.

## Impression générale

Le haut du menu marche : la liste des espaces se lit d'un coup d'œil, les badges sont alignés
même quand un nom est coupé. Le bas est surchargé : créer, rejoindre par lien, chercher sur le
réseau, régler cet espace et ouvrir les réglages, le tout dans 260 points, sans titre de
groupe ni bouton principal. Le plus grand risque est dans « Cet espace » : la règle des IA
autorisées s'inverse quand on coche une case. La plus grande chance : garder le menu pour
**choisir** un espace et sortir **créer** et **rejoindre** dans une petite fenêtre chacun.

## Ce qui marche

- **La liste des espaces.** Nom, badge « Privé » ou « Partagé » aligné à droite même pour un
  nom coupé, coche sur l'espace ouvert, infobulle qui explique le badge (« Sur cet ordinateur
  seulement. »). On sait où l'on est et qui voit quoi.
- **Le choix privé ou partagé est explicite.** Un nouvel espace n'est créé qu'une fois le
  choix fait (« Choisissez qui le verra : privé ou partagé. »), et la phrase sous le choix
  change avec lui.
- **Les refus disent pourquoi.** Changer d'espace pendant qu'une IA travaille est refusé avec
  la raison et quoi faire ; un lien d'invitation incomplet est signalé sous le champ ;
  « Retirer cet espace… » demande un second clic en rouge.

## Problèmes prioritaires

**[F1 · P1] Cocher une IA autorisée interdit toutes les autres.**
Dans « Cet espace › IA autorisées ici », avec « Vos IA », sept cases sont décochées et une
ligne grise dit « Rien de coché : toutes vos IA. ». Cocher « Claude Code » pour l'autoriser
retire en réalité Codex, Copilot, Vibe… La règle s'enregistre au clic, sans message.
*Correction :* montrer l'état réel : toutes les cases cochées quand tout est permis ; décocher
une IA l'interdit. Garder `allowed_ai` vide pour « toutes » dans le fichier, mais l'afficher
coché. Dire « Enregistré » ou résumer la règle en une phrase (« Claude Code et Codex
seulement »).
*Commande :* `clarify`.

**[F2 · P1] L'avertissement d'un espace partagé est en petit gris et en jargon.**
Choisir « Partagé » affiche quatre lignes en encre tertiaire de 11,5 points : « Le serveur
d'espace démarre sur cet ordinateur, visible du réseau local ; il ne chiffre pas la
connexion : réseau de confiance seulement. » C'est la seule mise en garde de sécurité du menu,
et elle a l'air d'une note de bas de page. Le bouton reste « Créer ».
*Correction :* une phrase courte en mots simples, avec un point orange : « Les ordinateurs de
votre réseau pourront s'y connecter, sans chiffrement : à utiliser chez vous ou au bureau. »
Le bouton dit ce qu'il fait : « Créer et partager ».
*Commande :* `clarify`.

**[F3 · P2] « Créer », « Rejoindre » et « Renommer » ont l'air désactivés même quand ils
marchent.**
Ce sont des boutons egui par défaut, sans cadre dans le style du menu : grisés, ils sont gris
clair ; actifs, à peine plus clairs (capture du nouvel espace). Rien ne dit quand on peut
créer. DESIGN.md demande `style::button` partout et un bouton principal par carte.
*Correction :* `style::button` ; « Créer » et « Rejoindre » principaux quand ils sont prêts,
secondaires sinon.
*Commande :* `polish`.

**[F4 · P2] Six tâches dans un seul menu.**
Choisir un espace, en créer un, rejoindre par un lien, chercher sur le réseau, régler cet
espace, ouvrir les réglages : treize éléments au premier regard, plus le choix et ses quatre
lignes dès qu'un nom est tapé. Le menu grandit vers le haut à chaque ligne ajoutée. Les
groupes ne sont séparés que par un vide de 10 points, sans titre.
*Correction :* le menu garde la liste des espaces, puis trois lignes : « Nouvel espace… »,
« Rejoindre un espace… », « Cet espace › ». « Nouvel espace… » ouvre une petite fenêtre (nom,
privé ou partagé, la mise en garde) ; « Rejoindre un espace… » aussi, avec le champ du lien et
la liste « Sur ce réseau » dessous.
*Commande :* `distill`.

**[F5 · P2] « Partagé » est écrit dans le bleu de l'action.**
Le badge « Partagé » et la ligne « Espace partagé : cette page est visible par ses membres. »
sont en bleu (`style::BLUE`), la couleur qui veut dire « agir » ou « lien ». Le badge n'est pas
cliquable.
*Correction :* « Partagé » en encre seconde avec l'icône des personnes, comme « Privé » ; la
ligne de rappel en encre seconde avec la même icône.
*Commande :* `colorize`.

## Signaux d'alerte par profil

**Alex (expert pressé).** Changer d'espace demande d'aller en bas de la barre latérale, de
cliquer, de viser la ligne : aucun raccourci, aucune entrée dans ⌘K. Créer un espace : taper,
puis viser un petit bouton radio, puis « Créer ».

**Sam (clavier et lecteur d'écran).** Les deux champs n'ont qu'un texte d'aide, qui disparaît
dès qu'on tape : le lecteur d'écran annonce un champ sans nom. Les lignes des espaces et
« Réglages » sont dessinées à la main par `menu_item`, sans `widget_info` : le lecteur
d'écran n'annonce ni le nom de l'espace, ni son badge, ni la coche (F19). Le bouton radio
choisi n'a qu'un petit point en thème sombre.

**La personne qui fait travailler des IA (PRODUCT.md, premier public).** Elle ouvre « Cet
espace » pour interdire une IA dans l'espace d'un client, coche celle qu'elle veut garder, et
interdit sans le savoir toutes les autres (F1).

**Une petite équipe (PRODUCT.md).** La personne qui crée l'espace partagé ne voit pas que la
connexion n'est pas chiffrée (F2). Celle qui le rejoint ne trouve « Sur ce réseau » qu'en
lisant une ligne grise sous le champ du lien, et cliquer un espace trouvé lui dit seulement de
demander un lien.

**Riley (cas limites).** Fermer le menu avec un nom tapé et « Partagé » choisi, changer
d'espace, rouvrir le menu : le brouillon est toujours là, prêt à démarrer un serveur en un clic
(F9). Un premier clic sur « Retirer cet espace… » reste armé sans limite de temps (F8).

## Charge cognitive

Quatre points sur huit échouent (charge élevée) : **un seul objet d'attention** (choisir et
créer se partagent l'écran), **regroupement par quatre au plus** (treize éléments),
**hiérarchie visuelle** (aucun bouton principal, champs et titres au même gris), **peu de
choix** (six actions plus les champs). Passent : rien à retenir d'un écran à l'autre, le choix
privé ou partagé n'apparaît qu'après le nom, les groupes sont séparés par un vide, un seul
champ prend la frappe à la fois.

## Parcours émotionnel

Le moment fort est simple et rassurant : cliquer un espace, le voir s'ouvrir, un message
« Espace « … » ». Le moment sensible, créer un espace partagé, n'a ni mise en garde visible ni
retour : le menu se ferme, le serveur démarre. La fin d'un changement d'espace est abrupte :
tous les onglets ouverts sont fermés sans prévenir.

## Remarques mineures

- **F6 · P2** Champs sans libellé : « Nouvel espace… » et « Lien d'invitation… » ne sont que
  des textes d'aide. Une fois « Projet client » tapé, rien ne dit à quoi sert le champ. Donner
  un nom au champ (aussi pour le lecteur d'écran) ; avec F4, la fenêtre le porte en titre.
- **F7 · P2** « Réglages » ouvre la fenêtre que la barre latérale appelle « Paramètres »
  (15 « Paramètres › » dans l'app, 4 « Réglages › », dont l'infobulle de l'export). Un seul
  nom : « Paramètres ».
- **F8 · P2** « Retirer cet espace… » devient « Confirmer : retirer cet espace » et le reste
  sans limite, même après avoir fermé et rouvert le menu. Ailleurs (questions de la page
  projet), la confirmation s'éteint au bout de 4 s. Dire aussi, avant, que les fichiers
  restent sur l'ordinateur.
- **F9 · P2** Le brouillon d'un nouvel espace (nom et choix « Partagé ») survit à la
  fermeture du menu et au changement d'espace. Le vider à la fermeture du menu.
- **F10 · P2** « IA de l'espace seulement » est proposé pour un espace de cet ordinateur, qui
  ne fournit jamais d'IA : le choisir revient à « Aucune IA » (« L'espace ne fournit pas
  encore d'IA : aucune IA ne travaille ici. »). Ne le proposer que pour un espace d'équipe.
- **F11 · P3** « Orchestra respecte cette règle ; il ne peut pas empêcher… » est justifié par
  la mise en page du menu : les mots s'écartent. Même correctif que `new_space_rows`
  (`ui.vertical`).
- **F12 · P3** « Sur ce réseau » est un titre écrit comme son contenu (11,5 points, encre
  tertiaire, « Recherche d'espaces… » dessous), et la recherche sur le réseau local se lance à
  chaque ouverture du menu sans que la personne l'ait demandée.
- **F13 · P3** Les boutons radio « Privé » et « Partagé » sont serrés contre la phrase qui
  suit et contre le champ du lien, sans le vide de 10 points des autres groupes.
- **F14 · P3** Un nom long est coupé (« Cours de master, semestre d… ») et l'infobulle de la
  ligne n'explique que le badge : le nom entier n'est lisible nulle part dans le menu.
- **F15 · P2** La fenêtre « Administrer l'espace » (vue dans le code seulement) est au look
  egui par défaut : `ui.heading`, séparateurs, grille rayée, listes déroulantes, bouton
  « ✓ », début de clé en hexadécimal, outil écrit `claude-code`. DESIGN.md l'interdit à côté
  des écrans retravaillés.
- **F16 · P3** Dans « Cet espace » d'un espace d'équipe (code) : « Relié à ws://… », « {url} :
  {erreur} » brute. Dire « Relié au serveur de l'équipe » et une erreur en mots simples,
  l'adresse en infobulle.
- **F17 · P3** Pluriels « (s) » contraires à PRODUCT.md : « 1 session(s) autonome(s) en
  cours », « terminal(aux) ouvert(s) », « page(s) exportée(s) ».
- **F18 · P3** Aucun raccourci pour changer d'espace, et ⌘K ne trouve pas les espaces.
- **F19 · P2** `menu_item` (lignes des espaces, « Réglages ») ne donne aucun `widget_info` :
  pour un lecteur d'écran, la liste des espaces est une suite de boutons sans nom. DESIGN.md
  demande un `widget_info` à chaque contrôle dessiné à la main. Annoncer « Mon espace,
  Privé, ouvert ».

## Questions à se poser

- Le menu doit-il servir à autre chose qu'à **choisir** un espace ? Créer et rejoindre sont
  rares ; les montrer à chaque ouverture coûte à chaque passage.
- La règle des IA autorisées est-elle à sa place dans un sous-menu, ou dans Paramètres ›
  Collaboration, à côté du serveur et des membres ?
- Si « Partagé » voulait dire « visible par d'autres sur le réseau, sans chiffrement », la
  personne le choisirait-elle ? Le menu le lui dit-il ?

## Tous les constats

| ID | P | H | Où | Quoi | Correction |
|---|---|---|---|---|---|
| F1 | P1 | 5, 2 | `this_space_menu`, IA autorisées | Cocher une IA interdit les autres ; enregistré sans retour | Cases cochées = permises ; résumé de la règle |
| F2 | P1 | 5, 2 | `new_space_rows`, choix « Partagé » | Mise en garde de sécurité en petit gris et en jargon | Phrase simple avec point orange ; « Créer et partager » |
| F3 | P2 | 4, 1 | `entry_row` | Boutons egui par défaut ; actif et grisé se ressemblent | `style::button`, principal quand prêt |
| F4 | P2 | 8 | `space_menu` | Six tâches, treize éléments, sans bouton principal | Liste + « Nouvel espace… », « Rejoindre un espace… », « Cet espace › » |
| F5 | P2 | 4 | `space_row`, `notice_line` | « Partagé » dans le bleu d'action | Encre seconde et icône des personnes |
| F6 | P2 | 6 | `entry_row` | Champs sans libellé | Nom du champ, aussi pour le lecteur d'écran |
| F7 | P2 | 4 | Dernière ligne du menu | « Réglages » au lieu de « Paramètres » | Un seul nom |
| F8 | P2 | 5 | « Retirer cet espace… » | Confirmation armée sans limite | 4 s comme ailleurs ; dire que les fichiers restent |
| F9 | P2 | 3 | Brouillon `new-space` | Survit à la fermeture et au changement d'espace | Le vider à la fermeture |
| F10 | P2 | 5 | `this_space_menu`, règle | « IA de l'espace seulement » pour un espace local | Seulement pour un espace d'équipe |
| F11 | P3 | 8 | Note sous les IA | Texte justifié, mots écartés | `ui.vertical` |
| F12 | P3 | 1, 8 | `lan_list` | Titre comme son contenu ; recherche lancée sans le dire | Titre de groupe ; dire ce qui se passe |
| F13 | P3 | 8 | Boutons radio du nouvel espace | Serrés contre le texte et le champ suivant | Vide de groupe |
| F14 | P3 | 6 | `space_row` | Nom coupé, jamais lisible en entier | Nom entier dans l'infobulle |
| F15 | P2 | 4 | `team_admin_window` | Look egui par défaut | Jetons de DESIGN.md |
| F16 | P3 | 2, 9 | « Cet espace » d'équipe | `ws://…` et erreur brute | Mots simples, adresse en infobulle |
| F17 | P3 | 2 | `space_busy`, `export_message` | Pluriels « (s) » | Phrases au singulier ou au pluriel |
| F18 | P3 | 7 | Sélecteur | Pas de raccourci, pas dans ⌘K | Espaces dans ⌘K |
| F19 | P2 | 4, 6 | `settings::menu_item` | Lignes sans nom pour le lecteur d'écran | `widget_info` avec nom, badge et état |

Total : 2 P1, 10 P2, 7 P3.

## Finition (`polish`, 08/12/2026)

- Les derniers « Réglages › IA » (lancement d'une session, Orchestration, recherche ⌘K) et
  le « Réglages… » du menu de partage en direct disent « Paramètres ».
- Menu revu à l'écran (thème sombre) : rien d'autre à reprendre. **F18** (les espaces dans
  ⌘K) est une fonction nouvelle, pas une finition : elle reste à décider.

## Notes de l'exécution

- Cible : `src/app/spaces_ui.rs` (menu des espaces). Pas de liste d'exclusions
  (`.impeccable/critique/ignore.md` absent).
- Revue seule, en un seul contexte ; détecteur et surimpression non applicables (app native).
- Le lanceur `impeccable` n'est pas installé dans le dépôt (skill servi par `use_skill`) : pas
  d'instantané dans `.impeccable/critique/`, pas de tendance. Ce fichier et la page « Revue
  design » d'Orchestra en tiennent lieu.
- Copie de test arrêtée après les captures ; données de test dans un dossier temporaire.
  Aucun espace n'a été créé, retiré ni rejoint.

## Suite donnée (07/12/2026)

Option B appliquée (les 2 P1 et les 10 P2), faute de réponse à la question posée, avec
quelques P3 voisins. Captures « après » : [menu](apres/espaces-menu.png), [nouvel espace
partagé](apres/espaces-nouvel-espace.png), [rejoindre un espace](apres/espaces-rejoindre.png),
[« Cet espace »](apres/espaces-cet-espace.png).

- **F1** Une case cochée est une IA permise : tout est coché quand tout l'est (`allowed_ai`
  reste vide dans le fichier), décocher une IA n'interdit qu'elle, décocher la dernière passe
  à « Aucune IA ». Une phrase résume la règle (« Toutes vos IA sauf Codex. »).
- **F2** Choisir « Partagé » affiche une phrase simple en encre normale avec un point
  orange ; le bouton devient « Créer et partager ».
- **F3** Boutons de l'app (`style::button`) : principal quand prêt, grisé sinon.
- **F4, F9, F12** Le menu garde la liste, puis « Nouvel espace… », « Rejoindre un
  espace… », « Cet espace », « Paramètres ». Créer et rejoindre ont chacun leur petite
  fenêtre, vide à chaque ouverture ; la recherche « Sur ce réseau » ne tourne que dans
  « Rejoindre un espace », sous un vrai titre de groupe.
- **F5** « Partagé » et le rappel en haut des pages sont en encre seconde, avec l'icône des
  personnes.
- **F6, F19** Champs nommés (libellé au-dessus, relié pour le lecteur d'écran) ; les lignes
  du menu (`menu_item`) et des espaces (« Mon espace, Privé, ouvert ») ont un nom.
- **F7** « Réglages » devient « Paramètres » dans le menu, l'infobulle de l'export et
  « Paramètres du serveur… ». Les « Réglages › IA » d'autres écrans restent à reprendre.
- **F8** « Confirmer : retirer cet espace » s'éteint après 4 s ; une ligne dit que les
  fichiers restent sur l'ordinateur.
- **F10** « IA de l'espace seulement » n'est proposé que pour un espace d'équipe (ou s'il
  est déjà choisi).
- **F11, F14, F16, F17** Note des IA non justifiée ; nom entier de l'espace dans
  l'infobulle ; « Relié au serveur de l'équipe » (adresse et erreur en infobulle) ; plus de
  « (s) » dans les refus et l'export.
- **F15** « Administrer l'espace » prend les jetons de DESIGN.md : cadre et titre des
  fenêtres de l'app, titres de section, listes déroulantes de l'app, champs de l'app, boutons
  `style`, clé d'un membre en infobulle, « Claude Code » au lieu de `claude-code`,
  « Enregistrer » au lieu de « ✓ ».
- Restent : **F13** (sans objet dans la nouvelle fenêtre), **F18** (espaces dans ⌘K).
