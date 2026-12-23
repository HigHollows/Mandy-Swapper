# Mesures de performances

## Sources et limites

| Mesure | Source | Limites | Essayé sur matériel réel |
|---|---|---|---|
| Charge processeur, par fil | `sysinfo` (interfaces Windows) | | Oui (i5-14400F) |
| Fréquence processeur | Compteurs Windows (PDH) | Valeur globale estimée (fréquence de base × % de performance) | Oui |
| Température et puissance processeur | Aucune | Pas d'interface documentée sans pilote : non affichées | — |
| GPU NVIDIA : charge, mémoire, température, fréquences, puissance, ventilateur | NVML (`nvml.dll` du pilote) | Point chaud non exposé | Oui (RTX 5070) |
| GPU d'une autre marque | Compteurs « GPU Engine » | Charge seulement ; ADLX non intégré | Non |
| GPU, mémoire vidéo et mémoire partagée du jeu | Compteurs « GPU Engine » et « GPU Process Memory » | | Non (aucun jeu lancé) |
| Mémoire, mémoire engagée, disque | `sysinfo` et PDH | Disque : total de tous les disques | Oui |
| FPS, temps d'image, latence | PresentMon (ETW) | Voir ci-dessous | **Non** |

## Calculs

- Les FPS en direct portent sur la dernière seconde ; les autres chiffres sur les 60 dernières secondes de jeu.
- **1 % bas** : FPS moyen des 1 % d'images les plus lentes. Il faut au moins 100 images (1 000 pour le 0,1 %).
- **Saccade** : image au moins 2,5 fois plus longue que la médiane et d'au moins 8 ms de plus.
- Avec la génération d'images, PresentMon peut compter les images générées : ne comparez que des essais faits avec le même réglage.

## PresentMon

Mandy ne le télécharge pas. Récupérez `PresentMon-…-x64.exe` sur
<https://github.com/GameTechDev/PresentMon/releases>, puis choisissez-le dans Performances › Overlay.
Son empreinte est mémorisée : s'il change, Mandy refuse de le lancer.

PresentMon lit les événements de Windows (ETW), ce qui demande des droits. Au choix :
lancer Mandy en administrateur, ou ajouter son compte au groupe « Utilisateurs du journal de performances »
(PowerShell administrateur, puis rouvrir la session Windows) :

```powershell
Add-LocalGroupMember -SID S-1-5-32-559 -Member $env:USERNAME
```

## Overlay

Fenêtre transparente, toujours au premier plan, qui laisse passer la souris. Aucune injection dans le jeu.
Utilisez le mode sans bordure. En plein écran exclusif elle peut être masquée. **Aucun des deux modes n'a encore été essayé avec le jeu.**

Raccourcis par défaut : `Ctrl+Shift+O` afficher, `Ctrl+Shift+E` déplacer, `Ctrl+Shift+R` mesurer.

## Coût

Une mesure prend environ 8 ms sur un i5-14400F, soit moins de 1 % d'un cœur à une mesure par seconde.
Le coût de la fenêtre d'overlay et son effet sur les FPS du jeu **n'ont pas été mesurés**.
Une session enregistrée occupe quelques mégaoctets par heure.
