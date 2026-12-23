# Mandy Swapper

Launcher, gestionnaire de builds et de mods pour Grand Theft Auto VI, pour Windows 10/11 64 bits (Tauri 2, Rust, React, SQLite).

Mandy Swapper gère des fichiers **déjà présents sur votre PC**. Il ne contient, ne télécharge et ne distribue aucun fichier de jeu ni aucun port, et ne contourne aucune protection. Projet indépendant, sans lien avec Rockstar Games ni Take-Two ; aucune illustration ni marque graphique de leur part n'est incluse.

## Installer
Téléchargez `Mandy-Swapper_x.y.z_x64-setup.exe` depuis les [releases](https://github.com/HigHollows/Mandy-Swapper/releases) (aucune n'est publiée tant que la liste est vide). L'installateur n'a pas de certificat Windows : SmartScreen affichera un avertissement. Les mises à jour, elles, sont signées et vérifiées par l'application.

## Premier démarrage
1. Choisissez les dossiers à analyser. Le scan est en lecture seule.
2. Validez les builds reconnues et leurs associations.
3. Au premier lancement d'une build, confirmez l'exécutable (empreinte SHA-256).

Le temps de jeu compte quand le **moteur** tourne (pas le lanceur), tant que Mandy Swapper est ouvert. Activez « Démarrer avec Windows » pour couvrir les lancements externes.

## Développer
Prérequis : Rust stable (MSVC), Node 22+, WebView2.
```powershell
npm install
npm run tauri dev
cargo test -p mandy-core
npm run tauri build
```
`npm run dev` seul affiche l'interface dans un navigateur avec des données fictives signalées par un bandeau.

## Publier une version
1. Augmentez `version` dans `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml` et `package.json`.
2. `node scripts/release.mjs "Notes de version"`
3. Créez la release `vX.Y.Z` sur GitHub et joignez les deux fichiers de `release/`.

La clé privée de signature est `~/.tauri/mandy-swapper.key` : elle n'est pas dans le dépôt. Conservez-en une copie ; sans elle, les installations existantes ne pourront plus être mises à jour.

Voir [ARCHITECTURE.md](ARCHITECTURE.md), [FEATURES.md](FEATURES.md), [SECURITY.md](SECURITY.md), [ROADMAP.md](ROADMAP.md).
