# Sécurité

## Garanties
- Le scan n'écrit rien dans les dossiers analysés.
- Archives : tout chemin absolu, `..`, lecteur, flux NTFS ou nom réservé fait refuser l'archive entière ; taille et nombre d'entrées plafonnés ; extraction en transit puis copie.
- Programmes et scripts contenus dans un mod : jamais exécutés ni installés.
- Aucun fichier retiré sans comparaison d'empreinte ; les remplacés sont conservés ; opérations annulables.
- Lancement : confirmation au premier usage et à chaque changement de l'exécutable ; `PATH` et variables voisines refusées.
- Interface : aucun accès direct aux fichiers ni au shell, CSP sans origine distante.
- Téléchargements : HTTPS seulement, jamais exécutés, analyse Microsoft Defender (indicative).
- Mises à jour : signature vérifiée avec la clé publique intégrée.

## Limites connues
- Les mods (`.asi`, `.dll`) sont du code natif exécuté par le port avec vos droits. Mandy Swapper ne peut pas garantir qu'ils sont sains.
- Certaines commandes de lecture (tailles, comparaison, image) acceptent un chemin choisi par l'utilisateur.
- L'installateur n'est pas signé Authenticode.
- La clé privée de mise à jour n'a pas de mot de passe : protégez le fichier.

Signaler une faille : ouvrez un « security advisory » privé sur le dépôt GitHub.
