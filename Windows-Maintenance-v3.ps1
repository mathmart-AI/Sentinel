#Requires -RunAsAdministrator
<#
.SYNOPSIS
    Script de maintenance Windows complet - v3.0
    Par Mathis Martini / Pour Benjamin
.DESCRIPTION
    - Verifications integrite systeme (DISM, SFC)
    - Sante disques (SMART)
    - Audit securite (Firewall, Defender, comptes admin, taches planifiees)
    - Mises a jour Windows + drivers + apps (winget, choco, scoop)
    - Nettoyage disque (temp, prefetch, WinSxS, thumbnails, DNS cache)
    - Optimisation RAM (opt-in seulement)
    - Defragmentation / TRIM selon type de disque
    - Reset reseau (seulement si probleme detecte)
    - Rapport final HTML
.PARAMETER SkipUpdates
    Passe les mises a jour (Windows, winget, choco, scoop, npm, pip)
.PARAMETER SkipDefrag
    Passe la defragmentation / TRIM
.PARAMETER SkipNetworkReset
    Passe le reset TCP/IP meme si des problemes sont detectes
.PARAMETER ForceRAMFlush
    Active le flush des working sets (desactive par defaut)
.PARAMETER DryRun
    Affiche ce qui serait fait sans rien executer
.PARAMETER LogRetentionDays
    Nombre de jours de retention des logs (defaut: 30)
.PARAMETER TimeoutMinutes
    Timeout global du script en minutes (defaut: 60)
.EXAMPLE
    .\Windows-Maintenance-v3.ps1
    .\Windows-Maintenance-v3.ps1 -DryRun
    .\Windows-Maintenance-v3.ps1 -SkipUpdates -ForceRAMFlush
#>

param(
    [switch]$SkipUpdates,
    [switch]$SkipDefrag,
    [switch]$SkipNetworkReset,
    [switch]$ForceRAMFlush,
    [switch]$DryRun,
    [int]$LogRetentionDays = 30,
    [int]$TimeoutMinutes = 60
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Continue"

# ============================================================
# CONFIG
# ============================================================
$LogDir     = "$env:SystemDrive\MaintenanceLogs"
$Timestamp  = Get-Date -Format "yyyyMMdd_HHmmss"
$LogFile    = "$LogDir\maintenance_$Timestamp.log"
$ReportFile = "$LogDir\rapport_$Timestamp.html"
$LockFile   = "$LogDir\.maintenance.lock"
$ScriptVersion = "3.0"
$ScriptStart   = Get-Date
$DeadlineUTC   = $ScriptStart.AddMinutes($TimeoutMinutes)

# ============================================================
# HELPERS
# ============================================================
function Write-Log {
    param([string]$Message, [string]$Level = "INFO")
    $ts = Get-Date -Format "HH:mm:ss"
    $prefix = if ($DryRun -and $Level -notin @("TITLE","INFO")) { "[DRY-RUN] " } else { "" }
    $line = "[$ts][$Level] $prefix$Message"
    Add-Content -Path $LogFile -Value $line -ErrorAction SilentlyContinue
    switch ($Level) {
        "OK"    { Write-Host $line -ForegroundColor Green }
        "WARN"  { Write-Host $line -ForegroundColor Yellow }
        "ERROR" { Write-Host $line -ForegroundColor Red }
        "TITLE" { Write-Host "`n$line`n$('=' * 60)" -ForegroundColor Cyan }
        default { Write-Host $line }
    }
}

function Test-CommandExists {
    param([string]$cmd)
    return [bool](Get-Command $cmd -ErrorAction SilentlyContinue)
}

function Test-RemoteSession {
    try {
        $sessions = query user 2>&1
        return ($sessions -match "rdp-tcp|ica-tcp")
    } catch { return $false }
}

function Test-Timeout {
    if ((Get-Date) -ge $DeadlineUTC) {
        Write-Log "TIMEOUT GLOBAL ATTEINT ($TimeoutMinutes min) - saut vers le rapport" "ERROR"
        return $true
    }
    return $false
}

function Get-FolderSizeBytes {
    param([string]$Path)
    if (-not (Test-Path $Path)) { return [long]0 }
    return [long](Get-ChildItem $Path -Recurse -Force -ErrorAction SilentlyContinue |
            Measure-Object -Property Length -Sum).Sum
}

function Remove-FolderContents {
    param([string]$Path, [string]$Filter = $null)
    if (-not (Test-Path $Path)) { return [long]0 }
    $before = Get-FolderSizeBytes -Path $Path
    if (-not $DryRun) {
        if ($Filter) {
            Get-ChildItem $Path -Filter $Filter -Force -ErrorAction SilentlyContinue |
                Remove-Item -Force -Recurse -ErrorAction SilentlyContinue
        } else {
            Get-ChildItem $Path -Recurse -Force -ErrorAction SilentlyContinue |
                Remove-Item -Force -Recurse -ErrorAction SilentlyContinue
        }
    }
    $after = Get-FolderSizeBytes -Path $Path
    return [long][Math]::Max(0, $before - $after)
}

# ============================================================
# INIT
# ============================================================
if (-not (Test-Path $LogDir)) { New-Item -ItemType Directory -Path $LogDir -Force | Out-Null }

# Lock file - prevent concurrent execution
if (Test-Path $LockFile) {
    $lockContent = Get-Content $LockFile -ErrorAction SilentlyContinue
    $lockPid = $null
    if ($lockContent -match "PID:(\d+)") { $lockPid = [int]$Matches[1] }
    if ($lockPid -and (Get-Process -Id $lockPid -ErrorAction SilentlyContinue)) {
        Write-Host "[ERREUR] Une instance du script tourne deja (PID: $lockPid). Quitter." -ForegroundColor Red
        exit 1
    }
    Write-Host "[WARN] Lock file orphelin detecte, suppression..." -ForegroundColor Yellow
    Remove-Item $LockFile -Force
}
"PID:$PID | Start:$Timestamp" | Out-File $LockFile -Force

# Cleanup on exit
$null = Register-EngineEvent PowerShell.Exiting -Action {
    Remove-Item "$env:SystemDrive\MaintenanceLogs\.maintenance.lock" -Force -ErrorAction SilentlyContinue
}
trap { Remove-Item $LockFile -Force -ErrorAction SilentlyContinue }

$Results = [ordered]@{}
$SecurityFindings = [System.Collections.ArrayList]::new()

Write-Log "=== DEBUT MAINTENANCE WINDOWS v$ScriptVersion ===" "TITLE"
if ($DryRun) { Write-Log ">>> MODE DRY-RUN : aucune modification ne sera effectuee <<<" "WARN" }
Write-Log "Machine : $env:COMPUTERNAME | OS : $((Get-CimInstance Win32_OperatingSystem).Caption)"
Write-Log "Parametres : SkipUpdates=$SkipUpdates | SkipDefrag=$SkipDefrag | ForceRAMFlush=$ForceRAMFlush | DryRun=$DryRun"
Write-Log "Timeout : $TimeoutMinutes min | Retention logs : $LogRetentionDays jours"
Write-Log "Log : $LogFile"

# ============================================================
# SECTION 0 - ROTATION DES LOGS
# ============================================================
Write-Log "SECTION 0 : ROTATION DES LOGS" "TITLE"

$cutoffDate = (Get-Date).AddDays(-$LogRetentionDays)
$oldLogs = Get-ChildItem $LogDir -File -ErrorAction SilentlyContinue |
           Where-Object { $_.LastWriteTime -lt $cutoffDate -and $_.Name -ne ".maintenance.lock" }

if ($oldLogs.Count -gt 0) {
    $oldSizeMB = [math]::Round(($oldLogs | Measure-Object -Property Length -Sum).Sum / 1MB, 1)
    Write-Log "$($oldLogs.Count) ancien(s) fichier(s) de log (> $LogRetentionDays jours, ~$oldSizeMB MB)"
    if (-not $DryRun) {
        $oldLogs | Remove-Item -Force -ErrorAction SilentlyContinue
        Write-Log "Anciens logs supprimes" "OK"
    } else {
        Write-Log "Suppression de $($oldLogs.Count) fichiers (dry-run, skip)" "WARN"
    }
    $Results["Rotation logs"] = "✅ $($oldLogs.Count) fichier(s) supprimé(s) (~$oldSizeMB MB)"
} else {
    Write-Log "Aucun log obsolete" "OK"
    $Results["Rotation logs"] = "✅ Aucun log obsolète"
}

# ============================================================
# SECTION 1 - INTÉGRITÉ SYSTÈME
# ============================================================
if (Test-Timeout) { & { goto REPORT } }
Write-Log "SECTION 1 : INTEGRITE SYSTEME" "TITLE"

# Fix journalisation DISM
Write-Log "Verification journalisation DISM..."
$dismLogDir = "$env:SystemRoot\Logs\DISM"
if (-not (Test-Path $dismLogDir)) {
    if (-not $DryRun) {
        New-Item -ItemType Directory -Path $dismLogDir -Force | Out-Null
    }
    Write-Log "Dossier DISM logs recree" "WARN"
}
if (-not $DryRun) {
    try {
        takeown /f $dismLogDir /r /d y 2>&1 | Out-Null
        icacls $dismLogDir /reset /t 2>&1 | Out-Null
        Write-Log "Permissions DISM logs corrigees" "OK"
    } catch { Write-Log "Impossible de corriger permissions DISM : $_" "WARN" }
}

# DISM CheckHealth
Write-Log "DISM CheckHealth..."
if (-not $DryRun) {
    $dismCheck = dism /online /cleanup-image /checkhealth 2>&1
    if ($LASTEXITCODE -eq 0) {
        Write-Log "DISM CheckHealth : OK" "OK"
        $Results["DISM CheckHealth"] = "✅ Aucun endommagement"
    } else {
        Write-Log "DISM CheckHealth : probleme detecte, lancement ScanHealth..." "WARN"
        $Results["DISM CheckHealth"] = "⚠️ Problème détecté"

        Write-Log "DISM ScanHealth..."
        dism /online /cleanup-image /scanhealth 2>&1 | Out-Null

        Write-Log "DISM RestoreHealth..."
        dism /online /cleanup-image /restorehealth 2>&1 | Out-Null
        if ($LASTEXITCODE -eq 0) {
            $Results["DISM CheckHealth"] = "✅ Réparé avec succès"
            Write-Log "DISM RestoreHealth : OK" "OK"
        } else {
            $Results["DISM CheckHealth"] = "❌ Réparation échouée"
            Write-Log "DISM RestoreHealth : ECHEC" "ERROR"
        }
    }

    # Nettoyage composants
    Write-Log "DISM StartComponentCleanup..."
    dism /online /cleanup-image /startcomponentcleanup 2>&1 | Out-Null
    Write-Log "Nettoyage composants termine" "OK"
    $Results["DISM Cleanup"] = "✅ Composants nettoyés"
} else {
    Write-Log "DISM CheckHealth / RestoreHealth / Cleanup (dry-run, skip)" "WARN"
    $Results["DISM CheckHealth"] = "➖ Dry-run"
    $Results["DISM Cleanup"] = "➖ Dry-run"
}

# SFC
Write-Log "SFC /scannow..."
if (-not $DryRun) {
    $sfcOutput = sfc /scannow 2>&1
    $sfcText = $sfcOutput | Out-String
    if ($sfcText -match "no integrity violations|aucune violation") {
        Write-Log "SFC : Aucune violation d'integrite" "OK"
        $Results["SFC"] = "✅ Aucune violation"
    } elseif ($sfcText -match "repaired|reparees|réparées") {
        Write-Log "SFC : Fichiers repares" "OK"
        $Results["SFC"] = "✅ Fichiers réparés"
    } else {
        Write-Log "SFC : Resultat inconnu / erreur" "WARN"
        $Results["SFC"] = "⚠️ Vérifier le log CBS"
    }
} else {
    Write-Log "SFC /scannow (dry-run, skip)" "WARN"
    $Results["SFC"] = "➖ Dry-run"
}

# ============================================================
# SECTION 2 - SANTÉ DISQUES (SMART)
# ============================================================
if (Test-Timeout) { & { goto REPORT } }
Write-Log "SECTION 2 : SANTE DISQUES (SMART)" "TITLE"

try {
    $physicalDisks = Get-PhysicalDisk -ErrorAction Stop
    foreach ($disk in $physicalDisks) {
        $diskName = "$($disk.FriendlyName) ($($disk.MediaType), $([math]::Round($disk.Size/1GB))GB)"
        Write-Log "Disque : $diskName"

        $health = $disk.HealthStatus
        $opStatus = $disk.OperationalStatus
        Write-Log "  Sante : $health | Status : $opStatus"

        try {
            $reliability = Get-PhysicalDisk -FriendlyName $disk.FriendlyName |
                          Get-StorageReliabilityCounter -ErrorAction Stop
            if ($reliability) {
                $temp     = $reliability.Temperature
                $hours    = $reliability.PowerOnHours
                $readErr  = $reliability.ReadErrorsTotal
                $writeErr = $reliability.WriteErrorsTotal
                $wear     = $reliability.Wear

                $details = @()
                if ($temp)              { $details += "Temp: ${temp}C" }
                if ($hours)             { $details += "Heures: $hours" }
                if ($readErr -ne $null) { $details += "Err lecture: $readErr" }
                if ($writeErr -ne $null){ $details += "Err ecriture: $writeErr" }
                if ($wear -ne $null)    { $details += "Usure: $wear%" }

                Write-Log "  SMART: $($details -join ' | ')"

                # Alertes
                $warnings = @()
                if ($temp -and $temp -gt 55)        { $warnings += "Temperature elevee (${temp}C)" }
                if ($readErr -and $readErr -gt 0)    { $warnings += "$readErr erreur(s) lecture" }
                if ($writeErr -and $writeErr -gt 0)  { $warnings += "$writeErr erreur(s) ecriture" }
                if ($wear -ne $null -and $wear -gt 80) { $warnings += "Usure SSD critique ($wear%)" }
                if ($hours -and $hours -gt 40000)    { $warnings += "Disque ancien ($hours heures)" }

                if ($warnings.Count -gt 0) {
                    foreach ($w in $warnings) {
                        Write-Log "  ⚠ $w" "WARN"
                        [void]$SecurityFindings.Add("Disque '$($disk.FriendlyName)': $w")
                    }
                    $Results["SMART $($disk.FriendlyName)"] = "⚠️ $($warnings -join ', ')"
                } else {
                    $Results["SMART $($disk.FriendlyName)"] = "✅ OK ($($details -join ', '))"
                }
            }
        } catch {
            Write-Log "  SMART non disponible pour ce disque" "WARN"
            $Results["SMART $($disk.FriendlyName)"] = "➖ SMART non disponible"
        }

        if ($health -ne "Healthy") {
            Write-Log "  ALERTE : Disque en mauvaise sante ($health)" "ERROR"
            [void]$SecurityFindings.Add("CRITIQUE: Disque '$($disk.FriendlyName)' sante = $health")
            $Results["SMART $($disk.FriendlyName)"] = "❌ Santé: $health"
        }
    }
} catch {
    Write-Log "Impossible de lire les infos SMART : $_" "WARN"
    $Results["SMART"] = "⚠️ Non disponible"
}

# ============================================================
# SECTION 3 - AUDIT SÉCURITÉ
# ============================================================
if (Test-Timeout) { & { goto REPORT } }
Write-Log "SECTION 3 : AUDIT SECURITE" "TITLE"

# Firewall
Write-Log "Verification Firewall Windows..."
try {
    $fwProfiles = Get-NetFirewallProfile -ErrorAction Stop
    $fwDisabled = $fwProfiles | Where-Object { $_.Enabled -eq $false }
    if ($fwDisabled) {
        $disabledNames = ($fwDisabled | ForEach-Object { $_.Name }) -join ", "
        Write-Log "Firewall DESACTIVE sur : $disabledNames" "ERROR"
        [void]$SecurityFindings.Add("Firewall desactive: $disabledNames")
        $Results["Firewall"] = "❌ Désactivé ($disabledNames)"
    } else {
        Write-Log "Firewall actif sur tous les profils" "OK"
        $Results["Firewall"] = "✅ Actif (tous profils)"
    }
} catch {
    Write-Log "Impossible de verifier le Firewall : $_" "WARN"
    $Results["Firewall"] = "⚠️ Vérification impossible"
}

# Windows Defender
Write-Log "Verification Windows Defender..."
try {
    $defStatus = Get-MpComputerStatus -ErrorAction Stop
    $rtEnabled = $defStatus.RealTimeProtectionEnabled
    $sigAge    = $defStatus.AntivirusSignatureAge
    $lastScan  = $defStatus.QuickScanEndTime

    if (-not $rtEnabled) {
        Write-Log "Defender : Protection temps reel DESACTIVEE" "ERROR"
        [void]$SecurityFindings.Add("Windows Defender temps reel desactive")
        $Results["Defender"] = "❌ Temps réel désactivé"
    } elseif ($sigAge -gt 3) {
        Write-Log "Defender : Signatures obsoletes ($sigAge jours)" "WARN"
        [void]$SecurityFindings.Add("Signatures Defender obsoletes ($sigAge jours)")
        $Results["Defender"] = "⚠️ Signatures: $sigAge jour(s)"
    } else {
        Write-Log "Defender : OK (temps reel actif, signatures a jour)" "OK"
        $Results["Defender"] = "✅ Actif, signatures récentes"
    }

    if ($lastScan -and ((Get-Date) - $lastScan).TotalDays -gt 7) {
        $daysSinceScan = [math]::Round(((Get-Date) - $lastScan).TotalDays)
        Write-Log "Defender : Dernier scan il y a $daysSinceScan jours" "WARN"
        [void]$SecurityFindings.Add("Dernier scan Defender: $daysSinceScan jours")
    }
} catch {
    Write-Log "Defender non disponible (antivirus tiers ?) : $_" "WARN"
    $Results["Defender"] = "➖ Non disponible"
}

# Comptes administrateurs locaux
Write-Log "Audit comptes administrateurs locaux..."
try {
    $adminGroup = Get-LocalGroupMember -Group "Administrateurs" -ErrorAction SilentlyContinue
    if (-not $adminGroup) {
        $adminGroup = Get-LocalGroupMember -Group "Administrators" -ErrorAction Stop
    }
    $adminList = $adminGroup | ForEach-Object { $_.Name }
    Write-Log "Comptes admin : $($adminList -join ', ')"
    $Results["Comptes admin"] = "ℹ️ $($adminList.Count) compte(s)"

    # Check guest
    $guest = Get-LocalUser -Name "Invité" -ErrorAction SilentlyContinue
    if (-not $guest) { $guest = Get-LocalUser -Name "Guest" -ErrorAction SilentlyContinue }
    if ($guest -and $guest.Enabled) {
        Write-Log "Compte invite ACTIVE" "ERROR"
        [void]$SecurityFindings.Add("Compte invite active")
        $Results["Compte invité"] = "❌ Activé"
    } else {
        $Results["Compte invité"] = "✅ Désactivé"
    }
} catch {
    Write-Log "Impossible d'auditer les comptes : $_" "WARN"
    $Results["Comptes admin"] = "⚠️ Audit impossible"
}

# Taches planifiees suspectes
Write-Log "Scan taches planifiees suspectes..."
try {
    $suspiciousPaths = @("\\AppData\\", "\\Temp\\", "\\Downloads\\", "\\ProgramData\\", "powershell.*-enc", "cmd.*/c.*http")
    $tasks = Get-ScheduledTask -ErrorAction Stop | Where-Object { $_.State -ne "Disabled" }
    $suspiciousTasks = @()

    foreach ($task in $tasks) {
        try {
            foreach ($action in $task.Actions) {
                $exec = "$($action.Execute) $($action.Arguments)"
                foreach ($pattern in $suspiciousPaths) {
                    if ($exec -match $pattern) {
                        $suspiciousTasks += "$($task.TaskName) -> $($action.Execute)"
                        break
                    }
                }
            }
        } catch {}
    }

    if ($suspiciousTasks.Count -gt 0) {
        Write-Log "$($suspiciousTasks.Count) tache(s) suspecte(s) :" "WARN"
        foreach ($st in $suspiciousTasks) {
            Write-Log "  - $st" "WARN"
            [void]$SecurityFindings.Add("Tache suspecte: $st")
        }
        $Results["Tâches planifiées"] = "⚠️ $($suspiciousTasks.Count) suspecte(s)"
    } else {
        Write-Log "Aucune tache suspecte" "OK"
        $Results["Tâches planifiées"] = "✅ RAS"
    }
} catch {
    Write-Log "Scan taches : erreur : $_" "WARN"
    $Results["Tâches planifiées"] = "⚠️ Scan incomplet"
}

# Evenements critiques recents (7 jours)
Write-Log "Recherche evenements critiques (7 derniers jours)..."
try {
    $criticalEvents = Get-WinEvent -FilterHashtable @{
        LogName   = 'System'
        Level     = @(1, 2)
        StartTime = (Get-Date).AddDays(-7)
    } -MaxEvents 20 -ErrorAction Stop

    if ($criticalEvents.Count -gt 0) {
        Write-Log "$($criticalEvents.Count) evenement(s) critique(s)" "WARN"
        $grouped = $criticalEvents | Group-Object -Property ProviderName |
                   Sort-Object Count -Descending | Select-Object -First 5
        foreach ($g in $grouped) {
            Write-Log "  $($g.Name) : $($g.Count) occurrence(s)" "WARN"
        }
        $Results["Événements critiques"] = "⚠️ $($criticalEvents.Count) en 7 jours"
    } else {
        Write-Log "Aucun evenement critique" "OK"
        $Results["Événements critiques"] = "✅ Aucun"
    }
} catch {
    if ($_.Exception.Message -match "No events were found") {
        Write-Log "Aucun evenement critique" "OK"
        $Results["Événements critiques"] = "✅ Aucun"
    } else {
        Write-Log "Lecture Event Log : erreur : $_" "WARN"
        $Results["Événements critiques"] = "⚠️ Lecture impossible"
    }
}

# ============================================================
# SECTION 4 - MISES À JOUR
# ============================================================
if (Test-Timeout) { & { goto REPORT } }
Write-Log "SECTION 4 : MISES A JOUR" "TITLE"

if ($SkipUpdates) {
    Write-Log "Mises a jour sautees (-SkipUpdates)" "WARN"
    $Results["Mises à jour"] = "➖ Sautées (-SkipUpdates)"
} else {
    # Windows Update
    Write-Log "Verification module PSWindowsUpdate..."
    if (-not (Get-Module -ListAvailable -Name PSWindowsUpdate)) {
        if (-not $DryRun) {
            try {
                Install-Module -Name PSWindowsUpdate -Force -Scope AllUsers -ErrorAction Stop
                Write-Log "PSWindowsUpdate installe" "OK"
            } catch { Write-Log "Impossible d'installer PSWindowsUpdate : $_" "WARN" }
        } else {
            Write-Log "PSWindowsUpdate non installe (dry-run)" "WARN"
        }
    }

    if (Get-Module -ListAvailable -Name PSWindowsUpdate) {
        Import-Module PSWindowsUpdate -Force
        Write-Log "Recherche de mises a jour Windows..."
        try {
            $wuList = Get-WindowsUpdate -MicrosoftUpdate -ErrorAction Stop
            if ($wuList.Count -gt 0) {
                Write-Log "$($wuList.Count) mise(s) a jour disponible(s)" "WARN"
                if (-not $DryRun) {
                    Install-WindowsUpdate -MicrosoftUpdate -AcceptAll -AutoReboot:$false -ErrorAction Stop | Out-Null
                    Write-Log "Mises a jour installees" "OK"
                    $Results["Windows Update"] = "✅ $($wuList.Count) MAJ installée(s)"
                } else {
                    foreach ($wu in $wuList) { Write-Log "  [DRY] $($wu.Title)" "WARN" }
                    $Results["Windows Update"] = "➖ $($wuList.Count) disponible(s) (dry-run)"
                }
            } else {
                Write-Log "Windows est a jour" "OK"
                $Results["Windows Update"] = "✅ À jour"
            }
        } catch {
            Write-Log "Erreur Windows Update : $_" "WARN"
            $Results["Windows Update"] = "⚠️ Erreur - voir log"
        }
    } else {
        $Results["Windows Update"] = "⚠️ Module non disponible"
    }

    # Winget
    Write-Log "Mise a jour winget..."
    if (Test-CommandExists "winget") {
        if (-not $DryRun) {
            try {
                winget upgrade --all --include-unknown --accept-source-agreements --accept-package-agreements --silent 2>&1 | Out-Null
                Write-Log "Winget OK" "OK"
                $Results["Winget"] = "✅ Applications mises à jour"
            } catch {
                Write-Log "Winget : erreur : $_" "WARN"
                $Results["Winget"] = "⚠️ Erreur partielle"
            }
        } else {
            Write-Log "Winget (dry-run)" "WARN"
            $Results["Winget"] = "➖ Dry-run"
        }
    } else {
        $Results["Winget"] = "❌ Non disponible"
    }

    # Chocolatey
    if (Test-CommandExists "choco") {
        Write-Log "Mise a jour Chocolatey..."
        if (-not $DryRun) {
            try {
                choco upgrade all -y --no-progress 2>&1 | Out-Null
                Write-Log "Chocolatey OK" "OK"
                $Results["Chocolatey"] = "✅ Packages mis à jour"
            } catch {
                $Results["Chocolatey"] = "⚠️ Erreur"
            }
        } else { $Results["Chocolatey"] = "➖ Dry-run" }
    } else { $Results["Chocolatey"] = "➖ Non installé" }

    # Scoop
    if (Test-CommandExists "scoop") {
        Write-Log "Mise a jour Scoop..."
        if (-not $DryRun) {
            try {
                scoop update * 2>&1 | Out-Null
                Write-Log "Scoop OK" "OK"
                $Results["Scoop"] = "✅ Packages mis à jour"
            } catch { $Results["Scoop"] = "⚠️ Erreur" }
        } else { $Results["Scoop"] = "➖ Dry-run" }
    } else { $Results["Scoop"] = "➖ Non installé" }

    # npm - only update npm itself (safe)
    if (Test-CommandExists "npm") {
        Write-Log "Mise a jour npm..."
        if (-not $DryRun) {
            try {
                npm install -g npm@latest 2>&1 | Out-Null
                Write-Log "npm OK" "OK"
                $Results["npm"] = "✅ npm mis à jour"
            } catch { $Results["npm"] = "⚠️ Erreur" }
        } else { $Results["npm"] = "➖ Dry-run" }
    } else { $Results["npm"] = "➖ Non installé" }

    # pip - only upgrade pip itself (safe, no blind --upgrade all)
    if (Test-CommandExists "pip") {
        Write-Log "Mise a jour pip..."
        if (-not $DryRun) {
            try {
                python -m pip install --upgrade pip 2>&1 | Out-Null
                Write-Log "pip OK (packages intacts)" "OK"
                $Results["pip"] = "✅ pip mis à jour"
            } catch { $Results["pip"] = "⚠️ Erreur" }
        } else { $Results["pip"] = "➖ Dry-run" }
    } else { $Results["pip"] = "➖ Non installé" }
}

# ============================================================
# SECTION 5 - NETTOYAGE DISQUE
# ============================================================
if (Test-Timeout) { & { goto REPORT } }
Write-Log "SECTION 5 : NETTOYAGE DISQUE" "TITLE"

$BytesFreed = [long]0

# Temp utilisateur
Write-Log "Nettoyage temp utilisateur..."
$tempPaths = @($env:TEMP, $env:TMP, "$env:LOCALAPPDATA\Temp") | Select-Object -Unique
foreach ($path in $tempPaths) {
    $BytesFreed += (Remove-FolderContents -Path $path)
}
Write-Log "Temp utilisateur nettoye" "OK"

# Temp Windows
Write-Log "Nettoyage Windows\Temp..."
$BytesFreed += (Remove-FolderContents -Path "$env:SystemRoot\Temp")
Write-Log "Windows\Temp nettoye" "OK"

# Prefetch
Write-Log "Nettoyage Prefetch..."
$BytesFreed += (Remove-FolderContents -Path "$env:SystemRoot\Prefetch")
Write-Log "Prefetch nettoye" "OK"

# Thumbnails
Write-Log "Nettoyage cache thumbnails..."
$BytesFreed += (Remove-FolderContents -Path "$env:LOCALAPPDATA\Microsoft\Windows\Explorer" -Filter "thumbcache_*.db")
Write-Log "Thumbnails nettoyes" "OK"

# Corbeille
Write-Log "Vidage corbeille..."
if (-not $DryRun) {
    try { Clear-RecycleBin -Force -ErrorAction SilentlyContinue; Write-Log "Corbeille videe" "OK" }
    catch { Write-Log "Impossible de vider la corbeille" "WARN" }
} else { Write-Log "Corbeille (dry-run, skip)" "WARN" }

# Cache Windows Update
Write-Log "Nettoyage cache Windows Update..."
if (-not $DryRun) {
    try {
        Stop-Service -Name wuauserv -Force -ErrorAction SilentlyContinue
        $BytesFreed += (Remove-FolderContents -Path "$env:SystemRoot\SoftwareDistribution\Download")
        Start-Service -Name wuauserv -ErrorAction SilentlyContinue
        Write-Log "Cache WU nettoye" "OK"
    } catch { Write-Log "Erreur nettoyage cache WU : $_" "WARN" }
} else {
    $wuSize = Get-FolderSizeBytes -Path "$env:SystemRoot\SoftwareDistribution\Download"
    Write-Log "Cache WU : ~$([math]::Round($wuSize/1MB,1)) MB (dry-run)" "WARN"
}

# Nettoyages supplementaires (crash dumps, CBS logs)
Write-Log "Nettoyage crash dumps et logs CBS..."
$extraPaths = @(
    "$env:SystemRoot\Logs\CBS\*.log",
    "$env:LOCALAPPDATA\CrashDumps\*",
    "$env:SystemRoot\Minidump\*",
    "$env:SystemRoot\memory.dmp"
)
foreach ($ep in $extraPaths) {
    if (Test-Path $ep) {
        $items = Get-Item $ep -Force -ErrorAction SilentlyContinue
        if ($items) {
            $epSize = ($items | Measure-Object -Property Length -Sum -ErrorAction SilentlyContinue).Sum
            if (-not $DryRun) {
                $items | Remove-Item -Force -Recurse -ErrorAction SilentlyContinue
            }
            $BytesFreed += [long]$epSize
        }
    }
}
Write-Log "Nettoyages supplementaires OK" "OK"

$mbFreed = [math]::Round($BytesFreed / 1MB, 1)
Write-Log "Espace total libere : ~$mbFreed MB" "OK"
$Results["Nettoyage disque"] = "✅ ~$mbFreed MB libérés"

# DNS Cache
Write-Log "Vidage cache DNS..."
if (-not $DryRun) { ipconfig /flushdns 2>&1 | Out-Null }
Write-Log "Cache DNS vide" "OK"
$Results["DNS Cache"] = "✅ Vidé"

# ============================================================
# SECTION 6 - OPTIMISATION RAM
# ============================================================
if (Test-Timeout) { & { goto REPORT } }
Write-Log "SECTION 6 : OPTIMISATION RAM" "TITLE"

if (-not $ForceRAMFlush) {
    Write-Log "Flush RAM desactive par defaut (utiliser -ForceRAMFlush)" "INFO"
    Write-Log "Windows gere sa memoire de maniere optimale dans la plupart des cas" "INFO"
    $Results["Optimisation RAM"] = "➖ Désactivé (opt-in via -ForceRAMFlush)"
} else {
    Write-Log "Flush working sets (ForceRAMFlush actif)..."
    if (-not $DryRun) {
        try {
            $code = @"
using System;
using System.Runtime.InteropServices;
public class MemoryOptimizer {
    [DllImport("kernel32.dll")] public static extern IntPtr OpenProcess(uint access, bool inherit, int pid);
    [DllImport("psapi.dll")] public static extern bool EmptyWorkingSet(IntPtr process);
    [DllImport("kernel32.dll")] public static extern bool CloseHandle(IntPtr handle);
    public static void FlushAll() {
        foreach (var proc in System.Diagnostics.Process.GetProcesses()) {
            try {
                IntPtr h = OpenProcess(0x1F0FFF, false, proc.Id);
                if (h != IntPtr.Zero) { EmptyWorkingSet(h); CloseHandle(h); }
            } catch {}
        }
    }
}
"@
            Add-Type -TypeDefinition $code -ErrorAction SilentlyContinue
            [MemoryOptimizer]::FlushAll()
            Write-Log "Working sets flushed" "OK"
            $Results["Optimisation RAM"] = "✅ Working sets flushés"
        } catch {
            Write-Log "Flush RAM : erreur : $_" "WARN"
            $Results["Optimisation RAM"] = "⚠️ Erreur flush"
        }
    } else {
        $Results["Optimisation RAM"] = "➖ Dry-run"
    }
}

# ============================================================
# SECTION 7 - DÉFRAGMENTATION / TRIM
# ============================================================
if (Test-Timeout) { & { goto REPORT } }
Write-Log "SECTION 7 : DEFRAGMENTATION / TRIM" "TITLE"

if ($SkipDefrag) {
    Write-Log "Defrag/TRIM sautes (-SkipDefrag)" "WARN"
    $Results["Défrag/TRIM"] = "➖ Sauté"
} else {
    $volumes = Get-Volume | Where-Object {
        $_.DriveLetter -and $_.DriveType -eq 'Fixed' -and $_.FileSystemType
    }

    foreach ($vol in $volumes) {
        $letter = $vol.DriveLetter
        if (-not $letter) { continue }
        Write-Log "Analyse disque ${letter}:..."

        try {
            $partition = Get-Partition -DriveLetter $letter -ErrorAction Stop
            $physDisk = Get-Disk -Number $partition.DiskNumber -ErrorAction Stop |
                       Get-PhysicalDisk -ErrorAction Stop
            $diskType = $physDisk.MediaType
            Write-Log "  Type : $diskType"

            if ($DryRun) {
                $action = if ($diskType -eq 'SSD' -or $diskType -eq 'Unspecified') { 'TRIM' } else { 'Defrag' }
                Write-Log "  $action (dry-run, skip)" "WARN"
                $Results["Disque ${letter}:"] = "➖ Dry-run ($diskType)"
                continue
            }

            if ($diskType -eq "SSD" -or $diskType -eq "Unspecified") {
                Write-Log "  SSD/NVMe -> TRIM..."
                Optimize-Volume -DriveLetter $letter -ReTrim -ErrorAction Stop 2>&1 | Out-Null
                Write-Log "  TRIM OK" "OK"
                $Results["Disque ${letter}:"] = "✅ TRIM (SSD)"
            } elseif ($diskType -eq "HDD") {
                Write-Log "  HDD -> Defrag..."
                Optimize-Volume -DriveLetter $letter -Defrag -ErrorAction Stop 2>&1 | Out-Null
                Write-Log "  Defrag OK" "OK"
                $Results["Disque ${letter}:"] = "✅ Défragmenté (HDD)"
            } else {
                Write-Log "  Type inconnu -> TRIM par precaution" "WARN"
                Optimize-Volume -DriveLetter $letter -ReTrim -ErrorAction Stop 2>&1 | Out-Null
                $Results["Disque ${letter}:"] = "⚠️ Type inconnu - TRIM"
            }
        } catch {
            Write-Log "  Erreur ${letter}: $_" "ERROR"
            $Results["Disque ${letter}:"] = "❌ Erreur"
        }
    }
}

# ============================================================
# SECTION 8 - DIAGNOSTIC & RESET RÉSEAU
# ============================================================
if (Test-Timeout) { & { goto REPORT } }
Write-Log "SECTION 8 : DIAGNOSTIC RESEAU" "TITLE"

$isRemote = Test-RemoteSession
if ($isRemote) {
    Write-Log "Session RDP detectee - reset reseau IGNORE" "WARN"
    $Results["Réseau"] = "⚠️ Session RDP - reset ignoré"
} elseif ($SkipNetworkReset) {
    Write-Log "Reset reseau saute (-SkipNetworkReset)" "WARN"
    $Results["Réseau"] = "➖ Sauté"
} else {
    # Test connectivite avant reset
    Write-Log "Test de connectivite..."
    $networkOK = $true
    $targets = @("8.8.8.8", "1.1.1.1", "208.67.222.222")

    foreach ($target in $targets) {
        try {
            $ping = Test-Connection -ComputerName $target -Count 3 -ErrorAction Stop
            $avgMs = [math]::Round(($ping | Measure-Object -Property ResponseTime -Average).Average, 1)
            Write-Log "  $target : ${avgMs}ms" "OK"
            if ($avgMs -gt 200) { $networkOK = $false }
        } catch {
            Write-Log "  $target : INJOIGNABLE" "ERROR"
            $networkOK = $false
        }
    }

    if ($networkOK) {
        Write-Log "Connectivite OK - reset NON NECESSAIRE" "OK"
        if (-not $DryRun) { ipconfig /flushdns 2>&1 | Out-Null }
        $Results["Réseau"] = "✅ Connectivité OK"
    } else {
        Write-Log "Problemes detectes - reset TCP/IP..." "WARN"
        if (-not $DryRun) {
            # Backup config avant reset
            $netBackup = "$LogDir\netconfig_$Timestamp.txt"
            ipconfig /all 2>&1 | Out-File $netBackup
            route print 2>&1 | Out-File $netBackup -Append
            Write-Log "Config sauvegardee : $netBackup"

            netsh int ip reset 2>&1 | Out-Null
            netsh winsock reset 2>&1 | Out-Null
            ipconfig /flushdns 2>&1 | Out-Null
            ipconfig /release 2>&1 | Out-Null
            Start-Sleep -Seconds 3
            ipconfig /renew 2>&1 | Out-Null
            Write-Log "Reset TCP/IP + DHCP renew OK" "OK"
            $Results["Réseau"] = "⚠️ Problèmes - Reset effectué"
        } else {
            $Results["Réseau"] = "➖ Reset nécessaire (dry-run)"
        }
    }
}

# Services critiques
Write-Log "Verification services critiques..."
$criticalServices = @("wuauserv", "bits", "cryptsvc", "msiserver")
$svcIssues = 0
foreach ($svc in $criticalServices) {
    try {
        $s = Get-Service -Name $svc -ErrorAction SilentlyContinue
        if ($s -and $s.StartType -eq "Disabled") {
            Write-Log "  $svc : DESACTIVE" "WARN"
            $svcIssues++
        }
    } catch {}
}
$Results["Services critiques"] = if ($svcIssues -eq 0) { "✅ OK" } else { "⚠️ $svcIssues désactivé(s)" }

# ============================================================
# SECTION 9 - RAPPORT HTML
# ============================================================
:REPORT
Write-Log "SECTION 9 : GENERATION RAPPORT" "TITLE"

$duration = (Get-Date) - $ScriptStart
$durationStr = "$([int]$duration.TotalMinutes)m $($duration.Seconds)s"

$osInfo   = Get-CimInstance Win32_OperatingSystem
$cpuInfo  = (Get-CimInstance Win32_Processor).Name
$ramTotal = [math]::Round($osInfo.TotalVisibleMemorySize / 1MB, 1)
$ramFree  = [math]::Round($osInfo.FreePhysicalMemory / 1MB, 1)
$uptime   = (Get-Date) - $osInfo.LastBootUpTime
$uptimeStr = "$([int]$uptime.TotalDays)j $([int]($uptime.Hours))h $($uptime.Minutes)m"

$diskInfoHtml = Get-Volume | Where-Object {
    $_.DriveLetter -and $_.DriveType -eq 'Fixed'
} | ForEach-Object {
    $totalGB  = [math]::Round($_.Size / 1GB, 1)
    $freeGB   = [math]::Round($_.SizeRemaining / 1GB, 1)
    $usedGB   = [math]::Round(($_.Size - $_.SizeRemaining) / 1GB, 1)
    $pctUsed  = if ($_.Size -gt 0) { [math]::Round(($_.Size - $_.SizeRemaining) / $_.Size * 100) } else { 0 }
    $barColor = if ($pctUsed -gt 90) { "#ef4444" } elseif ($pctUsed -gt 75) { "#f59e0b" } else { "#00d4aa" }
    "<tr><td>$($_.DriveLetter):</td><td>${totalGB} GB</td><td>${usedGB} GB</td><td>${freeGB} GB</td><td><div class='bar-bg'><div class='bar-fill' style='width:${pctUsed}%;background:${barColor}'>${pctUsed}%</div></div></td></tr>"
}

$rowsHtml = ""
foreach ($key in $Results.Keys) {
    $val = $Results[$key]
    $sc = if ($val -match "^✅") { "ok" } elseif ($val -match "^⚠️") { "warn" } elseif ($val -match "^❌") { "err" } elseif ($val -match "^ℹ️") { "info" } else { "skip" }
    $rowsHtml += "<tr><td>$key</td><td class='status $sc'>$val</td></tr>`n"
}

$securityHtml = ""
if ($SecurityFindings.Count -gt 0) {
    $items = ($SecurityFindings | ForEach-Object { "<li>$_</li>" }) -join "`n"
    $securityHtml = @"
<h2>⚠ Alertes securite ($($SecurityFindings.Count))</h2>
<div class="security-box"><ul>$items</ul></div>
"@
}

$dryRunBanner = ""
if ($DryRun) { $dryRunBanner = '<div class="dry-run-banner">MODE DRY-RUN — Aucune modification effectuée</div>' }

$htmlReport = @"
<!DOCTYPE html>
<html lang="fr">
<head>
<meta charset="UTF-8">
<title>Rapport Maintenance - $Timestamp</title>
<style>
  * { box-sizing: border-box; }
  body { font-family: 'Segoe UI', system-ui, sans-serif; background: #0a0a0a; color: #d4d4d4; margin: 0; padding: 2rem; line-height: 1.5; }
  h1 { color: #00d4aa; font-size: 1.6rem; border-bottom: 2px solid #00d4aa; padding-bottom: 0.5rem; }
  h2 { color: #7ecfff; font-size: 1.05rem; margin-top: 2rem; }
  .dry-run-banner { background: #7c3aed; color: white; text-align: center; padding: 0.6rem; border-radius: 6px; font-weight: 700; margin-bottom: 1.5rem; letter-spacing: 1px; }
  .meta { display: grid; grid-template-columns: repeat(auto-fill, minmax(170px, 1fr)); gap: 0.75rem; margin: 1rem 0 2rem; }
  .meta-card { background: #141414; border: 1px solid #2a2a2a; border-radius: 8px; padding: 0.65rem 1rem; }
  .meta-card .label { font-size: 0.7rem; color: #666; text-transform: uppercase; letter-spacing: 1px; }
  .meta-card .value { font-size: 1rem; font-weight: 600; color: #e0e0e0; margin-top: 0.15rem; }
  table { width: 100%; border-collapse: collapse; margin-top: 0.5rem; }
  th { background: #141414; color: #666; text-align: left; padding: 0.5rem 0.75rem; font-size: 0.72rem; text-transform: uppercase; letter-spacing: 1px; border-bottom: 1px solid #222; }
  td { padding: 0.45rem 0.75rem; border-bottom: 1px solid #1a1a1a; font-size: 0.85rem; }
  tr:hover td { background: #161616; }
  .status.ok   { color: #00d4aa; font-weight: 600; }
  .status.warn { color: #f59e0b; font-weight: 600; }
  .status.err  { color: #ef4444; font-weight: 600; }
  .status.info { color: #7ecfff; font-weight: 600; }
  .status.skip { color: #525252; }
  .bar-bg { background: #1e1e1e; border-radius: 4px; height: 18px; overflow: hidden; }
  .bar-fill { height: 100%; border-radius: 4px; text-align: center; font-size: 0.7rem; color: #000; font-weight: 700; line-height: 18px; min-width: 30px; }
  .security-box { background: #1a1008; border: 1px solid #f59e0b44; border-radius: 8px; padding: 0.75rem 1.25rem; }
  .security-box ul { margin: 0; padding-left: 1.25rem; }
  .security-box li { margin: 0.25rem 0; color: #f59e0b; font-size: 0.85rem; }
  .footer { margin-top: 2.5rem; font-size: 0.7rem; color: #444; border-top: 1px solid #1a1a1a; padding-top: 0.75rem; }
  .params { font-size: 0.75rem; color: #555; margin-top: 0.25rem; }
</style>
</head>
<body>
$dryRunBanner
<h1>Rapport de maintenance Windows</h1>
<p class="params">v$ScriptVersion | Duree: $durationStr | SkipUpdates=$SkipUpdates SkipDefrag=$SkipDefrag ForceRAM=$ForceRAMFlush DryRun=$DryRun</p>

<div class="meta">
  <div class="meta-card"><div class="label">Machine</div><div class="value">$env:COMPUTERNAME</div></div>
  <div class="meta-card"><div class="label">OS</div><div class="value">$($osInfo.Caption)</div></div>
  <div class="meta-card"><div class="label">CPU</div><div class="value">$($cpuInfo.Substring(0, [Math]::Min(28, $cpuInfo.Length)))</div></div>
  <div class="meta-card"><div class="label">RAM libre</div><div class="value">${ramFree} / ${ramTotal} GB</div></div>
  <div class="meta-card"><div class="label">Uptime</div><div class="value">$uptimeStr</div></div>
  <div class="meta-card"><div class="label">Date</div><div class="value">$(Get-Date -Format 'dd/MM/yyyy HH:mm')</div></div>
  <div class="meta-card"><div class="label">Duree script</div><div class="value">$durationStr</div></div>
</div>

$securityHtml

<h2>Resultats des operations</h2>
<table>
  <thead><tr><th>Operation</th><th>Resultat</th></tr></thead>
  <tbody>
$rowsHtml
  </tbody>
</table>

<h2>Etat des disques</h2>
<table>
  <thead><tr><th>Lecteur</th><th>Total</th><th>Utilise</th><th>Libre</th><th>Utilisation</th></tr></thead>
  <tbody>
$($diskInfoHtml -join "`n")
  </tbody>
</table>

<div class="footer">
  Rapport genere le $(Get-Date -Format 'dd/MM/yyyy a HH:mm:ss') | Log: $LogFile<br>
  Script de maintenance v$ScriptVersion - Mathis Martini
</div>
</body>
</html>
"@

$htmlReport | Out-File -FilePath $ReportFile -Encoding UTF8
Write-Log "Rapport HTML : $ReportFile" "OK"

# ============================================================
# CLEANUP & RÉSUMÉ
# ============================================================
Remove-Item $LockFile -Force -ErrorAction SilentlyContinue

Write-Log "=== MAINTENANCE TERMINEE ===" "TITLE"
Write-Log "Duree totale : $durationStr"
Write-Log "Log complet  : $LogFile" "OK"
Write-Log "Rapport HTML : $ReportFile" "OK"

$okCount   = ($Results.Values | Where-Object { $_ -match "^✅" }).Count
$warnCount = ($Results.Values | Where-Object { $_ -match "^⚠️" }).Count
$errCount  = ($Results.Values | Where-Object { $_ -match "^❌" }).Count
$skipCount = ($Results.Values | Where-Object { $_ -match "^➖" }).Count
Write-Log "Bilan : $okCount OK | $warnCount Avertissements | $errCount Erreurs | $skipCount Ignores" "OK"

if ($SecurityFindings.Count -gt 0) {
    Write-Log ""
    Write-Log ">>> $($SecurityFindings.Count) ALERTE(S) SECURITE - voir rapport <<<" "ERROR"
}

Write-Log ""
Write-Log ">>> Ouverture du rapport..."
Start-Process $ReportFile

if (-not $DryRun) {
    Write-Log ""
    Write-Log "ATTENTION : Un redemarrage peut etre necessaire pour finaliser certaines MAJ." "WARN"
    Write-Log "Lancer : Restart-Computer -Force (quand pret)" "WARN"
}
