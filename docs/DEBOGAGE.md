# Centre de débogage

Tout est en lecture seule. Mandy n'ouvre pas le processus du jeu, n'injecte rien et ne modifie aucun fichier ; seul le rapport est écrit, à l'endroit choisi.

| Onglet | Source | Limites |
|---|---|---|
| Journaux | Fichiers `.log` des dossiers de la build | 256 Ko affichés en direct (3000 lignes), 2 Mo analysés |
| Recherche | Les mêmes fichiers, 60 au plus | 300 résultats |
| Plantages | Journal « Application » de Windows (événements 1000 et 1002), 500 derniers | Historique limité par Windows ; un jeu fermé sans erreur signalée n'y figure pas |
| Activité | Processus lancés depuis le dossier de la build ; dates de modification des fichiers | Ni les lectures, ni l'auteur d'une écriture |
| Dépendances | Informations connues des mods | Une dépendance non déclarée est invisible |
| Sessions | Parties enregistrées par Mandy | Un journal réécrit ne garde pas la trace d'une ancienne partie |

Le niveau d'une ligne vient de son étiquette (`[ERROR]`, `[WARN]`, `[INFO]`) ou, à défaut, de mots comme « error » ou « failed » : un classement, pas un diagnostic. Un mod « mentionné » dans une erreur n'est pas forcément en cause.

Le rapport remplace le dossier du compte Windows par `%USERPROFILE%`. Il contient toujours les noms de dossiers et des extraits de journaux : relisez-le avant de le partager.

## Vérifié
- Sur les installations de ce PC : lecture et analyse des journaux, activité, rapport.
- Sur des exemples uniquement : les plantages (aucun du jeu dans le journal Windows de ce PC).
