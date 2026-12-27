# Centre de restauration · édition GitHub 6.3.0

Dans **Profils → Centre de restauration**, Sentinel relit les sauvegardes du **compte Windows courant**. La lecture seule ne crée ni point de restauration, ni rapport d’historique, ni copie des fichiers. Les changements confirmés restent consignés dans l’historique des opérations.

1. Vérifiez le compte actif puis cliquez sur **Actualiser les sauvegardes** si vous venez de changer un réglage.
2. Choisissez une seule ligne. L’aperçu indique ce qui sera rétabli. Pour le démarrage, contrôlez le chemin et l’éditeur.
3. **Annuler** ne consomme aucune sauvegarde. Si vous confirmez, Sentinel contrôle l’état avant et après le changement. Un résultat non confirmé nécessite une nouvelle lecture, pas une répétition aveugle.

| Type | Portée et limites |
| --- | --- |
| Profil et alimentation | Retour à l’état initial mémorisé par Sentinel, pas au profil précédent. Une session interrompue est signalée. Si une valeur a changé en dehors des états prévus ou si le matériel n’est plus compatible, ne forcez pas la restauration. |
| Explorateur | Affichage des extensions et lecture automatique, indépendamment. Une valeur initialement absente peut être rétablie comme telle. |
| Démarrage | Seulement les lancements de votre compte désactivés par Sentinel encore reconnus et compatibles. Les services, les tâches système et les entrées à examiner ne sont pas proposés. La restauration autorise le prochain lancement à la connexion, elle ne démarre pas le logiciel immédiatement. |

Une erreur d’accès ou une source partielle ne prouve pas l’absence de sauvegarde. Les sauvegardes illisibles ne sont pas effacées automatiquement. En cas de conflit, revenez à la page d’origine et consultez la dernière opération.

## Autres cas

- **Jeux** : dans Stockage, comparez la copie et restaurez dans un dossier distinct. Fermez le jeu avant de décider quels fichiers reprendre.
- **Éléments mis à la corbeille** : restaurez-les dans Windows si la corbeille les contient encore.
- **Nettoyage définitif**, désinstallation, pilote ou mise à jour : aucun retour global avec ce centre. Vérifiez vos copies et les possibilités de récupération de Windows ou de l’éditeur avant d’agir.

## Recette sans modification

Sur une VM sans sauvegarde, vérifiez l’état vide et le retour aux profils. Dans une VM de test déjà configurée, ouvrez chaque aperçu puis annulez. Vérifiez qu’un rafraîchissement ne supprime pas les choix compatibles. En dehors de ces machines de test, ne modifiez pas le registre pour fabriquer une sauvegarde. La CI lit l’inventaire réel ; les écritures de test restent dans les simulations et les clés jetables dédiées.
