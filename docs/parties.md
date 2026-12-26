# Copies locales de parties · édition GitHub 6.2

Cette fonction est disponible depuis la 6.2 sur GitHub. Elle n’est pas dans le MSIX de diagnostic. Elle ne demande pas les droits administrateur et ne nécessite ni analyse du disque ni installation d’un lanceur.

## Préparer une copie

1. Fermez le jeu. Attendez la fin de la synchronisation, puis suspendez-la si le lanceur le permet. N'utilisez pas cette fonction pour départager deux versions cloud.
2. Ouvrez **Stockage → Sauvegardes de jeux → Parcourir…**. Sélectionnez le dossier qui contient directement les parties, pas le dossier d’installation. Emplacements pris en charge : un sous-dossier de **Parties enregistrées** (Saved Games), de `Documents\My Games` ou le dossier `%LOCALAPPDATA%\<jeu>\Saved\SaveGames` et ses sous-dossiers.
3. Choisissez **Préparer une copie**. Contrôlez les noms, dates, tailles, destination et éléments ignorés. La lecture peut être arrêtée. Seule la confirmation **Créer la copie** écrit des données. Réduire la fenêtre pendant la copie est possible.
4. Cliquez sur **Localiser la dernière copie** pour la retrouver dans l’Explorateur. La liste présente le nom du dossier de jeu et la date. Ce nom abrégé sert de repère : il ne certifie pas l’identité du jeu ni le compte du joueur.

Formats reconnus par extension : `.sav`, `.save`, `.ess`, `.fos`, `.sl2`, `.rpgsave`, `.sgd`. Les autres fichiers et tous les sous-dossiers sont ignorés : certains jeux nécessitent des index, des données de profil ou plusieurs dossiers. Vérifiez la méthode officielle de votre jeu avant de compter sur cette copie. Limites par dossier : 4 096 entrées, 512 fichiers retenus, 2 Gio. Conservez au moins 16 Mio de marge.

## Comparer, puis récupérer sans écraser

- **Comparer** vérifie la copie et compare les fichiers portant le même nom avec le dossier que vous avez choisi. **Identique** ou **Différent** porte sur le contenu, pas sur la date ; **Absent** signifie que ce nom manque dans le dossier choisi. Les autres parties locales ne sont pas modifiées. Si le jeu n’est plus installé ou porte un autre nom, utilisez **Aperçu** pour vérifier la copie seule.
- **Restaurer à part** place les fichiers dans un nouveau dossier. L’original et les copies précédentes restent intacts. Sentinel ne remplace jamais la partie active et ne relance pas le jeu. Les dates de la copie sont celles des fichiers créés ; les droits et métadonnées d’origine ne sont pas répliqués. Utilisez ensuite la fonction d’importation du jeu si disponible.
- Les dossiers connus de synchronisation, liens physiques multiples, liens symboliques, jonctions, fichiers distants, protégés ou en cours d’écriture sont refusés. Cette détection n’est pas exhaustive. Sentinel ne consulte pas le cloud : en cas de conflit, gardez les deux versions séparées et vérifiez les instructions du lanceur avant de reprendre la synchronisation.

## Données locales

Dans `%LOCALAPPDATA%\SentinelMaintenance`, chaque opération utilise un sous-dossier daté neuf, sous `Parties` pour la sauvegarde et `Restaurations` pour la récupération. L’inventaire `sentinel-partie.json` écrit en dernier dans la sauvegarde contient les noms directs, tailles et empreintes SHA-256, sans chemin d’origine complet. Il est comparé à un nouvel inventaire des fichiers présents, jamais utilisé pour choisir les chemins. Les contrôles détectent une copie incomplète ou modifiée, mais ne garantissent pas la provenance si fichiers et inventaire ont tous deux été remplacés.

Les copies restent lisibles, sans envoi ni chiffrement par Sentinel. Aucune rotation ni suppression automatique. Un échec après création du répertoire peut laisser des fichiers partiels ; vérifiez le chemin signalé. Protégez ces données et conservez aussi une copie indépendante hors du PC. Une sauvegarde sur le même disque ne protège pas de sa panne.

## Essai sur fichiers fictifs

1. Sur un PC de test, dans un nouveau sous-dossier `SentinelEssai` de **Parties enregistrées**, créez deux fichiers texte fictifs nommés `a.sav` et `b.sav` ainsi qu’un fichier `notes.txt`. Affichez les extensions pour éviter `.sav.txt`. N’utilisez aucune vraie partie.
2. Préparez une copie, vérifiez les deux fichiers et l’exclusion du troisième, annulez. Aucun dossier de sauvegarde ne doit être ajouté. Recommencez et confirmez.
3. Modifiez le contenu de `a.sav` dans le dossier du jeu fictif. **Comparer** doit indiquer « Différent » pour A et « Identique » pour B. Modifiez encore A avant de confirmer : Sentinel doit demander un nouvel aperçu.
4. Recommencez la comparaison et confirmez la restauration. Les fichiers récupérés doivent correspondre à la première copie ; le dossier d’essai garde la dernière valeur de A. Vérifiez la récupération avec **Aperçu** après avoir renommé ce dossier. Altérez une copie **fictive** : l’aperçu doit la refuser.
