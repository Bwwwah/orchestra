# Collaboration : espaces et serveur auto-hébergeable

Plan de la version collaborative : espaces d'équipe, serveur auto-hébergeable et écriture
simultanée.

## Ce qu'il y avait avant

Trois modes, tous sans compte :

* **Dossier partagé** et **commande maison** : chacun publie une copie entière de son espace,
  tout le monde fusionne les copies des autres.
* **En direct** : un poste (ou `orchestra serveur`) relaie les messages, chiffrés avec un code
  commun (SPAKE2 + ChaCha20-Poly1305, `secure.rs`).

Fusion bloc par bloc, la modification la plus récente gagne (`collab::merge_page`, horloge
hybride). Seuls les projets cochés « partagés » sortent.

Limites pour une équipe : un code commun (pas d'identité, pas de révocation, pas de droits),
l'espace relu et réécrit en entier à chaque message, une reconnexion qui renvoie tout, un
protocole TCP maison qui ne passe pas derrière un proxy HTTPS, deux personnes dans le même
paragraphe : la dernière écrase l'autre.

**Décision :** le dossier partagé et la commande maison sont retirés (trop à maintenir, remplacés
par les espaces). Le mode en direct n'est pas retiré : il devient l'hébergement d'un espace
depuis l'appli (principe 8) ; son code (relais, garde contre les essais de code, présence,
discussion) sert de base au serveur.

## Les principes

1. **Des espaces.** `Mon espace` est local et privé. Chaque serveur rejoint est un autre espace,
   qu'on choisit dans le sélecteur en haut de la barre latérale. Chaque espace a son propre
   dossier : rien d'un espace ne peut partir vers un autre. Dans un espace partagé, tout est
   partagé avec ses membres (des droits par projet viendront plus tard).
2. **Une identité par clé.** Orchestra crée une clé sur la machine : c'est le compte, le même
   pour tous les serveurs. On rejoint un serveur par un lien d'invitation (adresse + jeton à
   usage unique) ; le serveur garde la clé publique et le nom. Sauvegarde de la clé et second
   appareil : à prévoir.
3. **Des réglages personnels communs à tous les espaces** : abonnements IA, limites par IA,
   langue, thème… Ils sortent du fichier de l'espace.
4. **Une règle d'IA par espace**, fixée par l'administrateur :
   * *IA libres* : ses propres IA, et celles de l'espace s'il y en a ;
   * *IA de l'espace seulement* ;
   * *Sans IA*.
   Plus une liste d'IA permises. Tous les lancements d'IA (Automatique, orchestration, état des
   lieux, questions) ne proposent que les IA permises ; le serveur MCP refuse d'écrire dans un
   espace qui n'autorise pas l'IA qui l'appelle.
5. **Des IA fournies par l'espace** : un profil donné par le serveur (outil — Claude Code, Codex,
   Vibe… —, adresse du modèle de l'entreprise — vLLM, Ollama, LiteLLM, Bedrock… —, modèle, clé
   personnelle par membre, révocable). L'agent tourne sur le poste (il lit les fichiers), ses
   appels au modèle partent chez l'entreprise. Branché sur le mode API existant (`sync::api_env`).
   Orchestra ne fait pas de passerelle d'IA lui-même : il distribue la configuration et les clés.
6. **Écriture à plusieurs dans le même paragraphe** : un CRDT (Loro de préférence — texte riche,
   liste déplaçable, arbre ; yrs en alternative) pour le texte et l'ordre des blocs des pages
   des espaces partagés. Le modèle `Page`/`Block` reste la vue sur laquelle s'appuient MCP,
   export et IA ; chaque frappe est traduite en insertions / suppressions.
7. **Un seul programme** : `orchestra serveur` devient le serveur d'équipe. SQLite (comptes,
   invitations, projets, membres, rôles, journal des modifications), WebSocket derrière le HTTPS
   de l'hébergeur (Caddy, Traefik…), un salon par projet, asynchrone (tokio) pour tenir des
   centaines de connexions. La reprise après coupure vient du CRDT (« ce qui t'a manqué depuis
   la version X »).

8. **Les petites équipes sans serveur : n'importe quel Orchestra peut héberger un espace.**
   « Partager cet espace depuis mon ordinateur » fait tourner le même serveur dans l'appli. Un
   seul protocole, deux façons d'héberger (l'appli, ou `orchestra serveur` / Docker), mêmes
   identités, invitations, règle d'IA et écriture simultanée : pas de double maintenance. Un
   espace hébergé sur un poste peut être déplacé sur un serveur quand l'équipe grandit.
   Contrepartie : le poste qui héberge doit être allumé pour que les autres se synchronisent
   (chacun continue sur sa copie entre-temps) et joignable (même réseau, Tailscale,
   WireGuard…). À réexaminer après le CRDT : un mode « dossier synchronisé » (Syncthing,
   Nextcloud) où personne n'a besoin d'être en ligne, devenu simple et sûr avec les
   modifications CRDT.

## Ce qu'Orchestra ne peut pas garantir

Orchestra *respecte* la règle d'IA d'un espace, il ne peut pas l'*imposer* : la personne garde
la main sur sa machine et peut lancer une IA sur le même dossier en dehors d'Orchestra. Le
serveur garantit seulement ce qui passe par lui : les IA de l'espace ne marchent qu'avec une clé
qu'il délivre et révoque, leurs appels peuvent être tracés, un membre retiré perd l'accès aux
pages et aux IA. Une interdiction stricte relève des outils de l'entreprise (gestion des postes,
accès au code). La documentation d'hébergement doit le dire.

## Étapes

1. **Espaces en local, sans réseau** : registre des espaces, un dossier par espace, sélecteur,
   réglages personnels sortis de l'espace, MCP qui écrit dans l'espace du projet de son dossier
   (sinon `Mon espace`, jamais un espace partagé par défaut), règle d'IA par espace réglable à la
   main pour la tester.
2. **Serveur** : identité par clé, invitations, WebSocket, SQLite. Un espace partagé est la copie
   locale d'un serveur ; sa règle d'IA vient du serveur. D'abord avec la fusion bloc par bloc
   actuelle, pour un circuit complet au plus vite.
3. **IA d'espace** : profils et clés par membre distribués par le serveur.
4. **Écriture simultanée** (CRDT), puis les curseurs des autres.
5. **Rôles, révocation, quotas**, image Docker, guide d'hébergement, sauvegardes.
   **Hébergement depuis l'appli** (le même serveur, dans la fenêtre) et déplacement d'un espace
   vers un serveur ; le mode en direct à code commun disparaît alors, remplacé par lui.

## Avancement

* [x] Plan consigné.
* [x] Dossier partagé et commande maison retirés.
* [ ] Étape 1 — espaces en local.
  * [x] Registre des espaces (`espaces.json`), un dossier par espace (`src/space.rs`) ; `Mon
    espace` garde le dossier de données actuel, donc rien à migrer.
  * [x] Chaque programme choisit son espace (`store::use_space`) ; sans choix, `Mon espace`.
  * [x] Règle d'IA par espace (modèle et tests ; pas encore appliquée aux lancements).
  * [x] Sélecteur d'espace (« Mon espace ⌄ » en bas de la barre latérale) : liste des espaces,
    création d'un espace local (pour essayer), réglages. Changement refusé tant qu'une IA
    travaille (session autonome, réponse, état des lieux) ou qu'un terminal est ouvert. La
    fenêtre rouvre le dernier espace choisi.
  * [x] Deux espaces côte à côte, chacun dans sa fenêtre : « Ouvrir dans une nouvelle fenêtre »
    (voir « Plusieurs fenêtres » dans `architecture.md`).
  * [x] Réglages personnels communs à tous les espaces : ils vivent dans `Mon espace` et y
    retournent quand ils changent ailleurs ; le dernier écran affiché reste propre à chaque espace.
  * [x] « Cet espace › » dans le sélecteur : renommer, règle d'IA (réglable à la main en
    attendant le serveur), retirer de la liste (deux clics ; les fichiers restent sur le disque).
  * [x] Supprimer un espace : Paramètres › Général › « Zone de danger », une ligne par espace
    sauf `Mon espace`. Il faut taper son nom ; il quitte la liste, puis son dossier
    `espaces/<id>/` (pages, projets, historique) est effacé de cet ordinateur, sans retour.
    Pour un espace d'équipe, seule la copie locale part : le serveur n'est pas touché. Les
    copies de travail des sessions autonomes, rangées ailleurs, restent.
  * [x] Le serveur MCP travaille dans l'espace qui contient le projet du dossier où l'IA a été
    lancée (`space::space_for_folder`), sinon `Mon espace`. Les sessions autonomes, qui
    travaillent dans une copie du dossier, nomment leur espace (ORCHESTRA_SPACE).
  * [x] Règle d'IA appliquée : sessions autonomes (et le choix « Automatique »), appels sans
    fenêtre (état des lieux, questions, remplissage, regard extérieur), boutons de lancement
    dans un terminal, et serveur MCP (il reconnaît l'IA à son nom de connexion ; une IA
    inconnue n'est admise que là où toutes le sont).
  * Limite connue : une IA dont Orchestra ne peut pas régler les serveurs MCP par session
    (Antigravity) reçoit l'espace par son environnement ; si elle ne le transmet pas, son
    serveur MCP retombe sur le choix par dossier, et une copie de dossier n'appartient à aucun
    projet : il écrit alors dans `Mon espace`.
* [ ] Étape 2 — serveur.
  * [x] Identité par clé Ed25519 (`src/identity.rs`, `.identite` dans le dossier de données).
  * [x] Serveur d'équipe `orchestra equipe [port]` (`src/team.rs`) : SQLite (`espace.sqlite` :
    membres, invitations, pages, suppressions, discussion), WebSocket, connexion par défi
    signé, invitations à usage unique (`orchestra equipe inviter`), la première personne
    entrée est administratrice, nom et règle d'IA de l'espace (`orchestra equipe nom`,
    `orchestra equipe ia`).
  * [x] Dans l'appli : « Lien d'invitation… › Rejoindre » dans le sélecteur ; un espace
    d'équipe se connecte tout seul (au lancement, au changement d'espace), toutes ses pages
    sont partagées, le nom et la règle d'IA viennent du serveur. Pages, discussion et présence
    passent par le même chemin que le mode en direct.
  * [x] Discussion d'équipe par canal (`src/discussion.rs`) : un document Loro, envoyé entier à
    la connexion puis seulement ce qui est nouveau. Le serveur retire l'identifiant d'un autre
    membre sur un message reçu, et remet un message existant qui a été changé ou supprimé.
  * [x] Débats (`src/debate/share.rs`) : tous envoyés à la connexion, puis ceux qui ont changé.
    Le serveur les joint aux siens, passe aux autres ce qui a changé et rend à l'expéditeur ce
    qui lui manque. Les textes reçus sont bornés ; ce qu'envoie un lecteur est ignoré.
  * [x] Vérifié avec le vrai programme : un serveur, deux personnes ; la page d'Ana arrive chez
    Bob, le bloc de Bob arrive chez Ana en direct.
  * [x] `wss://` : TLS dans l'appli (rustls, autorités de la liste Mozilla, plus celle d'une
    entreprise avec `ORCHESTRA_CA=<fichier.pem>`). Le serveur reste en WebSocket simple,
    derrière le proxy HTTPS de l'hébergeur. Vérifié : certificat inconnu refusé (message
    clair, pas de nouvelles tentatives), accepté avec l'autorité de l'entreprise.
  * [x] Reprise par numéro de changement : chaque changement stocké reçoit un numéro ; l'appli
    garde le dernier reçu (`server_seq`) et ne reçoit que la suite ; le serveur accuse
    réception de chaque envoi, l'appli ne renvoie que ce qui n'a pas été accusé
    (`server_pushed`, une minute de marge). Vérifié : au retour de Bob, 1 page envoyée sur 2.
  * [x] Charge : un fil par connexion avec une petite pile (256 Kio), 4096 connexions au plus.
    Pas de tokio : à ce volume, des fils suffisent ; le goulot serait la base (une écriture à
    la fois), pas les connexions.
  * [x] Administration : `orchestra equipe membres`, `retirer` (coupé en moins de 5 s),
    `reintegrer`, `role <manager|membre|veto|lecteur>`, `inviter … lecteur`. Un lecteur voit tout ;
    ses modifications ne sont pas prises (il en est prévenu). Vérifié en vrai.
  * [x] Rôles : **manager** (l'administrateur, clé `admin`) gère l'espace, termine une étape
    qui attend la fusion et publie une version ; **membre** ; **veto sécurité** (clé
    `security`), un membre qui peut aussi renvoyer une étape avant la fusion ; **lecteur**. Le
    serveur vérifie qui administre et refuse les modifications d'un lecteur. La fusion, la
    publication et le renvoi sont tenus par l'appli de chacun, comme la règle d'IA : le
    serveur ne les contrôle pas dans les pages reçues. Une version d'avant le rôle « veto
    sécurité » ne sait pas le lire et n'arrive pas à se connecter pour un membre qui l'a :
    mettre l'appli à jour avant de le donner.
  * [x] Réglages › Espace et membres : les membres, leurs équipes, leur
    rôle, et le lien d'invitation. Une invitation vaut 24 h. L'appli chiffre le lien (adresse
    et jeton, `src/invite.rs`) avec un code à donner autrement que le lien : le lien seul ne
    sert à rien. `orchestra equipe inviter` donne encore un lien en clair. Le code protège le
    lien, pas la connexion : `ws://` reste réservé à un réseau privé.
  * [x] Administration depuis l'appli : « Cet espace › Administrer l'espace… » (administrateurs
    seulement, vérifié par le serveur à chaque demande) : nom et règle d'IA, membres (rôle,
    retirer, réintégrer), invitation copiée, IA de l'espace (ajout, clé pour tous, quota,
    suppression), appels du jour. Jamais une clé n'est renvoyée. Un administrateur ne peut ni
    se retirer ni changer son propre rôle. Vérifié : Bob retiré depuis la fenêtre, coupé.
  * [x] Hébergement depuis l'appli, sans ligne de commande : « Paramètres › Collaboration ›
    Serveur d'espace d'équipe » (`team::start`, `src/app/host_ui.rs`). Mêmes données que
    `orchestra equipe` (`serveur-equipe/`) ; le serveur redémarre avec l'appli tant qu'il est
    en marche ; cet ordinateur rejoint son espace (neuf, il commence vide) comme
    administrateur. Ses invitations portent l'adresse de l'ordinateur sur le réseau local, ou
    celle saisie pour « À distance » : la connexion n'étant pas chiffrée, par un réseau privé.
    Reste à faire : y déplacer les pages d'un espace existant.
* [x] Étape 3 — IA d'espace.
  * Le serveur garde les IA de l'espace (`orchestra equipe ia-espace ajouter <nom>
    <claude-code|codex> <url> [modèle] [chat]`) et une clé par membre ou pour tous
    (`ia-espace cle <nom> <membre|tous> <clé>`) ; chaque membre reçoit à sa connexion celles
    qui ont une clé pour lui (un lecteur n'en reçoit pas). Retirer une IA ou une clé la retire
    chez tous à leur connexion suivante ; la révocation définitive d'une clé se fait dans la
    passerelle de l'entreprise.
  * Dans un espace qui fournit une IA pour un outil, c'est elle qui est utilisée (sessions
    autonomes, appels sans fenêtre, boutons de terminal) : Claude Code avec
    `ANTHROPIC_BASE_URL` / `ANTHROPIC_AUTH_TOKEN` / `ANTHROPIC_MODEL`, Codex avec un fournisseur
    `-c model_providers.orchestra_espace=…` dont la clé passe par l'environnement. La clé n'est
    jamais sur une ligne de commande. « IA de l'espace seulement » n'autorise qu'elles.
  * Vérifié avec les vrais Claude Code et Codex contre une passerelle de test : requêtes
    reçues sur `/v1/messages` et `/v1/responses`, avec la clé de l'espace et son modèle.
  * [x] Jeton de session : chaque session qu'Orchestra lance sur une IA d'espace reçoit un
    jeton (`ORCHESTRA_SESSION`, valable 48 h, noté dans `.sessions-espace.json`) ; dans un
    espace « IA de l'espace seulement », le serveur MCP refuse toute IA sans jeton valide (un
    Claude Code lancé à la main). Vérifié : refus sans jeton et avec un faux, accord avec un
    vrai ; Claude Code et Codex transmettent bien le jeton à leur serveur MCP.
* [x] Étape 4 — écrire à plusieurs dans le même paragraphe (`src/crdt.rs`).
  * Dans un espace d'équipe, le texte de chaque bloc vit aussi dans un petit document Loro
    (`Block::crdt`). L'éditeur, les IA (MCP), l'import et l'export travaillent toujours sur
    `Block::text` ; avant chaque envoi, la différence est versée dans le document
    (`LoroText::update`), et une fusion joint les deux documents caractère par caractère.
  * Une même modification versée deux fois porte le même nom (calculé du bloc, de l'état du
    document et du texte visé) : Loro ne la compte qu'une fois. Un bloc reçoit son document
    dès qu'il entre dans l'espace (à l'ouverture, à la réception, sur le serveur), avant toute
    modification.
  * Les espaces de cet ordinateur et le mode en direct gardent l'ancienne règle (le bloc
    modifié en dernier l'emporte).
  * Vérifié avec le vrai programme : serveur coupé, Ana et Bob complètent le même paragraphe
    chacun de son côté ; au retour du serveur, les deux ajouts sont gardés, à l'identique chez
    Ana, chez Bob et sur le serveur.
  * [x] Ordre des blocs : une liste Loro par page (`Page::order_crdt`), versée avant chaque
    envoi avec le moins de déplacements possible (la plus longue suite déjà dans l'ordre reste
    en place). Deux personnes qui déplacent des blocs différents gardent toutes deux leur
    déplacement ; des blocs ajoutés des deux côtés restent à leur place. Vérifié : Ana
    remonte « d », Bob descend « a » hors ligne → `d, b, c, a` partout.
  * [x] Curseurs des autres : la présence dit le bloc et la place du curseur, sous forme d'un
    repère Loro qui suit le texte quand d'autres écrivent avant lui ; envoyée au plus toutes
    les 150 ms quand le curseur bouge. L'éditeur dessine une barre à la couleur de la
    personne, son initiale au-dessus. Vérifié : le curseur de Bob s'affiche chez Ana à sa
    place exacte.
  * [x] Allègement : toutes les heures, le serveur réduit à leur état actuel les documents des
    blocs inchangés depuis 7 jours (`orchestra equipe alleger [jours]` à la main) ; un
    ordinateur qui reçoit la copie allégée d'un état qu'il a déjà la garde. Une vieille
    modification hors ligne qui ne peut plus être fusionnée prend la règle de secours (la
    copie modifiée en dernier, sans doublon). Vérifié : le serveur allège, Ana reçoit la page
    allégée et l'adopte, même texte.
* [x] Relais des IA d'espace par le serveur (`src/proxy.rs`) : les membres ne reçoivent plus
  la clé de l'entreprise, seulement un jeton personnel ; leur agent appelle le serveur
  (`/ia/<nom>/…`, même port que l'espace), qui vérifie le jeton à chaque appel (un membre
  retiré est coupé aussitôt), compte l'appel, applique le quota du jour
  (`ia-espace quota <nom> <n>`), puis transmet au modèle de l'entreprise avec la vraie clé et
  renvoie la réponse au fil de l'eau. `ia-espace conso` : les appels par jour, membre et IA.
  Vérifié en vrai : morceaux reçus à une seconde d'intervalle, passerelle ne voyant que la
  clé de l'entreprise, Codex passant par le relais, faux jeton refusé, membre retiré coupé.
