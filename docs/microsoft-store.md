# Sentinel-Maintenance · Microsoft Store · 6.0.1

> Référence de la première fiche. Pour la préversion V7, voir le [dossier de préparation distinct](preview-7.md#dossier-microsoft-à-conserver-en-brouillon). Ne pas utiliser les anciens fichiers ni les anciennes notes comme soumission V7.

**Préparation uniquement.** Aucun téléversement ni envoi automatique à Microsoft. L’édition GitHub complète (Setup/ZIP) et le diagnostic MSIX sont deux programmes distincts : ne pas soumettre le Setup à la place du MSIX, ne pas distribuer le MSIX non signé aux utilisateurs.

## Branche 6.1 · ne pas modifier la soumission 6.0.1

La branche de développement ajoute le [moniteur et ses essais A/B](moniteur.md) et [l’estimation des caches](nettoyage.md) en lecture seule. Pas de nouvelle capacité, d’élévation ou d’installation externe. Avant une éventuelle nouvelle soumission, adapter les captures, la notice de confidentialité et la description de `runFullTrust` aux mesures du PC et à la consultation **sur demande** des métadonnées de Temp et des caches HTTP locaux du compte. Le diagnostic ne conserve pas les chemins du relevé de caches. Essais et statistiques de caches restent en mémoire uniquement.

## Produit et propriétés

Ouvrir le [produit MSIX et son identité dans Partner Center](https://partner.microsoft.com/fr-fr/dashboard/products/9NDD7XBRXPG6/identity), pas le brouillon Win32 EXE. Comparer les champs du [manifeste](../installer/store/AppxManifest.xml) avant toute soumission.

| Champ | Valeur |
| --- | --- |
| Nom réservé et affiché | Sentinel-Maintenance |
| Store ID | `9NDD7XBRXPG6` |
| Package/Identity/Name | `mathmart.Sentinel-Maintenance` |
| Package/Identity/Publisher | `CN=FD5F463B-8EFC-4ECE-AD56-8BA6401C9D93` |
| Package/Properties/PublisherDisplayName | `mathmart` |
| Version du paquet | `6.0.1.0` |
| Plateforme | PC x64, Windows.Desktop, Windows 10 build 19041 minimum ou Windows 11 |
| Langue de l’interface et de la fiche | Français (fr-FR) |
| Catégorie suggérée | Utilitaires et outils ; sous-catégorie système si proposée |
| Site | [mathmart.ch/sentinel/](https://mathmart.ch/sentinel/) |
| Confidentialité | [mathmart.ch/sentinel/privacy/](https://mathmart.ch/sentinel/privacy/) · [English](https://mathmart.ch/sentinel/privacy/en/) |
| Assistance | [mathmart.ch/sentinel/support/](https://mathmart.ch/sentinel/support/) · [support@mathmart.ch](mailto:support@mathmart.ch) |

## Fiche française à reprendre

**Description courte :** Faites le bilan de votre PC, identifiez les dossiers volumineux et consultez les logiciels et pilotes installés.

**Description :**

Sentinel-Maintenance vous aide à comprendre l’état d’un PC Windows. Lancez un bilan pour examiner le matériel, le stockage, les événements récents et les informations de protection disponibles. Consultez les pilotes et les applications installés, puis repérez les programmes qui se lancent au démarrage.

Choisissez un disque ou un dossier pour visualiser la place occupée, retrouver de gros fichiers, comparer deux analyses pendant la session et repérer des doublons. Passez du thème clair au thème sombre ou suivez la préférence de Windows.

Cette édition de diagnostic fonctionne sans compte Sentinel. Les résultats restent sur votre PC et sont oubliés à la fermeture de l’application. Le choix du thème est conservé localement. Les informations disponibles dépendent des droits de votre compte et des services Windows. Sentinel ne remplace pas un antivirus. Cette édition ne nettoie pas le PC, ne supprime pas de fichiers, n’installe pas de logiciels ni de pilotes et ne modifie pas les réglages Windows.

**Mots-clés suggérés :** diagnostic PC ; espace disque ; applications installées ; démarrage ; pilotes ; doublons ; matériel.

**Nouveautés :** Première édition MSIX de diagnostic local, en français avec thèmes Système, Clair et Sombre.

## Fichiers et vérification

Utiliser le seul fichier `Sentinel-Store-6.0.1-x64.msixupload` dans **Packages**, après accord de l’éditeur. Le `.msix` est le même paquet extrait, pas un deuxième fichier à envoyer. Ni le ZIP regroupant les documents, ni les certificats temporaires, ni le Setup ne vont dans ce champ. [Formats acceptés par Microsoft](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/upload-app-packages).

Pour la fiche PC, charger les PNG du dossier `screenshots`, dans cet ordre. Les données sont fictives ; les écrans sont rendus par la véritable édition de diagnostic.

- **Home** : lancez un bilan local de votre PC.
- **Storage** : identifiez les dossiers volumineux sur une carte du disque.
- **Programs** : consultez les applications installées, leurs versions et leurs tailles.
- **Home-dark** : choisissez le mode sombre ou suivez Windows.

`Logo-300.png` : icône carrée. `Logo-1080.png` : visuel carré de la fiche. Voir les [formats d’images Microsoft](https://learn.microsoft.com/fr-fr/windows/apps/publish/publish-your-app/msix/screenshots-and-images). Ne pas reprendre les captures du site : elles montrent les outils de maintenance de la version complète.

## Capacité restreinte et notes de certification proposées

**Justification de `runFullTrust` (en anglais) :**

Sentinel-Maintenance is a native Rust desktop app using a Win32 window and Windows desktop APIs. The packaged process runs at medium integrity under the signed-in user, not as administrator. It needs desktop access to read WMI hardware data, Plug and Play device information, Windows event logs, application and startup inventories, security status, and file metadata for the disk or folder the user chooses. Duplicate detection reads candidate files locally. The Store edition does not launch an elevated worker, install updates, start external installers, modify startup entries or delete files. Only the app's display preference is retained in package-local settings. App updates are managed by the Store.

**Notes pour les tests :**

No login, subscription or license key is required. The user interface is French. Launch Sentinel-Maintenance, select “Lancer le bilan”, then inspect “Matériel”, “Applications”, “Sécurité” and “Démarrage”. In “Stockage”, select a small local test folder and run the analysis. Switch “Thème” between “Clair”, “Sombre” and “Système”. A restricted data source may be reported as unavailable. User-initiated help and privacy links open GitHub in the default browser. A user action can open Windows Security. Close and reopen the app to check that results are not kept. The product website also describes the separate full desktop edition; those maintenance features are not included here.

## Construction et recette avant envoi

1. Sur Windows avec Rust MSVC x64, Python 3.11+ et le SDK Windows : `cargo test --locked --features store`, puis `python installer/msix.py`. Hors Windows : `python3 installer/msix.py --check-layout` ne fabrique pas un paquet. L’index PRI contient toutes les échelles. MakeAppx valide le manifeste et les fichiers sont comparés à la préparation.
2. Le [workflow Store](../.github/workflows/store.yml) vérifie séparément le profil de compilation, les vues, le diagnostic natif, les images, le contenu et l’installation. Une **copie** est signée avec un certificat éphémère dans la VM GitHub Windows Server. Elle doit s’ouvrir par son identifiant, rejeter la commande de l’installateur et être désinstallée. La VM retire le certificat. La tâche manuelle sur `main` conserve le paquet non signé et ses visuels dans `Sentinel-Store-x64` et atteste les deux fichiers. Aucun secret Microsoft n’est requis.
3. Vérifier `SHA256SUMS.txt` et la provenance avec `gh attestation verify Sentinel-Store-6.0.1-x64.msixupload -R mathmart-AI/Sentinel --signer-workflow mathmart-AI/Sentinel/.github/workflows/store.yml --source-ref refs/heads/main --deny-self-hosted-runners`. La [signature de distribution du Store](https://learn.microsoft.com/en-us/windows/msix/package/packaging-uwp-apps) ne signe pas l’installateur EXE GitHub.
4. Avant soumission, tester une copie signée en environnement isolé sur Windows 10 et 11 x64 avec un compte standard et le Windows App Certification Kit. Vérifier la [recette](validation-windows.md), la réception effective des demandes de support et la politique de confidentialité. Ne pas installer de certificat de développement sur un PC utilisateur.
5. Le titulaire valide la qualification de l’éditeur, les droits sur le produit, les pays et le prix, les coordonnées, le questionnaire d’âge et les déclarations de données et de capacités. Vérifier les [règles du Store](https://learn.microsoft.com/en-us/windows/apps/publish/store-policies) et le [dossier de préparation](https://learn.microsoft.com/en-us/windows/apps/publish/store-readiness-checklist). La validation GitHub ne préjuge pas de la certification par Microsoft.
