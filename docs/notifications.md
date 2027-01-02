# Les messages de l'application

Il n'y a plus de barre d'état en bas de la fenêtre. Chaque message a un niveau
(`src/app/notices.rs`) :

| Niveau | Appel | Où il apparaît | Exemples |
|---|---|---|---|
| Confirmation | `self.ack(…)` | petite fenêtre en bas à droite, qui s'efface après 2,5 s ; rien n'est gardé | « Lien copié », « Zoom 110 % » |
| Information | `self.info(…)` | boîte de réception | « Exporté : … », « Claude Code est branché » |
| Erreur | `self.fail(…)` | boîte de réception **et** fenêtre rouge (9 s, ou jusqu'à la fermer) | « Enregistrement impossible : … » |

Cliquer sur une fenêtre d'erreur ouvre la boîte de réception. Survolée, une fenêtre reste
affichée.

## « À traiter » et « Activité »

La boîte de réception a deux listes. « À traiter » ne contient que ce qui attend une action de
la personne ; tout le reste est dans « Activité », sans pastille. La règle est une seule
fonction, `attention::Rule::why` (`src/attention.rs`), partagée par l'écran, les pastilles (volet,
espaces, icône de l'app sur Mac), la carte « À traiter » du tableau de bord et le bot Telegram
ou Discord.

| Message | Sort de « À traiter » quand |
|---|---|
| Question d'une IA | elle a une réponse |
| Maquette à choisir | le choix est fait, ou la suite se fait sans maquette |
| Débat à trancher | la proposition est acceptée ou abandonnée |
| Session qui attend un accord dans son terminal | elle repart |
| Sécurité | chaque point est corrigé ou accepté |
| Erreur | « C'est réglé », la copie est fusionnée ou abandonnée, ou la réussite est constatée (voir plus bas) |
| Étape renvoyée | elle est refaite |
| Fin de session, groupe fini par toutes les équipes | le travail est fusionné ou abandonné |
| Skill à autoriser | il est autorisé, refusé ou gardé ainsi |

Lire un message ne l'en sort pas. Ce que l'espace de travail sait déjà est relu à chaque fois ;
le reste est gardé dans `InboxMsg::settled_at`. Ce qui se règle ailleurs (un skill autorisé dans
son écran, un fichier corrigé, une copie supprimée) est vérifié toutes les 30 secondes
(`src/app/orch_ui/inbox/settle.rs`). Un type de message inconnu va dans « Activité », sauf si son
nom commence par « erreur ». Un nouveau type qui attend une action s'ajoute dans `why`, avec son
test.

### « Réglé tout seul »

Une erreur passe seule dans « Activité », avec l'heure, quand l'app **voit** que ce qui échouait
marche, jamais après un délai. `InboxMsg::about` dit ce qui le prouvera :

| Erreur | Envoyée par | Réglée quand |
|---|---|---|
| Dossier du projet introuvable | `self.fail_on(projet, …)` | le dossier est là (regardé toutes les 30 secondes) |
| Fichier non enregistré | `self.fail_saving(quoi, …)` | ce même fichier est vraiment écrit (`saved_again`) |
| Vérification en échec | la session, avec `about_checks` | les vérifications des mêmes étapes passent (`checks_passed`) |
| Fusion ratée | `self.fail_merge(…)` | le travail de cette session est fusionné (`merge_passed`) |

Une erreur sans `about`, comme celles d'avant, attend « C'est réglé ». « Remettre à traiter » la
ramène dans tous les cas.

### Une ligne par session

`InboxMsg::session` dit de quelle session vient un message ; `push_inbox` le remplit avec
`Workspace::writing_session` (voir `in_session` et `writing_as`). Une session relancée toute seule
garde l'identifiant de la première (`RunRecord::goes_on`). « Activité » montre une ligne par
session (`src/activity.rs`) et son déroulé à droite (`src/app/orch_ui/inbox/story.rs`). Un message
sans session reste sur sa propre ligne, et dans « À traiter » chaque message reste seul.

### Ce qui est effacé

« Activité » garde 30 jours, comptés sur le dernier message d'une session, qui part en entier.
Au-delà de 500 messages, l'activité la plus ancienne part d'abord. Ne partent jamais ainsi : ce qui
est « À traiter », une question avec ou sans réponse, et les messages d'une session en cours ou
qui va reprendre. La boîte peut donc dépasser 500 messages.

## Messages répétés

Un même message répété (une erreur qui revient à chaque tentative) ne s'empile pas : le
message existant, non lu ou pas encore réglé, remonte en haut, et la fenêtre d'erreur ne réapparaît pas plus d'une
fois par minute.

Quand le message vient d'un fil de travail ou d'une fonction qui ne tient pas `NotesApp`,
renvoyez un `Notice` (`Notice::Ack`, `Notice::Info`, `Notice::Error`, ou
`Notice::from_result(résultat)`) et appelez `self.notice(n)` ensuite.

Les synchronisations automatiques (toutes les 30 s) sont silencieuses sauf en cas d'échec ;
leur journal reste dans Réglages → Collaboration.
