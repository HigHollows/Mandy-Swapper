<div align="center">

<img src="src/assets/logo.png" alt="Mandy Swapper" width="420">

**Launcher, gestionnaire de builds et de mods pour Grand Theft Auto VI sur PC**

[![Version](https://img.shields.io/github/v/release/HigHollows/Mandy-Swapper?label=version&color=e879a5)](https://github.com/HigHollows/Mandy-Swapper/releases/latest)
![Windows 10/11](https://img.shields.io/badge/Windows-10%20%7C%2011%20·%20x64-1b1b24?logo=windows11&logoColor=white)
![Tauri 2](https://img.shields.io/badge/Tauri-2-24C8DB?logo=tauri&logoColor=white)
![Rust](https://img.shields.io/badge/Rust-moteur-b7410e?logo=rust&logoColor=white)
![React](https://img.shields.io/badge/React-19-149ECA?logo=react&logoColor=white)
![TypeScript](https://img.shields.io/badge/TypeScript-interface-3178C6?logo=typescript&logoColor=white)
![SQLite](https://img.shields.io/badge/SQLite-local-003B57?logo=sqlite&logoColor=white)

### [⬇️ Télécharger la dernière version](https://github.com/HigHollows/Mandy-Swapper/releases/latest)

[Fonctionnalités](#-fonctionnalités) · [Installation](#-installation) · [Raccourcis](#️-raccourcis) · [État du projet](#-état-du-projet) · [Développement](#️-développement)

</div>

> [!NOTE]
> Mandy Swapper gère des fichiers **déjà présents sur votre PC**. Il ne contient, ne télécharge et ne distribue aucun fichier de jeu ni aucun port, et ne contourne aucune protection. Projet indépendant, sans lien avec Rockstar Games ni Take-Two ; aucune illustration ni marque graphique de leur part n'est incluse.

## ✨ Fonctionnalités

| Page | Ce qu'elle fait |
|---|---|
| 📚 **Bibliothèque** | Détecte vos builds (scan en lecture seule), lance les jeux, règle les graphismes et précharge les shaders |
| ✅ **Préparation** | Contrôle les fichiers et la version avant de jouer |
| 🧩 **Mods** | Installation guidée, activation, désinstallation réversible, conflits et dépendances |
| 🗂️ **Profils** | Un jeu de mods et d'arguments par usage |
| 💾 **Sauvegardes** | Copie, restauration et snapshots |
| ⬇️ **Téléchargements** | HTTPS uniquement, empreinte SHA-256, jamais exécutés |
| 📊 **Statistiques** | Temps de jeu et historique des parties |
| 🎯 **Performances** | Processeur, carte graphique, mémoire, overlay, FPS avec PresentMon, sessions et export |
| 🛠️ **Outils** | Stockage, comparateur, journaux, configurations, nettoyage |
| 🧑‍💻 **Atelier** | Projets de mods, éditeur de code, versions, paquet installable et Git local |
| 🐞 **Débogage** | Journaux en direct, plantages signalés par Windows, rapport de diagnostic |
| 🔎 **Données** | Explorateur en lecture seule, vue hexadécimale, comparaison, contrôle d'intégrité |

Interface en français et en anglais (les messages du moteur restent en français).

## 📦 Installation

**Configuration requise :** Windows 10 ou 11 en 64 bits, avec WebView2 (déjà présent sur Windows 11).

1. Téléchargez `Mandy-Swapper_x.y.z_x64-setup.exe` depuis la [dernière release](https://github.com/HigHollows/Mandy-Swapper/releases/latest).
2. Lancez-le. L'installateur n'a pas de certificat Windows : SmartScreen affiche un avertissement (**Informations complémentaires** puis **Exécuter quand même**).
3. Au premier démarrage, choisissez les dossiers à analyser. Le scan n'y écrit rien.
4. Validez les builds reconnues. Au premier lancement de chacune, confirmez l'exécutable.

Les mises à jour se font depuis l'application : leur signature est vérifiée avant installation.

> [!TIP]
> Le temps de jeu compte quand le **moteur** tourne (pas le lanceur), tant que Mandy Swapper est ouvert. Activez « Démarrer avec Windows » pour couvrir les lancements externes.

### Images par seconde (facultatif)

| Il faut | Comment |
|---|---|
| [PresentMon](https://github.com/GameTechDev/PresentMon/releases) (non fourni) | **Performances › Overlay › Choisir le fichier** |
| Le droit de mesure Windows | Lancer Mandy en administrateur, ou ajouter votre compte au groupe « Utilisateurs du journal de performances » |

Détail des mesures et de leurs sources : [docs/PERFORMANCE.md](docs/PERFORMANCE.md).

## ⌨️ Raccourcis

| Raccourci | Action |
|---|---|
| <kbd>Ctrl</kbd> + <kbd>K</kbd> | Recherche |
| <kbd>Ctrl</kbd> + <kbd>1</kbd> à <kbd>9</kbd> | Pages du menu, de Bibliothèque à Outils |
| <kbd>Ctrl</kbd> + <kbd>Maj</kbd> + <kbd>O</kbd> | Afficher ou masquer l'overlay |
| <kbd>Ctrl</kbd> + <kbd>Maj</kbd> + <kbd>E</kbd> | Déplacer et redimensionner l'overlay |
| <kbd>Ctrl</kbd> + <kbd>Maj</kbd> + <kbd>R</kbd> | Démarrer ou arrêter un enregistrement |

## 🚦 État du projet

Première version. Le détail, fonctionnalité par fonctionnalité, est dans [FEATURES.md](FEATURES.md).

| | Exemples |
|---|---|
| ✅ Essayé sur de vraies installations | Scan, diagnostic, mesures du PC, journaux, explorateur |
| 🧪 Testé sur de faux dossiers | Installation de mods, sauvegardes, atelier, intégrité |
| ⚠️ Pas encore vérifié | FPS avec le jeu, overlay en plein écran exclusif, installateur, installation d'une mise à jour |

## 🔒 Sécurité

- Scan et explorateur de données en lecture seule.
- Mods et configurations : l'original est conservé avant tout remplacement ; les opérations sur les mods sont annulables.
- Aucune injection dans le jeu : l'overlay est une fenêtre Windows ordinaire.
- Confirmation au premier lancement d'un exécutable, et à chaque fois qu'il change.

Garanties et limites : [SECURITY.md](SECURITY.md). Les mods natifs (`.asi`, `.dll`) s'exécutent avec vos droits : n'installez que ceux auxquels vous faites confiance.

## 🛠️ Développement

**Prérequis :** Rust stable (MSVC), Node 22 ou plus, WebView2.

```powershell
npm install
npm run tauri dev      # application en développement
cargo test -p mandy-core
npm run tauri build
```

`npm run dev` seul affiche l'interface dans un navigateur, avec des données fictives signalées par un bandeau.

| Dossier | Contenu |
|---|---|
| `core/` | Moteur en Rust (scan, mods, sauvegardes, mesures) et ses tests |
| `src-tauri/` | Application Windows et commandes exposées à l'interface |
| `src/` | Interface React et TypeScript |
| `docs/` | Documentation des modules |
| `scripts/` | Construction d'une release signée |

### Publier une version

1. Augmentez `version` dans `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml` et `package.json`.
2. `node scripts/release.mjs "Notes de version"`
3. Créez la release sur GitHub avec le tag **exactement** `vX.Y.Z` et joignez les deux fichiers de `release/`. Un autre tag casse le lien de mise à jour.

> [!IMPORTANT]
> La clé privée de signature (`~/.tauri/mandy-swapper.key`) n'est pas dans le dépôt. Conservez-en une copie : sans elle, les installations existantes ne pourront plus être mises à jour.

## 📖 Documentation

| Document | Sujet |
|---|---|
| [ARCHITECTURE.md](ARCHITECTURE.md) | Organisation du code |
| [FEATURES.md](FEATURES.md) | État réel des fonctionnalités |
| [docs/PERFORMANCE.md](docs/PERFORMANCE.md) | Mesures, overlay, sources et limites |
| [docs/ATELIER.md](docs/ATELIER.md) | Atelier de mods |
| [docs/DEBOGAGE.md](docs/DEBOGAGE.md) | Centre de débogage |
| [docs/EXPLORATEUR.md](docs/EXPLORATEUR.md) | Explorateur de données |
| [CHANGELOG.md](CHANGELOG.md) · [ROADMAP.md](ROADMAP.md) · [CONTRIBUTING.md](CONTRIBUTING.md) · [SECURITY.md](SECURITY.md) | Suivi du projet |
