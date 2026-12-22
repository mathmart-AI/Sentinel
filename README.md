# Sentinel Maintenance 5.1

**[Télécharger le Setup Windows x64 (.exe)](https://github.com/mathmart-AI/maintenance-AI/releases/download/v5.1.0/Sentinel-Setup-5.1.0-x64.exe)** · [ZIP avec le même installateur](https://github.com/mathmart-AI/maintenance-AI/releases/download/v5.1.0/Sentinel-5.1.0-Windows-x64.zip) · [Empreintes SHA-256](https://github.com/mathmart-AI/maintenance-AI/releases/download/v5.1.0/SHA256SUMS.txt) · [Dernière version](https://github.com/mathmart-AI/maintenance-AI/releases/latest)

Application de maintenance en français pour **Windows 10 et 11 x64 (Intel ou AMD)**. L’interface et le moteur sont écrits en Rust. Pas de serveur local, de navigateur intégré, de Node.js ni de script PowerShell à installer pour utiliser la v5.

## Sur le PC Windows

1. Téléchargez **Sentinel-Setup-5.1.0-x64.exe** via le lien ci-dessus, sans compte GitHub. Ce fichier suffit pour installer Sentinel. Si vous choisissez le ZIP de la [version v5.1.0](https://github.com/mathmart-AI/maintenance-AI/releases/tag/v5.1.0), extrayez-le d’abord. Les archives *Source code* et *Code → Download ZIP* ne contiennent pas le Setup.
2. L’installateur **n’est pas signé**. Depuis le dossier du fichier, utilisez PowerShell : `Get-FileHash .\Sentinel-Setup-5.1.0-x64.exe -Algorithm SHA256`. Comparez le résultat à l’empreinte publiée pour le fichier `.exe`. L’empreinte vérifie le contenu, pas l’identité de l’éditeur. N’exécutez pas un fichier d’origine incertaine et ne désactivez aucune protection Windows.
3. Double-cliquez sur le fichier et autorisez l’installation pour le PC. Ouvrez ensuite **Sentinel Maintenance** depuis le menu Démarrer ou le Bureau. L’installation ne lance aucun nettoyage, aucune mise à jour ni optimisation.
4. Commencez par **Diagnostics → Diagnostic complet**. Autorisez la lecture administrateur si vous souhaitez continuer. Le rapport est enregistré localement, sans modification des réglages. **Lancer le bilan** sur l’accueil donne un résumé plus rapide avec l’inventaire et les indices.
5. Pour chercher des virus, ouvrez **Sécurité → Lancer l’analyse rapide**. Pour les pilotes, ouvrez **Mises à jour → Rechercher en ligne**. Ces opérations sont distinctes du diagnostic.
6. Pour jouer, ouvrez **Profils**, comparez les colonnes *Actuel* et *Après*, puis validez le profil voulu. Pour revenir en arrière, utilisez **Restaurer** avec le même compte.

L’application démarre avec les droits du compte courant. Les opérations sensibles présentent une confirmation puis une demande Windows si nécessaire. Une opération à la fois. Attendez la fin des écritures avant de fermer ou de redémarrer. Sur une machine de travail, respectez les stratégies et les règles de votre organisation.

> Les essais sur VM Windows Server 2025 x64 couvrent notamment les fournisseurs Windows, l’installation, l’ouverture et la désinstallation. Ils ne remplacent pas un essai du matériel, des pilotes ou des profils sur votre Windows 10 ou 11. Voir [la procédure de validation](docs/validation-windows.md).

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

**Mises à jour** utilise [l’agent Windows Update](https://learn.microsoft.com/en-us/windows/win32/api/wuapi/nf-wuapi-iupdatesearcher-search) et la source configurée sur le PC, y compris si elle est gérée par l’entreprise. Consultez les deux onglets avant de confirmer. L’inventaire fonctionne aussi quand la recherche en ligne échoue.

- Aucune mise à jour n’est cochée au départ. **Recommandés** ajoute les propositions éligibles de l’onglet affiché. La sélection des autres onglets reste visible dans le récapitulatif. **Effacer** vide toute la sélection. Limite de 64 paquets par lot.
- Les pilotes facultatifs et ceux portant une date antérieure à un pilote local associé restent à sélectionner manuellement. [Le pilote choisi par Windows n’est pas forcément le plus récent](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/how-windows-selects-a-driver-for-a-device). La date est un avertissement, pas une comparaison universelle des versions.
- Les préversions, firmwares, BIOS, UEFI et changements majeurs de Windows identifiés, les paquets interactifs et les métadonnées insuffisantes sont écartés. Ces filtres dépendent des données du catalogue. Pour les matériels reconnus, **Matériel** propose aussi les pages officielles [NVIDIA](https://www.nvidia.com/fr-fr/drivers/), [AMD](https://www.amd.com/fr/support/download/drivers.html) ou [Intel](https://www.intel.fr/content/www/fr/fr/support/detect.html). Les liens ne transmettent pas les identifiants matériels. Vérifiez aussi l’assistance du fabricant du PC.
- Après accord explicite sur les licences éventuelles, Sentinel recherche de nouveau les paquets et compare les identifiants, révisions et métadonnées. Une sélection obsolète, ambiguë ou en conflit est refusée.
- Si le lot contient un pilote, l’application demande un [point de restauration Windows](https://learn.microsoft.com/en-us/windows/win32/sr/createrestorepoint-systemrestore) et exige un point vérifiable datant de moins de 24 heures. Windows peut réutiliser un point récent. Si le contrôle échoue, tout le lot est bloqué. Vérifiez la protection du système ou sélectionnez uniquement les mises à jour logicielles. Ce point ne remplace pas une sauvegarde de vos fichiers.
- Téléchargement et installation un par un. En cas d’échec ou de redémarrage requis, les autres paquets sont différés. Les installations déjà terminées ne sont pas annulées. Sentinel ne déclenche aucun redémarrage. Après redémarrage, refaites une recherche.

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

Les 30 derniers rapports JSON sont propres au compte, dans `%LOCALAPPDATA%\SentinelMaintenance`. L’estimation et la lecture de profil ne sont pas archivées. Les rapports peuvent contenir des noms de logiciels, de matériels et de menaces, mais pas la liste des chemins à supprimer, l’identifiant machine du journal de profil ni les identifiants Plug-and-Play. Relisez le texte avant de le partager.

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

Si `makensis` n’est pas détecté, ajoutez `--nsis "C:\Program Files (x86)\NSIS\makensis.exe"`. L’option `--verify` exige `7z` ou `7zz` dans le PATH. La recette construit l’application, génère les licences, crée l’installateur, vérifie son contenu si demandé et écrit `dist/SHA256SUMS.txt`.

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
