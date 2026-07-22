#requires -Version 5.1

[CmdletBinding()]
param()

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$projectRoot = Split-Path -Parent $PSScriptRoot
Import-Module (Join-Path $projectRoot 'Modules/Core.psm1') -Force -DisableNameChecking
$gamingModule = Import-Module (Join-Path $projectRoot 'Modules/Gaming.psm1') -Force -DisableNameChecking -PassThru

function Assert-GamingTest {
    param([bool]$Condition, [string]$Message)
    if (-not $Condition) { throw "Echec du test Gaming: $Message" }
}

$testRoot = Join-Path ([System.IO.Path]::GetTempPath()) ("sentinel-gaming-test-{0}" -f [Guid]::NewGuid().ToString('N'))
$logFile = Join-Path $testRoot 'test.log'
$invalidBackup = Join-Path (Join-Path $testRoot 'GamingBackups') 'gaming_backup_20260721_120000_000_00000000000000000000000000000000.json'
$backupDirectory = Join-Path $testRoot 'GamingBackups'
$linkedBackupTarget = Join-Path $testRoot 'linked-backup-target'

try {
    New-Item -ItemType Directory -Path $testRoot -Force | Out-Null
    $config = '{"gaming":{"enableGameMode":true,"disableGameDvr":true,"setHighPerformancePowerPlan":true,"allowHighPerformanceOnLaptop":false,"deliveryOptimizationBackgroundLimitKbps":0}}' | ConvertFrom-Json
    Initialize-State -LogFile $logFile -DryRun $true -TimeoutMinutes 5 -Config $config -Profile 'Gaming' -Version '4.2.0-test'

    Invoke-GamingProfile -Mode Audit -DryRun
    $state = Get-State
    $auditResult = $state.Results['Gaming Profile']
    Assert-GamingTest ($auditResult.Status -eq 'OK') 'Audit doit réussir même si certains contrôles sont indisponibles'
    Assert-GamingTest ($state.Results.Count -ge 8) 'Audit doit produire les contrôles Gaming détaillés'
    Assert-GamingTest (-not (Test-Path -LiteralPath $backupDirectory)) 'Audit ne doit créer aucune sauvegarde'

    $atomicBackup = Join-Path $backupDirectory 'gaming_backup_20260721_120000_000_22222222222222222222222222222222.json'
    $atomicWriter = { param($Data, $Path) Write-GamingJsonAtomic -Data $Data -Path $Path }
    $null = $gamingModule.Invoke($atomicWriter, @([ordered]@{ TestValue = 1 }, $atomicBackup))
    $null = $gamingModule.Invoke($atomicWriter, @([ordered]@{ TestValue = 2 }, $atomicBackup))
    $atomicData = Get-Content -LiteralPath $atomicBackup -Raw -Encoding UTF8 | ConvertFrom-Json
    Assert-GamingTest ([int]$atomicData.TestValue -eq 2) 'le remplacement atomique doit conserver la nouvelle version valide'
    Remove-Item -LiteralPath $atomicBackup -Force

    $regNoneBackup = [ordered]@{
        Schema = 'Sentinel.GamingProfileBackup'; Version = 1; ComputerName = 'TEST-PC'; UserName = 'TestUser'; UserSid = 'S-1-5-21-1'
        Restored = $false
        RegistryValues = @([ordered]@{
            TargetId = 'GameMode'; Path = 'HKCU:\Software\Microsoft\GameBar'; Name = 'AutoGameModeEnabled'
            KeyExists = $true; ValueExists = $true; Type = 'None'; Value = @(1)
        })
        PowerPlan = [ordered]@{ Managed = $false; Guid = '381b4222-f694-41f0-9685-ff5bb260df2e' }
    }
    $regNoneRejected = $false
    try {
        $null = $gamingModule.Invoke({ param($Backup) Assert-GamingGeneratedBackupReady -Backup $Backup }, @($regNoneBackup))
    } catch {
        $regNoneRejected = $true
    }
    Assert-GamingTest $regNoneRejected 'REG_NONE doit être refusé avant écriture de la sauvegarde'
    Assert-GamingTest (@(Get-ChildItem -LiteralPath $backupDirectory -Filter 'gaming_backup_*.json' -File -ErrorAction SilentlyContinue).Count -eq 0) 'le refus REG_NONE ne doit laisser aucun backup'

    $unknownConfig = '{"gaming":{"enableGameMode":true,"disableGameDvr":true,"setHighPerformancePowerPlan":true,"allowHighPerformanceOnLaptop":true,"deliveryOptimizationBackgroundLimitKbps":0}}' | ConvertFrom-Json
    Initialize-State -LogFile $logFile -DryRun $true -TimeoutMinutes 5 -Config $unknownConfig -Profile 'Gaming' -Version '4.2.0-test'
    $unknownPlanOutput = @($gamingModule.Invoke({
        function Test-IsLaptop { return $false }
        function Get-CimInstance { throw 'Détection matériel simulée indisponible' }
        Get-GamingEnablePlan
    }, @()))
    $unknownPlan = $unknownPlanOutput[-1]
    Assert-GamingTest ($unknownPlan.Config.DeviceType -eq 'Unknown') 'le matériel simulé doit rester inconnu'
    Assert-GamingTest ([string]::IsNullOrWhiteSpace([string]$unknownPlan.PowerPlanGuid)) "l’opt-in laptop ne doit jamais autoriser un matériel inconnu"
    Initialize-State -LogFile $logFile -DryRun $true -TimeoutMinutes 5 -Config $config -Profile 'Gaming' -Version '4.2.0-test'
    $state = Get-State

    New-Item -ItemType Directory -Path $backupDirectory -Force | Out-Null
    [System.IO.File]::WriteAllText($invalidBackup, '{"Schema":"malicious"}', [System.Text.UTF8Encoding]::new($false))
    Invoke-GamingProfile -Mode Restore -BackupFile $invalidBackup -DryRun
    $restoreResult = $state.Results['Gaming Profile']
    Assert-GamingTest ($restoreResult.Status -eq 'ERROR') 'une sauvegarde incompatible doit être refusée'
    Assert-GamingTest ((Get-Content -LiteralPath $invalidBackup -Raw) -eq '{"Schema":"malicious"}') 'un Restore DryRun invalide ne doit pas réécrire le fichier'

    Remove-Item -LiteralPath $invalidBackup -Force
    Remove-Item -LiteralPath $backupDirectory -Force
    New-Item -ItemType Directory -Path $linkedBackupTarget -Force | Out-Null
    $backupLinkCreated = $false
    try {
        New-Item -ItemType SymbolicLink -Path $backupDirectory -Target $linkedBackupTarget -ErrorAction Stop | Out-Null
        $backupLinkCreated = $true
    } catch {
        Write-Host '[INFO] Création de lien symbolique indisponible; contrôle de sauvegarde liée ignoré.' -ForegroundColor Yellow
    }
    if ($backupLinkCreated) {
        $linkedBackup = Join-Path $backupDirectory 'gaming_backup_20260721_120000_000_11111111111111111111111111111111.json'
        [System.IO.File]::WriteAllText((Join-Path $linkedBackupTarget (Split-Path -Leaf $linkedBackup)), '{"Schema":"malicious"}', [System.Text.UTF8Encoding]::new($false))
        Invoke-GamingProfile -Mode Restore -BackupFile $linkedBackup -DryRun
        Assert-GamingTest ($state.Results['Gaming Profile'].Status -eq 'ERROR') 'un dossier GamingBackups lié doit être refusé'
        Assert-GamingTest ((Get-Content -LiteralPath (Join-Path $linkedBackupTarget (Split-Path -Leaf $linkedBackup)) -Raw) -eq '{"Schema":"malicious"}') "la cible d’un dossier lié ne doit pas être modifiée"
    }

    Write-Host 'Tests Gaming réussis.' -ForegroundColor Green
}
finally {
    if (Test-Path -LiteralPath $testRoot) {
        Remove-Item -LiteralPath $testRoot -Recurse -Force
    }
}
