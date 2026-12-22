# Sentinel 5.6 sur Windows

[Setup Windows x64](https://github.com/mathmart-AI/Sentinel/releases/download/v5.6.0/Sentinel-Setup-5.6.0-x64.exe) · [ZIP avec le même Setup](https://github.com/mathmart-AI/Sentinel/releases/download/v5.6.0/Sentinel-5.6.0-Windows-x64.zip) · [Empreintes SHA-256](https://github.com/mathmart-AI/Sentinel/releases/download/v5.6.0/SHA256SUMS.txt) · [Documentation](../README.md)

Les captures sont des rendus de l’interface avec des données d’exemple. Elles ne décrivent pas votre PC. Le numéro en bas à gauche indique votre version.

## Passer à la 5.6

**Depuis la 5.4 ou la 5.5**, téléchargez le [Setup](https://github.com/mathmart-AI/Sentinel/releases/download/v5.6.0/Sentinel-Setup-5.6.0-x64.exe) une fois. Le dépôt a été renommé. Les versions antérieures n’acceptent pas le nouveau lien et ne peuvent pas vous proposer cette mise à niveau directement.

1. Attendez la fin d’une opération en cours, puis fermez Sentinel.
2. Vérifiez le fichier comme indiqué dans les [étapes d’installation](../README.md#sur-le-pc-windows). Lancez le Setup et acceptez l’autorisation Windows si vous souhaitez continuer.
3. Laissez **Relancer Sentinel** coché et cliquez sur **Terminer**. Si la fenêtre ne réapparaît pas, ouvrez **Sentinel Maintenance** dans le menu Démarrer. Vérifiez le numéro **v5.6.0**.

Il n’est pas nécessaire de désinstaller la version précédente, de supprimer l’historique ou de lancer un fichier .bat. Pour une première installation, utilisez **Ouvrir Sentinel** à la fin de l’assistant.

**À partir de la 5.6**, la recherche utilise l’identifiant du dépôt. Lorsqu’une version plus récente est proposée à l’ouverture, choisissez **Mettre à jour maintenant** ou **Plus tard**. Pour vérifier manuellement, utilisez **Mises à jour → Vérifier la version de Sentinel**.

## Consulter le PC pendant une analyse

La 5.6 s’ouvre sur **Vue d’ensemble**. Elle vérifie la version de Sentinel en arrière-plan, sans installer quoi que ce soit. Après un redémarrage demandé par une mise à jour, **Vérifier maintenant** relit les catalogues du PC. Vous pouvez ignorer cette proposition.

Dans **Sécurité**, Microsoft Defender prend en charge les analyses. **Réduire** laisse Sentinel ouvert. Pendant une analyse, utilisez le menu de gauche pour consulter les résultats déjà chargés. **Voir le suivi** ramène à la progression. Pour actualiser une autre page ou lancer une deuxième opération, attendez la fin de la première.

![Une analyse complète continue pendant la consultation de l’accueil](images/5.6/analyse.png)

## Choisir les applications au démarrage

Ouvrez **Démarrage**, puis **Actualiser** si nécessaire. Recherchez un nom ou un éditeur.

- **Mesures** : Windows ne fournit pas une durée pour chaque lancement. « Non mesuré » ne signifie pas zéro. La RAM est celle utilisée au moment du relevé. Elle ne mesure pas le temps de démarrage.
- **À examiner** : un emplacement inhabituel ou une signature non vérifiée invite à un contrôle. Ce n’est pas un diagnostic d’infection. En cas de signalement actif de Defender, consultez **Sécurité Windows**.
- **Gérables** : sélection limitée à des applications personnelles reconnues, signées et compatibles. Les services, tâches et protections restent en lecture seule.

![Applications, durées et indices à examiner sur la page Démarrage](images/5.6/demarrage.png)

Pour empêcher un lancement à la prochaine connexion, choisissez **Désactiver**, contrôlez le nom, l’éditeur et le chemin, puis **Confirmer**. Sentinel enregistre l’état précédent sans arrêter ni désinstaller l’application. Pour annuler, utilisez **Restaurer → Confirmer** avec le même compte. Si l’entrée a été modifiée ailleurs, Sentinel refuse de l’écraser. Restaurez les entrées souhaitées avant de désinstaller Sentinel.

## Pourquoi une application reste-t-elle dans la liste ?

Dans **Mises à jour → Applications → Offres WinGet**, une offre en pause a déjà fait l’objet d’un essai. Un installateur peut annoncer un succès alors que l’ancienne version est toujours visible. Vérifiez alors la version directement dans l’application. Un fichier introuvable ou un installateur incompatible demande souvent une correction de la source.

![Exemple fictif avec uniquement des offres en pause](images/5.6/applications.png)

**Tout sélectionner** et les lots ignorent ces mêmes versions pendant 24 h au maximum, dans la limite des 30 derniers rapports. Le bouton de lot peut donc être grisé alors que des lignes sont visibles. Une version différente peut être proposée sans attendre. Pour un nouvel essai, cochez individuellement l’offre puis choisissez **Installer la sélection**.

En cas d’erreur, relevez l’heure, l’action et le code affiché. **Historique → Ouvrir le dossier** ouvre les rapports locaux, également accessibles avec **Win + R** puis `%LOCALAPPDATA%\SentinelMaintenance`. Relisez-les avant tout partage : ils peuvent contenir des noms de logiciels et de périphériques.
