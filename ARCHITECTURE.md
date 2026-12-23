# Architecture

```
core/            crate mandy-core : toute la logique, sans interface (testable sur faux dossiers)
  src/db.rs      SQLite, migrations (PRAGMA user_version), sauvegarde, récupération
  src/fsx.rs     chemins confinés, empreintes en cache, transactions annulables, aperçus
  src/modules/   builds, mods, profiles, saves, playtime, downloads, snapshots,
                 diagnostics, tools, scanner, archive, process
src-tauri/       commandes Tauri (liste fermée), fil de suivi, mise à jour
src/             React + TypeScript + Tailwind ; pages/ et lib/
```
Les « statistiques » sont calculées dans l'interface à partir des sessions ; les « paramètres » sont la table `settings`.

## Modèle
- **Installation** (`installs`) : dossier des données du jeu, partagé entre builds.
- **Build** (`builds`) : un port (runtime). `launch_exe` est ce qu'on démarre, `engine_exe` ce qu'on chronomètre.
- Mods, profils, sauvegardes, snapshots et sessions se rattachent à une build.

## Détection
Une build demande plusieurs indices (moteur, lanceur `X-launcher.exe`, composants VISE/ViceHook, D3D12, réglage `launcher-config.json` d'un lanceur sous %APPDATA%). Un nom de dossier seul ne suffit jamais. Les données du jeu demandent l'exécutable ou les métadonnées de paquet, plus les archives RPF.

## Opérations sur les fichiers
`fsx::Txn` écrit un journal avant chaque étape. Une erreur annule tout ; un arrêt brutal est annulé au démarrage suivant. Un seul journal existe à la fois, donc une seule opération.

- **Désactiver un mod** : un plugin `.asi` va dans `plugins/.disabled` (convention VISE) ; les autres fichiers sont rangés dans les données de l'application. Le fichier d'origine remplacé est restauré.
- **Snapshots** : manifeste + contenus dédupliqués par SHA-256 pour les fichiers ≤ 64 Mo ; au-delà, taille et date seulement. Pas de liens durs : un installateur qui modifie une archive sur place altérerait aussi la « copie ».
- **Temps de jeu** : un battement toutes les 3 s. Après un arrêt brutal ou une veille (> 120 s), la session s'arrête au dernier battement. Un index unique interdit deux sessions ouvertes par build.

## Données
`%APPDATA%\app.mandyswapper.desktop\` : `mandy.db`, `saves\`, `snapshots\`, `downloads\`, `mod-backups\`, `parked\`, `trash\`, `config-backups\`.

## Ajouter une langue
Créer `src/lib/xx.ts` sur le modèle de `en.ts`, l'ajouter à `DICTS` dans `i18n.ts`. `node scripts/i18n-keys.mjs` liste les textes anglais manquants.
