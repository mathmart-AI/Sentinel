# Windows Maintenance v4.2 « Sentinel »

Cette page documente la version PowerShell, indépendante de [Sentinel 5 en Rust](../README.md). Elle combine diagnostics, maintenance contrôlée, audit de sécurité, score de santé et rapports HTML/JSON/Prometheus. Exécutez les commandes depuis la racine.

Voir aussi [l’architecture](ARCHITECTURE.md) et [la recette Windows](VALIDATION.md).

## Points forts

- Quatre scores indépendants : Sécurité, Fiabilité, Stockage et Performance.
- Profils Full, Quick, Security, Gaming et Custom, plus un vrai mode `-DryRun`.
- Contrôles DISM/SFC, SMART, espace disque, batterie, journaux système, pression mémoire et services critiques.
- Audit Defender, pare-feu, administrateurs locaux, tâches planifiées, IOC, historique des menaces, RDP, partages SMB et mini-baseline CIS-like.
- Mises à jour Windows et gestionnaires de paquets avec vérification des codes de sortie.
- Nettoyage prudent avec âge minimum, chemins protégés, refus des jonctions/liens et mesure réelle de l’espace libéré.
- Profil Gaming réversible : audit, sauvegarde, optimisation ciblée et restauration.
- Rapports corrélés par Run ID, historique atomique, métriques Prometheus et dashboard temps réel.
- Dashboard limité à `127.0.0.1`, protégé par un jeton aléatoire et une politique d’origine stricte.

La baseline CIS-like est un indicateur d’hygiène, pas une certification CIS officielle.

## Structure

```text
maintenance-AI/
├── Windows-Maintenance-v4.ps1
├── Lancer-Maintenance-v4.bat
├── config.example.json
├── fix_bom.py
├── docs/
│   ├── ARCHITECTURE.md
│   └── VALIDATION.md
├── tests/
│   ├── Invoke-StaticValidation.ps1
│   ├── Invoke-CoreSelfTest.ps1
│   ├── Invoke-CleanupSelfTest.ps1
│   └── Invoke-GamingSelfTest.ps1
├── Modules/
│   ├── Core.psm1
│   ├── HealthChecks.psm1
│   ├── Security.psm1
│   ├── Performance.psm1
│   ├── Gaming.psm1
│   ├── Network.psm1
│   ├── Cleanup.psm1
│   ├── Updates.psm1
│   └── Reporting.psm1
└── web/
    ├── server.js
    ├── lib/                         # Profils, options et flux PowerShell
    ├── scripts/check.js
    ├── test/                        # Tests JavaScript et HTTP/WebSocket
    ├── package.json
    └── public/                      # app.js, console-view.js, HTML/CSS
```

## Démarrage

### Dashboard local

Depuis la racine du dépôt, installer une première fois les dépendances du dashboard avec Node.js/npm :

```powershell
cd .\web
npm ci
cd ..
```

Sous Windows, double-cliquer ensuite sur `Lancer-Maintenance-v4.bat`. Le lanceur :

- demande l’élévation administrateur ;
- exige l’empreinte SHA-256 officielle épinglée du binaire Node.js et contrôle aussi sa signature Authenticode ;
- utilise la version LTS prise en charge Node.js 24.18.0 plutôt qu’une branche en fin de vie ;
- démarre le serveur uniquement sur `127.0.0.1:3847` ;
- génère un jeton temporaire de 256 bits ;
- ouvre le navigateur après que le serveur est prêt.

Ne partagez pas l’URL contenant le paramètre `token`. Le jeton n’est valable que pour la session du serveur.

Pour un lancement manuel du dashboard :

```powershell
cd .\web
npm ci
npm start
```

Le serveur affiche alors l’URL locale authentifiée à ouvrir.

### PowerShell direct

```powershell
# Maintenance complète
.\Windows-Maintenance-v4.ps1 -Profile Full

# Rapide : sans mises à jour ni défragmentation
.\Windows-Maintenance-v4.ps1 -Profile Quick

# Audit de sécurité uniquement, sans remédiation
.\Windows-Maintenance-v4.ps1 -Profile Security

# Audit Gaming en lecture seule
.\Windows-Maintenance-v4.ps1 -Profile Gaming

# Optimisation Gaming avec sauvegarde préalable
.\Windows-Maintenance-v4.ps1 -Profile Gaming -GamingMode Enable

# Restauration de la dernière optimisation Gaming
.\Windows-Maintenance-v4.ps1 -Profile Gaming -GamingMode Restore

# Audit complet sans modification de maintenance
.\Windows-Maintenance-v4.ps1 -Profile Full -DryRun

# Profil piloté par sections.* dans config.json
.\Windows-Maintenance-v4.ps1 -Profile Custom -ConfigFile .\config.json

# Remédiations de sécurité avec sauvegarde préalable
.\Windows-Maintenance-v4.ps1 -Profile Security -AutoFix
```

PowerShell doit être exécuté en administrateur. `DryRun` conserve les écritures nécessaires aux logs, au verrou et aux rapports, mais n’applique pas les opérations de maintenance. DISM utilise `/CheckHealth` et SFC `/verifyonly` dans ce mode.

## Profils

| Profil | Comportement |
|---|---|
| `Full` | Toutes les sections de maintenance générale ; Gaming reste séparé |
| `Quick` | Full sans mises à jour ni défragmentation/TRIM |
| `Security` | Audits de sécurité uniquement |
| `Gaming` | Audit, optimisation réversible ou restauration des réglages Gaming |
| `Custom` | Sections choisies via `sections.*` dans la configuration |
| Dashboard « Dry Run » | Équivaut à `Full -DryRun` |

Les switches `-SkipUpdates`, `-SkipDefrag`, `-SkipNetworkReset`, `-SkipBrowserCache`, `-SkipCis` et `-SkipIoc` restent prioritaires.

## Profil Gaming réversible

Le mode `Audit`, utilisé par défaut, contrôle Game Mode, Game DVR, le plan d’alimentation, HAGS, VBS/Memory Integrity, les overlays connus, les services Xbox et Delivery Optimization. Il ne modifie rien.

Le mode `Enable` applique uniquement les réglages ciblés suivants :

- activation de Game Mode ;
- désactivation réversible de Game DVR et de l’enregistrement en arrière-plan ;
- plan High Performance uniquement lorsque le matériel est identifié comme desktop ;
- limitation de Delivery Optimization uniquement si une valeur positive est configurée.

Avant la première écriture, Sentinel crée et relit une sauvegarde sous `C:\MaintenanceLogs\GamingBackups\`. Si une écriture ou sa vérification échoue, les changements déjà appliqués sont annulés immédiatement.

Le mode `Restore` choisit la sauvegarde non restaurée la plus récente. Il vérifie le schéma, l’ordinateur, le SID utilisateur, les types, le GUID du plan d’alimentation, une allowlist fixe de valeurs registre et l’absence de jonction/lien dans le chemin. Une sauvegarde précise, générée par Sentinel et située directement dans `GamingBackups`, peut aussi être fournie :

```powershell
.\Windows-Maintenance-v4.ps1 -Profile Gaming -GamingMode Restore `
    -GamingBackupFile C:\MaintenanceLogs\GamingBackups\gaming_backup_20260721_120000_000_0123456789abcdef0123456789abcdef.json
```

Sentinel ne modifie jamais automatiquement Defender, le pare-feu, VBS/Memory Integrity, HAGS, Secure Boot, TPM, les services Xbox, le fichier d’échange, les caches shaders ou les réglages BCDEdit/timer. `-DryRun` prévisualise Enable/Restore sans écrire de sauvegarde ni de réglage. Lors d’une restauration, Sentinel retire ses valeurs si elles étaient initialement absentes, mais conserve volontairement une éventuelle clé registre devenue vide afin de ne jamais effacer une valeur créée en concurrence par une autre application.

## Sécurité des remédiations

`-AutoFix` peut réactiver les profils pare-feu et certaines protections Defender, puis corriger UAC, NLA, AutoRun, LLMNR et SMBv1. Avant toute remédiation, Sentinel :

1. sauvegarde les réglages concernés dans `security-backup_<timestamp>.json` ;
2. tente un point de restauration si `security.createRestorePointBeforeAutoFix` vaut `true` ;
3. bloque les remédiations si la sauvegarde échoue.

Le contournement `security.allowAutoFixWithoutBackup` existe, mais reste désactivé par défaut.

Les opérations à risque ou très contextuelles sont également opt-in :

- vidage de la corbeille ;
- installation automatique de PSWindowsUpdate ;
- mises à jour de pilotes ;
- mises à jour globales pip/npm ;
- flush des working sets RAM via `-ForceRAMFlush`.

Le reset réseau n’est lancé qu’après diagnostic et est ignoré par défaut en session RDP. Une sauvegarde réseau est écrite avant son exécution.

## Score de santé

Le score global est une moyenne pondérée :

| Dimension | Poids |
|---|---:|
| Sécurité | 35 % |
| Fiabilité | 25 % |
| Stockage | 20 % |
| Performance | 20 % |

Chaque finding pénalise uniquement sa dimension : Critical −25, High −15, Medium −7, Low −3, Info 0. Les findings identiques sont dédupliqués avant calcul.

## Configuration

Copier `config.example.json` vers `config.json`, puis utiliser `-ConfigFile`. Les valeurs de ligne de commande gagnent sur la configuration générale. Les clés `sections.*` pilotent uniquement le profil Custom.

Les défauts importants sont volontairement prudents :

```json
{
  "cleanup": {
    "emptyRecycleBin": false,
    "includeDiagnosticArtifacts": false,
    "allowCustomPathsOutsideUserProfile": false
  },
  "security": {
    "createRestorePointBeforeAutoFix": true,
    "allowAutoFixWithoutBackup": false
  },
  "gaming": {
    "enableGameMode": true,
    "disableGameDvr": true,
    "setHighPerformancePowerPlan": true,
    "allowHighPerformanceOnLaptop": false,
    "deliveryOptimizationBackgroundLimitKbps": 0
  },
  "updates": {
    "includeDrivers": false,
    "installPSWindowsUpdateIfMissing": false,
    "updateDeveloperToolchains": false
  }
}
```

Les chemins personnalisés de nettoyage sont refusés dans Windows, Program Files, ProgramData, à la racine d’un volume ou dans le profil d’un autre utilisateur. La racine et chaque cible sont revérifiées avant suppression ; les jonctions/liens symboliques ne sont jamais parcourus et tout échec remonte le résultat en avertissement. Une limite Delivery Optimization positive est saisie en Kbit/s puis arrondie vers le haut dans l’unité KB/s attendue par Windows.

## Rapports

Par défaut, les artefacts sont écrits dans `C:\MaintenanceLogs\` :

```text
maintenance_<timestamp>.log
rapport_<timestamp>.html
rapport_<timestamp>.json
metrics_<timestamp>.prom
history.json
security-backup_<timestamp>.json
net-backup-<timestamp>.txt
GamingBackups\gaming_backup_<timestamp>_<id>.json
.maintenance.lock
```

Le JSON contient le statut final, le code de sortie, le Run ID, les scores, findings, métriques et chemins des rapports. Le HTML encode les données dynamiques et applique une Content Security Policy. Les métriques Prometheus incluent notamment :

```text
maintenance_health_score
maintenance_category_score
maintenance_duration_seconds
maintenance_findings_total
maintenance_findings_by_severity
maintenance_space_freed_bytes
maintenance_result_count
maintenance_run_success
maintenance_run_partial
maintenance_run_timed_out
maintenance_run_exit_code
```

## Validation

Après toute modification PowerShell :

```powershell
python .\fix_bom.py
powershell -ExecutionPolicy Bypass -File .\tests\Invoke-StaticValidation.ps1
powershell -ExecutionPolicy Bypass -File .\tests\Invoke-CoreSelfTest.ps1
powershell -ExecutionPolicy Bypass -File .\tests\Invoke-CleanupSelfTest.ps1
powershell -ExecutionPolicy Bypass -File .\tests\Invoke-GamingSelfTest.ps1

cd .\web
npm run check
npm test
npm run audit
```

Les tests JavaScript utilisent le runner intégré de Node.js. Ils couvrent les profils, les options, les flux UTF-8, le journal et l’authentification HTTP/WebSocket, sans lancer de maintenance Windows. `npm run check` vérifie tous les fichiers JavaScript hors dépendances.

Tous les fichiers `.ps1` et `.psm1` doivent rester en UTF-8 avec BOM et CRLF pour Windows PowerShell 5.1. La sortie JSON/Prometheus reste volontairement en UTF-8 sans BOM.

## Prérequis et limites

- Windows 10/11 avec droits administrateur.
- Windows PowerShell 5.1 minimum ; PowerShell 7 est également supporté.
- Node.js 24 LTS et les dépendances `express`/`ws` pour le dashboard (le lanceur peut télécharger et vérifier le binaire x64 officiel).
- PSWindowsUpdate, winget, Chocolatey, Scoop, Python ou npm uniquement pour leurs sections respectives.

Le délai global est vérifié entre les étapes. Une commande native déjà lancée, comme DISM, SFC ou un gestionnaire de paquets, peut terminer avant que le dépassement soit pris en compte.
