# Sentinel Maintenance · 7.0.0-preview.1

**Branche de travail, non publiée.** Essayez le thème **Verre fumé**, personnalisez la vue d’ensemble avec **F7** et parcourez le menu au clavier avec **F6**, **Tab**, **Entrée** et **Échap**. [Guide du prototype et préparation de l’édition diagnostic](docs/preview-7.md). Les téléchargements ci-dessous concernent la **6.5.0 stable sur GitHub**, pas la V7.

Avec le [benchmark WinSAT](docs/benchmark.md), comparez deux essais sur le même PC, même après un redémarrage. Aucun test de charge ne démarre sans votre accord.

[Veille et alertes](docs/veille.md) : gardez Sentinel réduit, vérifiez les nouvelles versions et soyez prévenu si un disque manque d’espace. Les alertes et l’icône près de l’horloge s’activent dans **Profils**.

Édition complète sur GitHub : suivez la consommation des applications, replacez un incident dans son contexte et retrouvez les sauvegardes de vos réglages. Pour un diagnostic en lecture seule, choisissez [Sentinel-Maintenance sur le Microsoft Store](https://apps.microsoft.com/detail/9ndd7xbrxpg6). Les deux éditions sont mises à jour séparément.

[Wiki](https://github.com/mathmart-AI/Sentinel/wiki) · [Feuille de route et calendrier](ROADMAP.md) · [Jalons](https://github.com/mathmart-AI/Sentinel/milestones) · [Assistance](SUPPORT.md) · [Sécurité](SECURITY.md) · [Contribuer](CONTRIBUTING.md)

**[Télécharger le Setup Windows x64 (.exe)](https://github.com/mathmart-AI/Sentinel/releases/download/v6.5.0/Sentinel-Setup-6.5.0-x64.exe)** · [ZIP avec le même installateur](https://github.com/mathmart-AI/Sentinel/releases/download/v6.5.0/Sentinel-6.5.0-Windows-x64.zip) · [Empreintes SHA-256](https://github.com/mathmart-AI/Sentinel/releases/download/v6.5.0/SHA256SUMS.txt) · [Dernière version](https://github.com/mathmart-AI/Sentinel/releases/latest)

Application de maintenance en français pour **Windows 10 et 11 x64 (Intel ou AMD)**. L’interface et le moteur sont écrits en Rust. Pas de serveur local, de navigateur intégré, de Node.js ni de script PowerShell à installer pour utiliser Sentinel 6.5.0.

**Depuis la 5.6**, ouvrez **Mises à jour → Vérifier la version de Sentinel** ou acceptez la proposition à l’ouverture. Vous pouvez passer directement des versions 5.7, 5.8, 5.9, 6.0.0, 6.0.1, 6.1.0, 6.2.0, 6.3.0 ou 6.4.0 à la 6.5.0, sans installer les versions intermédiaires. [Guide illustré 5.7 : applications, pilotes et catalogue signé](docs/catalogue.md).

**Déjà sur la 5.4 ou la 5.5 ?** Le dépôt a été renommé. Fermez Sentinel, téléchargez le Setup ci-dessus et lancez-le une fois, sans désinstaller l’ancienne version. Laissez **Relancer Sentinel** coché et cliquez sur **Terminer**. [Guide 5.6 : mise à niveau, démarrage et analyses](docs/guide-5.6.md).

**Depuis la 5.8** · [Stockage et ZIP de diagnostic](docs/stockage.md) : choisissez un disque ou un dossier, repérez les fichiers volumineux et les copies identiques. Les déplacements et la mise à la corbeille de fichiers personnels compatibles demandent une confirmation par fichier. La 5.8 Preview 1 peut aussi rejoindre le canal stable depuis Sentinel.

**Depuis la 5.9** · [Nettoyage ciblé](docs/nettoyage.md) : comparez les six catégories, choisissez celles à traiter et contrôlez le bilan de chacune.

**Depuis la 6.0** · [Applications](docs/applications.md) : recherchez les logiciels de bureau, MSIX, WinGet et portables, mesurez un dossier compatible et prévisualisez la réparation ou le retrait de produits MSI vérifiés. Les autres fiches restent en lecture seule.

## Nouveautés de la 6.5.0

Dans **[Benchmark](docs/benchmark.md)** (édition complète), consultez le dernier bilan Windows sans relancer le test, ou mesurez une référence A sur secteur. Après un changement de réglage, confirmez une seconde mesure B. Sentinel conserve jusqu’à 30 mesures par compte. Les écarts du processeur, de la mémoire, du disque et du bureau graphique sont exprimés en points, pas en FPS. Une comparaison peu fiable est masquée et expliquée.

WinSAT peut être indisponible. La validation automatisée se limite à la lecture native et aux scénarios simulés ; les essais de charge sur PC Windows 10 et 11 restent à effectuer.

## Nouveautés de la 6.4.0

Dans **Profils → [Veille et alertes](docs/veille.md)**, réglez les options de votre compte :

- **Version de Sentinel** : en plus du contrôle à l’ouverture, vérification toutes les six heures, désactivable. **Plus tard** reporte le rappel pour cette version pendant 24 h. Aucune installation automatique.
- **Espace disque** : sur activation, mesure des disques fixes toutes les 15 minutes ou à la demande. Seuil de 5, 10 ou 15 % d’espace libre, sans analyse de fichiers ni nettoyage.
- **Icône de notification** : sur activation, un clic restaure la fenêtre et le clic droit donne accès au moniteur, au stockage et aux mises à jour. Fermer Sentinel arrête la veille.

## Nouveautés de la 6.3.0

- **Vue d’ensemble → [Températures et applications](docs/activite.md)** : affichez les applications les plus gourmandes en CPU, GPU, mémoire et entrées/sorties. Le direct ne crée pas de journal. **Activer le suivi 7 j** conserve les mesures localement, même fenêtre réduite. Fermer Sentinel arrête le suivi. Les températures dépendent des capteurs disponibles.
- **Historique → [Chronologie locale](docs/chronologie.md)** : rapprochez les rapports, les mesures de stockage et, sur demande, les événements Windows. Prévisualisez un export limité aux compteurs de la période.
- **Profils → [Centre de restauration](docs/restauration.md)** : examinez et restaurez séparément les sauvegardes compatibles du compte, après confirmation.
- **[Diagnostics](docs/reseau-support.md)** : mesurez le trafic réseau local et consultez le calendrier de support de votre édition de Windows.
- **Accueil et navigation** : retrouvez les raccourcis sur la vue d’ensemble modernisée. L’indice de santé apparaît uniquement quand les quatre volets du bilan sont disponibles.

## Nouveautés de la 6.2.0

- **Profils → Pour une seule partie** : choisissez une fenêtre de jeu, confirmez les réglages temporaires et laissez Sentinel ouvert. Ils sont restaurés à la sortie du processus ; en cas d’interruption, Sentinel propose une reprise. Le profil agit sur le compte, pas uniquement sur le jeu. [Guide](docs/session-jeu.md).
- **Moniteur → FPS** : comparez deux captures CSV PresentMon déjà enregistrées, flux par flux. FPS présentés ou affichés, 1 % low et percentiles des temps d’image restent distincts de la charge GPU. Sentinel ne lance pas de capture. [Méthode](docs/temps-image.md).
- **Stockage → Sauvegardes de jeux** : prévisualisez les fichiers compatibles, copiez-les localement, comparez leur contenu et restaurez dans un nouveau dossier sans écraser la partie active. Pas de synchronisation cloud. [Emplacements et limites](docs/parties.md).

## Nouveautés de la 6.1.0

**Estimer l’espace** compare en une lecture les fichiers temporaires et caches du compte âgés d’au moins 7, 30 ou 90 jours. [Voir les emplacements et exclusions](docs/nettoyage.md). Dans **Entretien** (bureau), changer de seuil décoche la sélection. L’estimation ne supprime rien. Le nettoyage est définitif après confirmation.

Ouvrez **Moniteur** pour suivre CPU, mémoire vive, GPU, mémoire vidéo, débits des disques et du réseau. Les cartes et capteurs dépendent du matériel et de ce que fournit Windows. Sélectionnez **1 min**, **5 min** ou **15 min** ; survolez la courbe pour lire une valeur à une heure précise. La pause fige la vue. Hors essai chronométré, quitter la page ou réduire la fenêtre suspend les nouvelles lectures.

Les courbes globales et le [suivi facultatif des applications](docs/activite.md) sont indépendants : seul ce dernier peut tenir un historique sur sept jours.

**Comparer** permet de mesurer deux fois le même parcours, par exemple avant et après un changement de profil. Chaque essai se poursuit en arrière-plan pendant la durée choisie. Sentinel affiche moyennes et pics, puis l’écart B − A pour les mesures complètes d’un même composant. C’est la charge de tout le PC, pas un compteur de FPS.

Le moniteur ne demande pas les droits administrateur. Les mesures restent en mémoire, sans télémétrie ni export automatique. Aucun pilote, service ou HWiNFO à installer. [Comprendre les mesures et leurs limites](docs/moniteur.md) · [Essais Windows à réaliser](docs/validation-windows.md).

**Stockage → Analyser → Jeux** : choisissez une bibliothèque pour classer les dossiers par espace occupé, consulter les indices de lanceur (Steam, Epic Games, GOG, Microsoft/Xbox) et estimer l’espace qui resterait sur un autre disque. Les dossiers ambigus ne comptent pas dans le total reconnu. Aucun déplacement depuis cet onglet : utilisez le lanceur du jeu. [Guide des bibliothèques](docs/stockage.md).

## Nouveautés de la 6.0.1

- **Thème**, en bas du menu : Système, Clair ou Sombre depuis la 6.0.1 ; Verre fumé dans cette préversion V7. Le choix reste local, indépendant des profils de maintenance. Changer de thème n’interrompt pas un diagnostic. Le site a son propre sélecteur.
- Le **Setup et le ZIP GitHub** restent l’édition complète. L’[édition MSIX de diagnostic](docs/microsoft-store.md), distincte, suit son propre calendrier. Elle n’est pas distribuée par la release GitHub.
- [Confidentialité, en français et en anglais](PRIVACY.md) · [Support](SUPPORT.md) · [Site de présentation](https://mathmart.ch/sentinel/).

## Sur le PC Windows

1. Téléchargez **Sentinel-Setup-6.5.0-x64.exe** via le lien ci-dessus, sans compte GitHub. Ce fichier suffit pour installer Sentinel. Si vous choisissez le ZIP de la [version v6.5.0](https://github.com/mathmart-AI/Sentinel/releases/tag/v6.5.0), extrayez-le d’abord. Les archives *Source code* et *Code → Download ZIP* ne contiennent pas le Setup.
2. Le Setup ne possède pas de **signature Authenticode** : Windows peut afficher « Éditeur inconnu ». Comparez `Get-FileHash .\Sentinel-Setup-6.5.0-x64.exe -Algorithm SHA256` aux empreintes publiées. Pour vérifier la [provenance GitHub](https://github.com/mathmart-AI/Sentinel/attestations), utilisez `gh attestation verify .\Sentinel-Setup-6.5.0-x64.exe -R mathmart-AI/Sentinel --source-ref refs/heads/main --deny-self-hosted-runners`. Ne désactivez pas SmartScreen ni l’antivirus. [Procédure de vérification](docs/publication.md).
3. Fermez toute version de Sentinel déjà ouverte. Double-cliquez sur le Setup et autorisez l’installation pour le PC. À la fin de l’installation, cochez **Ouvrir Sentinel** ou utilisez le raccourci du menu Démarrer ou du Bureau. L’installation ne lance aucun nettoyage, aucune mise à jour ni optimisation.
4. Ouvrez Sentinel normalement, puis acceptez la demande Windows pour cette session. **Lancer le bilan** donne un résumé rapide. **Diagnostics → Diagnostic complet** enregistre un rapport local, sans modifier les réglages.
5. Pour rechercher des virus, ouvrez **Sécurité → Analyse rapide**. Dans **Mises à jour**, choisissez **Tout mettre à jour** pour le lot global, ou cochez uniquement les pilotes, paquets Windows et applications souhaités puis cliquez sur **Installer la sélection**. Vérifiez le récapitulatif et les accords avant de confirmer.
6. Pour jouer, ouvrez **Profils**, comparez les colonnes *Actuel* et *Après*, puis validez le profil voulu. Pour revenir en arrière, utilisez **Restaurer** avec le même compte.

L’interface reste sur votre compte. Une autorisation Windows à l’ouverture ouvre une session administrateur pour les opérations prévues, jusqu’à la fermeture de Sentinel. Si vous refusez, la consultation reste possible et **Activer les droits** permet de réessayer. L’analyse rapide et les diagnostics réutilisent cette session. Si vous fournissez un autre compte administrateur, les applications restent sur le compte initial. Un installateur tiers, le Setup ou une stratégie Windows peuvent encore demander une autorisation. Ne désactivez pas l’UAC.

> Les essais sur VM Windows Server 2025 x64 couvrent notamment les fournisseurs Windows, l’installation, l’ouverture et la désinstallation. Ils ne remplacent pas un essai du matériel, des pilotes ou des profils sur votre Windows 10 ou 11. Voir [la procédure de validation](docs/validation-windows.md).

### Pendant une opération

Utilisez **Réduire** ou la commande de la barre de titre. Laissez Sentinel ouvert. Pendant une analyse, consultez les autres pages et leurs résultats déjà chargés. **Voir le suivi** ramène à la progression. Une seule opération de maintenance à la fois : si une page n’a pas encore de données, actualisez-la après la fin de l’opération. Le résultat reste sur la page qui a lancé l’analyse et dans **Historique** pour les opérations journalisées.

## Tout corriger

Sur l’accueil, dans **Entretien** ou après un diagnostic, **Tout corriger** prépare un lot. L’analyse rapide Defender est incluse par défaut et peut mettre des éléments en quarantaine. Modifiez ce choix dans **Profils → Options de maintenance**.

Après confirmation, Sentinel contrôle le redémarrage et le stockage, actualise les signatures si Defender est actif puis exécute DISM RestoreHealth et SFC Scannow si possible. Vérifiez le rapport et relancez un bilan. Ce bouton ne répare pas les pannes matérielles, ne règle pas les stratégies de sécurité, ne vide ni caches ni journaux et ne remplace pas **Tout mettre à jour**.

## Diagnostics avancés

Le **diagnostic complet** réunit l’audit de sécurité avancé, le registre, les performances, les événements récents et l’état des volumes. Les contrôles ciblés restent disponibles séparément. Le diagnostic ne lance ni mise à jour, ni antivirus, ni réparation.

Depuis la 6.3 sur GitHub : [réseau local et calendrier de support Windows](docs/reseau-support.md) en lecture seule, séparément ou dans le diagnostic complet. Pas de test de débit Internet, pas de validation de licence.

- **Registre** : 53 valeurs de sécurité et 12 de performance. Les stratégies absentes, illisibles et hors format sont distinguées. Aucune suppression générale de clés. Le volet **Profils → Options de maintenance** permet d’afficher les extensions et de désactiver la lecture automatique, avec sauvegarde et restauration séparées.
- **Sécurité** : contrôles de Defender, des trois profils de pare-feu, du TPM, du chiffrement et des protections Windows. Une ancienne détection n’est pas assimilée à une menace active.
- **Journaux** : cinq journaux sur sept jours, occurrences regroupées par source et numéro, conseils et raccourcis vers les outils Windows. Aucun effacement.
- **Performances et disques** : charge CPU, mémoire, fichier d’échange, démarrage, réglages de jeu, alimentation, volumes, fragmentation et compteurs matériels disponibles.

Les résultats à examiner sont prioritaires. Décochez **À examiner** pour tout afficher, ou recherchez un nom, une clé ou un numéro. **Nouveau diagnostic** revient au choix des contrôles sans supprimer le rapport. Voir le [guide des résultats et corrections](docs/diagnostics.md).

## Ce que couvre le bilan

- Matériel, version de Windows, processeur, carte mère, BIOS, GPU, cartes réseau, périphériques et pilotes.
- Mémoire utilisée, principaux processus par mémoire résidente, programmes au démarrage et neuf services. Sentinel ne ferme pas de processus et ne désactive pas de service.
- Volumes, espace libre, état physique des disques fourni par Windows, batterie et capacité estimée quand disponibles. Le journal système est limité aux 50 dernières erreurs et alertes critiques sur sept jours.
- Defender, protection en temps réel, âge des signatures, dates des analyses, menaces actives signalées, pare-feu, UAC, démarrage sécurisé et redémarrage en attente.
- Les priorités dirigent vers les pages utiles. Aucun correctif automatique n’est appliqué par le bilan. Les résultats sont datés, actualisez-les après une intervention.

### Indices du bilan

Sécurité 35 %, fiabilité 25 %, stockage 20 %, performance 20 %. Chaque catégorie démarre à 100. Une alerte critique coûte 25 points, un avertissement de sécurité 15 et un autre avertissement 7. Un même titre n’est pénalisé qu’une fois par catégorie. Une erreur de collecte dans un groupe évalué rend son indice et le total incomplets. Les informations matérielles descriptives ne sont pas notées. Le périmètre et les pénalités diffèrent de la v4. Ces indicateurs ne certifient ni la sécurité du PC ni les performances en jeu.

## Pilotes et composants Windows

La page **Matériel** fusionne l’état Plug-and-Play avec les versions, fournisseurs, dates, fichiers INF et indications de signature remontés par Windows. Les appareils en erreur, désactivés ou dont la signature est à vérifier apparaissent en tête. Une donnée absente ne signifie pas automatiquement qu’un pilote manque.

Le filtre accepte aussi un état ou un code, par exemple `code 43`. Sentinel donne des pistes selon [les codes du Gestionnaire de périphériques](https://support.microsoft.com/fr-fr/windows/hardware/drivers/error-codes-in-device-manager-in-windows), dont le [code 52 de signature](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/cm-prob-unsigned-driver). Le raccourci vers le gestionnaire n’active ni ne désinstalle aucun périphérique.

La première visite de la page **Mises à jour** lance une recherche si aucune autre opération n’est en cours. L’ouverture de Sentinel reste sur **Vue d’ensemble**. **Actualiser** relit l’inventaire et les catalogues sans installer. Laissez Sentinel ouvert, sans le lancer en administrateur. Vous pouvez changer de page pendant le travail ; une seule opération s’exécute à la fois.

- **Installer la sélection** : filtrez par nom ou version, cochez les lignes voulues dans **Pilotes**, **Windows** et **Applications**. Les cases restent cochées entre les onglets. **Tout sélectionner** cible les résultats admissibles du filtre courant, **Recommandés** les offres non facultatives. La case de groupe sélectionne par exemple l’audio ou le réseau.
- **Tout mettre à jour** ignore les cases et propose le lot complet admissible. **Applis disponibles** ne vise que les applications, y compris les offres éditeurs présentées. Annuler l’aperçu conserve les cases manuelles. Pour exclure une application, utilisez **Tout sélectionner**, décochez-la et utilisez **Installer la sélection**.
- **Accepter et installer** valide les accords présentés pour le lot. Pas de redirection vers les paramètres Windows Update. Sentinel utilise le [mode silencieux de Windows Update](https://learn.microsoft.com/en-us/windows/win32/api/wuapi/nf-wuapi-iupdateinstaller2-put_forcequiet) ; un éditeur peut refuser une installation silencieuse.
- Les applications passent avant Windows et les pilotes. Le lot global inclut les offres facultatives compatibles par défaut. Après une installation système confirmée, un second passage peut prendre les nouvelles offres Windows sans nouvelle licence, jamais un nouveau pilote. Les mises à jour non confirmées sont signalées. Si un redémarrage bloque la suite, enregistrez votre travail, redémarrez Windows puis rouvrez Sentinel : cliquez sur **Vérifier maintenant** dans **Vue d’ensemble**. Aucun catalogue n’est relancé automatiquement au démarrage.

### D’où viennent les pilotes ?

[L’agent Windows Update](https://learn.microsoft.com/en-us/windows/win32/api/wuapi/nf-wuapi-iupdatesearcher-search) utilise la source configurée sur le PC. Sentinel cherche aussi les offres facultatives du système et des pilotes et compare les versions locales. Le [catalogue complémentaire signé](docs/pilotes.md) apporte des pilotes Intel et NVIDIA pour des références précises. Une absence d’offre ne prouve pas qu’un appareil est à jour. Il n’y a pas de promesse de couverture identique à un catalogue commercial.

Sentinel revalide les identifiants, les révisions, les licences et les conflits avant installation. Les offres disparues ou modifiées ne sont pas remplacées par une autre version sans votre accord. Limite de 64 paquets Windows et pilotes par lot. Les doublons, préversions, firmwares, BIOS, UEFI, changements majeurs identifiés, métadonnées insuffisantes et pilotes de date ou de version antérieure sont exclus du lot global. Vérifiez tout avertissement avant une sélection manuelle.

Avant un pilote, Sentinel demande un [point de restauration Windows](https://learn.microsoft.com/en-us/windows/win32/sr/createrestorepoint-systemrestore) vérifiable de moins de 24 heures. S’il manque, seuls les pilotes sont différés. Vérifiez la **Protection du système** dans Windows. Un point ne remplace pas une sauvegarde. L’écran et la connexion réseau peuvent être momentanément interrompus.

### Applications, WinGet et éditeurs

Le [catalogue signé](docs/catalogue.md) complète WinGet et Windows Update. La publication est programmée toutes les six heures. Sentinel le vérifie à l’ouverture, puis toutes les six heures tant qu’il reste ouvert. **Actualiser** recalcule les offres du PC. Cette synchronisation n’installe rien.

**Mises à jour → Applications** distingue deux nombres :

- **Inventaire Windows** : logiciels de bureau déclarés sur le PC et le compte courant, y compris les logiciels sans offre connue. Cet inventaire reste local. Une entrée n’équivaut pas à une mise à jour.
- **Mises à jour** : offres de WinGet, du Store et des éditeurs compatibles. Avec le programme Microsoft App Installer x64 signé, Sentinel croise la recherche globale, les catalogues `winget` et Microsoft Store disponibles et, si possible, la [liste détaillée](https://learn.microsoft.com/en-us/windows/package-manager/winget/list) pour retrouver les identifiants tronqués. Un autre catalogue peut connaître des produits et des versions différents. Une offre ambiguë reste hors sélection.

**Éditeur vérifié** signale une offre directe qui correspond au produit installé. **WinGet + secours éditeur** indique une autre source possible en cas de lien manquant ou d’échec de lancement. Les paquets éditeurs sont limités aux offres confirmées : contrôle du produit et de la version, de l’origine HTTPS, de la taille, du SHA-256 et de la signature Windows avant exécution. Une fiche modifiée après confirmation exige une nouvelle sélection.

Après votre accord, chaque [mise à jour WinGet](https://learn.microsoft.com/en-us/windows/package-manager/winget/upgrade) est demandée par identifiant exact et par source, en mode silencieux, sans `--force` ni `--allow-reboot`. Pour la source `winget`, la version proposée est aussi imposée. L’assistant administrateur revérifie la source Microsoft et les offres. Les applications du Store et les installations qui interdisent l’élévation passent par le compte d’origine. Le Store peut recevoir le code pays de Windows lors de l’acceptation de ses conditions.

**Installer la sélection** ne complète jamais vos cases. **Applis disponibles** et **Tout mettre à jour** autorisent jusqu’à trois passages pour les nouvelles offres et une reprise par erreur temporaire éligible. Un contrôle final distingue les logiciels ciblés, ceux encore proposés et un éventuel catalogue partiel. Un succès de WinGet ne prouve pas à lui seul un changement de version.

**Profils → Options de maintenance** enregistre pour ce compte les choix de lots : offres facultatives compatibles, versions inconnues (réinstallation possible), applications épinglées sans blocage strict et analyse rapide dans **Tout corriger**. Les quatre choix sont activés par défaut. La sélection manuelle reste indépendante.

**En pause** : les offres déjà tentées à l’identique (source, identifiant, versions installée et proposée, fiche éditeur éventuelle) ne sont pas reprises par les lots suivants ni par **Tout sélectionner**. La pause dure au plus 24 h, dans la limite des 30 derniers rapports locaux. Les tentatives communautaires des versions 5.4 et 5.5 sont reprises quand les versions et le code sont lisibles. Un changement de version ou de fiche éditeur rend la nouvelle offre éligible. Si WinGet annonce un succès mais repropose la même version, vérifiez directement dans le logiciel. Après correction, cochez individuellement l’offre puis choisissez **Installer la sélection**. Les [codes WinGet](https://github.com/microsoft/winget-cli/blob/master/doc/windows/package-manager/winget/returnCodes.md) aident à distinguer installateur incompatible, téléchargement manquant ou échec de lancement.

### Mettre Sentinel à jour

**À partir de la 5.6**, Sentinel utilise l’identifiant permanent du dépôt GitHub pour rechercher la [dernière version stable](https://github.com/mathmart-AI/Sentinel/releases/latest) en arrière-plan à chaque ouverture. Depuis la 6.4, la [veille](docs/veille.md) peut aussi relancer cette vérification toutes les six heures. Ce contrôle est indépendant du bilan, des pilotes et de WinGet. Il n’installe rien et ne bloque pas la consultation hors ligne.

- **Mettre à jour maintenant** : vérifie à nouveau la publication officielle, télécharge et contrôle le Setup, puis demande son ouverture à Windows. Après autorisation, Sentinel se ferme, la mise à jour s’installe et l’application se rouvre dans la session du Bureau. Aucun redémarrage du PC. En cas de refus avant le lancement du Setup, Sentinel reste ouvert.
- **Plus tard** : masque l’encart pour cette ouverture en 6.3, pendant 24 h pour la même version en 6.4. La mise à niveau reste disponible sous **Mises à jour**. Utilisez **Vérifier la version de Sentinel** ou **Actualiser** pour relancer la recherche manuellement. **Télécharger** seul n’ouvre pas le Setup.
- **Versions antérieures à la 5.6** : utilisez le Setup direct. Les anciennes versions n’acceptent pas la [redirection liée au changement de nom](https://docs.github.com/en/repositories/creating-and-managing-repositories/renaming-a-repository). Fermez Sentinel avant de lancer le fichier, puis laissez **Relancer Sentinel** coché et cliquez sur **Terminer**.

La mise à niveau de Sentinel reste distincte de **Tout mettre à jour**. Le Setup peut nécessiter une autorisation Windows distincte. La nouvelle session peut demander ses propres droits de maintenance. Si le Bureau Windows n’est pas disponible pour la relance, ouvrez **Sentinel Maintenance** depuis Démarrer. Une installation silencieuse classique (`/S`) n’ouvre pas l’application.

Aucun inventaire n’est envoyé à GitHub. Sentinel contrôle le nom, l’URL, la taille et l’empreinte SHA-256 du Setup. Un fichier existant est revérifié, jamais écrasé. Ce contrôle ne remplace pas une signature Authenticode. Il n’est pas nécessaire de désinstaller ni d’effacer les rapports.

## Sécurité

**Vérifier la protection** lit les états disponibles. **Audit avancé** ajoute des lectures administrateur pour le TPM, la protection BitLocker du volume Windows, Credential Guard, l’intégrité mémoire et la configuration du Bureau à distance. Le contrôle ne lit pas les clés de récupération. Certains fournisseurs sont absents selon l’édition de Windows et le matériel.

**Analyse rapide** et **Analyse complète** utilisent [Microsoft Defender](https://learn.microsoft.com/en-us/defender-endpoint/command-line-arguments-microsoft-defender-antivirus). Sentinel vérifie le mode actif et la signature Microsoft de l’outil, tente une mise à jour des définitions puis lance l’analyse. En cas de définitions non actualisées, consultez l’avertissement. Defender peut traiter ou mettre en quarantaine des éléments selon vos règles. Une [analyse complète](https://learn.microsoft.com/en-us/defender-endpoint/schedule-antivirus-scans) peut durer plusieurs heures. Sentinel délègue le parcours des disques à Defender et ne lance pas une analyse concurrente par volume.

Un résultat sans menace active nécessite à la fois un retour réussi, une nouvelle date de fin cohérente pour l’analyse demandée et une liste de menaces lisible sans élément actif. Vérifiez aussi l’historique de protection de Windows. Aucune analyse ne prouve l’absence de tout logiciel malveillant. Si Defender est passif, utilisez votre antivirus actif.

## Démarrage

Ouvrez **Démarrage → Actualiser** pour consulter les lancements [Run et RunOnce](https://learn.microsoft.com/en-us/windows/win32/setupapi/run-and-runonce-registry-keys), les dossiers de démarrage, les stratégies de lancement, les [tâches planifiées](https://learn.microsoft.com/en-us/windows/win32/taskschd/itaskfolder-gettasks) au démarrage ou à la connexion et les services automatiques accessibles. La liste est bornée et plusieurs mécanismes peuvent concerner le même programme. Les entrées masquées et les lectures partielles sont signalées. Les raccourcis ne sont pas exécutés.

- **Mesures** : dernière durée totale signalée pour ce chemin par Diagnostics-Performance (événement 101 sur sept jours), et mémoire actuelle des processus du même chemin. Aucun rapprochement par nom seul. Ce n’est ni le temps gagné en désactivant l’application, ni [l’indice du Gestionnaire des tâches](https://support.microsoft.com/en-us/windows/experience/startup-boot/configure-startup-applications-in-windows). Une mesure absente n’est pas un zéro.
- **À examiner** : chemin temporaire, exécutable introuvable, lancement indirect ou signature non confirmée pour certaines entrées. Ces indices ne prouvent pas une infection. Lorsque les [ressources des menaces actives de Defender](https://learn.microsoft.com/en-us/previous-versions/windows/desktop/defender/msft-mpthreat) sont accessibles, les correspondances exactes avec un chemin de fichier sont prioritaires et restent en lecture seule. Consultez **Sécurité**. L’inventaire détaillé reste en mémoire ; le rapport de cette page contient des compteurs et les limites de lecture.
- **Gérables** : uniquement certaines applications personnelles signées et reconnues sous **Mon compte · Run**. Choisissez **Désactiver**, relisez la cible, puis **Confirmer**. À la prochaine ouverture de session, cette entrée ne doit plus lancer l’application. Pour annuler, utilisez **Restaurer → Confirmer**. La commande d’origine reste intacte ; la sauvegarde locale de l’état de lancement est vérifiée avant modification. Si l’entrée ou sa sauvegarde a changé, Sentinel refuse de l’écraser. Les services, tâches, composants système et protections n’ont pas de commande de désactivation.

## Optimisation et entretien

Depuis la 6.3 sur GitHub : **Profils → [Centre de restauration](docs/restauration.md)** regroupe les sauvegardes compatibles du compte (profil, Explorateur et démarrage), avec aperçu et confirmation séparés. Il ne remplace pas un point de restauration Windows.

Dans **Profils**, **Actualiser les profils** actualise aussi la charge mémoire, les cinq premiers groupes de processus par nom et les entrées de démarrage. La mémoire partagée peut apparaître plusieurs fois. Sentinel ne ferme pas ces programmes et ne désactive pas automatiquement leur lancement.

| Profil | Changements demandés |
| --- | --- |
| Jeu | Mode Jeu activé, capture Xbox et Game DVR désactivés. Plan haute performance seulement sur PC fixe alimenté et compatible. |
| Jeu compétitif | Comme Jeu, avec capture en arrière-plan, transparence et animations de la barre des tâches désactivées. |
| Jeu + capture | Même mode Jeu et même règle d’alimentation. Conserve les préférences de capture d’origine. |
| Équilibré | Réglages d’interface et de capture d’origine, plan équilibré si disponible. |
| Bureau léger | Équilibré, capture en arrière-plan, transparence et animations de la barre des tâches désactivées ; réglages de capture manuelle d’origine. |
| Autonomie | Captures, transparence et animations de la barre des tâches désactivées. Économie d’énergie, sinon plan équilibré s’il existe. |
| Restaurer | Valeurs et plan initialement sauvegardés, y compris les valeurs absentes au départ. |

Sentinel n’installe pas de nouveau plan. Les stratégies Windows peuvent primer sur les valeurs lues. Les gains dépendent du jeu et du matériel. Aucun profil ne touche à Defender, au pare-feu, à l’intégrité mémoire ou aux paramètres du BIOS.

Le journal de profil est enregistré sous `HKCU\Software\SentinelMaintenance\ProfileBackupV1`. Il conserve l’état d’origine entre les profils et permet une reprise après interruption. Si un réglage externe entre en conflit, l’opération peut être refusée. Relisez le message et actualisez le profil. Ne supprimez pas la sauvegarde pour contourner ce refus.

Dans **Entretien**, [estimez les fichiers temporaires et caches](docs/nettoyage.md), cochez les catégories souhaitées puis confirmez. Le nettoyage est définitif. Il cible les fichiers admissibles du seuil choisi (7, 30 ou 90 jours) dans Temp et les caches des profils reconnus d’Edge, Chrome, Brave, Vivaldi et Firefox. Un navigateur actif ou non vérifiable est ignoré. Le bilan distingue taille supprimée et variation de l’espace libre.

- **Vérifier le volume** demande [CHKDSK](https://learn.microsoft.com/fr-fr/windows-server/administration/windows-commands/chkdsk) sans option de réparation. **Vérifier sans réparer** lance DISM ScanHealth et SFC VerifyOnly. **Réparer Windows** utilise DISM RestoreHealth puis SFC Scannow si possible.
- **Analyser les composants** demande à DISM si un nettoyage est recommandé. La suppression des composants remplacés reste une action séparée et irréversible : [elle n’attend pas les 30 jours habituels](https://learn.microsoft.com/en-us/windows-hardware/manufacture/desktop/clean-up-the-winsxs-folder). L’application n’utilise pas `/ResetBase`.
- **Analyser la fragmentation** mesure les volumes compatibles. **Optimiser le disque** laisse [Windows choisir l’opération adaptée](https://learn.microsoft.com/fr-fr/windows-server/administration/windows-commands/defrag) au volume système après les contrôles de santé. **Gérer le démarrage** ouvre la page **Démarrage** de Sentinel.

## Historique et désinstallation

Depuis la 6.3 sur GitHub : [chronologie locale](docs/chronologie.md) · rapports, journaux Windows facultatifs, contexte d’un incident et export expurgé sur une période.

**Historique → Ouvrir le dossier** ou **Win + R** puis `%LOCALAPPDATA%\SentinelMaintenance`. Le dossier conserve jusqu’à 30 bilans `bilan-*.json` et 30 traces `operation-*.log`. La trace commence au lancement de l’opération et note les étapes ; sans ligne de fin, la fin n’est pas confirmée. L’estimation de nettoyage et la lecture de profil ne sont pas archivées. Les rapports 5.1 restent lisibles.

Le bilan de recherche détaille jusqu’à 100 offres Windows et pilotes, 200 offres d’applications exploitables, l’état du catalogue signé, les motifs d’exclusion, les échecs récents de Windows Update et jusqu’à 32 périphériques à vérifier. Les rapports peuvent contenir des noms de logiciels, de matériels et de menaces. Ils n’incluent ni les identifiants Plug-and-Play bruts ni la sortie brute de WinGet. Relisez-les avant partage. Les [journaux détaillés de WinGet](https://learn.microsoft.com/en-us/windows/package-manager/winget/troubleshooting) restent dans `%LOCALAPPDATA%\Packages\Microsoft.DesktopAppInstaller_8wekyb3d8bbwe\LocalState\DiagOutputDir`.

Avant de désinstaller Sentinel, utilisez **Démarrage → Gérables → Restaurer** pour rétablir les lancements souhaités. Restaurez aussi, si nécessaire, les réglages de jeu et préférences de chaque compte depuis **Profils**. Fermez Sentinel puis retirez-le dans **Paramètres → Applications**. Les données de chaque compte et les modifications de Windows restent en place. La désinstallation ne retire pas les pilotes ou mises à jour déjà installés.

## Compiler et tester

Les [contrôles automatiques Windows](https://github.com/mathmart-AI/Sentinel/actions/workflows/ci.yml) vérifient les changements. La [procédure de publication](docs/publication.md) distingue la validation de l’installateur du [contrôle de la dernière stable](https://github.com/mathmart-AI/Sentinel/actions/workflows/release-channel.yml).

Sur un poste de développement Windows x64, prévoyez Rust stable (1.93 ou plus récent), l’outillage C++ MSVC avec le SDK Windows, Python 3.11+, NSIS 3 Unicode récent et 7-Zip pour `--verify`. Exécutez depuis la racine dans un terminal de développement. Ces outils ne sont pas requis sur le PC à entretenir.

```powershell
rustup target add x86_64-pc-windows-msvc
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
py -3 installer/package.py --verify
```

Si `makensis` n’est pas détecté, ajoutez `--nsis "C:\Program Files (x86)\NSIS\makensis.exe"`. L’option `--verify` exige `7z` ou `7zz` dans le PATH. La recette construit l’application, génère les licences, crée le Setup et le ZIP, vérifie leur contenu si demandé et écrit `dist/SHA256SUMS.txt`.

Sur macOS ou Linux avec MinGW-w64 (GCC, ar et windres pour x86_64) et NSIS, la commande équivalente est la suivante.

```sh
rustup target add x86_64-pc-windows-gnu
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc
python3 installer/package.py --target x86_64-pc-windows-gnu --verify
```

`cargo run --locked` sur macOS affiche seulement un aperçu de l’interface. Les accès système sont compilés pour Windows dans `src/windows/`. La logique de sélection, de restauration et les tests d’interface fonctionnent hors Windows. Voir [validation, limites et dépendances](docs/validation-windows.md).

## Versions précédentes

- `Lancer-Maintenance.bat` ouvre Sentinel installé. Sans installation, il donne les instructions et s’arrête.
- [La v4.2 PowerShell et Node.js](docs/SENTINEL-v4.md) reste indépendante à la racine avec son propre lanceur `Lancer-Maintenance-v4.bat`.
- La version Rust couvre les fonctions décrites ci-dessus. Les commandes automatisées en lot, les gestionnaires de paquets tiers, les remédiations de sécurité AutoFix, l’audit IOC détaillé, les réinitialisations réseau et les exports HTML/Prometheus de la v4 n’ont pas été repris à l’identique. N’exécutez pas deux moteurs de maintenance simultanément. Si un profil v4 est actif, restaurez-le depuis la v4 avant la première application d’un profil dans la version Rust.
