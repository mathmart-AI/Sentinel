# Sentinel-Maintenance 7 · brouillon de fiche de diagnostic

**Ne pas soumettre cette préversion.** Ces textes concernent la future édition de diagnostic Windows x64, pas la 6.0.1 publiée ni l’édition GitHub complète. À réviser sur la candidate finale. [Guide de test et justification de runFullTrust](preview-7.md#dossier-microsoft-à-conserver-en-brouillon) · [Identité du produit existant](microsoft-store.md#produit-et-propriétés).

## Description proposée (français)

Que se passe-t-il sur votre PC ? Lancez un bilan pour consulter l’état du matériel et de la protection, repérer un pilote à examiner et voir les événements récents. Parcourez les applications installées et celles qui démarrent avec Windows.

Dans le Moniteur, suivez les courbes du processeur, de la mémoire, du GPU et des disques. Comparez deux séquences sur le même PC ou ouvrez vos propres fichiers CSV de temps d’image au format PresentMon. Sur l’accueil, retrouvez les dernières mesures de la session avec leur heure et leur pic. Adaptez votre tableau de bord au clavier ou à la souris, en mode simple ou détaillé, avec le thème de Windows, le thème clair, sombre ou Verre fumé.

Choisissez un volume ou un dossier pour comprendre ce qui occupe de la place. Repérez les gros fichiers, comparez deux analyses et identifiez des doublons. Consultez une estimation du volume des fichiers temporaires et de certains caches de votre compte sans rien effacer.

L’application fonctionne en français, sans compte Sentinel. Les informations disponibles dépendent de votre matériel, des services Windows et des droits de votre compte. Le diagnostic ne remplace pas un antivirus. Il ne supprime pas de fichiers, ne modifie pas le démarrage, ne lance pas de benchmark WinSAT et n’installe ni logiciel ni pilote.

**Mots-clés proposés** : diagnostic PC ; moniteur ; espace disque ; démarrage ; matériel ; doublons ; performances.

### Légendes des captures de démonstration

| Fichier | Légende |
| --- | --- |
| Home-tiny-skia.png | Accueil du diagnostic avant le premier bilan. |
| Home-glass-tiny-skia.png | Exemple en mode Verre fumé : dernier bilan, mesures de la session et espace disponible. |
| Programs-tiny-skia.png | Parcourez les applications et leurs tailles estimées. |
| Storage-tiny-skia.png | Comparez les tailles de dossiers dans un exemple de stockage. |

Régénérer les quatre fichiers par les tests du profil diagnostic de la candidate. Conserver uniquement des données fictives. Vérifier que les légendes, dimensions et traductions correspondent au rendu final.

## Paragraphes de confidentialité à intégrer avant publication

Ces compléments ne remplacent pas la [notice générale](../PRIVACY.md). Harmoniser **avant l’envoi** la notice du dépôt ouverte depuis le diagnostic, les pages [FR](https://mathmart.ch/sentinel/privacy/) et [EN](https://mathmart.ch/sentinel/privacy/en/) et la fiche. Contacts : [assistance](https://mathmart.ch/sentinel/support/) · [support@mathmart.ch](mailto:support@mathmart.ch).

**Français.** Le diagnostic du Microsoft Store lit les informations du PC avec vos droits habituels. Lorsque vous utilisez le Moniteur, les compteurs disponibles et vos essais restent en mémoire. Si vous choisissez un CSV de temps d’image, Sentinel le lit localement pour en comparer les flux et leurs statistiques, sans démarrer de programme de capture. À votre demande, l’application consulte les métadonnées des fichiers temporaires et de certains caches pour en estimer la taille. Dans les emplacements que vous choisissez d’analyser, elle peut comparer le contenu de fichiers susceptibles d’être identiques. Ces opérations ne suppriment pas vos fichiers.

Les résultats, les mesures importées et la disposition de l’accueil sont oubliés à la fermeture. Seul le thème est conservé par Sentinel dans les paramètres locaux du paquet. Sentinel ne transmet pas ces données à mathmart. Les liens d’aide ou de confidentialité ouvrent GitHub dans le navigateur sur demande. Microsoft Store gère les mises à jour. Windows et ses composants peuvent avoir leurs propres journaux et connexions.

**English.** The Microsoft Store diagnostic reads PC information with your standard user permissions. When you use the monitor, available performance counters and trials stay in memory. If you choose a frame-time CSV, Sentinel reads it locally to compare streams and statistics without starting capture software. On request, the app reads temporary file and cache metadata to estimate sizes. It can compare the contents of potential duplicates in locations you choose to scan. These operations do not delete files.

Results, imported measurements and the dashboard layout are discarded when the app closes. Sentinel stores only the theme in package-local settings. Sentinel does not send this data to mathmart. Help and privacy links open GitHub in your browser on request. Microsoft Store manages app updates. Windows and its components may keep their own logs and make their own connections.

## Recette de la future candidate signée

1. Comparer nom, éditeur, famille du paquet et capacités au produit existant **9NDD7XBRXPG6**. Contrôler que le numéro est supérieur à celui réellement diffusé. Utiliser une VM isolée ou un PC de recette x64, compte standard, sans données personnelles.
2. Sur une installation neuve, vérifier l’accueil au repos, sans demande UAC, recherche GitHub ou test de charge. Sur une installation de la version précédente, choisir un thème clair ou sombre avant la mise à niveau. Vérifier qu’une seule entrée subsiste et que le choix a été conservé. Tester aussi la coexistence avec l’édition GitHub.
3. Contrôler la [navigation et les effets](preview-7.md#essai-de-linterface). Vérifier les compteurs absents, l’annulation d’une sélection de fichier, un CSV valide puis invalide, les dossiers sans accès et les doublons sur un jeu de fichiers de test. Comparer les fichiers avant et après. Aucun bouton de correction, d’installation ou de suppression ne doit être proposé.
4. Réduire, restaurer et fermer. Rouvrir : thème retenu, mise en page initiale, compteurs et essais vides. Refaire sans réseau et tester séparément les liens d’aide sur demande. Vérifier l’absence de rapport local persistant du diagnostic.
5. Consigner les résultats Windows 10/11, le test de mise à niveau, les contrôles du kit de certification Windows et les limites. Revoir la fiche et les déclarations avec l’éditeur. Le paquet final, sa provenance et le feu vert de diffusion restent des étapes distinctes.
