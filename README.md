# Sentinel Maintenance 5.3

**[Télécharger le Setup Windows x64 (.exe)](https://github.com/mathmart-AI/maintenance-AI/releases/download/v5.3.0/Sentinel-Setup-5.3.0-x64.exe)** · [ZIP avec le même installateur](https://github.com/mathmart-AI/maintenance-AI/releases/download/v5.3.0/Sentinel-5.3.0-Windows-x64.zip) · [Empreintes SHA-256](https://github.com/mathmart-AI/maintenance-AI/releases/download/v5.3.0/SHA256SUMS.txt) · [Dernière version](https://github.com/mathmart-AI/maintenance-AI/releases/latest)

Application de maintenance en français pour **Windows 10 et 11 x64 (Intel ou AMD)**. L’interface et le moteur sont écrits en Rust. Pas de serveur local, de navigateur intégré, de Node.js ni de script PowerShell à installer pour utiliser la v5.

## Sur le PC Windows

1. Téléchargez **Sentinel-Setup-5.3.0-x64.exe** via le lien ci-dessus, sans compte GitHub. Ce fichier suffit pour installer Sentinel. Si vous choisissez le ZIP de la [version v5.3.0](https://github.com/mathmart-AI/maintenance-AI/releases/tag/v5.3.0), extrayez-le d’abord. Les archives *Source code* et *Code → Download ZIP* ne contiennent pas le Setup.
2. Le Setup ne possède pas de **signature Authenticode** : Windows peut afficher « Éditeur inconnu ». Comparez `Get-FileHash .\Sentinel-Setup-5.3.0-x64.exe -Algorithm SHA256` aux empreintes publiées. La [provenance signée sur GitHub](https://github.com/mathmart-AI/maintenance-AI/attestations/85302936) se vérifie également avec `gh attestation verify .\Sentinel-Setup-5.3.0-x64.exe -R mathmart-AI/maintenance-AI --source-digest 8d3fcd8a0ad687a33bc4d87bf35df1044575501d --source-ref refs/heads/main --deny-self-hosted-runners`. Ne désactivez pas SmartScreen ni l’antivirus. [Différences entre les signatures Windows](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options).
3. Fermez toute version de Sentinel déjà ouverte. Double-cliquez sur le Setup et autorisez l’installation pour le PC. Ouvrez ensuite **Sentinel Maintenance** depuis le menu Démarrer ou le Bureau. L’installation ne lance aucun nettoyage, aucune mise à jour ni optimisation.
4. Commencez par **Diagnostics → Diagnostic complet**. Autorisez la lecture administrateur si vous souhaitez continuer. Le rapport est enregistré localement, sans modification des réglages. **Lancer le bilan** sur l’accueil donne un résumé plus rapide avec l’inventaire et les indices.
5. Pour rechercher des virus, ouvrez **Sécurité → Lancer l’analyse rapide**. Dans **Mises à jour**, choisissez **Tout mettre à jour** pour le lot global, ou cochez uniquement les pilotes, paquets Windows et applications souhaités puis cliquez sur **Installer la sélection**. Vérifiez le récapitulatif et les accords avant de confirmer.
6. Pour jouer, ouvrez **Profils**, comparez les colonnes *Actuel* et *Après*, puis validez le profil voulu. Pour revenir en arrière, utilisez **Restaurer** avec le même compte.

L’application démarre avec les droits du compte courant. Les opérations sensibles présentent une confirmation puis une demande Windows si nécessaire. Une opération à la fois. Attendez la fin des écritures avant de fermer ou de redémarrer. Sur une machine de travail, respectez les stratégies et les règles de votre organisation.

> Les essais sur VM Windows Server 2025 x64 couvrent notamment les fournisseurs Windows, l’installation, l’ouverture et la désinstallation. Ils ne remplacent pas un essai du matériel, des pilotes ou des profils sur votre Windows 10 ou 11. Voir [la procédure de validation](docs/validation-windows.md).

## Tout corriger

Sur l’accueil, dans **Entretien** ou après un diagnostic, **Tout corriger** prépare un lot. Le récapitulatif présente les préférences réversibles proposées (extensions visibles, lecture automatique désactivée), que vous pouvez décocher. Une préférence déjà sauvegardée n’est jamais restaurée par ce bouton. L’analyse rapide Defender est facultative et peut mettre des éléments en quarantaine.

Après confirmation, Sentinel contrôle le redémarrage et le stockage, actualise les signatures si Defender est actif puis exécute DISM RestoreHealth et SFC Scannow si possible. Les préférences sont appliquées depuis le compte d’origine après sauvegarde, sans continuer en cas d’erreur bloquante ou de redémarrage. Vérifiez le rapport et relancez un bilan. Ce bouton ne répare pas les pannes matérielles, ne règle pas les stratégies de sécurité, ne vide ni caches ni journaux et ne remplace pas **Tout mettre à jour**.

## Diagnostics avancés

Le **diagnostic complet** réunit l’audit de sécurité avancé, le registre, les performances, les événements récents et l’état des volumes. Les quatre contrôles ciblés restent disponibles séparément. Le diagnostic ne lance ni mise à jour, ni antivirus, ni réparation.

- **Registre** : 53 valeurs de sécurité et 12 de performance. Les stratégies absentes, illisibles et hors format sont distinguées. Aucune suppression générale de clés. Le volet **Préférences du compte** permet d’afficher les extensions et de désactiver la lecture automatique, avec sauvegarde et restauration séparées.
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

**Mises à jour** lance la première recherche à l’ouverture. **Actualiser** relit l’inventaire et les catalogues sans installer. Laissez Sentinel ouvert, sans le lancer en administrateur. Vous pouvez changer de page pendant le travail ; une seule opération s’exécute à la fois.

- **Installer la sélection** : filtrez par nom ou version, cochez les lignes voulues dans **Pilotes**, **Windows** et **Applications**. Les cases restent cochées entre les onglets. **Tout sélectionner** cible les résultats admissibles du filtre courant, **Recommandés** les offres non facultatives. La case de groupe sélectionne par exemple l’audio ou le réseau.
- **Tout mettre à jour** ignore les cases et propose le lot complet admissible. **Toutes les applis** ne vise que WinGet. Annuler l’aperçu conserve les cases manuelles. Pour exclure une application, utilisez **Tout sélectionner**, décochez-la et utilisez **Installer la sélection**.
- Acceptez les licences applicables et confirmez. Sentinel ne lance pas la page des paramètres Windows Update. Les opérations sont demandées en mode silencieux, y compris les offres Windows qui *peuvent* réclamer une interaction ([ForceQuiet](https://learn.microsoft.com/en-us/windows/win32/api/wuapi/nf-wuapi-iupdateinstaller2-put_forcequiet)). Windows peut toujours demander l’UAC et un installateur tiers peut refuser le mode silencieux. Le refus de l’élévation Sentinel arrête le lot.
- Une offre non installée est signalée. Les éléments indépendants continuent si possible. Un redémarrage nécessaire suspend la suite ; aucun redémarrage n’est demandé automatiquement par Sentinel. Sans redémarrage, une nouvelle recherche suit le lot. Avec redémarrage, revenez dans **Mises à jour** après avoir redémarré.

### D’où viennent les pilotes ?

[L’agent Windows Update](https://learn.microsoft.com/en-us/windows/win32/api/wuapi/nf-wuapi-iupdatesearcher-search) utilise la source configurée sur le PC. Sentinel cherche aussi les pilotes facultatifs et compare les versions locales. Un [index complémentaire limité et vérifié](docs/pilotes.md) apporte des pilotes Intel et NVIDIA pour des références précises. Une absence d’offre ne prouve pas qu’un appareil est à jour. Il n’y a pas de promesse de couverture identique à un catalogue commercial.

Sentinel revalide les identifiants, les révisions, les licences et les conflits avant installation. Une sélection Windows devenue ambiguë est refusée. Limite de 64 paquets Windows et pilotes par lot. Les doublons, préversions, firmwares, BIOS, UEFI, changements majeurs identifiés, métadonnées insuffisantes et pilotes de date ou de version antérieure sont exclus du lot global. Vérifiez tout avertissement avant une sélection manuelle.

Avant un pilote, Sentinel demande un [point de restauration Windows](https://learn.microsoft.com/en-us/windows/win32/sr/createrestorepoint-systemrestore) vérifiable de moins de 24 heures. S’il manque, seuls les pilotes sont différés. Vérifiez la **Protection du système** dans Windows. Un point ne remplace pas une sauvegarde. L’écran et la connexion réseau peuvent être momentanément interrompus.

### Applications avec WinGet

**Applications** compare la version locale à celle proposée par [WinGet](https://learn.microsoft.com/en-us/windows/package-manager/winget/). Sentinel utilise le programme Microsoft App Installer x64 signé du compte. Il essaie aussi la source `winget` séparément si un accord manque et, sur les versions compatibles, l’affichage détaillé pour récupérer les identifiants tronqués. Une ligne ambiguë n’est pas sélectionnable. La limite d’affichage de 50 lignes de la 5.2 est supprimée.

**Installer la sélection** relit le catalogue puis cible chaque identifiant exact et sa source, avec la version proposée pour la source `winget`. Aucun passage implicite à `--all`. Une offre modifiée ou disparue est ignorée avec un message. En l’absence de WinGet, les paquets Windows restent accessibles et inversement.

Après accord explicite sur les sources configurées et les paquets du lot, Sentinel exécute [la mise à jour groupée](https://learn.microsoft.com/en-us/windows/package-manager/winget/upgrade) sans terminal. Options par défaut :

```powershell
winget upgrade --all --include-unknown --include-pinned --accept-source-agreements --accept-package-agreements --silent --disable-interactivity
```

Le lot est recalculé par WinGet à l’exécution. Décochez les versions inconnues pour éviter des réinstallations et les applications épinglées si vous voulez les conserver. Les épinglages bloquants sont respectés. Aucun `--force` ni `--allow-reboot`. Un retour global réussi ne prouve pas que chaque version a changé : actualisez et vérifiez les résultats.

### Mettre Sentinel à jour

Depuis la 5.3, **Actualiser** interroge aussi la dernière publication stable du [dépôt officiel](https://github.com/mathmart-AI/maintenance-AI/releases/latest). Aucune liste de matériels ou d’applications n’est transmise à GitHub. Si une version plus récente est disponible, **Télécharger le Setup** vérifie de nouveau le nom, l’URL, la taille et l’empreinte SHA-256 fournie par GitHub. Le téléchargement est conservé dans **Téléchargements**, sans écrasement ni exécution automatique. Fermez Sentinel puis lancez ce Setup. Ce contrôle d’intégrité ne remplace pas une signature Authenticode.

Pour passer de la 5.2 à la 5.3, téléchargez le Setup depuis GitHub et installez-le par-dessus la version fermée. Il n’est pas nécessaire de désinstaller ni d’effacer les rapports.

## Sécurité

**Vérifier la protection** lit les états disponibles. **Audit avancé** ajoute des lectures administrateur pour le TPM, la protection BitLocker du volume Windows, Credential Guard, l’intégrité mémoire et la configuration du Bureau à distance. Le contrôle ne lit pas les clés de récupération. Certains fournisseurs sont absents selon l’édition de Windows et le matériel.

**Analyse rapide** et **Analyse complète** utilisent [Microsoft Defender](https://learn.microsoft.com/en-us/defender-endpoint/command-line-arguments-microsoft-defender-antivirus). Sentinel vérifie le mode actif et la signature Microsoft de l’outil, tente une mise à jour des définitions puis lance l’analyse. En cas de définitions non actualisées, consultez l’avertissement. Defender peut traiter ou mettre en quarantaine des éléments selon vos règles. Une analyse complète peut durer plusieurs heures.

Un résultat sans menace active nécessite à la fois un retour réussi, une nouvelle date de fin cohérente pour l’analyse demandée et une liste de menaces lisible sans élément actif. Vérifiez aussi l’historique de protection de Windows. Aucune analyse ne prouve l’absence de tout logiciel malveillant. Si Defender est passif, utilisez votre antivirus actif.

## Optimisation et entretien

Dans **Profils**, **Relire les réglages** actualise aussi la charge mémoire, les cinq premiers groupes de processus par nom et les entrées de démarrage. La mémoire partagée peut apparaître plusieurs fois. Sentinel ne ferme pas ces programmes et ne désactive pas automatiquement leur lancement.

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

Dans **Entretien**, estimez d’abord l’espace récupérable et décochez les catégories à conserver. Fermez les navigateurs avant de confirmer. Le nettoyage est définitif, sans corbeille. Il vise les fichiers d’au moins sept jours dans `%LOCALAPPDATA%\Temp` et dans les dossiers `Cache\Cache_Data` des profils par défaut Chrome et Edge. L’estimation est plafonnée à 100 000 fichiers. Les fichiers modifiés, liés, occupés ou inaccessibles sont ignorés lorsque le contrôle échoue. Aucun balayage général du registre, du dossier Téléchargements, des mots de passe ni des cookies.

- **Vérifier le volume** demande [CHKDSK](https://learn.microsoft.com/fr-fr/windows-server/administration/windows-commands/chkdsk) sans option de réparation. **Vérifier sans réparer** lance DISM ScanHealth et SFC VerifyOnly. **Réparer Windows** utilise DISM RestoreHealth puis SFC Scannow si possible.
- **Analyser les composants** demande à DISM si un nettoyage est recommandé. La suppression des composants remplacés reste une action séparée et irréversible : [elle n’attend pas les 30 jours habituels](https://learn.microsoft.com/en-us/windows-hardware/manufacture/desktop/clean-up-the-winsxs-folder). L’application n’utilise pas `/ResetBase`.
- **Analyser la fragmentation** mesure les volumes compatibles. **Optimiser le disque** laisse [Windows choisir l’opération adaptée](https://learn.microsoft.com/fr-fr/windows-server/administration/windows-commands/defrag) au volume système après les contrôles de santé. **Gérer le démarrage** ouvre les paramètres Windows.

## Historique et désinstallation

**Historique → Ouvrir le dossier** ou **Win + R** puis `%LOCALAPPDATA%\SentinelMaintenance`. Le dossier conserve jusqu’à 30 bilans `bilan-*.json` et 30 traces `operation-*.log`. La trace commence au lancement de l’opération et note les étapes ; sans ligne de fin, la fin n’est pas confirmée. L’estimation de nettoyage, la préparation des corrections et la lecture de profil ne sont pas archivées. Les rapports 5.1 restent lisibles.

Le bilan de recherche détaille jusqu’à 100 offres, les motifs d’exclusion, les échecs récents de Windows Update et jusqu’à 32 périphériques à vérifier. Les rapports peuvent contenir des noms de logiciels, de matériels et de menaces. Ils n’incluent ni les identifiants Plug-and-Play bruts ni la sortie brute de WinGet. Relisez-les avant partage. Les [journaux détaillés de WinGet](https://learn.microsoft.com/en-us/windows/package-manager/winget/troubleshooting) restent dans `%LOCALAPPDATA%\Packages\Microsoft.DesktopAppInstaller_8wekyb3d8bbwe\LocalState\DiagOutputDir`.

Pour annuler les réglages, restaurez d’abord les **Profils** et les **Préférences du compte** depuis l’audit du registre, avec chaque compte concerné. Fermez Sentinel puis retirez-le dans **Paramètres → Applications**. Les données de chaque compte et les modifications de Windows restent en place. La désinstallation ne retire pas les pilotes ou mises à jour déjà installés.

## Compiler et tester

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

- `Lancer-Maintenance.bat` ouvre la v5 installée. Sans v5, il donne les instructions et s’arrête.
- [La v4.2 PowerShell et Node.js](docs/SENTINEL-v4.md) reste indépendante à la racine avec son propre lanceur `Lancer-Maintenance-v4.bat`.
- La v5 couvre les fonctions décrites ci-dessus. Les commandes automatisées en lot, les gestionnaires de paquets tiers, les remédiations de sécurité AutoFix, l’audit IOC détaillé, les réinitialisations réseau et les exports HTML/Prometheus de la v4 n’ont pas été repris à l’identique. N’exécutez pas deux moteurs de maintenance simultanément. Si un profil v4 est actif, restaurez-le depuis la v4 avant la première application d’un profil v5.
