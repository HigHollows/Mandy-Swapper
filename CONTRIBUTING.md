# Contribuer
- La logique sensible va dans `core/`, avec un test sur faux dossiers. Ne testez jamais une opération destructive sur une vraie installation.
- Toute écriture passe par `fsx` (chemins confinés, `Txn`) et propose un aperçu (`dry`).
- Une nouvelle commande Tauri valide ses entrées et est ajoutée à la liste de `commands.rs`.
- Avant une proposition : `cargo test -p mandy-core`, `npm run build`, `node scripts/i18n-keys.mjs`.
- Une fonctionnalité non exercée est notée « Écrit » dans FEATURES.md, pas « Testé ».
- Ne committez aucun fichier de jeu, clé, sauvegarde ou chemin personnel.
