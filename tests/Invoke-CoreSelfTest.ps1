#requires -Version 5.1

[CmdletBinding()]
param()

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$projectRoot = Split-Path -Parent $PSScriptRoot
$coreModule = Join-Path $projectRoot 'Modules/Core.psm1'

function Assert-True {
    param(
        [Parameter(Mandatory = $true)]
        [bool]$Condition,

        [Parameter(Mandatory = $true)]
        [string]$Message
    )

    if (-not $Condition) {
        throw "Échec du test : $Message"
    }
}

Import-Module $coreModule -Force -DisableNameChecking

$testRoot = Join-Path ([System.IO.Path]::GetTempPath()) ("sentinel-core-test-{0}" -f [Guid]::NewGuid().ToString('N'))
$logFile = Join-Path $testRoot 'Sentinel-test.log'
$historyFile = Join-Path $testRoot 'history.json'
$configFile = Join-Path $testRoot 'config.json'
$lockFile = Join-Path $testRoot '.maintenance.lock'

try {
    New-Item -ItemType Directory -Path $testRoot -Force | Out-Null

    $configJson = '{"performance":{"pagesInputPerSecondThreshold":20},"nested":{"enabled":true}}'
    [System.IO.File]::WriteAllText($configFile, $configJson, [System.Text.UTF8Encoding]::new($false))
    $config = Get-Content -LiteralPath $configFile -Raw | ConvertFrom-Json

    $initializeParameters = @{
        LogFile        = $logFile
        DryRun         = $false
        TimeoutMinutes = 60
        Config         = $config
        Profile        = 'Quick'
        Version        = '4.2.0-test'
    }
    Initialize-State @initializeParameters
    $state = Get-State

    Assert-True ((Get-ConfigValue -Path 'performance.pagesInputPerSecondThreshold' -Default 10) -eq 20) 'la configuration imbriquée doit être lue'
    Assert-True ((Get-ConfigValue -Path 'missing.value' -Default 42) -eq 42) 'la valeur par défaut doit être retournée'

    Add-SecurityFinding -Severity High -Category 'Performance' -Title 'Test dédupliqué' -Detail 'Premier signal'
    Add-SecurityFinding -Severity High -Category 'Performance' -Title 'Test dédupliqué' -Detail 'Signal répété'

    Assert-True ($state.SecurityFindings.Count -eq 1) 'les constats identiques doivent être dédupliqués'
    Assert-True ($state.HealthScores.Performance -eq 85) 'la pénalité High doit affecter uniquement Performance'
    Assert-True ($state.HealthScores.Security -eq 100) 'le score Sécurité ne doit pas être pénalisé par un constat Performance'

    $lock = Initialize-LockFile -LockFile $lockFile -RunId $state.RunId
    Assert-True ($null -ne $lock) 'le premier verrou doit être acquis'
    $secondLockRejected = $false
    try {
        Initialize-LockFile -LockFile $lockFile -RunId $state.RunId | Out-Null
    } catch {
        $secondLockRejected = $true
    }
    Assert-True $secondLockRejected 'un second verrou concurrent doit être refusé'
    Remove-LockFile -LockFile $lockFile -RunId $state.RunId
    Assert-True (-not (Test-Path -LiteralPath $lockFile)) 'le verrou propriétaire doit être supprimé'

    Set-ExecutionStatus -Status Success
    Save-HistoryEntry -HistoryFile $historyFile -MaxEntries 30 | Out-Null
    Set-ExecutionStatus -Status Partial
    Save-HistoryEntry -HistoryFile $historyFile -MaxEntries 30 | Out-Null

    $history = @(Get-Content -LiteralPath $historyFile -Raw | ConvertFrom-Json)
    Assert-True ($history.Count -eq 1) "un même RunId ne doit produire qu'une entrée d'historique"
    Assert-True ($history[0].Status -eq 'Partial') 'la dernière version du statut doit remplacer la précédente'

    $state.DeadlineUTC = [DateTime]::UtcNow.AddSeconds(-1)
    Assert-True (Test-Timeout) 'le dépassement de délai doit être détecté'
    Assert-True ($state.ExecutionStatus -eq 'TimedOut') 'le statut doit devenir TimedOut'
    Assert-True ($state.ExitCode -eq 124) 'le timeout doit utiliser le code de sortie 124'

    Write-Host 'Tests du cœur réussis.' -ForegroundColor Green
}
finally {
    if (Test-Path -LiteralPath $lockFile) {
        Remove-LockFile -LockFile $lockFile -RunId $state.RunId
    }
    if (Test-Path -LiteralPath $testRoot) {
        Remove-Item -LiteralPath $testRoot -Recurse -Force
    }
}
