# Nettoyage ciblé · à partir de la 5.9

Dans **Entretien → Estimer l’espace**, Sentinel lit les dossiers du compte actuel. L’estimation ne supprime rien. Les cases sont vides au départ. Cochez les catégories souhaitées ou utilisez **Tout sélectionner**. Fermez vos navigateurs, cliquez sur **Nettoyer**, puis relisez le récapitulatif. L’annulation conserve tous les fichiers. Une confirmation lance une **suppression définitive**, sans passage par la Corbeille.

## Comparer les seuils · depuis la 6.1

Une seule estimation compare les données âgées d’au moins **7, 30 ou 90 jours** depuis leur dernière modification. Ces chiffres se recouvrent, ils ne s’additionnent pas. Les catégories sont triées par espace alloué et les barres en indiquent la part. Les fichiers compressés ou très petits peuvent occuper un espace différent de leur taille logique. L’espace libre effectivement gagné n’est pas garanti.

- **Bureau → Entretien** : changer de seuil réinitialise la sélection. Seuls les fichiers déjà assez anciens au moment de la mesure peuvent être proposés. La confirmation rappelle le seuil, les catégories et le volume. L’âge est revérifié juste avant le retrait.
- **Diagnostic MSIX de test 6.1 → Caches** : uniquement sur demande, avec les droits du compte. L’analyse se limite aux métadonnées des emplacements locaux ci-dessous. Elle ne conserve que des statistiques en mémoire, sans liste de fichiers à supprimer, rapport persistant ou transmission. Aucune action de nettoyage. Cette page ne fait pas partie du paquet 6.0.1.

## Ce qui peut être proposé

Les six catégories partent du dossier local du compte Windows, normalement `%LOCALAPPDATA%`. La date de dernière modification doit remonter à **au moins 7, 30 ou 90 jours**, selon le seuil choisi.

| Catégorie | Limites |
|---|---|
| Temp | Uniquement les extensions .tmp, .temp, .cache, .etl, .log et .dmp. Les dossiers masqués par un préfixe point ou dollar et les dossiers connus de sauvegardes, téléchargements, jeux, shaders, sessions et récupération sont laissés de côté. |
| Edge, Chrome, Brave, Vivaldi | Profils `Default` et `Profile N`, uniquement des fichiers de cache HTTP reconnus directement dans `Cache\Cache_Data`. |
| Firefox | Profils locaux dont le nom commence par huit caractères alphanumériques suivis d’un point. Uniquement les entrées de cache à 40 chiffres hexadécimaux directement dans `cache2\entries`. |

Sentinel ne supprime pas les dossiers, les bases de mots de passe, les cookies, l’historique, les extensions ni les sessions des profils. Il ne nettoie pas l’ensemble d’AppData. Les profils déplacés ou renommés peuvent ne pas être reconnus. Une extension temporaire ne garantit pas qu’un document n’a plus d’utilité : si une récupération est en cours, ne sélectionnez pas Temp.

## Comprendre les chiffres

- L’estimation indique le nombre de profils trouvés avec un cache, la taille logique, l’espace alloué, l’âge du fichier le plus ancien, les fichiers récents et les exclusions. Un dossier écarté n’est compté qu’une fois. Un résultat partiel est signalé : au plus 100 000 entrées à examiner, 100 profils et 4 096 entrées de recherche par navigateur, avec les limites de profondeur et de mémoire du moteur Stockage.
- Avant chaque catégorie de navigateur, une vérification des processus est effectuée. Si le navigateur est encore détecté (même en arrière-plan) ou si le contrôle échoue, son cache est conservé. Sentinel ne ferme rien.
- Seuls les fichiers de l’estimation restent éligibles. Avant retrait, le chemin, l’identité, la date, la taille et l’allocation doivent encore correspondre. Les liens, les fichiers système, hors ligne, protégés ou non accessibles en exclusivité sont ignorés.
- Le bilan par catégorie distingue données supprimées, espace alloué à ces fichiers et variation observée de l’espace libre du volume. Ce dernier chiffre inclut les écritures des autres programmes et peut être négatif. Un cache pourra se reconstituer.

## Limites volontaires

Les miniatures sont stockées dans des bases partagées utilisées par l’Explorateur ; les temporaires système peuvent appartenir à Windows Update ou à des installations en cours. Aucun des deux ne fait partie du nettoyage du compte. Les composants remplacés ont leur propre analyse DISM dans **Entretien**. Les règles de nettoyage sont compilées dans Sentinel : aucun catalogue distant ne fournit de chemin, de commande ou de règle d’effacement.
