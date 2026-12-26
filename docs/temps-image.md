# Comparer la fluidité de deux parties

**Depuis la 6.2 sur GitHub.** Cette fonction est aussi testée dans le diagnostic de développement, mais pas dans le MSIX 6.0.1. L’import ne lance ni ne télécharge PresentMon ; sans capture, les [essais du moniteur](moniteur.md) restent disponibles et ne constituent pas une mesure de FPS.

## Essayer

1. Choisissez deux captures brutes de la même scène, de préférence de même durée, avec les mêmes réglages de résolution, synchronisation, limite d’images et génération d’images. Gardez une seule différence à étudier, par exemple un profil de jeu. Les options de la capture doivent aussi être identiques.
2. Dans **Moniteur → FPS · captures PresentMon**, choisissez **Importer A**. Sélectionnez le CSV brut **déjà terminé**, pas le fichier `-stats.csv`. Le sélecteur n’ouvre ni programme ni lien. Les données restent en mémoire, sans rapport et sans transfert.
3. Vérifiez le nom du programme, le PID, le flux graphique et la mesure. Chaque combinaison est séparée. Le flux avec le plus d’intervalles valides est affiché en premier : il peut s’agir d’un menu ou d’une autre application. Choisissez le bon flux dans la liste.
4. Cliquez sur **Importer B** puis vérifiez les deux flux. L’échec ou l’annulation du remplacement de B préserve le résultat précédent. **Effacer les captures** vide les résumés en mémoire et ne touche pas aux fichiers. Un changement de vue ne les efface pas ; quitter Sentinel les efface.

## Lire les chiffres

- **FPS présentés** : rythme des appels à Present d’après `MsBetweenPresents`. Ils ne garantissent pas qu’une image a atteint l’écran. Un premier zéro ou NA sans référence précédente est signalé et ignoré.
- **Images CPU/s** : faute de cette colonne, `FrameTime` ou `MsBetweenAppStart` mesure la production côté CPU. Ce n’est ni le temps GPU, ni la cadence de l’écran.
- **FPS affichés** : estimation séparée, uniquement d’après les intervalles positifs de `DisplayedTime`. Les lignes NA (non affichées) sont comptées à part. Les images générées peuvent influer sur les résultats.

La cadence est le nombre d’intervalles divisé par leur durée cumulée en secondes, pas la moyenne des FPS instantanés. Exemple : 10, 20 et 30 ms donnent 3 / 0,060 = **50/s**. La durée est celle des intervalles retenus, pas nécessairement celle de toute la partie. Le **1 % low** est la cadence calculée sur le 1 % des intervalles les plus longs (nombre arrondi au supérieur). Médiane, P95 et P99 sont les valeurs de rang supérieur de la série triée. La dernière ligne est la part des intervalles dépassant 1/30 s ; l’écart est en points de pourcentage.

Une absence d’écart n’indique pas une égalité. B − A exige le même nom d’exécutable et la même mesure, au moins 100 intervalles et 10 secondes de chaque côté, aucun intervalle invalide et au plus 10 % d’écart entre les durées, rapporté à la plus longue. Ces garde-fous ne vérifient ni la scène ni la configuration. Les comparaisons de petites séries sont peu représentatives.

## Formats et limites

CSV UTF-8 avec ou sans BOM, virgule ou point-virgule (virgule décimale acceptée avec ce dernier), une image par ligne. Nécessite `Application` (nom simple), `ProcessID`, `SwapChainAddress` (décimal ou 0x…) et au moins un indicateur ci-dessus. Intervalles retenus de 0,001 à 600 000 ms. Les limites de lecture sont 128 Mio, 500 000 lignes de données, 16 Kio par ligne, 256 colonnes et 128 combinaisons de programme, PID et chaîne de présentation. Un dépassement refuse l’import au lieu de produire des chiffres tronqués. Les captures non locales, les liens et les fichiers à rappeler du cloud sont exclus.

Références : [PresentMon actuel](https://github.com/GameTechDev/PresentMon/blob/main/README-ConsoleApplication.md), [CSV 2.3](https://github.com/GameTechDev/PresentMon/blob/v2.3.0/README-ConsoleApplication.md), [CSV 1.9](https://github.com/GameTechDev/PresentMon/blob/v1.9.2/README.md).
