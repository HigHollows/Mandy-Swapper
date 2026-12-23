# Explorateur de données

Page **Données**. Il parcourt uniquement les dossiers connus d'une build (portage, données du jeu, sauvegardes), sans suivre les liens ni les jonctions.

## Lecture seule
L'explorateur ne modifie, ne déplace et ne supprime aucun fichier. Deux écritures possibles :
- la référence d'intégrité, enregistrée dans les données de Mandy (jamais dans le jeu) ;
- la modification d'un fichier de configuration (portage ou sauvegardes, 1 Mo au plus), par l'éditeur existant : version précédente conservée, refus si le jeu tourne. Les données du jeu ne sont jamais modifiables.

## Formats
Le type vient des premiers octets (PE, PNG, ZIP, SQLite, archive RPF…). Les formats propriétaires ne sont ni décodés ni extraits : ni contenu d'archive, ni aperçu de texture ou de modèle. Seul l'en-tête PE, documenté, est lu (processeur, date de compilation).

## Limites
- Empreinte, comparaison et recherche d'octets sur un très gros fichier durent plusieurs minutes, sans barre de progression ni arrêt.
- Une référence complète lit tout le dossier ; l'arrêt prend effet après le fichier en cours.
- Une référence décrit un état, pas un état « sain ».
- Catalogue et recherche : 100 000 fichiers au plus ; 300 résultats.

## Vérifié
- Tests automatiques sur de faux dossiers.
- Sur ce PC, en lecture : liste, informations, vue hexadécimale, catalogue (163 fichiers du jeu) et recherche.
- Pas essayé sur les vrais fichiers : référence d'intégrité, comparaison, empreinte d'une grosse archive.
