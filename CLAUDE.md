# Orchestra

## Compatibilité de `workspace.json`

Les fichiers de données (`workspace.json`, `espaces.json` et les autres fichiers du dossier
de données) sont écrits par une version d'Orchestra et relus par toutes les suivantes. Un
champ perdu à la lecture est une donnée de la personne perdue à la prochaine écriture.

- **Un nom sérialisé est définitif.** Un champ, une variante d'enum ou une clé garde son nom
  et reste dans le type, même s'il ne sert plus (il est alors lu puis ignoré). Pour changer
  un nom côté Rust, garder l'ancien nom à l'écrit avec `#[serde(rename = "…")]`.
- **Tout nouveau champ porte `#[serde(default)]`** (ou `#[serde(default = "…")]`), pour
  que les fichiers écrits avant lui se lisent.
- **À chaque commit, le test du workspace réel passe** :
  `cargo test -- store::tests::a_real_workspace_reads_whole`. Il lit une copie anonymisée
  d'un vrai dossier de données (`tests/fixtures/`, voir son `README.md` pour y ajouter une
  forme) et vérifie qu'aucune valeur ne se perd à la réécriture. Si un changement touche les
  types sérialisés, lancer aussi `cargo test -- store::tests::` (fichiers des versions
  publiées).
- **Essayer l'app sur une copie des données** : copier le dossier de données dans un dossier
  temporaire, puis lancer l'app avec `ORCHESTRA_DIR` pointé sur cette copie. Le vrai dossier
  (`~/Library/Application Support/orchestra`, ou celui choisi dans les Réglages) reste
  intouché : l'app y lit et y écrit dès son lancement.
