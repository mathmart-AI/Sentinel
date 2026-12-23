# Stockage · préversion 5.8

Cette page est en cours de validation sur la branche de développement. Elle n’est pas incluse dans la 5.7 stable. Le Setup de test remplace l’installation locale : utilisez une machine de test. La recherche de mises à jour continue de ne proposer que les éditions stables, y compris la 5.8.0 lorsqu’elle remplacera sa préversion.

## Trouver ce qui occupe le disque

1. Dans **Stockage**, choisissez un disque local, utilisez **Parcourir…** ou saisissez un dossier absolu. **Actualiser** relit uniquement les capacités des volumes. Rien n'est analysé à l’ouverture.
2. Cliquez sur **Analyser**. Le compteur affiche les dossiers, les fichiers et les octets déjà mesurés. Aucun pourcentage ne peut être garanti avant la fin. Pendant la lecture, changez de page, réduisez Sentinel ou utilisez **Pause**, **Reprendre**, **Arrêter**. L’arrêt est coopératif : une lecture Windows déjà engagée doit se terminer. Les résultats interrompus sont signalés.
3. Dans **Dossiers**, cliquez sur une zone de la carte ou une ligne pour descendre dans un dossier. **Racine** et **Remonter** changent le niveau. La surface suit la taille logique. La zone « Autres » regroupe les petits éléments, accessibles dans la liste paginée. Cliquez sur un fichier pour vérifier son chemin et sa date, puis **Voir dans l’Explorateur** pour le localiser sans l’exécuter.
4. **Top 100** classe les fichiers du niveau choisi, sous-dossiers compris. Les trois filtres sont cumulables : extension (par exemple « iso »), taille minimale en Mo et nombre minimal de jours depuis la dernière modification. Laissez vide pour ne pas filtrer puis cliquez sur **Filtrer**.
5. Pour **Évolution**, terminez deux analyses successives du même chemin et du même dossier physique. Le bilan indique les variations de taille des éléments de premier niveau, sous-dossiers compris. Seules les 100 plus grandes variations sont affichées. Les mesures restent en mémoire, sans journal des chemins. Un renommage peut apparaître comme une disparition et une apparition. Une mesure partielle peut fausser un écart.

## Doublons

Dans le dossier voulu, ouvrez **Doublons**, puis **Rechercher les doublons**. Seuls les fichiers non vides de même taille sont relus. Sentinel vérifie identité, date et taille, calcule une empreinte SHA-256 puis compare le contenu octet par octet. Les fichiers modifiés, liés ou occupés peuvent être écartés. Le résultat est limité à 500 groupes et 10 000 copies ; les dix premiers chemins par groupe sont affichés. L’estimation des copies n’est pas une promesse d’espace récupérable.

Cette préversion ne propose **ni suppression, ni déplacement, ni mise à la corbeille**. Un contenu identique ne signifie pas qu’un logiciel peut se passer d’une copie. Évitez les modifications manuelles dans Windows, les répertoires de logiciels, AppData et les sauvegardes de jeux.

## Comprendre les limites

- **Taille logique** : longueur des fichiers. **Alloué** : espace rapporté pour leurs données par le système de fichiers, avec prise en compte des fichiers compressés et clairsemés. Les métadonnées NTFS, flux alternatifs, réservations système et autres coûts du volume ne sont pas inclus. Les capacités et l’espace libre sont ceux disponibles pour le compte actuel.
- Un lien physique est compté au premier emplacement rencontré. Les jonctions, liens symboliques, points de montage, entrées hors ligne ou nécessitant un rappel cloud sont exclus. Les chemins réseau ne sont pas proposés. La lecture ne tente pas d’obtenir des droits supplémentaires.
- La mesure n’est pas un instantané système atomique. Un fichier inaccessible, déplacé ou modifié en cours d’analyse peut manquer ; vérifiez les compteurs. Limites : un million d’entrées, 64 Mio de noms encodés et 192 niveaux de parcours. Si une limite est atteinte, sélectionnez un sous-dossier plus précis.
- Le stockage est indépendant du nettoyage de la page **Entretien**. Attendez la fin de l’analyse ou arrêtez-la avant de lancer une autre opération.

## Partager un résumé de diagnostic

Dans **Historique → Détails → Préparer un ZIP**, relisez le texte, puis choisissez **Annuler** ou **Enregistrer le ZIP**. L’archive est créée dans le dossier des rapports, sans écrasement ni envoi automatique. Elle contient uniquement **diagnostic.txt** : version de l’outil d’export, jour, catégorie, niveau du rapport, redémarrage, compteurs et, le cas échéant, codes numériques des essais d’installation. Les rapports originaux, noms, chemins, messages libres et empreintes d’applications ne sont pas joints. L’archive n’est pas chiffrée. Vous pouvez la retirer manuellement après usage.
