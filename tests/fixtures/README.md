# Fichiers d'espace des versions publiées

`workspace-vX.Y.Z.json` est un `workspace.json` écrit par le code de la version publiée
`vX.Y.Z` lui-même, et non à la main. Le test
`store::tests::a_workspace_written_by_a_published_version_reads_whole` lit chacun de ces
fichiers avec la version actuelle. Il vérifie que toutes les valeurs qu'ils contiennent sont
toujours là, identiques, dans ce que la version actuelle réécrit.

## Ajouter le fichier d'une nouvelle version publiée

1. Extraire la version dans un dossier temporaire, hors du dépôt :
   `git archive vX.Y.Z | tar -x -C <dossier>`.
2. Dans ce dossier, ajouter à la fin de `mod tests` de `src/mcp.rs` un test qui :
   - part de `fresh_workspace()` et enregistre `Workspace::starter()` ;
   - remplit l'espace avec les outils MCP (`call`) : projet avec dossier, étapes,
     décisions, session, question, page Markdown variée, base de données et page à la
     corbeille ;
   - ajoute directement ce qu'aucun outil n'écrit : commentaire, réglages, `runs`,
     `step_results`, et tout nouveau champ de cette version ;
   - enregistre l'espace avec `store::save`, puis copie `store::workspace_path()` vers le
     chemin indiqué par une variable d'environnement.
3. Lancer ce test avec `cargo test -- mcp::tests::<nom>` et copier le fichier obtenu ici.
4. Remplacer les chemins de la machine et les noms de personnes par des valeurs neutres
   (`/Users/exemple/...`, `exemple`).

Les identifiants et les dates restent ceux du fichier généré.

# Copie anonymisée d'un vrai dossier de données

`workspace-reel.json` et `espaces-reel.json` viennent d'un vrai dossier de données
d'Orchestra (décembre 2026, v0.9.4). Ils ont été réduits à un exemple de chaque forme
présente dans le vrai fichier : page avec ou sans projet, fichier importé (`source`) ou
dossier, page à la corbeille, les 14 types de blocs, projets à trois niveaux de réglages,
étapes de chaque forme, bases, boîte de réception, sessions autonomes (`runs`),
`step_results`, réglages et espaces. Les titres, les textes, les noms et les chemins sont
remplacés par des valeurs neutres ; les noms de champs, l'imbrication, les identifiants et
les dates restent ceux du vrai fichier. Un champ absent du vrai fichier reste absent : ne pas
y ajouter de `null`.

Le test `store::tests::a_real_workspace_reads_whole` les lit avec la version actuelle. Il
compte les projets, étapes, pages, blocs, bases et espaces lus, puis vérifie qu'aucune valeur
ne se perd quand la version actuelle les réécrit. Il doit passer à chaque commit.

Pour ajouter une forme apparue dans un vrai fichier, copier un exemple de cette forme, en
remplacer les textes, puis mettre à jour les comptes du test.
