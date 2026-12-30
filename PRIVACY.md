# Confidentialité de Sentinel

30 décembre 2026 · Sentinel-Maintenance pour Windows · GitHub 6.5.0 et diagnostic Store 6.0.1 · Français et anglais

**Responsable :** Mathis Martini (mathmart), Suisse. Contact : [support@mathmart.ch](mailto:support@mathmart.ch). [Assistance du projet](https://github.com/mathmart-AI/Sentinel/blob/main/SUPPORT.md). Ne publiez pas de données personnelles dans un ticket.

## Ce que Sentinel consulte sur votre PC

Sentinel fonctionne sans compte Sentinel, publicité ni outil de mesure d’audience. L’application n’envoie pas vos bilans, listes de logiciels, journaux ou fichiers à mathmart. Elle ne vend pas vos données.

Selon les vues et opérations demandées, Sentinel consulte le matériel, les pilotes, les applications, les entrées de démarrage, les processus, les tâches, les services, les événements système et l’état des protections, y compris les alertes de Microsoft Defender. Ces données servent à décrire le PC, expliquer les anomalies et présenter les possibilités d’entretien. Elles peuvent contenir des chemins, noms de comptes, de programmes ou de menaces.

Le stockage est analysé à votre demande. Les noms, dates et tailles sont lus pour établir les résultats. Pour les doublons, le contenu de certains fichiers est lu et comparé localement. Un exécutable portable choisi pour l’inventaire est inspecté sans être lancé. Les résultats détaillés de stockage restent en mémoire.

## Édition de diagnostic Microsoft Store (MSIX)

Seul le choix du thème est mémorisé par Sentinel dans les paramètres locaux du paquet. Les résultats restent dans la session de Sentinel et sont abandonnés à la fermeture de l’application. Cette édition ne crée ni historique de maintenance ni rapport de support. Elle ne lance pas l’installateur externe, WinGet, le catalogue de Sentinel ou une recherche de version sur GitHub. Les mises à jour de l’application relèvent du Microsoft Store. Les liens d’aide et de confidentialité ouvrent GitHub dans votre navigateur uniquement si vous cliquez dessus. Windows et ses composants peuvent avoir leurs propres journaux et connexions.

## Édition complète GitHub (Setup et ZIP)

**6.6 (préversion) — Séries et CSV.** À la première modification, la nouvelle édition crée `benchmark-v2.json` dans le même dossier. Elle conserve aussi l’empreinte locale des réglages contrôlés, la vérification du retour au profil initial et la sélection éventuelle de C. L’ancien fichier v1 reste intact pour la 6.5 ; il sert de source seulement si v2 est absent. « Retirer » agit sur le journal actif, pas sur la copie v1. Pour tout effacer, fermez Sentinel et retirez les deux fichiers et les éventuels CSV. Après aperçu et confirmation, les CSV dans ce dossier contiennent la date locale, le profil, la catégorie du plan d’alimentation et les indices des essais choisis. Aucun chemin, compte, identifiant matériel, empreinte ni nom de périphérique. Aucun envoi. [Détails](docs/series.md).

**6.5 — Benchmark facultatif.** Consulter le dernier bilan WinSAT n’ajoute aucune mesure. Un test confirmé crée un bilan géré par Windows. Sentinel conserve par compte jusqu’à 30 mesures, la paire A/B et jusqu’à 30 changements vérifiés de profil depuis la plus ancienne mesure. Le fichier local `%LOCALAPPDATA%\SentinelMaintenance\benchmark-v1.json` contient les dates locales, scores, build Windows, caractéristiques matérielles, versions des pilotes graphiques, charge initiale du processeur, profil, plan d’alimentation, catégories de réglages et empreintes de comparaison. L’empreinte du disque inclut le numéro de série fourni par Windows, jamais enregistré en clair dans ce fichier. Ces données ne sont pas transmises. « Retirer » supprime une mesure de Sentinel après confirmation ; pour effacer cet historique, fermez Sentinel puis supprimez le fichier. Les bilans de Windows et les sauvegardes de profils sont distincts.

Depuis la 6.4, la veille peut vérifier la version stable sur GitHub toutes les six heures en plus de l’ouverture, avec des tentatives espacées en cas d’échec. Ces contrôles ne transmettent ni relevé de disque ni inventaire. Les préférences et, si vous choisissez « Plus tard », la version et l’échéance du rappel sont conservées dans le registre du compte. Les alertes facultatives de capacité des disques n’enregistrent aucun historique. Si l’icône est activée, des notifications Windows peuvent afficher les lettres des lecteurs concernés ou le numéro de la nouvelle version. La veille s’arrête à la fermeture de Sentinel.

Depuis la 6.1, le moniteur consulte les compteurs locaux. Un essai démarré par l’utilisateur continue pendant la durée choisie, même fenêtre réduite. Les courbes et les résultats comparatifs restent en mémoire, sans export automatique. L’onglet Jeux réutilise les noms et tailles du dossier analysé pour classer les bibliothèques, sans ouvrir de compte de jeu ni transmettre cet inventaire. L’estimation des caches examine les métadonnées des fichiers admissibles. Une estimation seule ne supprime aucun fichier.

Dans la 6.2 GitHub, les captures CSV choisies (programme, PID, flux et mesures) sont analysées localement en mémoire. La session temporaire identifie le jeu par son exécutable, son PID et son heure de création. Elle conserve une sauvegarde des réglages du compte pour la reprise, sans inscrire ces identifiants dans le journal du profil. Les copies de parties, leurs métadonnées (noms, tailles, dates et empreintes) et les restaurations séparées ne sont pas chiffrées par Sentinel. Elles restent dans les sous-dossiers Parties et Restaurations de `%LOCALAPPDATA%\SentinelMaintenance` jusqu’à leur suppression manuelle. Sentinel ne synchronise pas ces données.

Depuis la 6.3, le [suivi facultatif](https://github.com/mathmart-AI/Sentinel/blob/main/docs/activite.md) enregistre localement, en clair, les noms d’exécutables du compte, les intervalles et les mesures agrégées (CPU, GPU, mémoire, entrées/sorties, températures). Aucun PID, chemin ni titre de fenêtre n’est enregistré dans cet historique. Pas de transmission ni d’inclusion dans le ZIP de support. Le suivi s’arrête à la fermeture. Les tranches couvrent sept jours ; celles qui expirent sont purgées à la réouverture du volet. Vous pouvez aussi effacer l’historique après arrêt et confirmation.

La chronologie peut lire les métadonnées des journaux Windows sur demande. Son export local se limite à des compteurs par date, catégorie et niveau, avec la version de Sentinel. Le diagnostic réseau mesure le trafic des interfaces localement sans conserver leurs identifiants dans l’historique.

Des opérations supplémentaires peuvent lire les préférences Windows, le registre, les caches et les informations nécessaires aux mises à jour. Les profils utilisent un identifiant local de la machine pour éviter d’appliquer une sauvegarde à un autre PC. Les préférences, dont le thème d’affichage, et les sauvegardes de restauration du compte utilisent notamment `HKCU\Software\SentinelMaintenance`.

Les bilans et traces utilisent `%LOCALAPPDATA%\SentinelMaintenance`, avec rotation jusqu’à 30 bilans et 30 traces. Ce dossier peut aussi contenir le cache du catalogue et les ZIP que vous enregistrez. Les rapports et ZIP ne sont pas chiffrés par Sentinel : les permissions de votre compte Windows en protègent l’accès. Ne les placez pas dans un dossier public. Le résumé de diagnostic est prévisualisé et enregistré localement, jamais transmis automatiquement.

Pour consulter ces données, ouvrez **Historique > Ouvrir le dossier**. Après avoir fermé Sentinel, vous pouvez effacer vos rapports, traces et exports devenus inutiles. Les téléchargements, exports et sauvegardes ne sont pas tous retirés à la désinstallation. Utilisez les commandes de restauration des profils et du démarrage avant de désinstaller si vous voulez annuler ces réglages. Windows, WinGet et les installateurs gèrent séparément leurs propres données.

## Connexions, site et destinataires

Sur les pages de téléchargement de mathmart.ch, le navigateur consulte directement l’API publique de GitHub pour afficher la dernière version stable. La vérification a lieu à l’ouverture, sur nouvelle tentative et environ toutes les dix minutes si la page reste visible. GitHub reçoit les données de connexion, dont l’adresse IP, mais la requête n’envoie ni cookies, ni préférence de thème, ni informations issues des diagnostics de Sentinel. Les pages d’aide et de confidentialité ne font pas cette vérification.

Sur l’ensemble de la vitrine Sentinel, y compris l’aide et la confidentialité, les navigateurs compatibles peuvent aussi demander à GitHub (raw.githubusercontent.com) un manifeste signé et les pages, styles et illustrations qui ont changé. Cette vérification se fait au chargement et environ toutes les dix minutes tant que la page est visible, sans cookie, adresse de provenance ou identifiant ajouté. GitHub reçoit l’adresse IP et les ressources demandées. Le navigateur conserve localement les fichiers vérifiés et la date du contrôle, ainsi qu’un repère par onglet pour éviter les rechargements en boucle. Effacer les données du site retire ce cache. Si le contrôle est impossible, le site garde le dernier contenu vérifié ou la copie hébergée par Infomaniak.

La version complète contacte GitHub en HTTPS à l’ouverture pour vérifier la version et actualiser le catalogue signé. Le catalogue est revérifié environ toutes les six heures pendant l’utilisation, et lors de certaines recherches. Une vérification n’installe pas la nouvelle version. Les recherches et installations demandées peuvent contacter Windows Update, WinGet, Microsoft Store, les sources configurées et les éditeurs ou leurs hébergeurs, par exemple NVIDIA, Intel, RARLAB et GitHub. Les services Windows de sécurité, de certificats et de mise à jour appliquent leurs propres politiques.

Selon l’opération, ces services reçoivent des données de connexion (adresse IP, date, logiciel client, ressource demandée), et peuvent recevoir des identifiants techniques, de matériel ou de paquets pour rechercher et distribuer les bons fichiers. Le navigateur peut mémoriser le choix clair ou sombre dans le stockage local du site (sentinel.theme). Sélectionner « Système » ou effacer les données du site retire ce choix. Le site de présentation sur mathmart.ch ne comporte ni publicité, ni formulaire, ni traceur ajouté par mathmart. Son hébergeur Infomaniak (Suisse) peut traiter les données de connexion nécessaires au service, aux journaux techniques et à la sécurité.

Les services tiers, dont Microsoft et GitHub, peuvent traiter des informations hors de Suisse, notamment aux États-Unis. Consultez leurs règles de conservation, de transfert et de protection : [Microsoft](https://privacy.microsoft.com/fr-fr/privacystatement), [GitHub](https://docs.github.com/fr/site-policy/privacy-policies/github-general-privacy-statement), [Infomaniak](https://www.infomaniak.com/fr/cgv/politique-de-confidentialite) et les conditions des sources que vous utilisez.

## Assistance et droits

Le partage est votre choix. Une demande de support transmet les coordonnées, le message et les pièces que vous fournissez. Ils servent à traiter votre demande, pendant le temps nécessaire au suivi et aux éventuelles obligations légales. Un ticket GitHub public peut rester visible et être copié par des tiers. Ne transmettez ni mot de passe, ni clé, ni journal brut. Préférez un résumé expurgé.

Pour poser une question, demander l’accès à vos données, leur rectification, leur effacement ou exercer vos autres droits selon le droit applicable, contactez [support@mathmart.ch](mailto:support@mathmart.ch). N’envoyez que les informations nécessaires pour identifier la demande. Les fichiers qui restent sur votre appareil ne sont pas accessibles à l’éditeur. Les changements apportés à cette notice seront datés sur cette page.

# Sentinel privacy notice

30 December 2026 · Sentinel-Maintenance for Windows · GitHub 6.5.0 and Store diagnostic 6.0.1

**Controller:** Mathis Martini (mathmart), Switzerland. Contact: [support@mathmart.ch](mailto:support@mathmart.ch). [Project support](https://github.com/mathmart-AI/Sentinel/blob/main/SUPPORT.md). Do not post personal data in a public issue.

## Information on your PC

No Sentinel account, advertising or analytics service is required. The app does not upload your reports, software inventory, logs or files to mathmart or sell your data.

Depending on what you choose to view or run, Sentinel reads device and driver information, installed software, startup items, processes, tasks, services, system events and security status including Microsoft Defender alerts. The purpose is to explain the state of your PC, issues and maintenance options. This can include paths, account names, software names and threat names.

Storage analysis is on demand. It reads names, timestamps and sizes. Duplicate detection also reads and compares the contents of candidate files locally. A portable program selected for inventory is inspected without being run. Detailed disk results are held in memory.

## Microsoft Store diagnostic edition (MSIX)

The only preference saved by this edition is the theme in the package’s local settings. Results are held for the app session and discarded on exit. This edition does not create maintenance history or support reports, start an external installer, run WinGet or request the Sentinel catalog or GitHub releases. The Microsoft Store manages app updates. Help and privacy links open GitHub in your browser only when clicked. Windows components may maintain their own logs and connections.

## Full GitHub edition (Setup and ZIP)

**6.6 preview — Series and CSV.** The first edit creates `benchmark-v2.json` in the same folder. The new file also stores a local fingerprint of checked settings, restore verification and the optional C selection. Version 6.5’s v1 file stays intact and is only read if v2 is absent. Removing an entry affects only the active history. To clear everything, quit Sentinel and delete both files and any exports. Upon preview and confirmation, a local CSV lists just the selected local timestamps, profile and power plan categories and scores, without paths, account or device names, hardware identifiers or fingerprints. There is no upload.

**6.5 — Optional benchmark.** Reading the latest WinSAT report adds no measurement. A confirmed run produces a report managed by Windows. Sentinel retains up to 30 measurements per account, the A/B selection and up to 30 verified profile changes since the oldest retained measurement. The local file `%LOCALAPPDATA%\SentinelMaintenance\benchmark-v1.json` includes local timestamps, scores, Windows build, hardware details, graphics driver versions, initial CPU load, profile, power plan, setting categories and comparison fingerprints. The disk fingerprint uses the serial number provided by Windows; the file does not store the raw serial number. This data is not transmitted. Use “Retirer” and confirm to remove one measurement, or close Sentinel and delete this file to clear this history. Windows reports and profile backups are separate.

Starting with version 6.4, Sentinel can check GitHub for a stable version every six hours in addition to launch, retrying at increasing intervals after a failure. No disk readings or inventory are sent by these checks. Preferences and, if you choose “Later”, the version and reminder expiry are stored in the account’s registry. Optional free space alerts do not record any history. If the tray icon is enabled, Windows notifications may show the affected drive letters or the available release number. Monitoring stops on exit.

Since 6.1 the monitor reads local counters. A user-started trial continues for the selected duration even if the window is minimized. Graphs and comparisons stay in memory and are not exported automatically. The Games tab reuses names and sizes from the scanned folder to classify libraries without accessing a game account or sending the inventory. Cache estimates use eligible file metadata. An estimate alone does not delete files.

In the GitHub 6.2 release, selected CSV captures (process name, PID, stream and measurements) are parsed locally in memory. Temporary game sessions identify the chosen executable by name, PID and creation time. Account settings are backed up for recovery without logging these identifiers in the profile log. Local game save copies, metadata (names, sizes, dates and checksums) and separate restores are not encrypted by Sentinel. They remain in the Parties and Restaurations subfolders of `%LOCALAPPDATA%\SentinelMaintenance` until manually removed. Sentinel does not sync this data.

Since 6.3, optional activity recording stores executable names for the current account, intervals and aggregate CPU, GPU, memory, I/O and temperature readings locally in plaintext. No process IDs, paths or window titles are recorded in this history. It is not transmitted or included in the support ZIP. Recording ends on exit. Expired records outside the seven-day window are pruned on reopening the panel. Manual clearing requires stopping and confirming.

The timeline can read Windows event log metadata on request. Its local export is limited to counts by date, category and severity, plus the Sentinel version. Network diagnostics measure interface traffic locally without storing interface identifiers in the history.

Maintenance may also access Windows settings, registry entries, caches and update information. Profiles use a local machine identifier to avoid restoring a backup on another PC. Preferences, including the display theme, and recovery data are stored under `HKCU\Software\SentinelMaintenance` in the user registry.

Sentinel rotates up to 30 reports and 30 operation logs in `%LOCALAPPDATA%\SentinelMaintenance`. The same folder can hold a catalog cache and ZIP files you save. Windows account permissions protect access. Sentinel does not encrypt these files. Do not store them in a public folder. A diagnostic summary can be previewed and saved locally. It is not automatically sent.

Open **Historique > Ouvrir le dossier** to inspect this information. Once Sentinel is closed, you can delete unwanted reports, logs and exports. Uninstalling does not remove all downloads, exports and recovery data. Restore startup items and profile settings before uninstalling if you wish to undo those changes. Windows, WinGet and installers manage their own data separately.

## Connections, website and recipients

On the mathmart.ch download pages, the browser checks GitHub’s public API for the latest stable version on opening, on retry and about every ten minutes while visible. GitHub receives connection data, including the IP address. This request does not send cookies, theme preferences or Sentinel diagnostic data. The support and privacy pages do not perform this check.

On all Sentinel website pages, including support and privacy, compatible browsers may also request a signed manifest and updated pages, styles and images from GitHub (raw.githubusercontent.com). This check runs on load and about every ten minutes while visible, without cookies, a referrer or any added user identifier. GitHub receives the IP address and requested resources. The browser caches verified files and the last check time locally, with a per-tab marker to avoid reload loops. Clearing site data removes the cache. If verification is unavailable, the site keeps the last verified content or uses the copy hosted by Infomaniak.

On launch, the full edition contacts GitHub over HTTPS to check the release and refresh the signed catalog. The catalog is checked about every six hours during use and during some searches. A check does not install a new version. Searches and installations you request may contact Windows Update, WinGet, Microsoft Store, configured sources and publishers or hosting providers such as NVIDIA, Intel, RARLAB and GitHub. Windows security, certificate and update services follow their own policies.

Depending on the operation, recipients receive connection details (IP address, time, client and requested resource) and may receive technical, hardware or package identifiers to find and deliver the appropriate files. The browser can remember the light or dark theme in site-local storage (sentinel.theme). Select System or clear site data to remove this preference. The mathmart.ch project pages have no advertising, contact forms or tracking added by mathmart. Infomaniak (Switzerland) may process connection data for hosting, technical logging and security.

Third parties including Microsoft and GitHub may process information outside Switzerland, including in the United States. For retention, transfer and protection information see [Microsoft](https://privacy.microsoft.com/en-us/privacystatement), [GitHub](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement), [Infomaniak](https://www.infomaniak.com/fr/cgv/politique-de-confidentialite) and the terms of the sources you use.

## Support and your rights

Sharing is optional. Contact details, messages and attachments you provide are used to handle your support request for as long as needed for follow-up and any legal obligations. Public GitHub issues can remain visible and be copied by others. Never send passwords, keys or raw logs. Prefer a redacted summary.

For questions, access, correction, erasure or other applicable rights, contact [support@mathmart.ch](mailto:support@mathmart.ch) with only the information needed to identify your request. The publisher cannot access files that remain on your device. Changes to this notice will be dated on this page.
