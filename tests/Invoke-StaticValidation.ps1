#Requires -Version 5.1
<#
.SYNOPSIS
    Valide les sources Sentinel sans exécuter la maintenance.

.DESCRIPTION
    Contrôle le parsing PowerShell, l'UTF-8 BOM requis par Windows PowerShell 5.1,
    la configuration JSON et, si Node.js est disponible, la syntaxe JavaScript.
#>

[CmdletBinding()]
param(
    [string]$ProjectRoot,
    [switch]$SkipNode
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
# Résoudre le chemin après la liaison des paramètres : le contexte du script
# n'est pas encore disponible dans leur expression par défaut sous PS 5.1.
if (-not $PSBoundParameters.ContainsKey('ProjectRoot')) {
    $ProjectRoot = Split-Path -Parent $PSScriptRoot
}
$failures = [System.Collections.ArrayList]::new()

function Add-ValidationFailure {
    param([string]$Message)
    [void]$failures.Add($Message)
    Write-Host "[ERREUR] $Message" -ForegroundColor Red
}

$powerShellFiles = @(Get-ChildItem -LiteralPath $ProjectRoot -Recurse -File -ErrorAction Stop |
    Where-Object {
        $_.Extension -in @('.ps1', '.psm1') -and
        $_.FullName -notmatch '[\\/](node_modules|\.git|\.codex-backups|archives)[\\/]'
    })

foreach ($file in $powerShellFiles) {
    $bytes = [System.IO.File]::ReadAllBytes($file.FullName)
    if ($bytes.Length -lt 3 -or $bytes[0] -ne 0xEF -or $bytes[1] -ne 0xBB -or $bytes[2] -ne 0xBF) {
        Add-ValidationFailure "$($file.FullName): BOM UTF-8 absent"
    }
    $sourceText = [System.Text.Encoding]::UTF8.GetString($bytes)
    if ($sourceText -match '(?<!\r)\n' -or $sourceText.Contains("`r`r`n")) {
        Add-ValidationFailure "$($file.FullName): fins de ligne non conformes (CRLF requis)"
    }

    $tokens = $null
    $parseErrors = $null
    [void][System.Management.Automation.Language.Parser]::ParseFile(
        $file.FullName,
        [ref]$tokens,
        [ref]$parseErrors
    )
    foreach ($parseError in @($parseErrors)) {
        Add-ValidationFailure "$($file.FullName):$($parseError.Extent.StartLineNumber) $($parseError.Message)"
    }
}

$configPath = Join-Path $ProjectRoot 'config.example.json'
$config = $null
try {
    $config = Get-Content -LiteralPath $configPath -Raw -Encoding UTF8 | ConvertFrom-Json -ErrorAction Stop
} catch {
    Add-ValidationFailure "$configPath : JSON invalide ($($_.Exception.Message))"
}

if ($config) {
    if ($config.sections.gaming -isnot [bool] -or $config.sections.gaming) {
        Add-ValidationFailure 'config.example.json : sections.gaming doit être le booléen false par défaut'
    }
    foreach ($propertyName in @('enableGameMode', 'disableGameDvr', 'setHighPerformancePowerPlan')) {
        if ($config.gaming.$propertyName -isnot [bool] -or -not $config.gaming.$propertyName) {
            Add-ValidationFailure "config.example.json : gaming.$propertyName doit être le booléen true"
        }
    }
    if ($config.gaming.allowHighPerformanceOnLaptop -isnot [bool] -or $config.gaming.allowHighPerformanceOnLaptop) {
        Add-ValidationFailure 'config.example.json : gaming.allowHighPerformanceOnLaptop doit être le booléen false'
    }
    if ([int64]$config.gaming.deliveryOptimizationBackgroundLimitKbps -ne 0) {
        Add-ValidationFailure 'config.example.json : la limite Delivery Optimization doit être 0 par défaut'
    }
}

$requiredFunctions = @{
    'Modules/Core.psm1' = @('Initialize-State', 'Get-ConfigValue', 'Add-SecurityFinding', 'Set-ExecutionStatus')
    'Modules/HealthChecks.psm1' = @('Invoke-DismCheck', 'Invoke-SfcCheck', 'Invoke-DiskSpaceCheck')
    'Modules/Security.psm1' = @('Invoke-FirewallAudit', 'Invoke-DefenderThreatHistoryAudit', 'Invoke-RdpExposureAudit', 'Invoke-SmbShareAudit')
    'Modules/Performance.psm1' = @('Invoke-MemoryPressureCheck', 'Invoke-StartupAnalyzer')
    'Modules/Gaming.psm1' = @('Invoke-GamingProfile')
    'Modules/Reporting.psm1' = @('Export-HtmlReport', 'Export-JsonReport', 'Export-PrometheusMetrics')
}

foreach ($relativePath in $requiredFunctions.Keys) {
    $modulePath = Join-Path $ProjectRoot $relativePath
    $tokens = $null
    $parseErrors = $null
    $ast = [System.Management.Automation.Language.Parser]::ParseFile(
        $modulePath,
        [ref]$tokens,
        [ref]$parseErrors
    )
    $defined = @($ast.FindAll({
        param($node)
        $node -is [System.Management.Automation.Language.FunctionDefinitionAst]
    }, $true) | ForEach-Object Name)
    foreach ($functionName in $requiredFunctions[$relativePath]) {
        if ($defined -notcontains $functionName) {
            Add-ValidationFailure "$relativePath : fonction requise absente ($functionName)"
        }
    }
}

$orchestratorPath = Join-Path $ProjectRoot 'Windows-Maintenance-v4.ps1'
$orchestratorTokens = $null
$orchestratorErrors = $null
$orchestratorAst = [System.Management.Automation.Language.Parser]::ParseFile(
    $orchestratorPath,
    [ref]$orchestratorTokens,
    [ref]$orchestratorErrors
)

function Get-ValidationSetFromParameter {
    param(
        [Parameter(Mandatory = $true)][object]$Ast,
        [Parameter(Mandatory = $true)][string]$ParameterName
    )
    $parameter = @($Ast.ParamBlock.Parameters | Where-Object { $_.Name.VariablePath.UserPath -eq $ParameterName }) | Select-Object -First 1
    if (-not $parameter) { return @() }
    $attribute = @($parameter.Attributes | Where-Object { $_.TypeName.Name -eq 'ValidateSet' }) | Select-Object -First 1
    if (-not $attribute) { return @() }
    return @($attribute.PositionalArguments | ForEach-Object { $_.Extent.Text.Trim([char[]]@(39, 34)) })
}

$profileValues = @(Get-ValidationSetFromParameter -Ast $orchestratorAst -ParameterName 'Profile')
foreach ($requiredProfile in @('Full', 'Quick', 'Security', 'Gaming', 'Custom')) {
    if ($profileValues -notcontains $requiredProfile) {
        Add-ValidationFailure "Windows-Maintenance-v4.ps1 : profil absent du ValidateSet ($requiredProfile)"
    }
}
$gamingModeValues = @(Get-ValidationSetFromParameter -Ast $orchestratorAst -ParameterName 'GamingMode')
foreach ($requiredMode in @('Audit', 'Enable', 'Restore')) {
    if ($gamingModeValues -notcontains $requiredMode) {
        Add-ValidationFailure "Windows-Maintenance-v4.ps1 : mode Gaming absent du ValidateSet ($requiredMode)"
    }
}

$orchestratorCommands = @($orchestratorAst.FindAll({
    param($node)
    $node -is [System.Management.Automation.Language.CommandAst]
}, $true))
$gamingInvocation = @($orchestratorCommands | Where-Object { $_.GetCommandName() -eq 'Invoke-GamingProfile' }) | Select-Object -First 1
if (-not $gamingInvocation) {
    Add-ValidationFailure 'Windows-Maintenance-v4.ps1 : appel Invoke-GamingProfile absent'
} else {
    $gamingInvocationParameters = @($gamingInvocation.CommandElements | Where-Object {
        $_ -is [System.Management.Automation.Language.CommandParameterAst]
    } | ForEach-Object { $_.ParameterName })
    foreach ($requiredArgument in @('Mode', 'BackupFile', 'DryRun')) {
        if ($gamingInvocationParameters -notcontains $requiredArgument) {
            Add-ValidationFailure "Windows-Maintenance-v4.ps1 : argument Gaming absent ($requiredArgument)"
        }
    }
}
$cisInvocation = @($orchestratorCommands | Where-Object { $_.GetCommandName() -eq 'Invoke-CisMiniBenchmark' }) | Select-Object -First 1
$rdpInvocation = @($orchestratorCommands | Where-Object { $_.GetCommandName() -eq 'Invoke-RdpExposureAudit' }) | Select-Object -First 1
if (-not $cisInvocation -or -not $rdpInvocation -or $cisInvocation.Extent.StartOffset -ge $rdpInvocation.Extent.StartOffset) {
    Add-ValidationFailure 'Windows-Maintenance-v4.ps1 : Mini-CIS doit précéder le nouvel audit RDP'
}
$orchestratorText = [System.IO.File]::ReadAllText($orchestratorPath)
if ($orchestratorText -notmatch '\$ScriptVersion\s*=\s*"4\.2"') {
    Add-ValidationFailure 'Windows-Maintenance-v4.ps1 : ScriptVersion doit valoir 4.2'
}
if ($orchestratorText -notmatch '\$otherEnabledSections' -or $orchestratorText -notmatch 'Gaming \$GamingMode doit être exécuté seul') {
    Add-ValidationFailure "Windows-Maintenance-v4.ps1 : garde d’exclusivité Gaming absent"
}
$lastSkipOffset = $orchestratorText.LastIndexOf('if ($SkipIoc)')
$gamingGuardOffset = $orchestratorText.IndexOf('if ($GamingMode -ne "Audit")')
if ($lastSkipOffset -lt 0 -or $gamingGuardOffset -le $lastSkipOffset -or
    $orchestratorText -notmatch '\$otherEnabledSections\.Count\s+-gt\s+0') {
    Add-ValidationFailure 'Windows-Maintenance-v4.ps1 : validation Gaming doit suivre les switches Skip et tester les sections restantes'
}

$launcherPath = Join-Path $ProjectRoot 'Lancer-Maintenance-v4.bat'
$launcherText = [System.IO.File]::ReadAllText($launcherPath)
if ($launcherText -notmatch 'set "NODE_VERSION=v24\.18\.0"' -or
    $launcherText -notmatch 'set "NODE_SHA256=9a4eb5f1c29c6a2e93852ead46b999e284a6a5ca8bab4d4e241d587d025a52de"' -or
    $launcherText -notmatch 'Get-FileHash') {
    Add-ValidationFailure 'Lancer-Maintenance-v4.bat : Node 24.18.0 et son SHA-256 épinglé sont requis'
}

$gamingModule = $null
try {
    $gamingModule = Import-Module (Join-Path $ProjectRoot 'Modules/Gaming.psm1') -Force -DisableNameChecking -PassThru -ErrorAction Stop
    $exported = @($gamingModule.ExportedFunctions.Keys)
    if ($exported.Count -ne 1 -or $exported[0] -ne 'Invoke-GamingProfile') {
        Add-ValidationFailure 'Modules/Gaming.psm1 : seul Invoke-GamingProfile doit être exporté'
    }
    $gamingCommand = $gamingModule.ExportedFunctions['Invoke-GamingProfile']
    foreach ($parameterName in @('Mode', 'BackupFile', 'DryRun')) {
        if (-not $gamingCommand.Parameters.ContainsKey($parameterName)) {
            Add-ValidationFailure "Modules/Gaming.psm1 : paramètre exporté absent ($parameterName)"
        }
    }
    $modeValidateSet = @($gamingCommand.Parameters['Mode'].Attributes | Where-Object {
        $_ -is [System.Management.Automation.ValidateSetAttribute]
    } | Select-Object -First 1)
    $actualGamingModes = if ($modeValidateSet.Count -eq 1) { @($modeValidateSet[0].ValidValues) } else { @() }
    $missingGamingModes = @(@('Audit', 'Enable', 'Restore') | Where-Object { $actualGamingModes -notcontains $_ })
    if ($actualGamingModes.Count -ne 3 -or
        $missingGamingModes.Count -gt 0) {
        Add-ValidationFailure 'Modules/Gaming.psm1 : ValidateSet de Mode invalide'
    }
} catch {
    Add-ValidationFailure "Modules/Gaming.psm1 : import/contrat impossible ($($_.Exception.Message))"
} finally {
    if ($gamingModule) { Remove-Module $gamingModule -Force -ErrorAction SilentlyContinue }
}

if (-not $SkipNode) {
    $node = Get-Command node -ErrorAction SilentlyContinue
    if ($node) {
        foreach ($relativePath in @('web/server.js', 'web/public/app.js')) {
            $javaScriptPath = Join-Path $ProjectRoot $relativePath
            & $node.Source --check $javaScriptPath
            if ($LASTEXITCODE -ne 0) {
                Add-ValidationFailure "$relativePath : syntaxe JavaScript invalide"
            }
        }
    } else {
        Write-Host '[INFO] Node.js absent, validation JavaScript ignorée' -ForegroundColor Yellow
    }
}

if ($failures.Count -gt 0) {
    Write-Host ''
    Write-Host "Validation échouée: $($failures.Count) erreur(s)." -ForegroundColor Red
    exit 1
}

Write-Host "Validation réussie: $($powerShellFiles.Count) source(s) PowerShell contrôlée(s)." -ForegroundColor Green
exit 0
