#requires -Version 5.1

[CmdletBinding()]
param()

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$projectRoot = Split-Path -Parent $PSScriptRoot
Import-Module (Join-Path $projectRoot 'Modules/Core.psm1') -Force -DisableNameChecking
Import-Module (Join-Path $projectRoot 'Modules/Cleanup.psm1') -Force -DisableNameChecking

function Assert-CleanupTest {
    param([bool]$Condition, [string]$Message)
    if (-not $Condition) { throw "Echec du test nettoyage: $Message" }
}

$testId = [Guid]::NewGuid().ToString('N')
$testRoot = Join-Path ([System.IO.Path]::GetTempPath()) "sentinel-cleanup-test-$testId"
$outsideRoot = Join-Path ([System.IO.Path]::GetTempPath()) "sentinel-cleanup-outside-$testId"
$nestedRoot = Join-Path $testRoot 'nested'
$staleFile = Join-Path $nestedRoot 'stale.tmp'
$outsideFile = Join-Path $outsideRoot 'must-remain.tmp'
$linkPath = Join-Path $testRoot 'outside-link'
$logFile = Join-Path $outsideRoot 'test.log'
$linkCreated = $false

try {
    New-Item -ItemType Directory -Path $nestedRoot -Force | Out-Null
    New-Item -ItemType Directory -Path $outsideRoot -Force | Out-Null
    [System.IO.File]::WriteAllText($staleFile, 'stale-data')
    [System.IO.File]::WriteAllText($outsideFile, 'protected-data')

    try {
        New-Item -ItemType SymbolicLink -Path $linkPath -Target $outsideRoot -ErrorAction Stop | Out-Null
        $linkCreated = $true
    } catch {
        Write-Host '[INFO] Création de lien symbolique indisponible; contrôle de jonction ignoré.' -ForegroundColor Yellow
    }

    Initialize-State -LogFile $logFile -DryRun $false -TimeoutMinutes 5 -Config $null -Profile 'Quick' -Version '4.2.0-test'

    $previewBytes = Invoke-SafeCleanup -Path $testRoot -Name 'Test preview' -DryRun
    Assert-CleanupTest (Test-Path -LiteralPath $staleFile) 'DryRun ne doit supprimer aucun fichier'
    Assert-CleanupTest (Test-Path -LiteralPath $outsideFile) 'DryRun doit préserver la cible extérieure'
    Assert-CleanupTest ($previewBytes -eq 10) 'DryRun doit compter uniquement le fichier interne'

    $freedBytes = Invoke-SafeCleanup -Path $testRoot -Name 'Test apply'
    Assert-CleanupTest (-not (Test-Path -LiteralPath $staleFile)) 'le fichier interne doit être supprimé'
    Assert-CleanupTest (Test-Path -LiteralPath $outsideFile) 'la cible extérieure doit rester intacte'
    Assert-CleanupTest ($freedBytes -eq 10) 'le delta libéré doit être exact'
    if ($linkCreated) {
        Assert-CleanupTest (Test-Path -LiteralPath $linkPath) 'le lien symbolique doit être conservé'
        $rootLinkBytes = Invoke-SafeCleanup -Path $linkPath -Name 'Test root link'
        Assert-CleanupTest ($rootLinkBytes -eq 0) 'un lien utilisé comme racine doit être refusé'
        Assert-CleanupTest (Test-Path -LiteralPath $outsideFile) 'une racine liée ne doit jamais nettoyer sa cible'
        Assert-CleanupTest ([int](Get-State).Metrics.CleanupFailureCount -ge 1) 'un refus de racine liée doit remonter comme échec visible'
    }

    $raceFile = Join-Path $testRoot 'race.tmp'
    [System.IO.File]::WriteAllText($raceFile, 'old')
    (Get-Item -LiteralPath $raceFile).LastWriteTimeUtc = (Get-Date).ToUniversalTime().AddHours(-2)
    $raceBefore = Get-Item -LiteralPath $raceFile
    $raceLengthBefore = [long]$raceBefore.Length
    $raceTimeBefore = [datetime]$raceBefore.LastWriteTimeUtc
    [System.IO.File]::WriteAllText($raceFile, 'new-content')
    $raceSafe = Test-CleanupDeletionTargetSafe -RootPath $testRoot -TargetPath $raceFile `
        -ExpectedLength $raceLengthBefore -ExpectedLastWriteTimeUtc $raceTimeBefore `
        -MaximumLastWriteTimeUtc (Get-Date).ToUniversalTime().AddHours(-1)
    Assert-CleanupTest (-not $raceSafe) 'un fichier remplacé ou rajeuni après inventaire doit être refusé'

    Write-Host 'Tests du nettoyage réussis.' -ForegroundColor Green
}
finally {
    if (Test-Path -LiteralPath $testRoot) {
        Remove-Item -LiteralPath $testRoot -Recurse -Force
    }
    if (Test-Path -LiteralPath $outsideRoot) {
        Remove-Item -LiteralPath $outsideRoot -Recurse -Force
    }
}
