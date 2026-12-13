# Rmerise

Atelier de modélisation Merise en Rust (egui) : MCD → MLD → SQL, rétro-conception.

```
cargo run --release              # lance l'éditeur
cargo run --release -- mon.rmerise
cargo test                       # conversions + aller-retour SQL sur les 5 SGBD
```

## Fonctions
- **MCD** : entités, associations (binaires, n-aires, réflexives), cardinalités libres (ex. 2,5 ou 3,n),
  identification relative, stabilité des liens, rôles, héritage (X / T / XT), contraintes entre associations
  (X, T, XT, S, I, =), historisation [H] d'entité/association/attribut, couleur par objet.
- **Attributs** : type, taille, identifiant, obligatoire, unique, auto-incrément, non signé, défaut, commentaire.
- **MLD** : schéma (tables déplaçables) ou texte. Conversion réglable par association
  (auto, table forcée, clé étrangère côté choisi) et par héritage (une table par entité ou absorption).
- **SQL** : MySQL/MariaDB, PostgreSQL, SQLite, SQL Server, Oracle, option DROP.
- **Rétro-conception** : script SQL → MCD (associations, héritages, identifications relatives détectés).
- **Exports** : PNG et SVG du MCD/MLD, texte du MLD, script SQL. Bibliothèque d'entités réutilisables.
- **Dictionnaire de données** (onglet « Dictionnaire ») : tableau des entités/associations et de leurs
  attributs (type, taille, clé primaire, obligatoire…), relié en direct au MCD. Import/export CSV
  compatible Excel (séparateur `;`, `,` ou tabulation ; colonnes reconnues par leur nom, dans n'importe
  quel ordre : objet/table, attribut/champ, type, taille, clé, obligatoire, unique, défaut, commentaire).
  Section « Associations » : entités liées, cardinalités (0,1 / 1,1 / 0,n / 1,n), rôle, identifiant
  relatif. En CSV : colonnes `entite_liee`, `cardinalite` (« 0,n », « 1..1 », « 0-N »…) et `role`.
- **Vérification** (bouton en haut à droite) : cardinalités impossibles, associations à moins de deux
  entités, noms en double, entités sans identifiant, réflexives sans rôles, ternaires avec patte x,1,
  héritages circulaires, clés étrangères obligatoires en boucle… Un clic sélectionne l'objet fautif.
- **Contraintes de cardinalité en SQL** : NOT NULL (minimum 1 côté clé étrangère), UNIQUE (maximum 1),
  et pour un maximum chiffré (ex. 2,5) une colonne `rang_…` avec `CHECK (rang BETWEEN 1 AND 5)` +
  `UNIQUE (clé, rang)`. Les minimums d'occurrences (1,n, 2,5…) ne sont pas exprimables en CHECK :
  ils sont listés en commentaire à la fin du script, ou contrôlés avec l'option « Cardinalités
  minimales » (mode expert) : vues `v_min_…` listant les infractions (tous SGBD) et, sous PostgreSQL,
  déclencheurs différés au COMMIT (`CONSTRAINT TRIGGER … DEFERRABLE INITIALLY DEFERRED`).
- **Débutant / Expert** (en haut à droite, mémorisé dans `theme.toml`) : le mode débutant masque les
  options avancées (historisation, stabilité, identification relative, conversion MLD, contraintes
  inter-associations, options SQL…). Une option déjà utilisée dans le modèle reste toujours visible.
- **Tutoriel intégré** (proposé au premier lancement, puis Aide > Tutoriel) : 13 étapes guidées pour
  construire un petit MCD de bibliothèque ; chaque étape détecte toute seule que l'action est faite.
- **Serveur MCP** : `rmerise --mcp` permet à Claude (ou tout client MCP) de lire et modifier un fichier
  `.rmerise`, le vérifier, générer le MLD et le SQL. Aide > Connecter Claude donne la commande à copier.
  La fenêtre recharge automatiquement un fichier modifié de l'extérieur (si rien n'est en cours d'édition).
- **Points de cassure** : double-clic sur un lien pour en ajouter un, glisser pour le déplacer,
  double-clic dessus pour le retirer (« Redresser » dans le panneau retire tous ceux d'un lien).
- **Multi-sélection** : glisser le fond (rectangle), Ctrl+clic, Ctrl+A. Déplacement, suppression et
  couleur en groupe ; le nuancier propose les couleurs déjà utilisées dans le modèle.
- Annuler/rétablir, zoom (Ctrl+molette), déplacement de la vue (clic droit/milieu glissé), « Tout voir ».

## Skin (image de fond, sticker, panneau)
Section `[skin]` de `theme.toml` (ajoutée automatiquement), puis Affichage > Recharger le thème :
`fond_image`, `sticker_image`, `panneau_image` (png/jpg/webp/gif, chemin relatif au dossier de
l'exécutable, ex. `skins/mon_image.png`), opacités, `fond_ajustement`, `sticker_position`,
`sticker_hauteur`, `sticker_devant`, `panneau_couleur`. Choix du skin : Affichage > Skin (mémorisé dans theme.toml). Chaque sous-dossier de `skins/`
qui contient un `skin.toml` est un skin ; « Créer un skin perso… » prépare un dossier modèle.
Les images ne sont jamais incluses dans les exports PNG/SVG.

## Modifier l'apparence
`theme.toml` est créé à côté de l'exécutable au premier lancement : couleurs, tailles, arrondis,
grille, mode sombre. Menu **Affichage > Recharger le thème** pour appliquer sans redémarrer.

## Code
| Fichier | Rôle |
|---|---|
| `model.rs` | structures du MCD, sauvegarde JSON (`.rmerise`) |
| `mld.rs` | conversion MCD → MLD |
| `sql.rs` | génération SQL par SGBD |
| `reverse.rs` | rétro-conception SQL → MCD |
| `scene.rs` | dessin des schémas en primitives (écran + SVG) |
| `canvas.rs` | rendu egui, zoom/défilement, export SVG |
| `app.rs` / `inspector.rs` | fenêtre, menus, outils / panneau de propriétés |
| `theme.rs` | lecture du thème |

## Distribution (Windows, macOS, Linux)
- **Windows** : `powershell -ExecutionPolicy Bypass -File packaging\package.ps1` produit un seul
  `target\package\Rmerise-<version>-windows-x64.exe`, à lancer directement (rien à installer).
- **macOS / Linux** : `packaging/package.sh macos|linux <binaire>` (Rmerise.app zippé / tar.gz).
- **Les trois d'un coup** : le workflow `.github/workflows/release.yml` compile sur les machines GitHub
  (onglet Actions > Paquets, ou tag `v0.1.0` pour une release).
- Thème, skins (dossier `skins`, à créer via Affichage > Skin) et bibliothèque sont rangés à côté de l'exécutable ;
  si son dossier est en lecture seule
  : `%APPDATA%\Rmerise`, `~/Library/Application Support/Rmerise` ou `~/.config/rmerise`.
- Skins fournis : `miku`, `skyrim`, `sylphie`. Les auteurs de chaque image sont indiqués en tête de leur `skin.toml` ; les images restent la propriété de leurs auteurs.
