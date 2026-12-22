# Sentinel Maintenance 5.2

**[Télécharger le Setup Windows x64 (.exe)](https://github.com/mathmart-AI/maintenance-AI/releases/download/v5.2.0/Sentinel-Setup-5.2.0-x64.exe)** · [ZIP avec le même installateur](https://github.com/mathmart-AI/maintenance-AI/releases/download/v5.2.0/Sentinel-5.2.0-Windows-x64.zip) · [Empreintes SHA-256](https://github.com/mathmart-AI/maintenance-AI/releases/download/v5.2.0/SHA256SUMS.txt) · [Dernière version](https://github.com/mathmart-AI/maintenance-AI/releases/latest)

Application de maintenance en français pour **Windows 10 et 11 x64 (Intel ou AMD)**. L’interface et le moteur sont écrits en Rust. Pas de serveur local, de navigateur intégré, de Node.js ni de script PowerShell à installer pour utiliser la v5.

## Sur le PC Windows

1. Téléchargez **Sentinel-Setup-5.2.0-x64.exe** via le lien ci-dessus, sans compte GitHub. Ce fichier suffit pour installer Sentinel. Si vous choisissez le ZIP de la [version v5.2.0](https://github.com/mathmart-AI/maintenance-AI/releases/tag/v5.2.0), extrayez-le d’abord. Les archives *Source code* et *Code → Download ZIP* ne contiennent pas le Setup.
2. Le Setup ne possède pas de **signature Authenticode** : Windows peut afficher « Éditeur inconnu ». Comparez `Get-FileHash .\Sentinel-Setup-5.2.0-x64.exe -Algorithm SHA256` aux empreintes publiées. La [provenance signée sur GitHub](https://github.com/mathmart-AI/maintenance-AI/attestations/85253765) se vérifie également avec `gh attestation verify .\Sentinel-Setup-5.2.0-x64.exe -R mathmart-AI/maintenance-AI --source-digest 9e872525867bd954422d93c019985c9a403b91d7 --deny-self-hosted-runners`. Ne désactivez pas SmartScreen ni l’antivirus. [Différences entre les signatures Windows](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options).
3. Si la 5.1 est ouverte, fermez-la. Double-cliquez sur le fichier et autorisez l’installation pour le PC. Ouvrez ensuite **Sentinel Maintenance** depuis le menu Démarrer ou le Bureau. L’installation ne lance aucun nettoyage, aucune mise à jour ni optimisation.
4. Commencez par **Diagnostics → Diagnostic complet**. Autorisez la lecture administrateur si vous souhaitez continuer. Le rapport est enregistré localement, sans modification des réglages. **Lancer le bilan** sur l’accueil donne un résumé plus rapide avec l’inventaire et les indices.
5. Pour rechercher des virus, ouvrez **Sécurité → Lancer l’analyse rapide**. Pour les pilotes, le système et les applications, ouvrez **Mises à jour → Actualiser → Tout mettre à jour**. Vérifiez le récapitulatif et les accords, puis confirmez.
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

**Mises à jour** lance la première recherche à l’ouverture. **Actualiser** la relance sans installer. **Tout mettre à jour** propose un lot complet, indépendant des cases de sélection manuelle. Après le récapitulatif et votre accord, Sentinel enchaîne les installations compatibles ; Windows ou un installateur peut encore demander une autorisation. Ne lancez pas Sentinel en tant qu’administrateur : laissez-le demander lui-même l’élévation.

- **Pilotes et Windows** : [l’agent Windows Update](https://learn.microsoft.com/en-us/windows/win32/api/wuapi/nf-wuapi-iupdatesearcher-search) utilise la source configurée sur le PC. Tous les pilotes ne sont pas distribués via ce catalogue. Sentinel ne télécharge pas d’exécutables sur les sites des constructeurs.
- **Tous les pilotes** ajoute aussi les pilotes facultatifs admissibles. **Recommandés** et **Tout sélectionner** ciblent l’onglet affiché. **Effacer** vide la sélection manuelle ; **Installer la sélection** ne lance pas WinGet. Limite de 64 paquets Windows par lot.
- Les pilotes dont la date est antérieure à celle d’un pilote local associé restent manuels. [Le pilote choisi par Windows n’est pas toujours le plus récent](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/how-windows-selects-a-driver-for-a-device). Les conflits, préversions, firmwares, BIOS, UEFI, changements majeurs de Windows identifiés, paquets interactifs et métadonnées insuffisantes sont écartés du lot. Les filtres dépendent des données du catalogue.
- Après accord sur les licences, seconde recherche et comparaison des identifiants, révisions et métadonnées. Une sélection obsolète ou ambiguë est refusée. Pour un pilote, Sentinel demande un [point de restauration Windows](https://learn.microsoft.com/en-us/windows/win32/sr/createrestorepoint-systemrestore) vérifiable datant de moins de 24 heures. S’il manque, **Tout mettre à jour** reporte les pilotes ; une sélection manuelle contenant des pilotes est bloquée en entier. Un point ne remplace pas une sauvegarde.
- Téléchargement et installation des paquets Windows un par un. En cas d’échec ou de redémarrage nécessaire, les étapes restantes sont différées. Les installations terminées ne sont pas annulées. Sentinel ne demande pas de redémarrage automatique. Après redémarrage, refaites une recherche.

### Applications avec WinGet

L’onglet **Applications** affiche un aperçu et permet d’agir séparément, même lorsque Windows Update est indisponible. Sentinel recherche [WinGet](https://learn.microsoft.com/en-us/windows/package-manager/winget/) via le paquet Microsoft App Installer x64 du compte et vérifie sa signature. Les mises à jour Windows restent accessibles si WinGet est absent. Si la liste est vide car une source exige un accord, Sentinel tente un aperçu de la seule source `winget`, sans accepter les conditions. L’aperçu limité à 50 lignes n’est pas un filtre d’installation.

Après accord explicite sur les sources configurées et les paquets du lot, Sentinel exécute [la mise à jour groupée](https://learn.microsoft.com/en-us/windows/package-manager/winget/upgrade) sans terminal. Options par défaut :

```powershell
winget upgrade --all --include-unknown --include-pinned --accept-source-agreements --accept-package-agreements --silent --disable-interactivity
```

Le lot est recalculé par WinGet à l’exécution. Décochez les versions inconnues pour éviter des réinstallations et les applications épinglées si vous voulez les conserver. Les épinglages bloquants sont respectés. Aucun `--force` ni `--allow-reboot`. Un retour global réussi ne prouve pas que chaque version a changé : actualisez et vérifiez les résultats.

## Sécurité

**Vérifier la protection** lit les états disponibles. **Audit avancé** ajoute des lectures administrateur pour le TPM, la protection BitLocker du volume Windows, Credential Guard, l’intégrité mémoire et la configuration du Bureau à distance. Le contrôle ne lit pas les clés de récupération. Certains fournisseurs sont absents selon l’édition de Windows et le matériel.

**Analyse rapide** et **Analyse complète** utilisent [Microsoft Defender](https://learn.microsoft.com/en-us/defender-endpoint/command-line-arguments-microsoft-defender-antivirus). Sentinel vérifie le mode actif et la signature Microsoft de l’outil, tente une mise à jour des définitions puis lance l’analyse. En cas de définitions non actualisées, consultez l’avertissement. Defender peut traiter ou mettre en quarantaine des éléments selon vos règles. Une analyse complète peut durer plusieurs heures.

Un résultat sans menace active nécessite à la fois un retour réussi, une nouvelle date de fin cohérente pour l’analyse demandée et une liste de menaces lisible sans élément actif. Vérifiez aussi l’historique de protection de Windows. Aucune analyse ne prouve l’absence de tout logiciel malveillant. Si Defender est passif, utilisez votre antivirus actif.

## Optimisation et entretien

| Profil | Changements demandés |
| --- | --- |
| Jeu | Mode Jeu activé, capture Xbox et Game DVR désactivés. Plan haute performance seulement sur PC fixe alimenté et compatible. |
| Jeu + capture | Même mode Jeu et même règle d’alimentation. Conserve les préférences de capture d’origine. |
| Équilibré | Réglages d’interface et de capture d’origine, plan équilibré si disponible. |
| Autonomie | Capture et transparence désactivées. Économie d’énergie, sinon plan équilibré s’il existe. |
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
