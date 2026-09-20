# ============================================================
# Gaming.psm1 - Auditable and reversible gaming profile
# Windows PowerShell 5.1 compatible
# ============================================================

$script:GamingBackupSchema = "Sentinel.GamingProfileBackup"
$script:GamingBackupVersion = 1
$script:GamingHighPerformanceGuid = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c"

# This is the complete mutation allowlist. Backup files are untrusted input:
# restore never accepts a registry path/name outside this table.
$script:GamingRegistryTargets = [ordered]@{
    GameMode = [ordered]@{
        Id = "GameMode"
        Path = "HKCU:\Software\Microsoft\GameBar"
        Name = "AutoGameModeEnabled"
    }
    GameDvrCapture = [ordered]@{
        Id = "GameDvrCapture"
        Path = "HKCU:\Software\Microsoft\Windows\CurrentVersion\GameDVR"
        Name = "AppCaptureEnabled"
    }
    GameDvrConfigStore = [ordered]@{
        Id = "GameDvrConfigStore"
        Path = "HKCU:\System\GameConfigStore"
        Name = "GameDVR_Enabled"
    }
    GameDvrPolicy = [ordered]@{
        Id = "GameDvrPolicy"
        Path = "HKLM:\SOFTWARE\Policies\Microsoft\Windows\GameDVR"
        Name = "AllowGameDVR"
    }
    DeliveryOptimizationBackground = [ordered]@{
        Id = "DeliveryOptimizationBackground"
        Path = "HKLM:\SOFTWARE\Policies\Microsoft\Windows\DeliveryOptimization"
        Name = "DOMaxBackgroundDownloadBandwidth"
    }
}

function Get-GamingObjectProperty {
    param(
        [Parameter(Mandatory = $true)][object]$Object,
        [Parameter(Mandatory = $true)][string]$Name,
        [switch]$Required
    )

    $property = $Object.PSObject.Properties[$Name]
    if (-not $property) {
        if ($Required) { throw "Propriete obligatoire absente: $Name" }
        return $null
    }
    return $property.Value
}

function Get-GamingCurrentIdentity {
    $sid = $null
    try {
        $sid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
    } catch {}

    return [ordered]@{
        ComputerName = [string]$env:COMPUTERNAME
        UserName = [string]$env:USERNAME
        UserSid = $sid
    }
}

function Get-GamingConfigBool {
    param([string]$Path, [bool]$Default = $false)
    $raw = Get-ConfigValue -Path $Path -Default $Default
    if ($raw -is [bool]) { return $raw }

    $parsed = $false
    if ([bool]::TryParse([string]$raw, [ref]$parsed)) { return $parsed }
    switch ([string]$raw) {
        "1" { return $true }
        "0" { return $false }
        default {
            Write-Log "Configuration invalide pour ${Path}; valeur par defaut utilisee" "WARN"
            return $Default
        }
    }
}

function Get-GamingConfigInt64 {
    param([string]$Path, [int64]$Default = 0)
    $raw = Get-ConfigValue -Path $Path -Default $Default
    $parsed = [int64]0
    if (-not [int64]::TryParse([string]$raw, [ref]$parsed)) {
        throw "Configuration invalide pour ${Path}: '$raw'"
    }
    return $parsed
}

function Get-GamingRegistryTarget {
    param(
        [string]$Id,
        [string]$Path,
        [string]$Name
    )

    foreach ($target in $script:GamingRegistryTargets.Values) {
        $idMatches = [string]::Equals([string]$target.Id, [string]$Id, [StringComparison]::OrdinalIgnoreCase)
        $pathMatches = [string]::Equals([string]$target.Path, [string]$Path, [StringComparison]::OrdinalIgnoreCase)
        $nameMatches = [string]::Equals([string]$target.Name, [string]$Name, [StringComparison]::OrdinalIgnoreCase)
        if ($idMatches -and $pathMatches -and $nameMatches) { return $target }
    }
    return $null
}

function Get-GamingRegistryState {
    param(
        [Parameter(Mandatory = $true)][string]$Path,
        [Parameter(Mandatory = $true)][string]$Name,
        [string]$TargetId,
        [switch]$Strict
    )

    $key = $null
    $state = [ordered]@{
        TargetId = $TargetId
        Path = $Path
        Name = $Name
        KeyExists = $false
        ValueExists = $false
        Type = $null
        Value = $null
        ReadError = $null
    }

    try {
        if (-not (Test-Path -LiteralPath $Path)) { return $state }
        $state.KeyExists = $true
        $key = Get-Item -LiteralPath $Path -ErrorAction Stop
        $valueNames = @($key.GetValueNames())
        if (-not ($valueNames -contains $Name)) { return $state }

        $state.ValueExists = $true
        $state.Type = [string]$key.GetValueKind($Name)
        $state.Value = $key.GetValue(
            $Name,
            $null,
            [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames
        )
        return $state
    } catch {
        $state.ReadError = $_.Exception.Message
        if ($Strict) { throw "Lecture registre impossible pour $Path\$Name : $($_.Exception.Message)" }
        return $state
    } finally {
        if ($key -and $key.PSObject.Methods['Close']) { $key.Close() }
    }
}

function Convert-GamingRegistryValueForRestore {
    param([string]$Type, [object]$Value)

    switch ($Type) {
        "DWord" {
            $parsed = [uint64]0
            if (-not [uint64]::TryParse([string]$Value, [ref]$parsed) -or $parsed -gt [uint32]::MaxValue) {
                throw "Valeur DWord invalide dans la sauvegarde"
            }
            return [uint32]$parsed
        }
        "QWord" {
            $parsed = [uint64]0
            if (-not [uint64]::TryParse([string]$Value, [ref]$parsed)) {
                throw "Valeur QWord invalide dans la sauvegarde"
            }
            return $parsed
        }
        { $_ -in @("String", "ExpandString") } {
            if ($null -eq $Value) { return "" }
            if ($Value -isnot [string]) { throw "Valeur texte invalide dans la sauvegarde" }
            return [string]$Value
        }
        "MultiString" {
            if ($null -eq $Value) { return [string[]]@() }
            $items = @($Value)
            foreach ($item in $items) {
                if ($item -isnot [string]) { throw "Valeur MultiString invalide dans la sauvegarde" }
            }
            return [string[]]$items
        }
        "Binary" {
            $bytes = [System.Collections.ArrayList]::new()
            foreach ($item in @($Value)) {
                $parsed = 0
                if (-not [int]::TryParse([string]$item, [ref]$parsed) -or $parsed -lt 0 -or $parsed -gt 255) {
                    throw "Valeur binaire invalide dans la sauvegarde"
                }
                [void]$bytes.Add([byte]$parsed)
            }
            return [byte[]]$bytes.ToArray([byte])
        }
        default { throw "Type registre non autorise: $Type" }
    }
}

function Test-GamingRegistryStateMatches {
    param(
        [Parameter(Mandatory = $true)][object]$Current,
        [Parameter(Mandatory = $true)][object]$Desired
    )

    if ([bool]$Current.ValueExists -ne [bool]$Desired.ValueExists) { return $false }
    if (-not [bool]$Desired.ValueExists) { return $true }
    if (-not [string]::Equals([string]$Current.Type, [string]$Desired.Type, [StringComparison]::OrdinalIgnoreCase)) { return $false }

    $desiredValue = Convert-GamingRegistryValueForRestore -Type ([string]$Desired.Type) -Value $Desired.Value
    switch ([string]$Desired.Type) {
        "Binary" { return ([Convert]::ToBase64String([byte[]]$Current.Value) -eq [Convert]::ToBase64String([byte[]]$desiredValue)) }
        "MultiString" { return ((@($Current.Value) -join "`0") -ceq (@($desiredValue) -join "`0")) }
        default { return ([string]$Current.Value -ceq [string]$desiredValue) }
    }
}

function Set-GamingRegistryState {
    param([Parameter(Mandatory = $true)][object]$State)

    $target = Get-GamingRegistryTarget -Id ([string]$State.TargetId) -Path ([string]$State.Path) -Name ([string]$State.Name)
    if (-not $target) { throw "Cible registre hors allowlist: $($State.Path)\$($State.Name)" }

    $current = Get-GamingRegistryState -Path $target.Path -Name $target.Name -TargetId $target.Id -Strict
    if (Test-GamingRegistryStateMatches -Current $current -Desired $State) {
        return
    }

    if (-not [bool]$State.ValueExists) {
        if ($current.ValueExists) {
            Remove-ItemProperty -LiteralPath $target.Path -Name $target.Name -ErrorAction Stop
        }
        $verifiedAbsent = Get-GamingRegistryState -Path $target.Path -Name $target.Name -TargetId $target.Id -Strict
        if ($verifiedAbsent.ValueExists) {
            throw "Verification de suppression echouee pour $($target.Path)\$($target.Name)"
        }
        # Ne jamais supprimer la clé elle-même. Une autre application pourrait
        # y créer une valeur entre le contrôle et Remove-Item; conserver une clé
        # vide est sans effet et évite toute perte de données concurrentes.
        return
    }

    $valueType = [string]$State.Type
    $value = Convert-GamingRegistryValueForRestore -Type $valueType -Value $State.Value
    if (-not (Test-Path -LiteralPath $target.Path)) {
        New-Item -Path $target.Path -Force -ErrorAction Stop | Out-Null
    }
    if ($current.ValueExists -and -not [string]::Equals([string]$current.Type, $valueType, [StringComparison]::OrdinalIgnoreCase)) {
        Remove-ItemProperty -LiteralPath $target.Path -Name $target.Name -ErrorAction Stop
    }
    New-ItemProperty -LiteralPath $target.Path -Name $target.Name -Value $value -PropertyType $valueType -Force -ErrorAction Stop | Out-Null

    $verified = Get-GamingRegistryState -Path $target.Path -Name $target.Name -TargetId $target.Id -Strict
    if (-not (Test-GamingRegistryStateMatches -Current $verified -Desired $State)) {
        throw "Verification registre echouee pour $($target.Path)\$($target.Name)"
    }
}

function New-GamingDesiredRegistryState {
    param(
        [Parameter(Mandatory = $true)][object]$Target,
        [Parameter(Mandatory = $true)][uint32]$Value,
        [Parameter(Mandatory = $true)][string]$Description
    )

    return [ordered]@{
        TargetId = $Target.Id
        Path = $Target.Path
        Name = $Target.Name
        KeyExists = $true
        ValueExists = $true
        Type = "DWord"
        Value = $Value
        Description = $Description
    }
}

function Invoke-GamingNativeCommand {
    param(
        [Parameter(Mandatory = $true)][string]$FilePath,
        [string[]]$Arguments = @()
    )

    try {
        $LASTEXITCODE = $null
        $output = & $FilePath @Arguments 2>&1 | Out-String
        $exitCode = $LASTEXITCODE
        if ($null -eq $exitCode) { $exitCode = 0 }
        return [ordered]@{
            Success = ($exitCode -eq 0)
            ExitCode = [int64]$exitCode
            Output = ($output -replace "`0", "").Trim()
        }
    } catch {
        return [ordered]@{
            Success = $false
            ExitCode = -1
            Output = $_.Exception.Message
        }
    }
}

function Test-GamingPowerGuid {
    param([string]$Guid)
    return ($Guid -match '^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$')
}

function Get-GamingActivePowerPlan {
    param([switch]$Strict)

    $result = Invoke-GamingNativeCommand -FilePath "powercfg.exe" -Arguments @("/getactivescheme")
    if (-not $result.Success) {
        if ($Strict) { throw "Lecture du plan d'alimentation impossible (code $($result.ExitCode)): $($result.Output)" }
        return [ordered]@{ Guid = $null; Name = $null; ExitCode = $result.ExitCode; ReadError = $result.Output }
    }

    $guidMatch = [regex]::Match($result.Output, '(?i)[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}')
    if (-not $guidMatch.Success) {
        if ($Strict) { throw "GUID du plan d'alimentation introuvable dans powercfg" }
        return [ordered]@{ Guid = $null; Name = $null; ExitCode = $result.ExitCode; ReadError = "GUID introuvable" }
    }

    $name = $null
    $nameMatch = [regex]::Match($result.Output, '\(([^\r\n()]*)\)\s*$')
    if ($nameMatch.Success) { $name = $nameMatch.Groups[1].Value.Trim() }
    return [ordered]@{
        Guid = $guidMatch.Value.ToLowerInvariant()
        Name = $name
        ExitCode = $result.ExitCode
        ReadError = $null
    }
}

function Set-GamingActivePowerPlan {
    param([Parameter(Mandatory = $true)][string]$Guid)
    if (-not (Test-GamingPowerGuid -Guid $Guid)) { throw "GUID de plan d'alimentation invalide" }

    $result = Invoke-GamingNativeCommand -FilePath "powercfg.exe" -Arguments @("/setactive", $Guid)
    if (-not $result.Success) {
        throw "Activation du plan d'alimentation echouee (code $($result.ExitCode)): $($result.Output)"
    }
    $verified = Get-GamingActivePowerPlan -Strict
    if (-not [string]::Equals($verified.Guid, $Guid, [StringComparison]::OrdinalIgnoreCase)) {
        throw "Le plan d'alimentation actif ne correspond pas au GUID demande"
    }
}

function Get-GamingBackupDirectory {
    $state = Get-State
    if (-not $state -or [string]::IsNullOrWhiteSpace([string]$state.LogFile)) { return $null }
    $logDirectory = Split-Path -Parent ([string]$state.LogFile)
    if ([string]::IsNullOrWhiteSpace($logDirectory)) { return $null }
    return (Join-Path $logDirectory "GamingBackups")
}

function Assert-GamingPathWithoutReparsePoint {
    param(
        [Parameter(Mandatory = $true)][string]$Path,
        [switch]$AllowMissing
    )

    $fullPath = [System.IO.Path]::GetFullPath($Path)
    if ($env:OS -ne 'Windows_NT') {
        if (Test-Path -LiteralPath $fullPath) {
            $unixItem = Get-Item -LiteralPath $fullPath -Force -ErrorAction Stop
            if ($unixItem.Attributes -band [System.IO.FileAttributes]::ReparsePoint) {
                throw "Jonction ou lien symbolique interdit dans le chemin de sauvegarde: $fullPath"
            }
        } elseif (-not $AllowMissing) {
            throw "Composant de sauvegarde introuvable: $fullPath"
        }
        return $fullPath
    }
    $root = [System.IO.Path]::GetPathRoot($fullPath)
    if ([string]::IsNullOrWhiteSpace($root)) { throw "Chemin de sauvegarde sans racine" }

    $current = $root
    $separatorChars = [char[]]@(
        [System.IO.Path]::DirectorySeparatorChar,
        [System.IO.Path]::AltDirectorySeparatorChar
    )
    foreach ($segment in $fullPath.Substring($root.Length).Split($separatorChars, [System.StringSplitOptions]::RemoveEmptyEntries)) {
        $current = Join-Path $current $segment
        if (-not (Test-Path -LiteralPath $current)) {
            if ($AllowMissing) { continue }
            throw "Composant de sauvegarde introuvable: $current"
        }
        $item = Get-Item -LiteralPath $current -Force -ErrorAction Stop
        if ($item.Attributes -band [System.IO.FileAttributes]::ReparsePoint) {
            throw "Jonction ou lien symbolique interdit dans le chemin de sauvegarde: $current"
        }
    }
    return $fullPath
}

function Get-GamingValidatedBackupPath {
    param(
        [Parameter(Mandatory = $true)][string]$Path,
        [switch]$AllowMissing
    )

    $backupDirectory = Get-GamingBackupDirectory
    if ([string]::IsNullOrWhiteSpace($backupDirectory)) { throw "Dossier de sauvegarde gaming indisponible" }

    $baseFullPath = [System.IO.Path]::GetFullPath($backupDirectory)
    $candidateFullPath = [System.IO.Path]::GetFullPath($Path)
    $candidateParent = [System.IO.Path]::GetDirectoryName($candidateFullPath)
    if (-not [string]::Equals($candidateParent, $baseFullPath, [StringComparison]::OrdinalIgnoreCase)) {
        throw "La sauvegarde doit se trouver directement dans GamingBackups"
    }

    $leafName = [System.IO.Path]::GetFileName($candidateFullPath)
    if ($leafName -notmatch '^gaming_backup_\d{8}_\d{6}_\d{3}_[a-fA-F0-9]{32}\.json$') {
        throw "Nom de sauvegarde gaming invalide"
    }

    if (Test-Path -LiteralPath $baseFullPath) {
        $null = Assert-GamingPathWithoutReparsePoint -Path $baseFullPath
    } else {
        $baseParent = [System.IO.Path]::GetDirectoryName($baseFullPath)
        $null = Assert-GamingPathWithoutReparsePoint -Path $baseParent
    }
    $null = Assert-GamingPathWithoutReparsePoint -Path $candidateFullPath -AllowMissing:$AllowMissing
    return $candidateFullPath
}

function Write-GamingJsonAtomic {
    param(
        [Parameter(Mandatory = $true)][object]$Data,
        [Parameter(Mandatory = $true)][string]$Path
    )

    $Path = Get-GamingValidatedBackupPath -Path $Path -AllowMissing
    $directory = Split-Path -Parent $Path
    if (-not (Test-Path -LiteralPath $directory -PathType Container)) {
        New-Item -Path $directory -ItemType Directory -Force -ErrorAction Stop | Out-Null
    }
    # Revalider après création pour empêcher toute redirection par jonction.
    $Path = Get-GamingValidatedBackupPath -Path $Path -AllowMissing

    $temporaryPath = Join-Path $directory (".{0}.{1}.tmp" -f (Split-Path -Leaf $Path), [Guid]::NewGuid().ToString("N"))
    try {
        $json = $Data | ConvertTo-Json -Depth 12
        Set-Content -LiteralPath $temporaryPath -Value $json -Encoding UTF8 -NoNewline -ErrorAction Stop
        $null = Get-Content -LiteralPath $temporaryPath -Raw -Encoding UTF8 -ErrorAction Stop | ConvertFrom-Json -ErrorAction Stop
        $Path = Get-GamingValidatedBackupPath -Path $Path -AllowMissing

        if (Test-Path -LiteralPath $Path) {
            $replacementBackupPath = Join-Path $directory (".{0}.{1}.previous" -f (Split-Path -Leaf $Path), [Guid]::NewGuid().ToString("N"))
            try {
                [System.IO.File]::Replace($temporaryPath, $Path, $replacementBackupPath)
                Remove-Item -LiteralPath $replacementBackupPath -Force -ErrorAction SilentlyContinue
            } catch {
                throw "Remplacement atomique de la sauvegarde impossible: $($_.Exception.Message)"
            }
        } else {
            [System.IO.File]::Move($temporaryPath, $Path)
        }
    } catch {
        Remove-Item -LiteralPath $temporaryPath -Force -ErrorAction SilentlyContinue
        throw
    }
}

function Assert-GamingBackupValue {
    param([Parameter(Mandatory = $true)][object]$Entry)

    $targetId = [string](Get-GamingObjectProperty -Object $Entry -Name "TargetId" -Required)
    $path = [string](Get-GamingObjectProperty -Object $Entry -Name "Path" -Required)
    $name = [string](Get-GamingObjectProperty -Object $Entry -Name "Name" -Required)
    $target = Get-GamingRegistryTarget -Id $targetId -Path $path -Name $name
    if (-not $target) { throw "Cible registre interdite dans la sauvegarde: $path\$name" }

    $valueExists = Get-GamingObjectProperty -Object $Entry -Name "ValueExists" -Required
    if ($valueExists -isnot [bool]) { throw "ValueExists doit etre booleen pour $targetId" }
    $keyExists = Get-GamingObjectProperty -Object $Entry -Name "KeyExists" -Required
    if ($keyExists -isnot [bool]) { throw "KeyExists doit etre booleen pour $targetId" }
    if ($valueExists -and -not $keyExists) { throw "Etat registre incoherent pour ${targetId}: valeur presente dans une cle absente" }

    if ($valueExists) {
        $type = [string](Get-GamingObjectProperty -Object $Entry -Name "Type" -Required)
        # REG_NONE/Unknown ne sont pas restaurés via New-ItemProperty sous
        # Windows PowerShell 5.1. Refuser avant toute mutation garantit le rollback.
        if ($type -notin @("DWord", "QWord", "String", "ExpandString", "MultiString", "Binary")) {
            throw "Type registre invalide pour ${targetId}: $type"
        }
        $value = Get-GamingObjectProperty -Object $Entry -Name "Value" -Required
        $null = Convert-GamingRegistryValueForRestore -Type $type -Value $value
    }
}

function Assert-GamingGeneratedBackupReady {
    param([Parameter(Mandatory = $true)][object]$Backup)

    if ([string](Get-GamingObjectProperty -Object $Backup -Name 'Schema' -Required) -ne $script:GamingBackupSchema -or
        [int64](Get-GamingObjectProperty -Object $Backup -Name 'Version' -Required) -ne $script:GamingBackupVersion) {
        throw 'Sauvegarde gaming générée avec un schéma incohérent'
    }

    $computerName = [string](Get-GamingObjectProperty -Object $Backup -Name 'ComputerName' -Required)
    $userName = [string](Get-GamingObjectProperty -Object $Backup -Name 'UserName' -Required)
    $userSid = [string](Get-GamingObjectProperty -Object $Backup -Name 'UserSid' -Required)
    if ([string]::IsNullOrWhiteSpace($computerName) -or [string]::IsNullOrWhiteSpace($userName) -or
        $userSid -notmatch '^S-\d+(?:-\d+)+$') {
        throw 'Identité locale invalide: sauvegarde gaming impossible'
    }

    $registryValues = @((Get-GamingObjectProperty -Object $Backup -Name 'RegistryValues' -Required))
    if ($registryValues.Count -gt $script:GamingRegistryTargets.Count) {
        throw 'Trop de valeurs registre dans la sauvegarde générée'
    }
    $seen = @{}
    foreach ($entry in $registryValues) {
        Assert-GamingBackupValue -Entry $entry
        $identityKey = (([string]$entry.Path) + '|' + ([string]$entry.Name)).ToLowerInvariant()
        if ($seen.ContainsKey($identityKey)) { throw 'Valeur registre dupliquée dans la sauvegarde générée' }
        $seen[$identityKey] = $true
    }

    $powerPlan = Get-GamingObjectProperty -Object $Backup -Name 'PowerPlan' -Required
    $managed = Get-GamingObjectProperty -Object $powerPlan -Name 'Managed' -Required
    $powerGuid = [string](Get-GamingObjectProperty -Object $powerPlan -Name 'Guid' -Required)
    if ($managed -isnot [bool] -or -not (Test-GamingPowerGuid -Guid $powerGuid)) {
        throw "Plan d’alimentation invalide dans la sauvegarde générée"
    }

    $restored = Get-GamingObjectProperty -Object $Backup -Name 'Restored' -Required
    if ($restored -isnot [bool] -or $restored) { throw 'Marqueur initial de sauvegarde gaming invalide' }
}

function Read-GamingBackup {
    param([Parameter(Mandatory = $true)][string]$Path)

    $Path = Get-GamingValidatedBackupPath -Path $Path
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { throw "Sauvegarde gaming introuvable: $Path" }
    $file = Get-Item -LiteralPath $Path -Force -ErrorAction Stop
    if ($file.Attributes -band [System.IO.FileAttributes]::ReparsePoint) { throw "Fichier de sauvegarde lié interdit" }
    if ($file.Length -gt 1MB) { throw "Sauvegarde gaming trop volumineuse ou corrompue" }

    try {
        $backup = Get-Content -LiteralPath $file.FullName -Raw -Encoding UTF8 -ErrorAction Stop | ConvertFrom-Json -ErrorAction Stop
    } catch {
        throw "JSON de sauvegarde invalide: $($_.Exception.Message)"
    }

    $schemaValue = Get-GamingObjectProperty -Object $backup -Name "Schema" -Required
    $version = Get-GamingObjectProperty -Object $backup -Name "Version" -Required
    if ($schemaValue -isnot [string] -or $schemaValue -ne $script:GamingBackupSchema) {
        throw "Schema ou version de sauvegarde incompatible"
    }
    if (($version -isnot [int]) -and ($version -isnot [long])) { throw "Version de sauvegarde non entiere" }
    if ([int64]$version -ne $script:GamingBackupVersion) { throw "Schema ou version de sauvegarde incompatible" }

    $backupIdValue = Get-GamingObjectProperty -Object $backup -Name "BackupId" -Required
    if ($backupIdValue -isnot [string]) { throw "BackupId doit etre une chaine" }
    $backupId = [string]$backupIdValue
    $parsedBackupId = [Guid]::Empty
    if (-not [Guid]::TryParse($backupId, [ref]$parsedBackupId)) { throw "BackupId invalide" }
    $createdAtValue = Get-GamingObjectProperty -Object $backup -Name "CreatedAt" -Required
    $parsedCreatedAt = [DateTimeOffset]::MinValue
    if ($createdAtValue -isnot [string] -or -not [DateTimeOffset]::TryParse([string]$createdAtValue, [ref]$parsedCreatedAt)) {
        throw "CreatedAt invalide dans la sauvegarde"
    }
    $restored = Get-GamingObjectProperty -Object $backup -Name "Restored" -Required
    if ($restored -isnot [bool]) { throw "Le marqueur Restored doit etre booleen" }
    $restoredAt = Get-GamingObjectProperty -Object $backup -Name "RestoredAt" -Required
    $restoredReason = Get-GamingObjectProperty -Object $backup -Name "RestoredReason" -Required
    $restoredBy = Get-GamingObjectProperty -Object $backup -Name "RestoredBy" -Required
    if ($null -ne $restoredAt -and $restoredAt -isnot [string]) { throw "RestoredAt doit etre nul ou textuel" }
    if ($null -ne $restoredReason -and $restoredReason -isnot [string]) { throw "RestoredReason doit etre nul ou textuel" }
    if ($null -ne $restoredBy -and $restoredBy -isnot [string]) { throw "RestoredBy doit etre nul ou textuel" }
    if ($restored) {
        $parsedRestoredAt = [DateTimeOffset]::MinValue
        if ([string]::IsNullOrWhiteSpace([string]$restoredAt) -or -not [DateTimeOffset]::TryParse([string]$restoredAt, [ref]$parsedRestoredAt)) {
            throw "Marqueur Restored incoherent: RestoredAt invalide"
        }
        if ([string]::IsNullOrWhiteSpace([string]$restoredReason) -or [string]::IsNullOrWhiteSpace([string]$restoredBy)) {
            throw "Marqueur Restored incomplet"
        }
    } elseif ($null -ne $restoredAt -or $null -ne $restoredReason -or $null -ne $restoredBy) {
        throw "Marqueur Restored incoherent"
    }

    $identity = Get-GamingCurrentIdentity
    $computerNameValue = Get-GamingObjectProperty -Object $backup -Name "ComputerName" -Required
    if ($computerNameValue -isnot [string] -or [string]::IsNullOrWhiteSpace($computerNameValue)) { throw "ComputerName invalide dans la sauvegarde" }
    $computerName = [string]$computerNameValue
    $userName = Get-GamingObjectProperty -Object $backup -Name "UserName" -Required
    if ($userName -isnot [string] -or [string]::IsNullOrWhiteSpace($userName)) { throw "UserName invalide dans la sauvegarde" }
    $userSid = Get-GamingObjectProperty -Object $backup -Name "UserSid" -Required
    if ($userSid -isnot [string] -or [string]::IsNullOrWhiteSpace($userSid) -or $userSid -notmatch '^S-\d+(?:-\d+)+$') {
        throw "UserSid invalide dans la sauvegarde"
    }
    if (-not [string]::Equals($computerName, $identity.ComputerName, [StringComparison]::OrdinalIgnoreCase)) {
        throw "Cette sauvegarde appartient a un autre ordinateur"
    }
    if (-not [string]::Equals([string]$userSid, [string]$identity.UserSid, [StringComparison]::OrdinalIgnoreCase)) {
        throw "Cette sauvegarde appartient a un autre utilisateur"
    }

    $registryValuesRaw = Get-GamingObjectProperty -Object $backup -Name "RegistryValues" -Required
    $registryValues = @($registryValuesRaw)
    if ($registryValues.Count -gt $script:GamingRegistryTargets.Count) { throw "Trop de valeurs registre dans la sauvegarde" }
    $seen = @{}
    foreach ($entry in $registryValues) {
        Assert-GamingBackupValue -Entry $entry
        $identityKey = (([string]$entry.Path) + "|" + ([string]$entry.Name)).ToLowerInvariant()
        if ($seen.ContainsKey($identityKey)) { throw "Valeur registre dupliquee dans la sauvegarde" }
        $seen[$identityKey] = $true
    }

    $powerPlan = Get-GamingObjectProperty -Object $backup -Name "PowerPlan" -Required
    $managed = Get-GamingObjectProperty -Object $powerPlan -Name "Managed" -Required
    if ($managed -isnot [bool]) { throw "PowerPlan.Managed doit etre booleen" }
    $guidValue = Get-GamingObjectProperty -Object $powerPlan -Name "Guid" -Required
    if ($guidValue -isnot [string]) { throw "PowerPlan.Guid doit etre textuel" }
    $guid = [string]$guidValue
    if (-not (Test-GamingPowerGuid -Guid $guid)) { throw "GUID de plan d'alimentation invalide dans la sauvegarde" }

    return [ordered]@{
        Path = $file.FullName
        Data = $backup
        RegistryValues = $registryValues
        PowerPlan = $powerPlan
    }
}

function Get-LatestGamingBackup {
    $directory = Get-GamingBackupDirectory
    if (-not $directory -or -not (Test-Path -LiteralPath $directory -PathType Container)) {
        throw "Aucun dossier de sauvegarde gaming disponible"
    }
    $null = Assert-GamingPathWithoutReparsePoint -Path $directory

    $files = @(Get-ChildItem -LiteralPath $directory -Filter "gaming_backup_*.json" -File -ErrorAction Stop |
        Sort-Object LastWriteTimeUtc -Descending)
    foreach ($file in $files) {
        # A corrupt newer backup is a hard stop. Never silently fall back to an
        # older file when the latest candidate cannot be trusted.
        $candidate = Read-GamingBackup -Path $file.FullName
        if (-not [bool](Get-GamingObjectProperty -Object $candidate.Data -Name "Restored" -Required)) {
            return $candidate
        }
    }
    throw "Aucune sauvegarde gaming non restauree disponible"
}

function Set-GamingBackupRestoredMarker {
    param(
        [Parameter(Mandatory = $true)][object]$BackupRecord,
        [Parameter(Mandatory = $true)][string]$Reason
    )

    $data = $BackupRecord.Data
    $data.Restored = $true
    $data.RestoredAt = (Get-Date).ToString("o")
    $data.RestoredReason = $Reason
    $data.RestoredBy = [string]$env:USERNAME
    Write-GamingJsonAtomic -Data $data -Path $BackupRecord.Path
}

function Get-GamingAuditData {
    $gameModeTarget = $script:GamingRegistryTargets.GameMode
    $captureTarget = $script:GamingRegistryTargets.GameDvrCapture
    $configStoreTarget = $script:GamingRegistryTargets.GameDvrConfigStore
    $policyTarget = $script:GamingRegistryTargets.GameDvrPolicy
    $doTarget = $script:GamingRegistryTargets.DeliveryOptimizationBackground

    $gameMode = Get-GamingRegistryState -Path $gameModeTarget.Path -Name $gameModeTarget.Name -TargetId $gameModeTarget.Id
    $capture = Get-GamingRegistryState -Path $captureTarget.Path -Name $captureTarget.Name -TargetId $captureTarget.Id
    $configStore = Get-GamingRegistryState -Path $configStoreTarget.Path -Name $configStoreTarget.Name -TargetId $configStoreTarget.Id
    $gameDvrPolicy = Get-GamingRegistryState -Path $policyTarget.Path -Name $policyTarget.Name -TargetId $policyTarget.Id
    $deliveryOptimization = Get-GamingRegistryState -Path $doTarget.Path -Name $doTarget.Name -TargetId $doTarget.Id

    $hags = Get-GamingRegistryState -Path "HKLM:\SYSTEM\CurrentControlSet\Control\GraphicsDrivers" -Name "HwSchMode" -TargetId "AuditOnlyHags"
    $vbs = Get-GamingRegistryState -Path "HKLM:\SYSTEM\CurrentControlSet\Control\DeviceGuard" -Name "EnableVirtualizationBasedSecurity" -TargetId "AuditOnlyVbs"
    $memoryIntegrity = Get-GamingRegistryState -Path "HKLM:\SYSTEM\CurrentControlSet\Control\DeviceGuard\Scenarios\HypervisorEnforcedCodeIntegrity" -Name "Enabled" -TargetId "AuditOnlyMemoryIntegrity"

    $deviceGuardRuntime = [ordered]@{
        Available = $false
        VirtualizationBasedSecurityStatus = $null
        SecurityServicesRunning = @()
        ReadError = $null
    }
    try {
        $deviceGuard = Get-CimInstance -Namespace "root\Microsoft\Windows\DeviceGuard" -ClassName "Win32_DeviceGuard" -ErrorAction Stop
        if ($deviceGuard) {
            $deviceGuardRuntime.Available = $true
            $deviceGuardRuntime.VirtualizationBasedSecurityStatus = $deviceGuard.VirtualizationBasedSecurityStatus
            $deviceGuardRuntime.SecurityServicesRunning = @($deviceGuard.SecurityServicesRunning)
        }
    } catch {
        $deviceGuardRuntime.ReadError = $_.Exception.Message
    }

    $knownOverlays = @(
        @{ Name = "Xbox Game Bar"; ProcessNames = @("GameBar", "GameBarFTServer", "GameBarPresenceWriter") }
        @{ Name = "Discord"; ProcessNames = @("Discord") }
        @{ Name = "Steam Overlay"; ProcessNames = @("gameoverlayui") }
        @{ Name = "NVIDIA Overlay"; ProcessNames = @("NVIDIA Share", "nvsphelper64") }
        @{ Name = "AMD Overlay"; ProcessNames = @("RadeonSoftware", "AMDRSServ") }
        @{ Name = "Overwolf"; ProcessNames = @("Overwolf", "OverwolfBrowser") }
    )
    $runningProcesses = @()
    $overlayReadError = $null
    if (Get-Command "Get-Process" -ErrorAction SilentlyContinue) {
        try { $runningProcesses = @(Get-Process -ErrorAction Stop) } catch { $overlayReadError = $_.Exception.Message }
    } else {
        $overlayReadError = "Cmdlet Get-Process indisponible"
    }
    $overlays = foreach ($overlay in $knownOverlays) {
        $matches = @($runningProcesses | Where-Object { $_.ProcessName -in $overlay.ProcessNames } | Select-Object -ExpandProperty ProcessName -Unique)
        [ordered]@{ Name = $overlay.Name; Running = ($matches.Count -gt 0); Processes = $matches }
    }

    $xboxServiceNames = @("XboxGipSvc", "XblAuthManager", "XblGameSave", "XboxNetApiSvc", "GamingServices", "GamingServicesNet")
    $serviceAuditAvailable = [bool](Get-Command "Get-Service" -ErrorAction SilentlyContinue)
    $serviceReadError = if ($serviceAuditAvailable) { $null } else { "Cmdlet Get-Service indisponible" }
    $xboxServices = foreach ($serviceName in $xboxServiceNames) {
        $service = $null
        if ($serviceAuditAvailable) {
            try { $service = Get-Service -Name $serviceName -ErrorAction SilentlyContinue } catch { $serviceReadError = $_.Exception.Message }
        }
        if ($service) {
            $startType = if ($service.PSObject.Properties['StartType']) { [string]$service.StartType } else { $null }
            [ordered]@{ Name = $serviceName; AuditAvailable = $true; Installed = $true; Status = [string]$service.Status; StartType = $startType }
        } elseif ($serviceAuditAvailable) {
            [ordered]@{ Name = $serviceName; AuditAvailable = $true; Installed = $false; Status = $null; StartType = $null }
        } else {
            [ordered]@{ Name = $serviceName; AuditAvailable = $false; Installed = $null; Status = $null; StartType = $null }
        }
    }
    $doService = $null
    if ($serviceAuditAvailable) {
        try { $doService = Get-Service -Name "DoSvc" -ErrorAction SilentlyContinue } catch { $serviceReadError = $_.Exception.Message }
    }
    $doServiceState = if ($doService) {
        $doStartType = if ($doService.PSObject.Properties['StartType']) { [string]$doService.StartType } else { $null }
        [ordered]@{ AuditAvailable = $true; Installed = $true; Status = [string]$doService.Status; StartType = $doStartType; ReadError = $null }
    } elseif ($serviceAuditAvailable) {
        [ordered]@{ AuditAvailable = $true; Installed = $false; Status = $null; StartType = $null; ReadError = $serviceReadError }
    } else {
        [ordered]@{ AuditAvailable = $false; Installed = $null; Status = $null; StartType = $null; ReadError = $serviceReadError }
    }

    return [ordered]@{
        GameMode = $gameMode
        GameDvr = [ordered]@{ AppCapture = $capture; ConfigStore = $configStore; Policy = $gameDvrPolicy }
        PowerPlan = Get-GamingActivePowerPlan
        Hags = $hags
        Vbs = [ordered]@{ Configuration = $vbs; MemoryIntegrity = $memoryIntegrity; Runtime = $deviceGuardRuntime }
        Overlays = @($overlays)
        OverlayReadError = $overlayReadError
        XboxServices = @($xboxServices)
        XboxServicesReadError = $serviceReadError
        DeliveryOptimization = [ordered]@{
            BackgroundBandwidthKBps = $deliveryOptimization
            Service = $doServiceState
        }
    }
}

function Add-GamingAuditResults {
    param([Parameter(Mandatory = $true)][object]$Audit)

    $gameModeEnabled = $Audit.GameMode.ValueExists -and ([int64]$Audit.GameMode.Value -eq 1)
    $gameModeStatus = if ($Audit.GameMode.ReadError) { "WARN" } elseif ($gameModeEnabled) { "OK" } else { "INFO" }
    $gameModeMessage = if ($Audit.GameMode.ReadError) { "Lecture impossible: $($Audit.GameMode.ReadError)" } elseif ($gameModeEnabled) { "Game Mode active" } elseif ($Audit.GameMode.ValueExists) { "Game Mode desactive" } else { "Game Mode non configure (valeur par defaut Windows)" }
    Add-Result -Key "Gaming - Game Mode" -Status $gameModeStatus -Message $gameModeMessage -Metadata @{ State = $Audit.GameMode }

    $dvrReadError = @(@($Audit.GameDvr.AppCapture.ReadError, $Audit.GameDvr.ConfigStore.ReadError, $Audit.GameDvr.Policy.ReadError) | Where-Object { $_ })
    $disabledByPolicy = $Audit.GameDvr.Policy.ValueExists -and ([int64]$Audit.GameDvr.Policy.Value -eq 0)
    $disabledByUser = $Audit.GameDvr.AppCapture.ValueExists -and ([int64]$Audit.GameDvr.AppCapture.Value -eq 0) -and $Audit.GameDvr.ConfigStore.ValueExists -and ([int64]$Audit.GameDvr.ConfigStore.Value -eq 0)
    $dvrStatus = if ($dvrReadError.Count -gt 0) { "WARN" } elseif ($disabledByPolicy -or $disabledByUser) { "OK" } else { "INFO" }
    $dvrMessage = if ($dvrReadError.Count -gt 0) { "Audit Game DVR partiel" } elseif ($disabledByPolicy) { "Game DVR desactive par politique" } elseif ($disabledByUser) { "Game DVR desactive pour l'utilisateur" } else { "Game DVR actif ou gere par Windows" }
    Add-Result -Key "Gaming - Game DVR" -Status $dvrStatus -Message $dvrMessage -Metadata @{ State = $Audit.GameDvr }

    $powerStatus = if ($Audit.PowerPlan.ReadError) { "WARN" } elseif ([string]::Equals($Audit.PowerPlan.Guid, $script:GamingHighPerformanceGuid, [StringComparison]::OrdinalIgnoreCase)) { "OK" } else { "INFO" }
    $powerMessage = if ($Audit.PowerPlan.ReadError) { "Plan d'alimentation illisible: $($Audit.PowerPlan.ReadError)" } else { "Plan actif: $($Audit.PowerPlan.Name) [$($Audit.PowerPlan.Guid)]" }
    Add-Result -Key "Gaming - Plan alimentation" -Status $powerStatus -Message $powerMessage -Metadata @{ State = $Audit.PowerPlan }

    $hagsText = if ($Audit.Hags.ReadError) { "Lecture impossible" } elseif (-not $Audit.Hags.ValueExists) { "Defaut Windows" } elseif ([int64]$Audit.Hags.Value -eq 2) { "Active" } elseif ([int64]$Audit.Hags.Value -eq 1) { "Desactive" } else { "Valeur inconnue: $($Audit.Hags.Value)" }
    Add-Result -Key "Gaming - HAGS" -Status $(if ($Audit.Hags.ReadError) { "WARN" } else { "INFO" }) -Message "HAGS: $hagsText (audit uniquement)" -Metadata @{ State = $Audit.Hags }

    $runtimeVbs = $Audit.Vbs.Runtime.VirtualizationBasedSecurityStatus
    $memoryIntegrityRunning = @($Audit.Vbs.Runtime.SecurityServicesRunning) -contains 2
    $vbsUnavailable = -not $Audit.Vbs.Runtime.Available
    $vbsMessage = if ($vbsUnavailable) {
        "Audit runtime VBS/Memory Integrity indisponible: $($Audit.Vbs.Runtime.ReadError)"
    } else {
        "VBS runtime: $runtimeVbs | Memory Integrity runtime: $(if ($memoryIntegrityRunning) { 'active' } else { 'non active' }) (audit uniquement)"
    }
    Add-Result -Key "Gaming - VBS Memory Integrity" -Status $(if ($vbsUnavailable) { "WARN" } else { "INFO" }) -Message $vbsMessage -Metadata @{ State = $Audit.Vbs }

    $runningOverlayNames = @($Audit.Overlays | Where-Object { $_.Running } | ForEach-Object { $_.Name })
    $overlayMessage = if ($Audit.OverlayReadError) { "Audit overlays indisponible: $($Audit.OverlayReadError)" } else { "Overlays/processus actifs: $(if ($runningOverlayNames.Count -gt 0) { $runningOverlayNames -join ', ' } else { 'aucun connu' })" }
    Add-Result -Key "Gaming - Overlays" -Status $(if ($Audit.OverlayReadError) { "WARN" } else { "INFO" }) -Message $overlayMessage -Metadata @{ Overlays = $Audit.Overlays; ReadError = $Audit.OverlayReadError }

    $runningXboxServices = @($Audit.XboxServices | Where-Object { $_.Installed -and $_.Status -eq "Running" } | ForEach-Object { $_.Name })
    $xboxMessage = if ($Audit.XboxServicesReadError) { "Audit services Xbox indisponible: $($Audit.XboxServicesReadError)" } else { "Services Xbox actifs: $(if ($runningXboxServices.Count -gt 0) { $runningXboxServices -join ', ' } else { 'aucun' }) (audit uniquement)" }
    Add-Result -Key "Gaming - Services Xbox" -Status $(if ($Audit.XboxServicesReadError) { "WARN" } else { "INFO" }) -Message $xboxMessage -Metadata @{ Services = $Audit.XboxServices; ReadError = $Audit.XboxServicesReadError }

    $doValue = $Audit.DeliveryOptimization.BackgroundBandwidthKBps
    $doMessage = if ($doValue.ReadError) { "Delivery Optimization illisible" } elseif ($doValue.ValueExists) { "Limite arriere-plan: $($doValue.Value) KB/s" } else { "Limite arriere-plan non configuree" }
    Add-Result -Key "Gaming - Delivery Optimization" -Status $(if ($doValue.ReadError) { "WARN" } else { "INFO" }) -Message $doMessage -Metadata @{ State = $Audit.DeliveryOptimization }
}

function Get-GamingDeviceClassification {
    # Test-IsLaptop is the shared Core helper. A second, strict chassis query is
    # used to distinguish a confirmed desktop from an unknown detection: the
    # High Performance plan must never be enabled on an unknown device by
    # interpreting a failed laptop probe as "desktop".
    if (Test-IsLaptop) {
        return [ordered]@{ Type = "Laptop"; ChassisTypes = @(); DetectionError = $null }
    }

    try {
        $enclosures = @(Get-CimInstance -ClassName "Win32_SystemEnclosure" -ErrorAction Stop)
        $chassisTypes = @($enclosures | ForEach-Object { @($_.ChassisTypes) } | ForEach-Object { [int]$_ })
        $portableTypes = @(8, 9, 10, 11, 14, 18, 21, 30, 31, 32)
        $desktopTypes = @(3, 4, 5, 6, 7, 13, 15, 16, 17, 23, 24, 33, 34, 35, 36)
        if (@($chassisTypes | Where-Object { $_ -in $portableTypes }).Count -gt 0) {
            return [ordered]@{ Type = "Laptop"; ChassisTypes = $chassisTypes; DetectionError = $null }
        }
        if (@($chassisTypes | Where-Object { $_ -in $desktopTypes }).Count -gt 0) {
            return [ordered]@{ Type = "Desktop"; ChassisTypes = $chassisTypes; DetectionError = $null }
        }
        return [ordered]@{ Type = "Unknown"; ChassisTypes = $chassisTypes; DetectionError = "Type de chassis non concluant" }
    } catch {
        return [ordered]@{ Type = "Unknown"; ChassisTypes = @(); DetectionError = $_.Exception.Message }
    }
}

function Get-GamingEnablePlan {
    $enableGameMode = Get-GamingConfigBool -Path "gaming.enableGameMode" -Default $true
    $disableGameDvr = Get-GamingConfigBool -Path "gaming.disableGameDvr" -Default $true
    $setHighPerformance = Get-GamingConfigBool -Path "gaming.setHighPerformancePowerPlan" -Default $true
    $allowHighPerformanceOnLaptop = Get-GamingConfigBool -Path "gaming.allowHighPerformanceOnLaptop" -Default $false
    $deliveryLimitKiloBitsPerSecond = Get-GamingConfigInt64 -Path "gaming.deliveryOptimizationBackgroundLimitKbps" -Default 0
    if ($deliveryLimitKiloBitsPerSecond -lt 0) { throw "gaming.deliveryOptimizationBackgroundLimitKbps ne peut pas etre negatif" }

    $desiredRegistry = [System.Collections.ArrayList]::new()
    $skipped = [System.Collections.ArrayList]::new()
    if ($enableGameMode) {
        [void]$desiredRegistry.Add((New-GamingDesiredRegistryState -Target $script:GamingRegistryTargets.GameMode -Value 1 -Description "Activer Game Mode"))
    }
    if ($disableGameDvr) {
        [void]$desiredRegistry.Add((New-GamingDesiredRegistryState -Target $script:GamingRegistryTargets.GameDvrCapture -Value 0 -Description "Desactiver App Capture"))
        [void]$desiredRegistry.Add((New-GamingDesiredRegistryState -Target $script:GamingRegistryTargets.GameDvrConfigStore -Value 0 -Description "Desactiver Game DVR utilisateur"))
        [void]$desiredRegistry.Add((New-GamingDesiredRegistryState -Target $script:GamingRegistryTargets.GameDvrPolicy -Value 0 -Description "Interdire Game DVR par politique"))
    }

    $deliveryLimitKiloBytesPerSecond = [int64]0
    if ($deliveryLimitKiloBitsPerSecond -gt 0) {
        # The Windows policy stores KB/s while the public config is expressed
        # in Kbps. Round upward so a positive requested cap never becomes zero.
        $deliveryLimitKiloBytesPerSecond = [int64][Math]::Ceiling($deliveryLimitKiloBitsPerSecond / 8.0)
        if ($deliveryLimitKiloBytesPerSecond -gt [uint32]::MaxValue) { throw "Limite Delivery Optimization trop elevee" }
        [void]$desiredRegistry.Add((New-GamingDesiredRegistryState -Target $script:GamingRegistryTargets.DeliveryOptimizationBackground -Value ([uint32]$deliveryLimitKiloBytesPerSecond) -Description "Limiter Delivery Optimization en arriere-plan"))
    }

    $device = Get-GamingDeviceClassification
    $desiredPowerGuid = $null
    if ($setHighPerformance) {
        if ($device.Type -eq "Desktop") {
            $desiredPowerGuid = $script:GamingHighPerformanceGuid
        } elseif ($device.Type -eq "Laptop" -and $allowHighPerformanceOnLaptop) {
            $desiredPowerGuid = $script:GamingHighPerformanceGuid
        } elseif ($device.Type -eq "Laptop") {
            [void]$skipped.Add("Plan High Performance ignore sur laptop (opt-in requis)")
        } else {
            # L'opt-in laptop ne transforme jamais une détection inconnue en
            # desktop : l'identification matérielle doit rester concluante.
            [void]$skipped.Add("Plan High Performance ignore: materiel non identifie comme desktop ou laptop")
        }
    }

    return [ordered]@{
        Registry = @($desiredRegistry)
        PowerPlanGuid = $desiredPowerGuid
        Skipped = @($skipped)
        Config = [ordered]@{
            EnableGameMode = $enableGameMode
            DisableGameDvr = $disableGameDvr
            SetHighPerformancePowerPlan = $setHighPerformance
            AllowHighPerformanceOnLaptop = $allowHighPerformanceOnLaptop
            DeliveryOptimizationBackgroundLimitKbps = $deliveryLimitKiloBitsPerSecond
            DeliveryOptimizationAppliedKBps = $deliveryLimitKiloBytesPerSecond
            DeviceType = $device.Type
            DeviceChassisTypes = $device.ChassisTypes
            DeviceDetectionError = $device.DetectionError
            IsLaptop = ($device.Type -eq "Laptop")
        }
    }
}

function Get-GamingChangesForEnable {
    param([Parameter(Mandatory = $true)][object]$Plan)

    $registryChanges = [System.Collections.ArrayList]::new()
    foreach ($desired in @($Plan.Registry)) {
        $before = Get-GamingRegistryState -Path $desired.Path -Name $desired.Name -TargetId $desired.TargetId -Strict
        if (-not (Test-GamingRegistryStateMatches -Current $before -Desired $desired)) {
            [void]$registryChanges.Add([ordered]@{ Before = $before; Desired = $desired; Description = $desired.Description })
        }
    }

    $powerBefore = Get-GamingActivePowerPlan -Strict
    $powerChange = $false
    if ($Plan.PowerPlanGuid) {
        $powerChange = -not [string]::Equals($powerBefore.Guid, $Plan.PowerPlanGuid, [StringComparison]::OrdinalIgnoreCase)
    }

    return [ordered]@{
        Registry = @($registryChanges)
        PowerPlan = [ordered]@{
            Managed = $powerChange
            Before = $powerBefore
            DesiredGuid = $Plan.PowerPlanGuid
        }
        Count = $registryChanges.Count + $(if ($powerChange) { 1 } else { 0 })
    }
}

function New-GamingBackup {
    param(
        [Parameter(Mandatory = $true)][object]$Plan,
        [Parameter(Mandatory = $true)][object]$Changes
    )

    $identity = Get-GamingCurrentIdentity
    return [ordered]@{
        Schema = $script:GamingBackupSchema
        Version = $script:GamingBackupVersion
        BackupId = [Guid]::NewGuid().ToString("D")
        CreatedAt = (Get-Date).ToString("o")
        ComputerName = $identity.ComputerName
        UserName = $identity.UserName
        UserSid = $identity.UserSid
        Restored = $false
        RestoredAt = $null
        RestoredReason = $null
        RestoredBy = $null
        RegistryValues = @($Changes.Registry | ForEach-Object { $_.Before })
        PowerPlan = [ordered]@{
            Managed = [bool]$Changes.PowerPlan.Managed
            Guid = [string]$Changes.PowerPlan.Before.Guid
            Name = [string]$Changes.PowerPlan.Before.Name
        }
        RequestedConfig = $Plan.Config
        RequestedChanges = @(
            @($Changes.Registry | ForEach-Object { $_.Description }) +
            $(if ($Changes.PowerPlan.Managed) { @("Activer High Performance") } else { @() })
        )
    }
}

function Invoke-GamingRollback {
    param(
        [object[]]$RegistryStates,
        [object]$PowerPlan,
        [switch]$PowerWasChanged
    )

    $errors = [System.Collections.ArrayList]::new()
    for ($index = @($RegistryStates).Count - 1; $index -ge 0; $index--) {
        try { Set-GamingRegistryState -State $RegistryStates[$index] } catch { [void]$errors.Add($_.Exception.Message) }
    }
    if ($PowerWasChanged -and $PowerPlan -and (Test-GamingPowerGuid -Guid ([string]$PowerPlan.Guid))) {
        try { Set-GamingActivePowerPlan -Guid ([string]$PowerPlan.Guid) } catch { [void]$errors.Add($_.Exception.Message) }
    }
    return @($errors)
}

function Invoke-GamingEnable {
    param([switch]$DryRun)

    $audit = Get-GamingAuditData
    Add-GamingAuditResults -Audit $audit
    $plan = Get-GamingEnablePlan
    $changes = Get-GamingChangesForEnable -Plan $plan

    $summaryMetadata = @{
        Config = $plan.Config
        Skipped = $plan.Skipped
        PlannedRegistry = @($changes.Registry | ForEach-Object { $_.Desired })
        PlannedPowerPlan = $changes.PowerPlan
        ChangeCount = $changes.Count
    }
    if ($changes.Count -eq 0) {
        Add-Result -Key "Gaming Profile" -Status "OK" -Message "Aucun changement gaming necessaire" -Metadata $summaryMetadata
        return
    }
    if ($DryRun) {
        Add-Result -Key "Gaming Profile" -Status "SKIP" -Message "DryRun: $($changes.Count) changement(s) seraient appliques, sans sauvegarde ecrite" -Metadata $summaryMetadata
        return
    }

    $backupDirectory = Get-GamingBackupDirectory
    if ([string]::IsNullOrWhiteSpace($backupDirectory)) { throw "LogDir indisponible: impossible de creer une sauvegarde gaming" }
    $backupData = New-GamingBackup -Plan $plan -Changes $changes
    # Valider notamment les types registre avant de créer un fichier. Un
    # REG_NONE/Unknown non restaurable ne doit jamais empoisonner Get-Latest.
    Assert-GamingGeneratedBackupReady -Backup $backupData
    $backupPath = Join-Path $backupDirectory ("gaming_backup_{0}_{1}.json" -f (Get-Date -Format "yyyyMMdd_HHmmss_fff"), ([string]$backupData.BackupId).Replace("-", ""))
    Write-GamingJsonAtomic -Data $backupData -Path $backupPath
    $backupRecord = Read-GamingBackup -Path $backupPath
    Write-Log "Sauvegarde gaming verifiee: $backupPath" "OK"

    $appliedBeforeStates = [System.Collections.ArrayList]::new()
    $powerChanged = $false
    try {
        foreach ($change in @($changes.Registry)) {
            [void]$appliedBeforeStates.Add($change.Before)
            Set-GamingRegistryState -State $change.Desired
            Write-Log "$($change.Description): applique" "OK"
        }
        if ($changes.PowerPlan.Managed) {
            $powerChanged = $true
            Set-GamingActivePowerPlan -Guid ([string]$changes.PowerPlan.DesiredGuid)
            Write-Log "Plan High Performance active" "OK"
        }

        $summaryMetadata.BackupFile = $backupPath
        Add-Result -Key "Gaming Profile" -Status "OK" -Message "$($changes.Count) changement(s) gaming appliques; sauvegarde disponible" -Metadata $summaryMetadata
    } catch {
        $failureMessage = $_.Exception.Message
        Write-Log "Echec Enable gaming, rollback immediat: $failureMessage" "ERROR"
        $rollbackErrors = @(Invoke-GamingRollback -RegistryStates @($appliedBeforeStates) -PowerPlan $changes.PowerPlan.Before -PowerWasChanged:$powerChanged)
        $rollbackSucceeded = ($rollbackErrors.Count -eq 0)
        if ($rollbackSucceeded) {
            try { Set-GamingBackupRestoredMarker -BackupRecord $backupRecord -Reason "AutomaticRollback" } catch { $rollbackSucceeded = $false; $rollbackErrors += $_.Exception.Message }
        }
        Add-Result -Key "Gaming Profile" -Status "ERROR" -Message "Enable gaming echoue; rollback $(if ($rollbackSucceeded) { 'reussi' } else { 'incomplet' })" -Metadata @{
            Error = $failureMessage
            BackupFile = $backupPath
            AppliedRegistry = @($appliedBeforeStates | ForEach-Object { $_.TargetId })
            PowerChanged = $powerChanged
            RollbackSucceeded = $rollbackSucceeded
            RollbackErrors = @($rollbackErrors)
        }
    }
}

function Invoke-GamingRestore {
    param(
        [string]$BackupFile,
        [switch]$DryRun
    )

    $backupRecord = if ([string]::IsNullOrWhiteSpace($BackupFile)) {
        Get-LatestGamingBackup
    } else {
        Read-GamingBackup -Path $BackupFile
    }
    $backup = $backupRecord.Data
    if ([bool]$backup.Restored) {
        Add-Result -Key "Gaming Profile" -Status "OK" -Message "Sauvegarde deja restauree; aucune action" -Metadata @{ BackupFile = $backupRecord.Path; RestoredAt = $backup.RestoredAt; Idempotent = $true }
        return
    }

    $registryChanges = [System.Collections.ArrayList]::new()
    foreach ($savedState in @($backupRecord.RegistryValues)) {
        $current = Get-GamingRegistryState -Path $savedState.Path -Name $savedState.Name -TargetId $savedState.TargetId -Strict
        if (-not (Test-GamingRegistryStateMatches -Current $current -Desired $savedState)) {
            [void]$registryChanges.Add([ordered]@{ Current = $current; Restore = $savedState })
        }
    }

    $powerCurrent = Get-GamingActivePowerPlan -Strict
    $powerChange = [bool]$backupRecord.PowerPlan.Managed -and -not [string]::Equals(
        $powerCurrent.Guid,
        [string]$backupRecord.PowerPlan.Guid,
        [StringComparison]::OrdinalIgnoreCase
    )
    $changeCount = $registryChanges.Count + $(if ($powerChange) { 1 } else { 0 })
    $metadata = @{
        BackupFile = $backupRecord.Path
        BackupId = $backup.BackupId
        RegistryChanges = @($registryChanges | ForEach-Object { $_.Restore })
        RestorePowerPlan = $powerChange
        PowerPlanGuid = [string]$backupRecord.PowerPlan.Guid
        ChangeCount = $changeCount
    }

    if ($DryRun) {
        Add-Result -Key "Gaming Profile" -Status "SKIP" -Message "DryRun: $changeCount changement(s) seraient restaures; sauvegarde non marquee" -Metadata $metadata
        return
    }

    $appliedCurrentStates = [System.Collections.ArrayList]::new()
    $powerWasChanged = $false
    try {
        foreach ($change in @($registryChanges)) {
            [void]$appliedCurrentStates.Add($change.Current)
            Set-GamingRegistryState -State $change.Restore
        }
        if ($powerChange) {
            $powerWasChanged = $true
            Set-GamingActivePowerPlan -Guid ([string]$backupRecord.PowerPlan.Guid)
        }

        Set-GamingBackupRestoredMarker -BackupRecord $backupRecord -Reason "UserRestore"
        Add-Result -Key "Gaming Profile" -Status "OK" -Message "$changeCount changement(s) gaming restaures; sauvegarde marquee" -Metadata $metadata
    } catch {
        $failureMessage = $_.Exception.Message
        $rollbackErrors = @(Invoke-GamingRollback -RegistryStates @($appliedCurrentStates) -PowerPlan $powerCurrent -PowerWasChanged:$powerWasChanged)
        Add-Result -Key "Gaming Profile" -Status "ERROR" -Message "Restauration gaming echouee; etat precedent $(if ($rollbackErrors.Count -eq 0) { 'retabli' } else { 'partiellement retabli' })" -Metadata @{
            Error = $failureMessage
            BackupFile = $backupRecord.Path
            RollbackErrors = @($rollbackErrors)
            BackupMarkedRestored = $false
        }
    }
}

function Invoke-GamingProfile {
    <#
    .SYNOPSIS Audits, enables, or restores the reversible Sentinel gaming profile.
    #>
    [CmdletBinding()]
    param(
        [Parameter(Mandatory = $true)]
        [ValidateSet("Audit", "Enable", "Restore")]
        [string]$Mode,
        [AllowNull()]
        [AllowEmptyString()]
        [string]$BackupFile,
        [switch]$DryRun
    )

    Write-Log "Profil gaming - mode $Mode$(if ($DryRun) { ' [DryRun]' } else { '' })" "STEP"
    try {
        switch ($Mode) {
            "Audit" {
                $audit = Get-GamingAuditData
                Add-GamingAuditResults -Audit $audit
                Add-Result -Key "Gaming Profile" -Status "OK" -Message "Audit gaming termine; aucun reglage modifie" -Metadata @{ Mode = "Audit"; DryRun = [bool]$DryRun; Audit = $audit }
            }
            "Enable" { Invoke-GamingEnable -DryRun:$DryRun }
            "Restore" { Invoke-GamingRestore -BackupFile $BackupFile -DryRun:$DryRun }
        }
    } catch {
        Add-Result -Key "Gaming Profile" -Status "ERROR" -Message "Mode $Mode echoue: $($_.Exception.Message)" -Metadata @{
            Mode = $Mode
            DryRun = [bool]$DryRun
            BackupFile = $BackupFile
            Error = $_.Exception.Message
            ErrorType = $_.Exception.GetType().FullName
        }
        Write-Log "Gaming ${Mode}: $($_.Exception.Message)" "ERROR"
    }
}

Export-ModuleMember -Function Invoke-GamingProfile
