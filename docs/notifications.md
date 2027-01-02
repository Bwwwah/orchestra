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
| Session qui attend un accord dans son terminal | elle repart |
| Sécurité | chaque point est corrigé ou accepté |
| Erreur | « C'est réglé », ou la copie est fusionnée ou abandonnée |
| Étape renvoyée | elle est refaite |
| Fin de session, groupe fini par toutes les équipes | le travail est fusionné ou abandonné |
| Skill à autoriser | il est autorisé, refusé ou gardé ainsi |

Lire un message ne l'en sort pas. Ce que l'espace de travail sait déjà est relu à chaque fois ;
le reste est gardé dans `InboxMsg::settled_at`. Ce qui se règle ailleurs (un skill autorisé dans
son écran, un fichier corrigé, une copie supprimée) est vérifié toutes les 30 secondes
(`src/app/orch_ui/inbox/settle.rs`). Un type de message inconnu va dans « Activité », sauf si son
nom commence par « erreur ». Un nouveau type qui attend une action s'ajoute dans `why`, avec son
test.

## Messages répétés

Un même message répété (une erreur qui revient à chaque tentative) ne s'empile pas : le
message existant, non lu ou pas encore réglé, remonte en haut, et la fenêtre d'erreur ne réapparaît pas plus d'une
fois par minute.

Quand le message vient d'un fil de travail ou d'une fonction qui ne tient pas `NotesApp`,
renvoyez un `Notice` (`Notice::Ack`, `Notice::Info`, `Notice::Error`, ou
`Notice::from_result(résultat)`) et appelez `self.notice(n)` ensuite.

Les synchronisations automatiques (toutes les 30 s) sont silencieuses sauf en cas d'échec ;
leur journal reste dans Réglages → Collaboration.
