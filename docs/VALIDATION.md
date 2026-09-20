# Recette Windows — Sentinel Maintenance v4.2

Ce document décrit le smoke test à exécuter sur un PC Windows de test avant distribution. Utiliser de préférence une VM ou une machine restaurable pour les essais Full et AutoFix.

## 1. Validation statique

Dans une console PowerShell :

```powershell
cd <chemin>\maintenance-AI
python .\fix_bom.py
powershell -ExecutionPolicy Bypass -File .\tests\Invoke-StaticValidation.ps1
powershell -ExecutionPolicy Bypass -File .\tests\Invoke-CoreSelfTest.ps1
powershell -ExecutionPolicy Bypass -File .\tests\Invoke-CleanupSelfTest.ps1
powershell -ExecutionPolicy Bypass -File .\tests\Invoke-GamingSelfTest.ps1

cd .\web
npm ci
npm run check
npm test
npm run audit
```

Résultat attendu :

- aucun parse error PowerShell ;
- tests fonctionnels du cœur, du nettoyage et du profil Gaming réussis ;
- tous les scripts en UTF-8 BOM ;
- aucune vulnérabilité npm connue ;
- `config.example.json` valide ;
- syntaxe de tous les fichiers JavaScript valide ;
- tests JavaScript et intégration HTTP/WebSocket réussis sans maintenance réelle.

## 2. Test DryRun

Depuis une console administrateur :

```powershell
cd <chemin>\maintenance-AI
powershell -NoProfile -ExecutionPolicy Bypass -File .\Windows-Maintenance-v4.ps1 -Profile Full -DryRun -SkipNetworkReset
```

Vérifier que :

- DISM utilise uniquement `/CheckHealth` ;
- SFC utilise `/verifyonly` ;
- aucun service n’est démarré ;
- aucun cache, fichier, volume ou gestionnaire de paquets n’est modifié ;
- les opérations mutantes sont marquées `SKIP` ou simulées ;
- les logs et rapports sont créés dans `C:\MaintenanceLogs\` ;
- le JSON final contient `runId`, `status`, `exitCode`, `scores` et `reportPaths`.

```powershell
$report = Get-ChildItem C:\MaintenanceLogs\rapport_*.json |
    Sort-Object LastWriteTime -Descending |
    Select-Object -First 1
$data = Get-Content $report.FullName -Raw | ConvertFrom-Json
$data | Select-Object runId, status, exitCode, success, partial, timedOut, globalScore
```

## 3. Test du dashboard

Lancer `Lancer-Maintenance-v4.bat`.

Vérifier que :

- l’élévation UAC est demandée ;
- la version affichée par `web\node.exe --version` est `v24.18.0` ;
- Node.js est accepté uniquement si son SHA-256 correspond à l’empreinte officielle épinglée ; la signature Authenticode est également contrôlée ;
- le serveur écoute sur `127.0.0.1:3847`, jamais sur toutes les interfaces ;
- l’URL ouverte contient un jeton hexadécimal de 64 caractères ;
- `http://127.0.0.1:3847/api/profiles` sans jeton retourne 403 ;
- le profil Dry Run progresse par étapes et termine avec un rapport corrélé ;
- une reconnexion de la page reprend le run actif sans lancer une seconde maintenance ;
- un échec ou un arrêt n’affiche jamais un score de 100 fictif.

Commande utile :

```powershell
Get-NetTCPConnection -LocalPort 3847 |
    Select-Object LocalAddress, LocalPort, State, OwningProcess
```

`LocalAddress` doit être `127.0.0.1`.

## 4. Test Quick

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\Windows-Maintenance-v4.ps1 -Profile Quick -SkipNetworkReset
```

Vérifier :

- espace disque, SMART, batterie, journaux, pression mémoire et sécurité exécutés ;
- mises à jour et défragmentation ignorées ;
- nettoyage limité aux éléments plus anciens que les seuils ;
- corbeille et artefacts de diagnostic conservés par défaut ;
- score pénalisé dans la bonne dimension, sans doublons.

## 5. Test Security et AutoFix

Commencer par l’audit seul :

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\Windows-Maintenance-v4.ps1 -Profile Security
```

Contrôler les résultats Defender, pare-feu, administrateurs, tâches planifiées, IOC, menaces, SMB, RDP et CIS-like.

Sur une machine restaurable uniquement :

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\Windows-Maintenance-v4.ps1 -Profile Security -AutoFix
```

Vérifier que :

- `security-backup_*.json` est créé avant la première remédiation ;
- un échec de sauvegarde bloque AutoFix ;
- chaque correction est revérifiée et apparaît dans `metrics.Remediations` ;
- les anomalies corrigées ne continuent pas à pénaliser le score ;
- UAC/SMBv1 indiquent le besoin éventuel de redémarrage.

Ne pas activer `security.allowAutoFixWithoutBackup` pendant la recette normale.

## 6. Test du profil Gaming réversible

Effectuer ce test sur une VM ou un PC restaurable. Relever d’abord l’état initial :

```powershell
$gameBar = 'HKCU:\Software\Microsoft\GameBar'
$gameConfig = 'HKCU:\System\GameConfigStore'
$baseline = [ordered]@{
    AutoGameModeEnabled = (Get-ItemProperty $gameBar -Name AutoGameModeEnabled -ErrorAction SilentlyContinue).AutoGameModeEnabled
    GameDVR_Enabled = (Get-ItemProperty $gameConfig -Name GameDVR_Enabled -ErrorAction SilentlyContinue).GameDVR_Enabled
    PowerPlan = (powercfg.exe /GETACTIVESCHEME | Out-String).Trim()
    Defender = Get-MpComputerStatus | Select-Object AntivirusEnabled, RealTimeProtectionEnabled
}
$baseline | ConvertTo-Json -Depth 4
```

Lancer l’audit et la simulation :

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\Windows-Maintenance-v4.ps1 -Profile Gaming
powershell -NoProfile -ExecutionPolicy Bypass -File .\Windows-Maintenance-v4.ps1 -Profile Gaming -GamingMode Enable -DryRun
```

Vérifier qu’aucune valeur registre, aucun plan d’alimentation et aucun fichier `GamingBackups\*.json` n’est créé ou modifié.

Appliquer ensuite l’optimisation :

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\Windows-Maintenance-v4.ps1 -Profile Gaming -GamingMode Enable
```

Vérifier que :

- une sauvegarde JSON valide est créée avant la première écriture ;
- Game Mode est activé et Game DVR/enregistrement en arrière-plan sont désactivés ;
- le plan High Performance est sélectionné seulement si la machine est identifiée comme desktop ;
- un portable conserve son plan par défaut, sauf opt-in explicite `allowHighPerformanceOnLaptop=true` ;
- Delivery Optimization reste inchangé avec la valeur par défaut `0` ;
- Defender, pare-feu, VBS/Memory Integrity, HAGS, services Xbox et caches shaders restent inchangés.

Restaurer enfin l’état initial :

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\Windows-Maintenance-v4.ps1 -Profile Gaming -GamingMode Restore
```

Comparer les valeurs prises en charge et le plan d’alimentation à `$baseline`. Une clé registre vide peut être conservée par sécurité, mais aucune valeur ajoutée par Sentinel ne doit rester. La sauvegarde doit être marquée restaurée. Une seconde restauration explicite du même fichier doit être sans effet. Un JSON incomplet, altéré, provenant d’un autre ordinateur, situé hors de `GamingBackups`, redirigé par une jonction ou visant une clé registre hors allowlist doit être refusé sans écriture.

## 7. Tests de sûreté

- Lancer deux instances simultanément : la seconde doit échouer sur le verrou sans supprimer celui de la première.
- Configurer `general.logDir` sur `C:\` : Sentinel doit refuser la racine du volume.
- Ajouter un vieux fichier quelconque au dossier de logs : la rotation ne doit supprimer que les familles d’artefacts Sentinel.
- Configurer `cleanup.customTempPaths` sur `C:\Windows`, `C:\Program Files`, un chemin UNC, un alias DOS 8.3 ou le profil d’un autre utilisateur : le chemin doit être refusé.
- Placer une jonction ou un lien symbolique dans un cache de test : son contenu cible ne doit jamais être parcouru ni supprimé.
- Provoquer un `Result ERROR` contrôlé : le statut final doit être `Partial`, pas `Success`.
- Définir un timeout court : le code final doit être 124 lorsque le contrôle entre étapes détecte le dépassement.

## 8. Test Full

Le profil Full installe des mises à jour et peut déclencher un reset réseau conditionnel. L’exécuter en dernier, hors session distante ou avec `-SkipNetworkReset`.

Les options suivantes restent désactivées tant qu’elles ne sont pas explicitement activées dans la configuration :

- pilotes ;
- installation automatique de PSWindowsUpdate ;
- toolchains pip/npm ;
- vidage de la corbeille.

Après le run, redémarrer si Sentinel le demande, puis relancer Quick afin de confirmer la disparition des anomalies réparées.

## Critères de sortie

- Aucun crash PowerShell ni erreur de parsing.
- Rapport HTML ouvrable et interactif.
- JSON lisible sans BOM par Node.js.
- Historique sans doublon pour un même Run ID.
- Dashboard inaccessible sans jeton.
- Scores cohérents avec les findings et leurs catégories.
- Aucun changement observé pendant DryRun, hors logs/verrou/rapports.
- Optimisation Gaming restaurable bit à bit pour les valeurs prises en charge, sans modification des protections de sécurité.
- BAT Authenticode/SHASUMS validé sur Windows réel.
