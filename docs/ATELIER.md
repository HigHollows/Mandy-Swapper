# Atelier de mods

Les projets sont des dossiers ordinaires dans `Documents\Mandy Swapper\Projets`. Rien d'un projet n'est exécuté, et aucun fichier de jeu n'est modifié.

## Ce qui est fait
- Créer un projet, ou importer un dossier ou une archive ZIP/7Z/RAR (la source reste intacte, son `.git` n'est pas repris).
- Éditeur avec coloration (Lua/Luau, JSON, XML, JavaScript, TypeScript, INI, TOML, YAML). Les fins de ligne du fichier sont conservées.
- Un fichier modifié ailleurs n'est jamais écrasé. Les fichiers binaires ou de plus de 2 Mo sont en lecture seule.
- Supprimer envoie le fichier dans `.mandy/trash`.
- Versions : copies ZIP complètes, comparaison, restauration (l'état actuel est enregistré avant).
- Paquet ZIP avec `mandy-mod.json` (empreintes SHA-256), importable dans la page Mods.
- Git local : création du dépôt, fichiers modifiés, commit, historique. Les crochets sont désactivés ; rien n'est envoyé sur internet.

## Limites
- Le texte non enregistré est perdu à la fermeture de Mandy.
- Pas de branches, de push ni de fusion.
- Un commit demande un nom et un e-mail déjà configurés dans Git.
- Aucun format propriétaire n'est interprété et aucune interface de modding de GTA VI n'est supposée.
- Le moteur est couvert par des tests automatiques ; dans l'application réelle, seule l'ouverture de la page a été vérifiée (le reste avec des données de démonstration dans un navigateur).

## Pas encore fait
Centre de débogage et explorateur de données du jeu (modules 2 et 3).
