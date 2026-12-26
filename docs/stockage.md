# Stockage et diagnostic local · depuis Sentinel 5.8

Depuis la 5.7 ou la préversion 5.8.0-preview.1, choisissez **Mises à jour → Vérifier la version de Sentinel**, puis acceptez la version stable proposée. L’installateur remplace la version existante et relance Sentinel. L’analyse du stockage n’est pas lancée automatiquement.

## Trouver ce qui occupe le disque

1. Dans **Stockage**, choisissez un disque local, utilisez **Parcourir…** ou saisissez un dossier absolu. **Actualiser** relit uniquement les capacités des volumes. Rien n'est analysé à l’ouverture.
2. Cliquez sur **Analyser**. Le compteur affiche les dossiers, les fichiers et les octets déjà mesurés. Aucun pourcentage ne peut être garanti avant la fin. Pendant la lecture, changez de page, réduisez Sentinel ou utilisez **Pause**, **Reprendre**, **Arrêter**. L’arrêt est coopératif : une lecture Windows déjà engagée doit se terminer. Les résultats interrompus sont signalés.
3. Dans **Dossiers**, cliquez sur une zone de la carte ou une ligne pour descendre dans un dossier. **Racine** et **Remonter** changent le niveau. La surface suit la taille logique. La zone « Autres » regroupe les petits éléments, accessibles dans la liste paginée. Cliquez sur un fichier pour vérifier son chemin et sa date, puis **Voir dans l’Explorateur** pour le localiser sans l’exécuter.
4. **Top 100** classe les fichiers du niveau choisi, sous-dossiers compris. Les trois filtres sont cumulables : extension (par exemple « iso »), taille minimale en Mo et nombre minimal de jours depuis la dernière modification. Laissez vide pour ne pas filtrer puis cliquez sur **Filtrer**.
5. Pour **Évolution**, terminez deux analyses successives du même chemin et du même dossier physique. Le bilan indique les variations de taille des éléments de premier niveau, sous-dossiers compris. Seules les 100 plus grandes variations sont affichées. Les mesures restent en mémoire, sans journal des chemins. Un renommage peut apparaître comme une disparition et une apparition. Une mesure partielle peut fausser un écart.

## Bibliothèques de jeux · depuis la 6.1

Ce premier volet du [jalon Jeux](https://github.com/mathmart-AI/Sentinel/issues/5) est disponible dans la 6.1 sur GitHub, pas dans le MSIX 6.0.1. Il n’installe rien et ne demande pas les droits administrateur.

1. Dans **Stockage**, choisissez une bibliothèque contenant vos jeux, puis **Analyser**. Sur un disque déjà analysé, descendez dans le dossier voulu avant d’ouvrir **Jeux**. Aucun second parcours du disque : si les fichiers ont changé, relancez l’analyse.
2. Les sous-dossiers sont triés par occupation sur disque, puis par taille logique. Recherchez un nom de dossier ou de lanceur. **Avec indice uniquement** masque les dossiers inconnus, partagés ou ambigus. Le total indiqué concerne les dossiers classés avec un indice unique, indépendamment du filtre.
3. Cliquez sur un dossier pour voir pourquoi il a été classé, ses cinq plus gros éléments directs et, si possible, la place estimée sur les autres volumes. **Masquer** conserve la recherche. **Explorer dans Sentinel** revient à l’arborescence.

Indices de structure (noms uniquement, sans ouvrir de manifestes) : [Steam](https://help.steampowered.com/en/faqs/view/4bd4-4528-6b2e-8327) sous `steamapps/common`, [Epic Games](https://dev.epicgames.com/docs/epic-games-store/store-presence/manage-artifacts) via le dossier `.egstore`, [GOG](https://docs.gog.com/sdk-dlc-discovery/) via `goggame-<numéro>.info` et [Microsoft/Xbox](https://learn.microsoft.com/en-us/gaming/gdk/docs/features/common/game-config/microsoftgameconfig-overview) via `MicrosoftGame.config` à la racine du jeu ou sous `Content`. Pour une bibliothèque Steam choisie, seul le contenu de `common` est classé, pas les téléchargements en cours ni les mods stockés ailleurs. Les dossiers d’outils reconnus sont séparés. Une démo, un dossier résiduel ou un contenu additionnel peut laisser un indice. Ce n’est ni une liste de licences ni une preuve d’installation.

Le calcul sur les autres lettres de lecteur prend la plus grande des tailles logique et allouée. Il est masqué pour une analyse incomplète ou avec des liens ou éléments exclus. Les chiffres proviennent du dernier relevé des disques : utiliser **Actualiser**. Compression, système de fichiers, téléchargements et marge du lanceur peuvent modifier le besoin réel. Au-delà de 10 000 sous-dossiers, seuls les plus volumineux sont classés et le nombre écarté est indiqué.

**Aucun déplacement ni lancement depuis Jeux.** Utilisez le gestionnaire de bibliothèque du lanceur concerné. Ni commandes de jeu, ni services, ni lecture de comptes. Le classement reste local, en mémoire, et est effacé à la nouvelle analyse ou au changement de dossier.

## Sauvegardes de jeux · branche de développement après la 6.1

L’édition bureau permet de [préparer une copie de parties et de les restaurer à part](parties.md) sans lancer une analyse complète du disque. Cette fonction est indépendante de la mesure de la taille des bibliothèques et absente du diagnostic Microsoft Store.

## Doublons

Dans le dossier voulu, ouvrez **Doublons**, puis **Rechercher les doublons**. Seuls les fichiers non vides de même taille sont relus. Sentinel vérifie identité, date et taille, calcule une empreinte SHA-256 puis compare le contenu octet par octet. Les fichiers modifiés, liés ou occupés peuvent être écartés. Le résultat est limité à 500 groupes et 10 000 copies ; les dix premiers chemins par groupe sont affichés. L’estimation des copies n’est pas une promesse d’espace récupérable.

Un contenu identique ne signifie pas qu’un logiciel peut se passer d’une copie. Aucun fichier n’est coché ou retiré automatiquement. Vérifiez le chemin de chaque exemplaire.

## Déplacer un fichier ou l’envoyer à la corbeille

Sélectionnez un seul fichier. **Déplacer…** ouvre le choix du dossier de destination, sur le même volume, sans écrasement. **Corbeille…** demande un recyclage Windows, sans suppression définitive de secours. Vérifiez chemin, date et taille, puis confirmez ou annulez. Une entrée modifiée, remplacée, liée ou non vérifiable doit être réanalysée. Après une réussite, relancez l’analyse pour obtenir une nouvelle mesure.

- Les actions sont limitées à des formats connus de documents, médias et archives, sous Bureau, Documents, Téléchargements, Images, Vidéos et Musique du compte, sur disque fixe local. Les dossiers, fichiers système, exécutables, éléments en lecture seule, emplacements cloud reconnus et zones sensibles comme AppData ou les dossiers de sauvegarde reconnus sont exclus. Les dossiers personnels redirigés ou aux chemins ambigus peuvent rester en lecture seule.
- Pour revenir en arrière, utilisez **Restaurer** dans la corbeille Windows avant qu’elle ne soit vidée, ou redéplacez le fichier à son emplacement initial. La corbeille occupe toujours de l’espace. Si Windows ne confirme pas le recyclage, vérifiez l’Explorateur et la corbeille avant toute nouvelle tentative.

## Comprendre les limites

- **Taille logique** : longueur des fichiers. **Alloué** : espace rapporté pour leurs données par le système de fichiers, avec prise en compte des fichiers compressés et clairsemés. Les métadonnées NTFS, flux alternatifs, réservations système et autres coûts du volume ne sont pas inclus. Les capacités et l’espace libre sont ceux disponibles pour le compte actuel.
- Un lien physique est compté au premier emplacement rencontré. Les jonctions, liens symboliques, points de montage, entrées hors ligne ou nécessitant un rappel cloud sont exclus. Les chemins réseau ne sont pas proposés. La lecture ne tente pas d’obtenir des droits supplémentaires.
- La mesure n’est pas un instantané système atomique. Un fichier inaccessible, déplacé ou modifié en cours d’analyse peut manquer ; vérifiez les compteurs. Limites : un million d’entrées, 64 Mio de noms encodés et 192 niveaux de parcours. Si une limite est atteinte, sélectionnez un sous-dossier plus précis.
- Le stockage est indépendant du nettoyage de la page **Entretien**. Attendez la fin de l’analyse ou arrêtez-la avant de lancer une autre opération.

## Partager un résumé de diagnostic

Dans **Historique → Détails → Préparer un ZIP**, relisez le texte, puis choisissez **Annuler** ou **Enregistrer le ZIP**. L’archive est créée dans le dossier des rapports, sans écrasement ni envoi automatique. Elle contient uniquement **diagnostic.txt** : version de l’outil d’export, jour, catégorie, niveau du rapport, redémarrage, compteurs et, le cas échéant, codes numériques des essais d’installation. Les rapports originaux, noms, chemins, messages libres et empreintes d’applications ne sont pas joints. L’archive n’est pas chiffrée. Vous pouvez la retirer manuellement après usage.
