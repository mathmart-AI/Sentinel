#Requires -RunAsAdministrator
<#
.SYNOPSIS
    Windows-Maintenance v4.2 "Sentinel" - Par Mathis Martini

.DESCRIPTION
    Script de maintenance Windows modulaire et observable.

    Nouveautés v4 :
    • Architecture modulaire (Modules/*.psm1)
    • Health Score global + 4 sous-scores (Security/Performance/Reliability/Storage)
    • Mini-benchmark CIS (~15 points de hardening)
    • Détection IOC (Run keys, WMI consumers, Userinit, shell hijack, process paths)
    • Battery health avec taux d'usure (laptops)
    • Browser cache cleanup (Chrome/Edge/Firefox/Brave)
    • Startup analyzer (programmes au démarrage)
    • Historique des runs (trending) - graph inclus
    • Export JSON + Prometheus (intégrable Grafana)
    • Rapport HTML Grafana-style : jauge SVG, cartes colorées, timeline, filtres, recherche
    • Configuration JSON optionnelle

.PARAMETER Profile
    Profil de maintenance : Quick | Full | Security | Gaming | Custom (défaut: Full).
    Full active toutes les sections de maintenance générale, hors Gaming;
    Quick exclut mises à jour et défrag;
    Security n'exécute que les audits de sécurité; Gaming n'exécute que le
    module Gaming; Custom lit sections.*.
    DryRun reste un switch séparé.

.PARAMETER GamingMode
    Action du module Gaming : Audit (défaut), Enable ou Restore.

.PARAMETER GamingBackupFile
    Sauvegarde optionnelle à transmettre au module Gaming, notamment pour Restore.

.PARAMETER SkipUpdates / SkipDefrag / SkipNetworkReset / SkipBrowserCache / SkipCis / SkipIoc
    Désactive individuellement une section.

.PARAMETER ForceRAMFlush
    Active le flush des working sets (opt-in).

.PARAMETER DryRun
    Exécute sans rien modifier.

.PARAMETER LogRetentionDays
    Durée de conservation des logs/rapports (défaut: 30).

.PARAMETER TimeoutMinutes
    Timeout global (défaut: 60).

.PARAMETER ConfigFile
    Chemin vers un fichier JSON de config (optionnel). Les réglages general.*
    s'appliquent à tous les profils; sections.* pilote le profil Custom.

.EXAMPLE
    .\Windows-Maintenance-v4.ps1
    .\Windows-Maintenance-v4.ps1 -Profile Quick
    .\Windows-Maintenance-v4.ps1 -DryRun
    .\Windows-Maintenance-v4.ps1 -Profile Security
    .\Windows-Maintenance-v4.ps1 -Profile Gaming -GamingMode Audit
#>

param(
    [ValidateSet("Quick","Full","Security","Gaming","Custom")]
    [string]$Profile = "Full",
    [switch]$SkipUpdates,
    [switch]$SkipDefrag,
    [switch]$SkipNetworkReset,
    [switch]$SkipBrowserCache,
    [switch]$SkipCis,
    [switch]$SkipIoc,
    [switch]$ForceRAMFlush,
    [switch]$DryRun,
    [switch]$WebEvents,
    [ValidateRange(1, 3650)]
    [int]$LogRetentionDays = 30,
    [ValidateRange(1, 1440)]
    [int]$TimeoutMinutes = 60,
    [string]$ConfigFile,
    [switch]$AutoFix,
    [ValidateSet("Audit","Enable","Restore")]
    [string]$GamingMode = "Audit",
    [string]$GamingBackupFile
)

[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
[Console]::InputEncoding = [System.Text.Encoding]::UTF8

Set-StrictMode -Version Latest
$ErrorActionPreference = "Continue"

if ($Profile -eq "Gaming" -and $AutoFix) {
    Write-Host "ERREUR: -AutoFix est incompatible avec le profil Gaming." -ForegroundColor Red
    exit 1
}

# ============================================================
# MODULES + CONFIGURATION
# ============================================================
$ScriptRoot = Split-Path -Parent $MyInvocation.MyCommand.Definition
$ModulesDir = Join-Path $ScriptRoot "Modules"
$ScriptVersion = "4.2"
$parsedRunId = [Guid]::Empty
if ($env:SENTINEL_RUN_ID -and [Guid]::TryParse($env:SENTINEL_RUN_ID.Trim(), [ref]$parsedRunId)) {
    # Préserver exactement la représentation fournie: le serveur web corrèle
    # l'événement done à cette valeur.
    $RunId = $env:SENTINEL_RUN_ID.Trim()
} else {
    $RunId = [Guid]::NewGuid().ToString("D")
}

if (-not (Test-Path $ModulesDir)) {
    Write-Host "ERREUR: dossier Modules introuvable à $ModulesDir" -ForegroundColor Red
    exit 1
}

$modules = @("Core","HealthChecks","Security","Performance","Network","Cleanup","Updates","Gaming","Reporting")
foreach ($m in $modules) {
    $path = Join-Path $ModulesDir "$m.psm1"
    if (-not (Test-Path $path)) {
        Write-Host "ERREUR: module manquant $path" -ForegroundColor Red
        exit 1
    }
    try {
        Import-Module $path -Force -Global -DisableNameChecking -ErrorAction Stop
    } catch {
        Write-Host "ERREUR: chargement du module $m impossible: $($_.Exception.Message)" -ForegroundColor Red
        exit 1
    }
}

$config = $null
$configWarning = $null
if ($ConfigFile) {
    if (Test-Path -LiteralPath $ConfigFile) {
        try {
            $config = Get-Content -LiteralPath $ConfigFile -Raw -Encoding UTF8 -ErrorAction Stop |
                ConvertFrom-Json -ErrorAction Stop
        } catch {
            $configWarning = "Configuration JSON invalide ($ConfigFile): $($_.Exception.Message)"
        }
    } else {
        $configWarning = "Fichier de configuration introuvable: $ConfigFile"
    }
}

function Get-ConfigInt {
    param([string]$Path, [int]$Default, [int]$Minimum, [int]$Maximum)
    $raw = Get-ConfigValue -Config $config -Path $Path -Default $Default
    $parsed = 0
    if (-not [int]::TryParse([string]$raw, [ref]$parsed)) { return $Default }
    if ($parsed -lt $Minimum -or $parsed -gt $Maximum) { return $Default }
    return $parsed
}

function Get-ConfigBool {
    param([string]$Path, [bool]$Default)
    $raw = Get-ConfigValue -Config $config -Path $Path -Default $Default
    if ($raw -is [bool]) { return $raw }
    $parsed = $false
    if ([bool]::TryParse([string]$raw, [ref]$parsed)) { return $parsed }
    return $Default
}

if (-not $PSBoundParameters.ContainsKey("LogRetentionDays")) {
    $LogRetentionDays = Get-ConfigInt -Path "general.logRetentionDays" -Default 30 -Minimum 1 -Maximum 3650
}
if (-not $PSBoundParameters.ContainsKey("TimeoutMinutes")) {
    $TimeoutMinutes = Get-ConfigInt -Path "general.timeoutMinutes" -Default 60 -Minimum 1 -Maximum 1440
}
$HistoryMaxEntries = Get-ConfigInt -Path "general.historyMaxEntries" -Default 30 -Minimum 1 -Maximum 10000
$AutoOpenReport = Get-ConfigBool -Path "general.autoOpenReport" -Default $true

$defaultLogDir = "$env:SystemDrive\MaintenanceLogs"
$configuredLogDir = [string](Get-ConfigValue -Config $config -Path "general.logDir" -Default $defaultLogDir)
$configuredLogDir = [Environment]::ExpandEnvironmentVariables($configuredLogDir)
if ([string]::IsNullOrWhiteSpace($configuredLogDir)) { $configuredLogDir = $defaultLogDir }
if (-not [System.IO.Path]::IsPathRooted($configuredLogDir)) {
    $configBase = if ($ConfigFile -and (Test-Path -LiteralPath $ConfigFile)) {
        Split-Path -Parent (Resolve-Path -LiteralPath $ConfigFile).Path
    } else { $ScriptRoot }
    $configuredLogDir = Join-Path $configBase $configuredLogDir
}

try {
    $configuredLogDir = [System.IO.Path]::GetFullPath($configuredLogDir)
    $volumeRoot = [System.IO.Path]::GetPathRoot($configuredLogDir)
    $trimSeparators = [char[]]@('\', '/')
    $normalizedLogDir = $configuredLogDir.TrimEnd($trimSeparators)
    $normalizedRoot = if ($volumeRoot) { $volumeRoot.TrimEnd($trimSeparators) } else { $null }
    if ($normalizedRoot -and [string]::Equals($normalizedLogDir, $normalizedRoot, [StringComparison]::OrdinalIgnoreCase)) {
        throw "general.logDir ne peut pas être la racine d'un volume ($configuredLogDir)"
    }
} catch {
    Write-Host "ERREUR: general.logDir non sécurisé: $($_.Exception.Message)" -ForegroundColor Red
    exit 1
}

$LogDir      = $configuredLogDir
$Timestamp   = Get-Date -Format "yyyyMMdd_HHmmss"
$LogFile     = Join-Path $LogDir "maintenance_$Timestamp.log"
$ReportFile  = Join-Path $LogDir "rapport_$Timestamp.html"
$JsonFile    = Join-Path $LogDir "rapport_$Timestamp.json"
$PromFile    = Join-Path $LogDir "metrics_$Timestamp.prom"
$LockFile    = Join-Path $LogDir ".maintenance.lock"
$HistoryFile = Join-Path $LogDir "history.json"

try {
    New-Item -Path $LogDir -ItemType Directory -Force -ErrorAction Stop | Out-Null
    if (-not (Test-Path -LiteralPath $LogFile)) {
        [System.IO.File]::WriteAllText($LogFile, "", [System.Text.UTF8Encoding]::new($true))
    }
} catch {
    Write-Host "ERREUR: impossible de préparer le dossier de logs '$LogDir': $_" -ForegroundColor Red
    exit 1
}

# ============================================================
# PROFILE RESOLUTION
# ============================================================
$sectionPlan = [ordered]@{
    Integrity    = $true
    Smart        = $true
    Battery      = $true
    DiskSpace    = $true
    Reliability  = $true
    Security     = $true
    Cis          = $true
    Ioc          = $true
    ThreatHistory = $true
    SmbAudit     = $true
    RdpAudit     = $true
    Performance  = $true
    Updates      = $true
    Cleanup      = $true
    BrowserCache = $true
    Defrag       = $true
    Network      = $true
    Gaming       = $false
}

switch ($Profile) {
    "Full" {
        # Toutes les sections de maintenance générale sont actives. Gaming
        # reste un profil explicite et les switches Skip restent prioritaires.
    }
    "Quick" {
        $sectionPlan.Updates = $false
        $sectionPlan.Defrag = $false
    }
    "Security" {
        foreach ($key in @($sectionPlan.Keys)) { $sectionPlan[$key] = $false }
        $sectionPlan.Security = $true
        $sectionPlan.Cis = $true
        $sectionPlan.Ioc = $true
        $sectionPlan.ThreatHistory = $true
        $sectionPlan.SmbAudit = $true
        $sectionPlan.RdpAudit = $true
    }
    "Gaming" {
        foreach ($key in @($sectionPlan.Keys)) { $sectionPlan[$key] = $false }
        $sectionPlan.Gaming = $true
    }
    "Custom" {
        foreach ($key in @($sectionPlan.Keys)) {
            $configName = switch ($key) {
                "Ioc" { "ioc" }
                "Cis" { "cis" }
                default { $key.Substring(0, 1).ToLowerInvariant() + $key.Substring(1) }
            }
            $defaultEnabled = $key -ne "Gaming"
            $sectionPlan[$key] = Get-ConfigBool -Path "sections.$configName" -Default $defaultEnabled
        }
        # Les sous-sections de sécurité et de nettoyage nécessitent leur parent.
        if (-not $sectionPlan.Security) {
            $sectionPlan.Cis = $false
            $sectionPlan.Ioc = $false
            $sectionPlan.ThreatHistory = $false
            $sectionPlan.SmbAudit = $false
            $sectionPlan.RdpAudit = $false
        }
        if (-not $sectionPlan.Cleanup) { $sectionPlan.BrowserCache = $false }
    }
}

# Les switches explicites gagnent toujours sur le profil et la configuration.
if ($SkipUpdates)      { $sectionPlan.Updates = $false }
if ($SkipDefrag)       { $sectionPlan.Defrag = $false }
if ($SkipBrowserCache) { $sectionPlan.BrowserCache = $false }
if ($SkipCis)          { $sectionPlan.Cis = $false }
if ($SkipIoc)          { $sectionPlan.Ioc = $false }

# Valider le plan final seulement après application de toutes les exclusions.
if ($GamingMode -ne "Audit" -and (-not $sectionPlan.Gaming)) {
    Write-Host "ERREUR: -GamingMode $GamingMode exige -Profile Gaming ou sections.gaming=true avec -Profile Custom." -ForegroundColor Red
    exit 1
}
if ($sectionPlan.Gaming -and $AutoFix) {
    Write-Host "ERREUR: -AutoFix ne peut pas être combiné avec la section Gaming." -ForegroundColor Red
    exit 1
}
if ($GamingMode -ne "Audit") {
    $otherEnabledSections = @($sectionPlan.Keys | Where-Object { $_ -ne "Gaming" -and [bool]$sectionPlan[$_] })
    if ($otherEnabledSections.Count -gt 0) {
        Write-Host "ERREUR: Gaming $GamingMode doit être exécuté seul. Sections encore actives: $($otherEnabledSections -join ', ')." -ForegroundColor Red
        exit 1
    }
}
if ($GamingBackupFile -and $GamingMode -ne "Restore") {
    Write-Host "ERREUR: -GamingBackupFile est réservé à -GamingMode Restore." -ForegroundColor Red
    exit 1
}

$healthSectionEnabled = $sectionPlan.Smart -or $sectionPlan.Battery -or $sectionPlan.DiskSpace -or $sectionPlan.Reliability
$TotalSections = 1 # Rapports, toujours tenté même après timeout/erreur fatale.
foreach ($enabled in @(
    $sectionPlan.Integrity,
    $healthSectionEnabled,
    $sectionPlan.Security,
    $sectionPlan.Performance,
    $sectionPlan.Updates,
    $sectionPlan.Cleanup,
    $sectionPlan.Defrag,
    $sectionPlan.Network,
    $sectionPlan.Gaming
)) {
    if ($enabled) { $TotalSections++ }
}

$TotalSteps = 0
if ($sectionPlan.Integrity)   { $TotalSteps += 3 }
if ($sectionPlan.Smart)       { $TotalSteps++ }
if ($sectionPlan.Battery)     { $TotalSteps++ }
if ($sectionPlan.DiskSpace)   { $TotalSteps++ }
if ($sectionPlan.Reliability) { $TotalSteps++ }
if ($sectionPlan.Security)    { $TotalSteps += 4 }
if ($sectionPlan.Security -and $AutoFix -and (-not $DryRun)) { $TotalSteps++ }
if ($sectionPlan.Security -and $sectionPlan.Ioc) { $TotalSteps++ }
if ($sectionPlan.Security -and $sectionPlan.Cis) { $TotalSteps++ }
if ($sectionPlan.Security -and $sectionPlan.ThreatHistory) { $TotalSteps++ }
if ($sectionPlan.Security -and $sectionPlan.SmbAudit) { $TotalSteps++ }
if ($sectionPlan.Security -and $sectionPlan.RdpAudit) { $TotalSteps++ }
if ($sectionPlan.Performance) { $TotalSteps += 6 }
if ($sectionPlan.Updates)     { $TotalSteps += 8 }
if ($sectionPlan.Cleanup)     { $TotalSteps++ }
if ($sectionPlan.Cleanup -and $sectionPlan.BrowserCache) { $TotalSteps++ }
if ($sectionPlan.Defrag)      { $TotalSteps++ }
if ($sectionPlan.Network) {
    $TotalSteps += 2 # Flush DNS + diagnostic.
    if (-not $SkipNetworkReset) { $TotalSteps++ } # Décision/reset tracé même si non nécessaire.
}
if ($sectionPlan.Gaming)       { $TotalSteps++ }

Initialize-State -LogFile $LogFile -DryRun ([bool]$DryRun) -TimeoutMinutes $TimeoutMinutes `
    -Config $config -WebEvents ([bool]$WebEvents) -AutoFix ([bool]$AutoFix) `
    -Profile $Profile -RunId $RunId -Version $ScriptVersion `
    -TotalSections $TotalSections -TotalSteps $TotalSteps

try {
    Initialize-LockFile -LockFile $LockFile -RunId $RunId | Out-Null
} catch {
    Write-Host "ERREUR: $_" -ForegroundColor Red
    exit 2
}

$lockCleanupData = @{ LockFile = $LockFile; RunId = $RunId }
Register-EngineEvent PowerShell.Exiting -MessageData $lockCleanupData -Action {
    try {
        Remove-LockFile -LockFile $event.MessageData.LockFile -RunId $event.MessageData.RunId
    } catch {}
} | Out-Null

# ============================================================
# BANNER
# ============================================================
Clear-Host
$banner = @"

   ███████╗███████╗███╗   ██╗████████╗██╗███╗   ██╗███████╗██╗
   ██╔════╝██╔════╝████╗  ██║╚══██╔══╝██║████╗  ██║██╔════╝██║
   ███████╗█████╗  ██╔██╗ ██║   ██║   ██║██╔██╗ ██║█████╗  ██║
   ╚════██║██╔══╝  ██║╚██╗██║   ██║   ██║██║╚██╗██║██╔══╝  ██║
   ███████║███████╗██║ ╚████║   ██║   ██║██║ ╚████║███████╗███████╗
   ╚══════╝╚══════╝╚═╝  ╚═══╝   ╚═╝   ╚═╝╚═╝  ╚═══╝╚══════╝╚══════╝

                Windows Maintenance v$ScriptVersion • Mathis Martini

"@
Write-Host $banner -ForegroundColor Cyan

if ($DryRun) {
    Write-Host "  ┌─────────────────────────────────────────────────────┐" -ForegroundColor Magenta
    Write-Host "  │  MODE DRY-RUN : aucune modification ne sera faite  │" -ForegroundColor Magenta
    Write-Host "  └─────────────────────────────────────────────────────┘" -ForegroundColor Magenta
    Write-Host ""
}

if ($AutoFix) {
    Write-Host "  ┌─────────────────────────────────────────────────────┐" -ForegroundColor Yellow
    Write-Host "  │  MODE AUTO-FIX : corrections de sécurité actives   │" -ForegroundColor Yellow
    Write-Host "  └─────────────────────────────────────────────────────┘" -ForegroundColor Yellow
    Write-Host ""
}

Write-Host "  Profil       : $Profile" -ForegroundColor Gray
Write-Host "  Run ID       : $RunId" -ForegroundColor Gray
Write-Host "  Timeout      : $TimeoutMinutes min" -ForegroundColor Gray
Write-Host "  Log          : $LogFile" -ForegroundColor Gray
Write-Host "  Rapport HTML : $ReportFile" -ForegroundColor Gray
Write-Host "  Rétention    : $LogRetentionDays jours" -ForegroundColor Gray
Write-Host ""

# ============================================================
# Rotation des logs (opération préparatoire, pas une section)
# ============================================================
if ($configWarning) { Write-Log $configWarning "WARN" }
Write-Log "Rotation des logs (>${LogRetentionDays}j)" "INFO"
try {
    $cutoff = (Get-Date).AddDays(-$LogRetentionDays)
    $sentinelArtifactName = '^(maintenance_\d{8}_\d{6}\.log|rapport_\d{8}_\d{6}\.(html|json)|metrics_\d{8}_\d{6}\.prom|security-backup_\d{8}_\d{6}\.json|net-backup-\d{8}_\d{6}\.txt)$'
    $old = @(Get-ChildItem -LiteralPath $LogDir -File -ErrorAction SilentlyContinue |
        Where-Object { $_.LastWriteTime -lt $cutoff -and $_.Name -match $sentinelArtifactName })
    if ($old) {
        $totalSize = ($old | Measure-Object Length -Sum).Sum
        if (-not $DryRun) {
            $old | ForEach-Object { Remove-Item -LiteralPath $_.FullName -Force -ErrorAction SilentlyContinue }
        }
        Add-Result -Key "Rotation logs" -Status "OK" -Message "✅ $($old.Count) fichier(s) - $(Format-Bytes $totalSize)"
    } else {
        Add-Result -Key "Rotation logs" -Status "OK" -Message "✅ Rien à purger"
    }
} catch {
    Add-Result -Key "Rotation logs" -Status "WARN" -Message "⚠️ $_"
}

function Invoke-SentinelStep {
    param(
        [string]$Name,
        [string]$Category,
        [scriptblock]$Script
    )
    if (Test-Timeout) { return $false }
    Invoke-TrackedStep -Name $Name -Category $Category -ContinueOnError -Script $Script
    if (Test-Timeout) { return $false }
    return $true
}

$fatalError = $null
try {
do {
    if ($sectionPlan.Integrity) {
        Write-Log "Intégrité système" "TITLE"
        if (-not (Invoke-SentinelStep -Name "DISM CheckHealth" -Category "Integrity" -Script {
            Invoke-DismCheck -DryRun:$DryRun
        })) { break }
        if (-not (Invoke-SentinelStep -Name "SFC Scan" -Category "Integrity" -Script {
            Invoke-SfcCheck -DryRun:$DryRun
        })) { break }
        if (-not (Invoke-SentinelStep -Name "Pending Reboot" -Category "Integrity" -Script {
            Invoke-PendingRebootCheck
        })) { break }
    } else {
        Add-Result -Key "Intégrité système" -Status "SKIP" -Message "⏭️ Désactivée par le profil/configuration"
    }

    if ($healthSectionEnabled) {
        Write-Log "Santé matérielle et fiabilité" "TITLE"
        if ($sectionPlan.Smart) {
            if (-not (Invoke-SentinelStep -Name "SMART disks" -Category "Hardware" -Script {
                Invoke-SmartHealthCheck
            })) { break }
        }
        if ($sectionPlan.Battery) {
            if (-not (Invoke-SentinelStep -Name "Battery" -Category "Hardware" -Script {
                Invoke-BatteryCheck
            })) { break }
        }
        if ($sectionPlan.DiskSpace) {
            if (-not (Invoke-SentinelStep -Name "Disk space" -Category "Storage" -Script {
                Invoke-DiskSpaceCheck
            })) { break }
        }
        if ($sectionPlan.Reliability) {
            if (-not (Invoke-SentinelStep -Name "Event Log audit" -Category "Reliability" -Script {
                Invoke-EventLogAudit
            })) { break }
        }
    } else {
        Add-Result -Key "Santé matérielle" -Status "SKIP" -Message "⏭️ Désactivée par le profil/configuration"
    }

    if ($sectionPlan.Security) {
        Write-Log "Audit sécurité" "TITLE"
        if ($AutoFix -and (-not $DryRun)) {
            if (-not (Invoke-SentinelStep -Name "AutoFix safety" -Category "Security" -Script {
                Initialize-SecurityRemediationSafety
            })) { break }
        }
        if (-not (Invoke-SentinelStep -Name "Firewall" -Category "Security" -Script {
            Invoke-FirewallAudit
        })) { break }
        if (-not (Invoke-SentinelStep -Name "Defender" -Category "Security" -Script {
            Invoke-DefenderAudit
        })) { break }
        if (-not (Invoke-SentinelStep -Name "Local admins" -Category "Security" -Script {
            Invoke-LocalAdminAudit
        })) { break }
        if (-not (Invoke-SentinelStep -Name "Scheduled tasks" -Category "Security" -Script {
            Invoke-ScheduledTasksAudit
        })) { break }
        if ($sectionPlan.Ioc) {
            if (-not (Invoke-SentinelStep -Name "IOC Detection" -Category "Security" -Script {
                Invoke-IOCDetection
            })) { break }
        }
        if ($sectionPlan.ThreatHistory) {
            if (-not (Invoke-SentinelStep -Name "Defender threat history" -Category "Security" -Script {
                Invoke-DefenderThreatHistoryAudit
            })) { break }
        }
        if ($sectionPlan.SmbAudit) {
            if (-not (Invoke-SentinelStep -Name "SMB shares" -Category "Security" -Script {
                Invoke-SmbShareAudit
            })) { break }
        }
        if ($sectionPlan.Cis) {
            if (-not (Invoke-SentinelStep -Name "Mini-CIS Benchmark" -Category "Security" -Script {
                Invoke-CisMiniBenchmark
            })) { break }
        }
        if ($sectionPlan.RdpAudit) {
            if (-not (Invoke-SentinelStep -Name "RDP exposure" -Category "Security" -Script {
                Invoke-RdpExposureAudit
            })) { break }
        }
    } else {
        Add-Result -Key "Audit sécurité" -Status "SKIP" -Message "⏭️ Désactivé par le profil/configuration"
    }

    if ($sectionPlan.Performance) {
        Write-Log "Performance" "TITLE"
        if (-not (Invoke-SentinelStep -Name "Power plan" -Category "Performance" -Script {
            Invoke-PowerPlanCheck
        })) { break }
        if (-not (Invoke-SentinelStep -Name "Startup analyzer" -Category "Performance" -Script {
            Invoke-StartupAnalyzer
        })) { break }
        if (-not (Invoke-SentinelStep -Name "Critical services" -Category "Performance" -Script {
            Invoke-CriticalServicesCheck -DryRun:$DryRun -Repair:($AutoFix -and (-not $DryRun))
        })) { break }
        if (-not (Invoke-SentinelStep -Name "Memory pressure" -Category "Performance" -Script {
            Invoke-MemoryPressureCheck
        })) { break }
        if (-not (Invoke-SentinelStep -Name "Top processes" -Category "Performance" -Script {
            Invoke-TopProcessesSnapshot
        })) { break }
        if (-not (Invoke-SentinelStep -Name "RAM flush" -Category "Performance" -Script {
            Invoke-RamFlush -Force:$ForceRAMFlush -DryRun:$DryRun
        })) { break }
    } else {
        Add-Result -Key "Performance" -Status "SKIP" -Message "⏭️ Désactivée par le profil/configuration"
    }

    if ($sectionPlan.Gaming) {
        Write-Log "Profil Gaming" "TITLE"
        if (-not (Invoke-SentinelStep -Name "Gaming $GamingMode" -Category "Gaming" -Script {
            Invoke-GamingProfile -Mode $GamingMode -BackupFile $GamingBackupFile -DryRun:$DryRun
        })) { break }
    } else {
        Add-Result -Key "Profil Gaming" -Status "SKIP" -Message "⏭️ Désactivé par le profil/configuration"
    }

    if ($sectionPlan.Updates) {
        Write-Log "Mises à jour" "TITLE"
        if (-not (Invoke-SentinelStep -Name "Windows Update" -Category "Updates" -Script {
            Invoke-WindowsUpdate -DryRun:$DryRun
        })) { break }
        if (-not (Invoke-SentinelStep -Name "winget" -Category "Updates" -Script {
            Invoke-WingetUpdate -DryRun:$DryRun
        })) { break }
        if (-not (Invoke-SentinelStep -Name "choco" -Category "Updates" -Script {
            Invoke-ChocoUpdate -DryRun:$DryRun
        })) { break }
        if (-not (Invoke-SentinelStep -Name "scoop" -Category "Updates" -Script {
            Invoke-ScoopUpdate -DryRun:$DryRun
        })) { break }
        if (-not (Invoke-SentinelStep -Name "pip" -Category "Updates" -Script {
            Invoke-PipSafeUpdate -DryRun:$DryRun
        })) { break }
        if (-not (Invoke-SentinelStep -Name "npm" -Category "Updates" -Script {
            Invoke-NpmSafeUpdate -DryRun:$DryRun
        })) { break }
        if (-not (Invoke-SentinelStep -Name "Driver updates" -Category "Updates" -Script {
            Invoke-DriverUpdate -DryRun:$DryRun
        })) { break }
        if (-not (Invoke-SentinelStep -Name "Post-update reboot audit" -Category "Updates" -Script {
            Invoke-PostUpdateRebootAudit
        })) { break }
    } else {
        Add-Result -Key "Mises à jour" -Status "SKIP" -Message "⏭️ Désactivées par le profil/configuration"
    }

    if ($sectionPlan.Cleanup) {
        Write-Log "Nettoyage disque" "TITLE"
        if (-not (Invoke-SentinelStep -Name "Disk cleanup" -Category "Cleanup" -Script {
            Invoke-DiskCleanup -DryRun:$DryRun
        })) { break }
        if ($sectionPlan.BrowserCache) {
            if (-not (Invoke-SentinelStep -Name "Browser caches" -Category "Cleanup" -Script {
                Invoke-BrowserCacheCleanup -DryRun:$DryRun
            })) { break }
        } else {
            Add-Result -Key "Caches navigateurs" -Status "SKIP" -Message "⏭️ Désactivés par le profil/configuration"
        }
    } else {
        Add-Result -Key "Nettoyage disque" -Status "SKIP" -Message "⏭️ Désactivé par le profil/configuration"
    }

    if ($sectionPlan.Defrag) {
        Write-Log "Défrag / TRIM" "TITLE"
        if (-not (Invoke-SentinelStep -Name "Defrag/TRIM" -Category "Storage" -Script {
            Invoke-Defragmentation -DryRun:$DryRun
        })) { break }
    } else {
        Add-Result -Key "Défragmentation" -Status "SKIP" -Message "⏭️ Désactivée par le profil/configuration"
    }

    if ($sectionPlan.Network) {
        Write-Log "Réseau" "TITLE"
        if (-not (Invoke-SentinelStep -Name "DNS cache flush" -Category "Network" -Script {
            Invoke-DnsCacheFlush -DryRun:$DryRun
        })) { break }

        $script:NetDiag = @{ NeedsReset = $false }
        if (-not (Invoke-SentinelStep -Name "Network diagnostic" -Category "Network" -Script {
            $script:NetDiag = Invoke-NetworkDiagnostic
        })) { break }

        if (-not $SkipNetworkReset) {
            if (-not (Invoke-SentinelStep -Name "Network reset decision" -Category "Network" -Script {
                if ($script:NetDiag.NeedsReset) {
                    Write-Log "Problèmes détectés - reset réseau recommandé" "WARN"
                    Invoke-NetworkReset -DryRun:$DryRun
                } else {
                    Add-Result -Key "Reset réseau" -Status "OK" -Message "✅ Non nécessaire (réseau sain)"
                }
            })) { break }
        } else {
            Add-Result -Key "Reset réseau" -Status "SKIP" -Message "⏭️ SkipNetworkReset actif"
        }
    } else {
        Add-Result -Key "Réseau" -Status "SKIP" -Message "⏭️ Désactivé par le profil/configuration"
    }
} while ($false)
} catch {
    $fatalError = $_.Exception.Message
    Set-ExecutionStatus -Status "Failed" -ErrorMessage $fatalError
    Write-Log "Erreur globale fatale: $_" "ERROR"
}

# ============================================================
# Génération des rapports (toujours tentée)
# ============================================================
$state = Get-State
$state.ReportPaths = @{
    Html       = $ReportFile
    Json       = $JsonFile
    Prometheus = $PromFile
    Log        = $LogFile
    History    = $HistoryFile
}
if (-not $fatalError) {
    if ($state.TimedOut) {
        Set-ExecutionStatus -Status "TimedOut"
    } elseif ($state.FailedSteps -gt 0 -or @($state.Results.Values | Where-Object { $_.Status -eq "ERROR" }).Count -gt 0) {
        Set-ExecutionStatus -Status "Partial"
    } else {
        Set-ExecutionStatus -Status "Success"
    }
}
$state.Metrics.Execution = @{
    Status      = $state.ExecutionStatus
    ExitCode    = $state.ExitCode
    Success     = $state.Success
    Partial     = $state.Partial
    TimedOut    = $state.TimedOut
    FatalError  = $state.FatalError
    Profile     = $state.Profile
    RunId       = $state.RunId
    ReportPaths = $state.ReportPaths
}

Write-Log "Rapports" "TITLE"
$history = @()
$reportErrors = 0

# JSON et Prometheus sont générés avant l'historique afin que les erreurs de
# génération puissent faire passer le run en statut Partial.
try {
    Export-JsonReport -Path $JsonFile
} catch {
    $reportErrors++
    Write-Log "JSON KO: $_" "ERROR"
}

try {
    Export-PrometheusMetrics -Path $PromFile
} catch {
    $reportErrors++
    Write-Log "Prometheus KO: $_" "ERROR"
}

if ($reportErrors -gt 0 -and (-not $fatalError) -and (-not $state.TimedOut)) {
    Set-ExecutionStatus -Status "Partial"
}

try {
    Save-HistoryEntry -HistoryFile $HistoryFile -MaxEntries $HistoryMaxEntries | Out-Null
    $history = @(Get-HistoryTrend -HistoryFile $HistoryFile)
    Write-Log "Historique: $($history.Count)/$HistoryMaxEntries entrée(s) enregistrée(s)" "OK"
} catch {
    $reportErrors++
    if (-not $fatalError -and (-not $state.TimedOut)) { Set-ExecutionStatus -Status "Partial" }
    Write-Log "Historique KO: $_" "WARN"
}

try {
    Export-HtmlReport -Path $ReportFile -History $history -Version $ScriptVersion
} catch {
    $reportErrors++
    if (-not $fatalError -and (-not $state.TimedOut)) { Set-ExecutionStatus -Status "Partial" }
    Write-Log "HTML KO: $_" "ERROR"
}

# Resynchroniser les artefacts structurés avec le statut réellement final
# (notamment si HTML ou l'historique ont échoué). Save-HistoryEntry remplace
# l'entrée du même RunId au lieu d'en ajouter une seconde.
$state.Metrics.Execution = @{
    Status      = $state.ExecutionStatus
    ExitCode    = $state.ExitCode
    Success     = $state.Success
    Partial     = $state.Partial
    TimedOut    = $state.TimedOut
    FatalError  = $state.FatalError
    Profile     = $state.Profile
    RunId       = $state.RunId
    ReportPaths = $state.ReportPaths
}
try { Export-JsonReport -Path $JsonFile } catch { Write-Log "Synchronisation JSON finale KO: $_" "WARN" }
try { Export-PrometheusMetrics -Path $PromFile } catch { Write-Log "Synchronisation Prometheus finale KO: $_" "WARN" }
try {
    Save-HistoryEntry -HistoryFile $HistoryFile -MaxEntries $HistoryMaxEntries | Out-Null
    $history = @(Get-HistoryTrend -HistoryFile $HistoryFile)
} catch { Write-Log "Synchronisation historique finale KO: $_" "WARN" }

# ============================================================
# CLEANUP & SUMMARY
# ============================================================
Remove-LockFile -LockFile $LockFile -RunId $RunId

$state = Get-State
$duration = (Get-Date) - $state.ScriptStart
$globalScore = Get-GlobalHealthScore
$finalExitCode = [int]$state.ExitCode

Write-Host ""
Write-Host "╔═══════════════════════════════════════════════════════════╗" -ForegroundColor Cyan
Write-Host "║  MAINTENANCE TERMINEE                                     ║" -ForegroundColor Cyan
Write-Host "╠═══════════════════════════════════════════════════════════╣" -ForegroundColor Cyan
Write-Host ("║  Statut          : {0,-36} ║" -f "$($state.ExecutionStatus)") -ForegroundColor Cyan
Write-Host ("║  Score global    : {0,-36} ║" -f "$globalScore / 100 ($(Get-ScoreLabel $globalScore))") -ForegroundColor Cyan
Write-Host ("║    └─ Sécurité   : {0,-36} ║" -f "$($state.HealthScores.Security)") -ForegroundColor Cyan
Write-Host ("║    └─ Performance: {0,-36} ║" -f "$($state.HealthScores.Performance)") -ForegroundColor Cyan
Write-Host ("║    └─ Fiabilité  : {0,-36} ║" -f "$($state.HealthScores.Reliability)") -ForegroundColor Cyan
Write-Host ("║    └─ Stockage   : {0,-36} ║" -f "$($state.HealthScores.Storage)") -ForegroundColor Cyan
Write-Host ("║  Durée           : {0,-36} ║" -f (Format-Duration $duration.TotalSeconds)) -ForegroundColor Cyan
Write-Host ("║  Findings sec.   : {0,-36} ║" -f "$($state.SecurityFindings.Count)") -ForegroundColor Cyan
Write-Host ("║  Findings IOC    : {0,-36} ║" -f "$($state.IOCFindings.Count)") -ForegroundColor Cyan
Write-Host "╚═══════════════════════════════════════════════════════════╝" -ForegroundColor Cyan
Write-Host ""
Write-Host "  📊 Rapport HTML : $ReportFile" -ForegroundColor Green
Write-Host "  📄 JSON         : $JsonFile" -ForegroundColor Green
Write-Host "  📈 Prometheus   : $PromFile" -ForegroundColor Green
Write-Host "  📜 Log          : $LogFile" -ForegroundColor Green
Write-Host ""

# Ouverture auto configurable (jamais depuis le mode WebEvents).
if ($AutoOpenReport -and (-not $WebEvents) -and (Test-Path -LiteralPath $ReportFile)) {
    try {
        Start-Process $ReportFile -ErrorAction SilentlyContinue
    } catch {}
}

# Emit final web event with scores + results count
if ($WebEvents) {
    Write-WebEvent @{
        type           = "done"
        success        = [bool]$state.Success
        partial        = [bool]$state.Partial
        status         = $state.ExecutionStatus
        profile        = $state.Profile
        runId          = $state.RunId
        timedOut       = [bool]$state.TimedOut
        fatalError     = $state.FatalError
        exitCode       = $finalExitCode
        globalScore    = $globalScore
        scores         = $state.HealthScores
        duration       = $duration.TotalSeconds
        durationStr    = (Format-Duration $duration.TotalSeconds)
        securityCount  = $state.SecurityFindings.Count
        iocCount       = $state.IOCFindings.Count
        resultsCount   = $state.Results.Count
        reportFile     = $ReportFile
        jsonFile       = $JsonFile
        promFile       = $PromFile
        logFile        = $LogFile
    }
}

if ($finalExitCode -ne 0) { exit $finalExitCode }
