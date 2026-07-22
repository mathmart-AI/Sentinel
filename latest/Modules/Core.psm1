# ============================================================
# Core.psm1 - Logging, Helpers, State Management
# Windows-Maintenance v4 "Sentinel"
# ============================================================

# State partagé entre modules
$script:State = @{
    Results           = [ordered]@{}
    SecurityFindings  = [System.Collections.ArrayList]::new()
    FindingKeys       = [System.Collections.Generic.HashSet[string]]::new([System.StringComparer]::OrdinalIgnoreCase)
    IOCFindings       = [System.Collections.ArrayList]::new()
    Timeline          = [System.Collections.ArrayList]::new()
    Metrics           = @{}
    ReportPaths       = @{}
    HealthScores      = @{
        Security    = 100
        Performance = 100
        Reliability = 100
        Storage     = 100
    }
    Config            = $null
    Profile           = "Full"
    RunId             = $null
    Version           = "4.2"
    LogFile           = $null
    DryRun            = $false
    WebEvents         = $false
    AutoFix           = $false
    ScriptStart       = Get-Date
    DeadlineUTC       = $null
    TimeoutMinutes    = 60
    TotalSections     = 0
    CurrentSection    = 0
    TotalSteps        = 0
    CompletedSteps    = 0
    FailedSteps       = 0
    ExecutionStatus   = "Initializing"
    ExitCode          = 0
    Success           = $false
    Partial           = $false
    TimedOut          = $false
    FatalError        = $null
    CompletedAt       = $null
}

function Initialize-State {
    param(
        [string]$LogFile,
        [bool]$DryRun,
        [int]$TimeoutMinutes,
        [object]$Config,
        [bool]$WebEvents = $false,
        [bool]$AutoFix = $false,
        [string]$Profile = "Full",
        [string]$RunId,
        [string]$Version = "4.2",
        [int]$TotalSections = 0,
        [int]$TotalSteps = 0
    )

    # Initialize-State peut être rappelé dans la même session (tests, hôte web
    # persistant). Réinitialiser toutes les collections évite de mélanger deux runs.
    $script:State.Results          = [ordered]@{}
    $script:State.SecurityFindings = [System.Collections.ArrayList]::new()
    $script:State.FindingKeys      = [System.Collections.Generic.HashSet[string]]::new([System.StringComparer]::OrdinalIgnoreCase)
    $script:State.IOCFindings      = [System.Collections.ArrayList]::new()
    $script:State.Timeline         = [System.Collections.ArrayList]::new()
    $script:State.Metrics          = @{}
    $script:State.ReportPaths      = @{}
    $script:State.HealthScores     = @{
        Security    = 100
        Performance = 100
        Reliability = 100
        Storage     = 100
    }

    $start = Get-Date
    $script:State.LogFile        = $LogFile
    $script:State.DryRun         = $DryRun
    $script:State.TimeoutMinutes = $TimeoutMinutes
    $script:State.ScriptStart    = $start
    $script:State.DeadlineUTC    = $start.AddMinutes($TimeoutMinutes)
    $script:State.Config         = $Config
    $script:State.WebEvents      = $WebEvents
    $script:State.AutoFix        = $AutoFix
    $script:State.Profile        = $Profile
    $script:State.RunId          = if ($RunId) { $RunId } else { [Guid]::NewGuid().ToString("N") }
    $script:State.Version        = $Version
    $script:State.TotalSections  = [Math]::Max(0, $TotalSections)
    $script:State.CurrentSection = 0
    $script:State.TotalSteps     = [Math]::Max(0, $TotalSteps)
    $script:State.CompletedSteps = 0
    $script:State.FailedSteps    = 0
    $script:State.ExecutionStatus = "Running"
    $script:State.ExitCode       = 0
    $script:State.Success        = $false
    $script:State.Partial        = $false
    $script:State.TimedOut       = $false
    $script:State.FatalError     = $null
    $script:State.CompletedAt    = $null
}

function Write-WebEvent {
    param([hashtable]$Event)
    if (-not $script:State.WebEvents) { return }
    try {
        $json = $Event | ConvertTo-Json -Compress -Depth 5
        [Console]::Out.WriteLine("##WEB_EVENT##$json")
        [Console]::Out.Flush()
    } catch {}
}

function Get-State { return $script:State }

function Get-ConfigValue {
    <#
    .SYNOPSIS Lit une valeur de configuration via un chemin pointé.
    .DESCRIPTION
        Accepte aussi bien les hashtables que les PSCustomObject produits par
        ConvertFrom-Json. La recherche des propriétés est insensible à la casse.
    #>
    param(
        [object]$Config,
        [Parameter(Mandatory = $true)]
        [string]$Path,
        [object]$Default = $null
    )

    if (-not $PSBoundParameters.ContainsKey("Config")) {
        $Config = $script:State.Config
    }
    if ($null -eq $Config -or [string]::IsNullOrWhiteSpace($Path)) { return $Default }

    $current = $Config
    foreach ($segment in ($Path -split '\.')) {
        if ($null -eq $current) { return $Default }

        if ($current -is [System.Collections.IDictionary]) {
            $matchedKey = $null
            foreach ($key in $current.Keys) {
                if ([string]::Equals([string]$key, $segment, [StringComparison]::OrdinalIgnoreCase)) {
                    $matchedKey = $key
                    break
                }
            }
            if ($null -eq $matchedKey) { return $Default }
            $current = $current[$matchedKey]
            continue
        }

        $property = $current.PSObject.Properties | Where-Object {
            [string]::Equals($_.Name, $segment, [StringComparison]::OrdinalIgnoreCase)
        } | Select-Object -First 1
        if (-not $property) { return $Default }
        $current = $property.Value
    }

    if ($null -eq $current) { return $Default }
    return $current
}

function Set-ExecutionStatus {
    param(
        [ValidateSet("Running","Success","Partial","TimedOut","Failed")]
        [string]$Status,
        [string]$ErrorMessage
    )

    # Failed est terminal. TimedOut ne peut être remplacé que par Failed afin
    # qu'une erreur de reporting ne transforme jamais un timeout en simple Partial.
    if ($script:State.ExecutionStatus -eq "Failed" -and $Status -ne "Failed") { return }
    if ($script:State.TimedOut -and $Status -notin @("TimedOut", "Failed")) { $Status = "TimedOut" }

    $script:State.ExecutionStatus = $Status
    $script:State.ExitCode = switch ($Status) {
        "Failed"   { 1 }
        "TimedOut" { 124 }
        default    { 0 }
    }
    $script:State.Success = ($Status -eq "Success")
    $script:State.Partial = ($Status -in @("Partial", "TimedOut"))
    $script:State.TimedOut = ($Status -eq "TimedOut") -or $script:State.TimedOut
    if ($ErrorMessage) { $script:State.FatalError = $ErrorMessage }
    if ($Status -in @("Success", "Partial", "TimedOut", "Failed")) {
        $script:State.CompletedAt = Get-Date
    }
}

function Write-Log {
    param(
        [string]$Message,
        [ValidateSet("INFO","OK","WARN","ERROR","TITLE","STEP","DEBUG")]
        [string]$Level = "INFO"
    )
    $ts = Get-Date -Format "HH:mm:ss.fff"
    $prefix = if ($script:State.DryRun -and $Level -notin @("TITLE","INFO","STEP","DEBUG")) { "[DRY-RUN] " } else { "" }
    $line = "[$ts][$Level] $prefix$Message"

    if ($script:State.LogFile) {
        # Windows PowerShell 5.1 utilise sinon l'encodage ANSI par défaut.
        Add-Content -Path $script:State.LogFile -Value $line -Encoding UTF8 -ErrorAction SilentlyContinue
    }

    # Emit web event
    if ($Level -eq "TITLE") {
        $script:State.CurrentSection++
        Write-WebEvent @{
            type    = "section"
            name    = $Message
            number  = $script:State.CurrentSection
            total   = $script:State.TotalSections
        }
    }
    Write-WebEvent @{
        type      = "log"
        level     = $Level
        message   = $prefix + $Message
        timestamp = $ts
    }

    switch ($Level) {
        "OK"    { Write-Host $line -ForegroundColor Green }
        "WARN"  { Write-Host $line -ForegroundColor Yellow }
        "ERROR" { Write-Host $line -ForegroundColor Red }
        "TITLE" {
            Write-Host ""
            Write-Host ("╔" + ("═" * 60) + "╗") -ForegroundColor Cyan
            Write-Host ("║ " + $Message.PadRight(58) + " ║") -ForegroundColor Cyan
            Write-Host ("╚" + ("═" * 60) + "╝") -ForegroundColor Cyan
        }
        "STEP"  { Write-Host "  → $Message" -ForegroundColor DarkCyan }
        "DEBUG" { if ($env:MAINTENANCE_DEBUG) { Write-Host $line -ForegroundColor DarkGray } }
        default { Write-Host $line -ForegroundColor Gray }
    }
}

function Add-Result {
    param(
        [string]$Key,
        [string]$Status,  # OK, WARN, ERROR, INFO, SKIP
        [string]$Message,
        [hashtable]$Metadata = @{}
    )
    $icon = switch ($Status) {
        "OK"    { "✅" }
        "WARN"  { "⚠️" }
        "ERROR" { "❌" }
        "INFO"  { "ℹ️" }
        "SKIP"  { "⏭️" }
        default { "•" }
    }
    $script:State.Results[$Key] = @{
        Status   = $Status
        Icon     = $icon
        Message  = $Message
        Metadata = $Metadata
        Time     = Get-Date
    }
    Write-WebEvent @{
        type    = "result"
        key     = $Key
        status  = $Status
        icon    = $icon
        message = $Message
    }
}

function Add-SecurityFinding {
    param(
        [string]$Title,
        [ValidateSet("Critical","High","Medium","Low","Info")]
        [string]$Severity = "Medium",
        [string]$Detail = "",
        [string]$Category = "General",
        [ValidateSet("Security","Performance","Reliability","Storage")]
        [string]$ScoreCategory,
        [string]$DeduplicationKey
    )

    if (-not $PSBoundParameters.ContainsKey("ScoreCategory")) {
        $ScoreCategory = switch -Regex ($Category) {
            "^(Storage|Disk|Disque|SSD|HDD|FileSystem)$" { "Storage"; break }
            "^(Performance|Startup|Memory|RAM|CPU|Power)$" { "Performance"; break }
            "^(Reliability|Integrity|Hardware|Battery|Network|Updates|System)$" { "Reliability"; break }
            default { "Security" }
        }
    }

    $penalty = switch ($Severity) {
        "Critical" { 25 }
        "High"     { 15 }
        "Medium"   { 7 }
        "Low"      { 3 }
        "Info"     { 0 }
    }

    if (-not $DeduplicationKey) {
        $DeduplicationKey = "$ScoreCategory|$Category|$Title"
    }
    if (-not $script:State.FindingKeys.Add($DeduplicationKey)) {
        Write-WebEvent @{
            type             = "finding_duplicate"
            kind             = "security"
            title            = $Title
            category         = $Category
            scoreCategory    = $ScoreCategory
            deduplicationKey = $DeduplicationKey
            penalty          = 0
        }
        return
    }

    [void]$script:State.SecurityFindings.Add(@{
        Title         = $Title
        Severity      = $Severity
        Detail        = $Detail
        Category      = $Category
        ScoreCategory = $ScoreCategory
        DeduplicationKey = $DeduplicationKey
        Penalty       = $penalty
        Time          = Get-Date
    })
    $script:State.HealthScores[$ScoreCategory] = [Math]::Max(
        0,
        [int]$script:State.HealthScores[$ScoreCategory] - $penalty
    )
    Write-WebEvent @{
        type          = "finding"
        kind          = "security"
        title         = $Title
        severity      = $Severity
        detail        = $Detail
        category      = $Category
        scoreCategory = $ScoreCategory
        penalty       = $penalty
        scores        = $script:State.HealthScores
    }
}

function Add-IOCFinding {
    param(
        [string]$Type,     # File, Registry, Process, Network, WMI
        [string]$Indicator,
        [string]$Detail = "",
        [ValidateSet("Critical","High","Medium","Low","Info")]
        [string]$Severity = "Medium"
    )
    [void]$script:State.IOCFindings.Add(@{
        Type      = $Type
        Indicator = $Indicator
        Detail    = $Detail
        Severity  = $Severity
        Time      = Get-Date
    })
    Write-WebEvent @{
        type      = "finding"
        kind      = "ioc"
        iocType   = $Type
        indicator = $Indicator
        detail    = $Detail
        severity  = $Severity
    }
}

function Start-TimelineEntry {
    param([string]$Name, [string]$Category = "General")
    $entry = @{
        Name      = $Name
        Category  = $Category
        Start     = Get-Date
        End       = $null
        Duration  = $null
        Status    = "Running"
    }
    [void]$script:State.Timeline.Add($entry)
    # Le total est normalement pré-calculé par l'orchestrateur. Les appels
    # dynamiques restent supportés sans jamais afficher completed > total.
    if ($script:State.TotalSteps -lt $script:State.Timeline.Count) {
        $script:State.TotalSteps = $script:State.Timeline.Count
    }
    Write-WebEvent @{
        type     = "step_start"
        name     = $Name
        category = $Category
        index    = $script:State.Timeline.Count - 1
        progress = @{
            completed = $script:State.CompletedSteps
            total     = $script:State.TotalSteps
        }
    }
    return $script:State.Timeline.Count - 1
}

function Stop-TimelineEntry {
    param([int]$Index, [string]$Status = "Done")
    if ($Index -ge 0 -and $Index -lt $script:State.Timeline.Count) {
        $entry = $script:State.Timeline[$Index]
        if ($entry.Status -ne "Running") { return }
        $entry.End      = Get-Date
        $entry.Duration = ($entry.End - $entry.Start).TotalSeconds
        $entry.Status   = $Status
        $script:State.CompletedSteps++
        Write-WebEvent @{
            type     = "step_end"
            name     = $entry.Name
            category = $entry.Category
            status   = $Status
            duration = $entry.Duration
            index    = $Index
            progress = @{
                completed = $script:State.CompletedSteps
                total     = $script:State.TotalSteps
            }
        }
    }
}

function Invoke-TrackedStep {
    <#
    .SYNOPSIS Exécute un bloc en trackant début/fin dans la timeline + gestion erreurs.
    #>
    param(
        [string]$Name,
        [string]$Category = "General",
        [scriptblock]$Script,
        [switch]$ContinueOnError
    )
    $idx = Start-TimelineEntry -Name $Name -Category $Category
    Write-Log "► $Name" "STEP"
    try {
        & $Script | Out-Null
        Stop-TimelineEntry -Index $idx -Status "Done"
    } catch {
        Stop-TimelineEntry -Index $idx -Status "Failed"
        $script:State.FailedSteps++
        if ($script:State.ExecutionStatus -eq "Running") {
            $script:State.ExecutionStatus = "Partial"
            $script:State.Partial = $true
        }
        Write-Log "Erreur dans '$Name': $_" "ERROR"
        if (-not $ContinueOnError) { throw }
    }
}

function Test-CommandExists {
    param([string]$Cmd)
    return [bool](Get-Command $Cmd -ErrorAction SilentlyContinue)
}

function Test-RemoteSession {
    try {
        $sessions = query user 2>&1
        return ($sessions -match "rdp-tcp|ica-tcp")
    } catch { return $false }
}

function Test-IsLaptop {
    try {
        $chassis = (Get-CimInstance Win32_SystemEnclosure).ChassisTypes
        # Types 8,9,10,11,14,18,21,30,31,32 = portable/laptop/notebook/tablet
        return ($chassis | Where-Object { $_ -in 8,9,10,11,14,18,21,30,31,32 }).Count -gt 0
    } catch { return $false }
}

function Test-Timeout {
    if ($null -eq $script:State.DeadlineUTC) { return $false }
    if ((Get-Date) -ge $script:State.DeadlineUTC) {
        if (-not $script:State.TimedOut) {
            Set-ExecutionStatus -Status "TimedOut"
            Write-Log "TIMEOUT GLOBAL ATTEINT ($($script:State.TimeoutMinutes) min)" "ERROR"
        }
        return $true
    }
    return $false
}

function Get-FolderSizeBytes {
    param([string]$Path)
    try {
        if (-not (Test-Path $Path)) { return 0 }
        $size = 0
        Get-ChildItem -Path $Path -Recurse -Force -ErrorAction SilentlyContinue | ForEach-Object {
            if (-not $_.PSIsContainer) { $size += $_.Length }
        }
        return $size
    } catch { return 0 }
}

function Format-Bytes {
    param([double]$Bytes)
    if ($Bytes -ge 1GB) { return "{0:N2} GB" -f ($Bytes / 1GB) }
    if ($Bytes -ge 1MB) { return "{0:N2} MB" -f ($Bytes / 1MB) }
    if ($Bytes -ge 1KB) { return "{0:N2} KB" -f ($Bytes / 1KB) }
    return "$Bytes B"
}

function Format-Duration {
    param([double]$Seconds)
    if ($Seconds -lt 60) { return "{0:N1}s" -f $Seconds }
    if ($Seconds -lt 3600) { return "{0:N0}m {1:N0}s" -f ([Math]::Floor($Seconds/60)), ($Seconds % 60) }
    return "{0:N0}h {1:N0}m" -f ([Math]::Floor($Seconds/3600)), (($Seconds % 3600) / 60)
}

function Initialize-LockFile {
    <#
    .SYNOPSIS Crée un verrou atomique et élimine uniquement les verrous orphelins.
    #>
    param(
        [Parameter(Mandatory = $true)]
        [string]$LockFile,
        [string]$RunId
    )

    $lockDirectory = Split-Path -Parent $LockFile
    if ($lockDirectory -and (-not (Test-Path $lockDirectory))) {
        New-Item -Path $lockDirectory -ItemType Directory -Force -ErrorAction Stop | Out-Null
    }

    $processStartUtc = $null
    try { $processStartUtc = (Get-Process -Id $PID -ErrorAction Stop).StartTime.ToUniversalTime().ToString("o") } catch {}
    $lock = [ordered]@{
        PID             = $PID
        RunId           = $RunId
        Start           = (Get-Date).ToString("o")
        ProcessStartUtc = $processStartUtc
        User            = $env:USERNAME
        Computer        = $env:COMPUTERNAME
    }
    $payload = $lock | ConvertTo-Json -Compress

    for ($attempt = 0; $attempt -lt 3; $attempt++) {
        try {
            $stream = [System.IO.File]::Open(
                $LockFile,
                [System.IO.FileMode]::CreateNew,
                [System.IO.FileAccess]::Write,
                [System.IO.FileShare]::None
            )
            try {
                $writer = [System.IO.StreamWriter]::new($stream, [System.Text.UTF8Encoding]::new($false))
                try { $writer.Write($payload); $writer.Flush() } finally { $writer.Dispose() }
            } finally {
                if ($stream) { $stream.Dispose() }
            }
            return [PSCustomObject]$lock
        } catch [System.IO.IOException] {
            # Le fichier existe. Ne jamais supprimer un verrou fraîchement créé
            # mais pas encore lisible par une instance concurrente.
        }

        $lockData = $null
        try {
            $raw = [System.IO.File]::ReadAllText($LockFile, [System.Text.Encoding]::UTF8)
            $lockData = $raw | ConvertFrom-Json -ErrorAction Stop
        } catch {
            $ageSeconds = 0
            try { $ageSeconds = ((Get-Date) - (Get-Item $LockFile -ErrorAction Stop).LastWriteTime).TotalSeconds } catch {}
            if ($ageSeconds -lt 60) {
                throw "Verrou de maintenance actif ou en cours de création: $LockFile"
            }
        }

        $ownerAlive = $false
        if ($lockData -and $lockData.PID) {
            $owner = Get-Process -Id ([int]$lockData.PID) -ErrorAction SilentlyContinue
            if ($owner) {
                $ownerAlive = $true
                if ($lockData.ProcessStartUtc) {
                    try {
                        $expectedStart = ([DateTime]$lockData.ProcessStartUtc).ToUniversalTime()
                        $actualStart = $owner.StartTime.ToUniversalTime()
                        $ownerAlive = ([Math]::Abs(($actualStart - $expectedStart).TotalSeconds) -lt 2)
                    } catch { $ownerAlive = $true }
                }
            }
        }

        if ($ownerAlive) {
            throw "Une autre instance tourne déjà (PID $($lockData.PID), run $($lockData.RunId), démarrée à $($lockData.Start))"
        }

        try {
            Remove-Item -LiteralPath $LockFile -Force -ErrorAction Stop
            Write-Log "Lock file orphelin détecté, nettoyage effectué" "WARN"
        } catch {
            if ($attempt -ge 2) { throw "Impossible de remplacer le verrou orphelin: $LockFile" }
        }
    }

    throw "Impossible d'acquérir le verrou de maintenance: $LockFile"
}

function Remove-LockFile {
    param(
        [string]$LockFile,
        [string]$RunId
    )
    if (-not (Test-Path $LockFile)) { return }

    try {
        $lockData = [System.IO.File]::ReadAllText($LockFile, [System.Text.Encoding]::UTF8) | ConvertFrom-Json -ErrorAction Stop
        if ([int]$lockData.PID -ne $PID) { return }
        if ($RunId -and $lockData.RunId -and ([string]$lockData.RunId -ne $RunId)) { return }
        Remove-Item -LiteralPath $LockFile -Force -ErrorAction SilentlyContinue
    } catch {
        # En cas de fichier corrompu, ne pas risquer de supprimer le verrou
        # appartenant à une autre instance.
    }
}

function Save-HistoryEntry {
    <#
    .SYNOPSIS Sauvegarde un résumé du run pour trending.
    #>
    param(
        [string]$HistoryFile,
        [ValidateRange(1, 10000)]
        [int]$MaxEntries = 30
    )
    $summary = [PSCustomObject]@{
        RunId          = $script:State.RunId
        Profile        = $script:State.Profile
        Timestamp      = (Get-Date).ToString("o")
        Duration       = ((Get-Date) - $script:State.ScriptStart).TotalSeconds
        Status         = $script:State.ExecutionStatus
        ExitCode       = $script:State.ExitCode
        Success        = $script:State.Success
        Partial        = $script:State.Partial
        TimedOut       = $script:State.TimedOut
        FatalError     = $script:State.FatalError
        CompletedSteps = $script:State.CompletedSteps
        FailedSteps    = $script:State.FailedSteps
        Scores         = $script:State.HealthScores
        ResultsCount   = $script:State.Results.Count
        Warnings       = @($script:State.Results.Values | Where-Object { $_.Status -eq "WARN" }).Count
        Errors         = @($script:State.Results.Values | Where-Object { $_.Status -eq "ERROR" }).Count
        SecurityCount  = $script:State.SecurityFindings.Count
        IOCCount       = $script:State.IOCFindings.Count
        DryRun         = $script:State.DryRun
    }

    $historyList = [System.Collections.ArrayList]::new()
    if (Test-Path $HistoryFile) {
        try {
            $existing = [System.IO.File]::ReadAllText($HistoryFile, [System.Text.Encoding]::UTF8) |
                ConvertFrom-Json -ErrorAction Stop
            if ($existing -is [Array]) {
                foreach ($item in $existing) { [void]$historyList.Add($item) }
            } elseif ($existing) {
                [void]$historyList.Add($existing)
            }
        } catch {}
    }
    # Écriture idempotente pour un même RunId: l'orchestrateur peut resynchroniser
    # le statut après la génération des rapports sans créer de doublon.
    $replaceIndex = -1
    if ($script:State.RunId) {
        for ($i = 0; $i -lt $historyList.Count; $i++) {
            $existingRunId = $null
            $item = $historyList[$i]
            if ($item -is [System.Collections.IDictionary]) {
                if ($item.Contains("RunId")) { $existingRunId = $item["RunId"] }
            } else {
                $runIdProperty = $item.PSObject.Properties["RunId"]
                if ($runIdProperty) { $existingRunId = $runIdProperty.Value }
            }
            if ($existingRunId -and ([string]$existingRunId -eq $script:State.RunId)) {
                $replaceIndex = $i
                break
            }
        }
    }
    if ($replaceIndex -ge 0) {
        $historyList[$replaceIndex] = $summary
    } else {
        [void]$historyList.Add($summary)
    }
    if ($historyList.Count -gt $MaxEntries) {
        $historyList = [System.Collections.ArrayList]@($historyList[($historyList.Count - $MaxEntries)..($historyList.Count - 1)])
    }
    $json = @($historyList) | ConvertTo-Json -Depth 6
    $historyDirectory = Split-Path -Parent $HistoryFile
    if ($historyDirectory -and (-not (Test-Path $historyDirectory))) {
        New-Item -Path $historyDirectory -ItemType Directory -Force -ErrorAction Stop | Out-Null
    }
    $tempHistory = "$HistoryFile.$PID.$($script:State.RunId).tmp"
    try {
        [System.IO.File]::WriteAllText($tempHistory, $json, [System.Text.UTF8Encoding]::new($false))
        if (Test-Path -LiteralPath $HistoryFile) {
            try {
                [System.IO.File]::Replace($tempHistory, $HistoryFile, $null)
            } catch {
                Move-Item -LiteralPath $tempHistory -Destination $HistoryFile -Force -ErrorAction Stop
            }
        } else {
            Move-Item -LiteralPath $tempHistory -Destination $HistoryFile -ErrorAction Stop
        }
    } finally {
        if (Test-Path $tempHistory) { Remove-Item -LiteralPath $tempHistory -Force -ErrorAction SilentlyContinue }
    }
    return $summary
}

function Get-HistoryTrend {
    param([string]$HistoryFile)
    if (-not (Test-Path $HistoryFile)) { return @() }
    try {
        $raw = [System.IO.File]::ReadAllText($HistoryFile, [System.Text.Encoding]::UTF8)
        return @(ConvertFrom-Json $raw)
    } catch { return @() }
}

Export-ModuleMember -Function *
