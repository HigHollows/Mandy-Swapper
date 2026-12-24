# Contribuer
- La logique sensible va dans `core/`, avec un test sur faux dossiers. Ne testez jamais une opération destructive sur une vraie installation.
- Toute écriture passe par `fsx` (chemins confinés, `Txn`) et propose un aperçu (`dry`).
- Une nouvelle commande Tauri valide ses entrées et est ajoutée à la liste de `commands.rs`.
- Avant une proposition : `cargo test -p mandy-core`, `npm run build`, `node scripts/i18n-keys.mjs`.
- Une fonctionnalité non exercée est notée « Écrit » dans FEATURES.md, pas « Testé ».
- Ne committez aucun fichier de jeu, clé, sauvegarde ou chemin personnel.

## Développement
Prérequis : Rust stable (MSVC), Node 22 ou plus, WebView2.

```powershell
npm install
npm run tauri dev
cargo test -p mandy-core
npm run tauri build
```

`npm run dev` seul affiche l'interface dans un navigateur, avec des données fictives signalées par un bandeau.

Le moteur est dans `core/`, l'application Windows dans `src-tauri/`, l'interface dans `src/`. Voir [ARCHITECTURE.md](ARCHITECTURE.md).

## Publier une version
1. Augmentez `version` dans `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml` et `package.json`.
2. `node scripts/release.mjs "Notes de version"`
3. Créez la release sur GitHub avec le tag exactement `vX.Y.Z` et joignez les deux fichiers de `release/`. Un autre tag casse le lien de mise à jour.

La clé privée de signature (`~/.tauri/mandy-swapper.key`) n'est pas dans le dépôt. Conservez-en une copie : sans elle, les installations existantes ne pourront plus être mises à jour.
