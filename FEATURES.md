# État réel des fonctionnalités (0.1.0)

**Testé** = test automatisé ou essai sur une vraie installation. **Écrit** = codé et compilé, jamais exercé de bout en bout.

| Fonctionnalité | État | Remarque |
|---|---|---|
| Scan lecture seule, 2 ports + jeu | Testé (réel) | |
| Détection des mods existants | Testé (réel) | composants du port séparés |
| Liste d'archives ZIP / 7Z | Testé | 7Z : liste vérifiée sur une vraie archive, extraction non testée |
| Archives RAR | Écrit | fichiers > 1 Go refusés |
| Installation / désinstallation / activation de mods | Testé (faux dossiers) | jamais appliqué aux vraies builds |
| Conflits, dépendances, incompatibilités | Testé (conflits) | dépendances déclarées à la main |
| Profils : créer, activer, dupliquer, comparer, exporter | Testé (activer, export/import) | pas de fichiers de configuration propres au profil |
| Temps de jeu, reprise après arrêt | Testé (processus simulés) | jamais mesuré avec le vrai jeu |
| Lancement | Écrit | |
| Graphismes par launcher | Lecture testée (réel) | enregistrement testé sur fichiers factices seulement |
| Préchargement des shaders (`prepare-shaders`) | Écrit | jamais exécuté avec un vrai port |
| Application compilée : démarrage, lecture de l’état, scan | Testé (réel) | aucun jeu lancé ; installateur non exécuté |
| Statistiques et historique | Vérifié à l'écran (données fictives) | |
| Sauvegardes : créer, restaurer | Testé (faux dossiers) | automatique, import, export : écrits |
| Snapshots : créer, comparer, restaurer | Testé (faux dossiers) | sert aussi de vérificateur d'intégrité |
| Clonage, comparateur | Testé | |
| Diagnostic | Testé (réel) | |
| Journaux, configurations, stockage | Écrit | |
| Nettoyage | Testé | |
| Téléchargements (reprise, SHA-256, Defender) | Écrit | jamais exercé sur le réseau |
| Sources de mods | Écrit | ouverture dans le navigateur ; aucune API de site intégrée |
| Mise à jour signée via GitHub | Écrit | fichier signé produit ; installation d’une mise à jour vérifiable seulement après deux releases |
| Français / anglais | Partiel | messages du moteur (diagnostic, erreurs, historique) en français seulement |
| Thèmes, images personnalisées, recherche, raccourcis, glisser-déposer | Écrit | |
| Mesures du PC, sessions de performance | Testé (réel) | températures du processeur non exposées |
| Overlay | Écrit | jamais vérifié par-dessus le jeu en plein écran exclusif |
| Images par seconde (PresentMon) | Testé (lecture d'une sortie réelle) | jamais mesurées avec le jeu dans Mandy |
| Atelier de mods | Testé (faux projets) | dans l'application réelle : ouverture de la page seulement |
| Débogage : journaux, activité, rapport | Testé (réel) | plantages testés sur des exemples |
| Explorateur de données | Testé (réel, en lecture) | intégrité et comparaison sur faux dossiers |

## Non réalisé
- Icône dans la zone de notification et démarrage minimisé ; notifications Windows (seules les notifications internes existent).
- Paramètres personnalisés et fichiers de configuration par profil.
- Snapshot automatique avant installation d'un mod (les fichiers remplacés et les sauvegardes le sont).
- Logos image pour les sources.
- Certificat de signature Windows (Authenticode).
