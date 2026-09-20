# ============================================================
# Reporting.psm1 - HTML Grafana-style + JSON + Prometheus export
# ============================================================

function ConvertTo-HtmlSafe {
    param($Value)
    if ($null -eq $Value) { return '' }
    return [System.Net.WebUtility]::HtmlEncode([string]$Value)
}

function ConvertTo-PrometheusLabelValue {
    param($Value)
    if ($null -eq $Value) { return '' }
    return ([string]$Value).Replace('\', '\\').Replace('"', '\"').Replace("`r", '').Replace("`n", '\n')
}

function ConvertTo-PrometheusNumber {
    param([double]$Value)
    return $Value.ToString('0.################', [System.Globalization.CultureInfo]::InvariantCulture)
}

function Get-ReportingStateValue {
    param([System.Collections.IDictionary]$State, [string]$Name, $Default = $null)
    if ($State -and $State.Contains($Name)) { return $State[$Name] }
    return $Default
}

function Get-GlobalHealthScore {
    $state = Get-State
    $scores = $state.HealthScores
    # Moyenne pondérée
    $global = ($scores.Security * 0.35) + ($scores.Performance * 0.20) + ($scores.Reliability * 0.25) + ($scores.Storage * 0.20)
    return [Math]::Round($global)
}

function Get-ScoreColor {
    param([int]$Score)
    if ($Score -ge 85) { return "#00d4aa" }   # green
    if ($Score -ge 65) { return "#f59e0b" }   # amber
    if ($Score -ge 40) { return "#fb7185" }   # pink/red
    return "#ef4444"                           # red
}

function Get-ScoreLabel {
    param([int]$Score)
    if ($Score -ge 85) { return "EXCELLENT" }
    if ($Score -ge 65) { return "BON" }
    if ($Score -ge 40) { return "À SURVEILLER" }
    return "CRITIQUE"
}

function Export-JsonReport {
    param([string]$Path)
    $state = Get-State
    $global = Get-GlobalHealthScore

    $export = [ordered]@{
        version        = Get-ReportingStateValue $state 'Version' '4.2'
        timestamp      = (Get-Date).ToString("o")
        runId          = Get-ReportingStateValue $state 'RunId' ''
        profile        = Get-ReportingStateValue $state 'Profile' ''
        computer       = $env:COMPUTERNAME
        user           = $env:USERNAME
        duration       = ((Get-Date) - $state.ScriptStart).TotalSeconds
        dryRun         = $state.DryRun
        autoFix        = Get-ReportingStateValue $state 'AutoFix' $false
        status         = Get-ReportingStateValue $state 'ExecutionStatus' 'Unknown'
        exitCode       = Get-ReportingStateValue $state 'ExitCode' 0
        success        = Get-ReportingStateValue $state 'Success' $true
        partial        = Get-ReportingStateValue $state 'Partial' $false
        timedOut       = Get-ReportingStateValue $state 'TimedOut' $false
        fatalError     = Get-ReportingStateValue $state 'FatalError' $null
        completedAt    = Get-ReportingStateValue $state 'CompletedAt' $null
        reportPaths    = Get-ReportingStateValue $state 'ReportPaths' @{}
        globalScore    = $global
        scores         = $state.HealthScores
        results        = $state.Results
        securityFindings = @($state.SecurityFindings)
        iocFindings    = @($state.IOCFindings)
        timeline       = @($state.Timeline)
        metrics        = $state.Metrics
    }

    $json = $export | ConvertTo-Json -Depth 14
    [System.IO.File]::WriteAllText($Path, $json, [System.Text.UTF8Encoding]::new($false))
    Write-Log "JSON exporté: $Path" "OK"
}

function Export-PrometheusMetrics {
    param([string]$Path)
    $state = Get-State
    $global = Get-GlobalHealthScore
    $duration = ((Get-Date) - $state.ScriptStart).TotalSeconds

    $labels = [ordered]@{
        computer = $env:COMPUTERNAME
        profile  = Get-ReportingStateValue $state 'Profile' 'Unknown'
    }
    $customLabels = Get-ConfigValue -Path 'reporting.prometheusLabels' -Default $null
    if ($customLabels) {
        if ($customLabels -is [System.Collections.IDictionary]) {
            foreach ($key in $customLabels.Keys) { $labels[[string]$key] = $customLabels[$key] }
        } else {
            foreach ($property in $customLabels.PSObject.Properties) { $labels[$property.Name] = $property.Value }
        }
    }
    $labelText = ($labels.GetEnumerator() | ForEach-Object {
        $safeName = ([string]$_.Key -replace '[^a-zA-Z0-9_]', '_')
        "$safeName=`"$(ConvertTo-PrometheusLabelValue $_.Value)`""
    }) -join ','

    $lines = @()
    $lines += "# HELP maintenance_health_score Global health score (0-100)"
    $lines += "# TYPE maintenance_health_score gauge"
    $lines += "maintenance_health_score{$labelText} $(ConvertTo-PrometheusNumber $global)"

    foreach ($key in $state.HealthScores.Keys) {
        $v = $state.HealthScores[$key]
        $lines += "maintenance_category_score{$labelText,category=`"$(ConvertTo-PrometheusLabelValue $key)`"} $(ConvertTo-PrometheusNumber $v)"
    }

    $lines += "# HELP maintenance_duration_seconds Script execution time"
    $lines += "# TYPE maintenance_duration_seconds gauge"
    $lines += "maintenance_duration_seconds{$labelText} $(ConvertTo-PrometheusNumber $duration)"

    $lines += "# HELP maintenance_findings_total Security/IOC findings count"
    $lines += "# TYPE maintenance_findings_total gauge"
    $lines += "maintenance_findings_total{$labelText,type=`"health_security`"} $($state.SecurityFindings.Count)"
    $lines += "maintenance_findings_total{$labelText,type=`"ioc`"} $($state.IOCFindings.Count)"

    foreach ($severity in @('Critical','High','Medium','Low','Info')) {
        $count = @($state.SecurityFindings | Where-Object { $_.Severity -eq $severity }).Count
        $lines += "maintenance_findings_by_severity{$labelText,severity=`"$($severity.ToLowerInvariant())`"} $count"
    }

    if ($state.Metrics.ContainsKey('SpaceFreed')) {
        $lines += "# HELP maintenance_space_freed_bytes Disk space freed during cleanup"
        $lines += "# TYPE maintenance_space_freed_bytes gauge"
        $lines += "maintenance_space_freed_bytes{$labelText} $(ConvertTo-PrometheusNumber ([double]$state.Metrics.SpaceFreed))"
    }

    $resultCounts = @{ ok=0; warn=0; error=0; info=0; skip=0 }
    foreach ($r in $state.Results.Values) {
        $k = $r.Status.ToLower()
        if ($resultCounts.ContainsKey($k)) { $resultCounts[$k]++ }
    }
    foreach ($k in $resultCounts.Keys) {
        $lines += "maintenance_result_count{$labelText,status=`"$k`"} $($resultCounts[$k])"
    }

    $successValue = if (Get-ReportingStateValue $state 'Success' $true) { 1 } else { 0 }
    $lines += "maintenance_run_success{$labelText} $successValue"
    $partialValue = if (Get-ReportingStateValue $state 'Partial' $false) { 1 } else { 0 }
    $timedOutValue = if (Get-ReportingStateValue $state 'TimedOut' $false) { 1 } else { 0 }
    $exitCode = [double](Get-ReportingStateValue $state 'ExitCode' 0)
    $lines += "maintenance_run_partial{$labelText} $partialValue"
    $lines += "maintenance_run_timed_out{$labelText} $timedOutValue"
    $lines += "maintenance_run_exit_code{$labelText} $(ConvertTo-PrometheusNumber $exitCode)"

    [System.IO.File]::WriteAllText($Path, ($lines -join "`n") + "`n", [System.Text.UTF8Encoding]::new($false))
    Write-Log "Prometheus exporté: $Path" "OK"
}

function Export-HtmlReport {
    param(
        [string]$Path,
        [array]$History = @(),
        [string]$Version = "4.2"
    )

    $state = Get-State
    $global = Get-GlobalHealthScore
    $globalColor = Get-ScoreColor $global
    $globalLabel = Get-ScoreLabel $global
    $duration = (Get-Date) - $state.ScriptStart
    $durationStr = Format-Duration $duration.TotalSeconds

    try { $os = Get-CimInstance Win32_OperatingSystem -ErrorAction Stop } catch {
        $os = [PSCustomObject]@{ Caption = 'Windows'; Version = 'Inconnue'; TotalVisibleMemorySize = 0; FreePhysicalMemory = 0; LastBootUpTime = Get-Date }
    }
    try { $cpu = (Get-CimInstance Win32_Processor -ErrorAction Stop | Select-Object -First 1).Name } catch { $cpu = 'CPU inconnu' }
    if (-not $cpu) { $cpu = 'CPU inconnu' }
    $ramTotalGB = if ($os.TotalVisibleMemorySize -gt 0) { [Math]::Round($os.TotalVisibleMemorySize / 1MB, 1) } else { 0 }
    $ramFreeGB  = if ($os.FreePhysicalMemory -gt 0) { [Math]::Round($os.FreePhysicalMemory / 1MB, 1) } else { 0 }
    $ramUsedPct = if ($ramTotalGB -gt 0) { [Math]::Round((($ramTotalGB - $ramFreeGB) / $ramTotalGB) * 100) } else { 0 }
    $uptime = (Get-Date) - $os.LastBootUpTime
    $uptimeStr = "{0}j {1}h {2}m" -f [int]$uptime.TotalDays, $uptime.Hours, $uptime.Minutes

    try { $disks = @(Get-DiskInventory) } catch { $disks = @() }
    $isLaptop = Test-IsLaptop

    # =================== Build sections ===================
    $sc = $state.HealthScores

    # Scores JSON pour graph historique
    $historyJson = if ($History.Count -gt 0) {
        $rawHistoryJson = ($History | ForEach-Object {
            @{
                t = $_.Timestamp
                g = [Math]::Round(($_.Scores.Security * 0.35) + ($_.Scores.Performance * 0.20) + ($_.Scores.Reliability * 0.25) + ($_.Scores.Storage * 0.20))
                s = $_.Scores.Security
                p = $_.Scores.Performance
                r = $_.Scores.Reliability
                d = $_.Scores.Storage
            }
        } | ConvertTo-Json -Compress)
        $rawHistoryJson.Replace('&', '\u0026').Replace('<', '\u003c').Replace('>', '\u003e')
    } else { "[]" }

    # Delta vs dernier run
    $scoreDelta = ""
    if ($History.Count -ge 2) {
        $prev = $History[-2]
        $prevGlobal = [Math]::Round(($prev.Scores.Security * 0.35) + ($prev.Scores.Performance * 0.20) + ($prev.Scores.Reliability * 0.25) + ($prev.Scores.Storage * 0.20))
        $delta = $global - $prevGlobal
        if ($delta -gt 0) { $scoreDelta = "<span class='delta up'>▲ +$delta</span>" }
        elseif ($delta -lt 0) { $scoreDelta = "<span class='delta down'>▼ $delta</span>" }
        else { $scoreDelta = "<span class='delta flat'>● =</span>" }
    }

    # Disques table
    $disksHtml = ($disks | ForEach-Object {
        $barColor = if ($_.UsedPct -gt 90) { "#ef4444" } elseif ($_.UsedPct -gt 75) { "#f59e0b" } else { "#00d4aa" }
        $typeIcon = if ($_.MediaType -eq "SSD") { "⚡" } elseif ($_.MediaType -eq "HDD") { "💾" } else { "❓" }
        $diskLetter = ConvertTo-HtmlSafe $_.Letter
        $diskLabel = ConvertTo-HtmlSafe $_.Label
        $diskMedia = ConvertTo-HtmlSafe $_.MediaType
        $usedPct = [Math]::Min(100, [Math]::Max(0, [double]$_.UsedPct))
        @"
<tr>
  <td><strong>${diskLetter}:</strong> $diskLabel</td>
  <td>$typeIcon $diskMedia</td>
  <td>$($_.TotalGB) GB</td>
  <td>$($_.UsedGB) GB</td>
  <td>$($_.FreeGB) GB</td>
  <td>
    <div class="bar-bg">
      <div class="bar-fill" style="width:${usedPct}%;background:$barColor">$usedPct%</div>
    </div>
  </td>
</tr>
"@
    }) -join "`n"

    # Disques détails (SMART)
    $smartHtml = ""
    if ($state.Metrics.ContainsKey('Disks')) {
        $smartRows = ($state.Metrics.Disks | ForEach-Object {
            $temp = if ($_.Temperature) { "$($_.Temperature)°C" } else { "—" }
            $poh  = if ($_.PowerOnHours) { "$([Math]::Round($_.PowerOnHours / 24))j ($($_.PowerOnHours)h)" } else { "—" }
            $wear = if ($_.Wear -ne $null) { "$($_.Wear)%" } else { "—" }
            $errs = if ($_.ReadErrors -ne $null) { "R:$($_.ReadErrors) W:$($_.WriteErrors)" } else { "—" }
            $healthBadge = if ($_.HealthStatus -eq 'Healthy') { '<span class="badge badge-ok">OK</span>' } else { "<span class='badge badge-err'>$(ConvertTo-HtmlSafe $_.HealthStatus)</span>" }
            "<tr><td>$(ConvertTo-HtmlSafe $_.Model)</td><td>$(ConvertTo-HtmlSafe $_.MediaType) $($_.Size) GB</td><td>$healthBadge</td><td>$(ConvertTo-HtmlSafe $temp)</td><td>$(ConvertTo-HtmlSafe $poh)</td><td>$(ConvertTo-HtmlSafe $wear)</td><td>$(ConvertTo-HtmlSafe $errs)</td></tr>"
        }) -join "`n"
        $smartHtml = @"
<h2 class="section">💾 Santé SMART</h2>
<div class="card">
<table>
  <thead><tr><th>Modèle</th><th>Type</th><th>Santé</th><th>Temp</th><th>Uptime</th><th>Usure</th><th>Erreurs</th></tr></thead>
  <tbody>$smartRows</tbody>
</table>
</div>
"@
    }

    # Results table avec recherche/filtre
    $resultRows = ""
    foreach ($k in $state.Results.Keys) {
        $r = $state.Results[$k]
        $cls = switch ($r.Status) {
            "OK"    { "ok" }
            "WARN"  { "warn" }
            "ERROR" { "err" }
            "INFO"  { "info" }
            "SKIP"  { "skip" }
            default { "info" }
        }
        $resultRows += "<tr data-status='$cls'><td>$(ConvertTo-HtmlSafe $k)</td><td class='status $cls'>$(ConvertTo-HtmlSafe $r.Message)</td></tr>`n"
    }

    # Security findings
    $secHtml = ""
    if ($state.SecurityFindings.Count -gt 0) {
        $bySeverity = $state.SecurityFindings | Group-Object Severity
        $summaryBadges = ($bySeverity | ForEach-Object {
            "<span class='sev-badge sev-$($_.Name.ToLower())'>$($_.Name) × $($_.Count)</span>"
        }) -join " "

        $secItems = ($state.SecurityFindings | Sort-Object @{E={
            switch ($_.Severity) { "Critical"{0} "High"{1} "Medium"{2} "Low"{3} "Info"{4} default{5} }
        }} | ForEach-Object {
            $safeSeverity = ConvertTo-HtmlSafe $_.Severity
            $safeCategory = ConvertTo-HtmlSafe $_.Category
            $safeTitle = ConvertTo-HtmlSafe $_.Title
            $safeDetail = ConvertTo-HtmlSafe $_.Detail
            @"
<div class="finding finding-$($_.Severity.ToLower())">
  <div class="finding-head">
    <span class='sev-badge sev-$($_.Severity.ToLower())'>$safeSeverity</span>
    <span class='finding-cat'>$safeCategory</span>
    <span class="finding-title">$safeTitle</span>
  </div>
  $(if ($_.Detail) { "<div class='finding-detail'>$safeDetail</div>" })
</div>
"@
        }) -join "`n"

        $secHtml = @"
<h2 class="section">🛡️ Findings santé &amp; sécurité ($($state.SecurityFindings.Count))</h2>
<div class="card">
  <div class="sev-summary">$summaryBadges</div>
  <div class="findings-list">$secItems</div>
</div>
"@
    }

    # IOC findings
    $iocHtml = ""
    if ($state.IOCFindings.Count -gt 0) {
        $iocRows = ($state.IOCFindings | ForEach-Object {
            "<tr><td><span class='sev-badge sev-$($_.Severity.ToLower())'>$(ConvertTo-HtmlSafe $_.Severity)</span></td><td>$(ConvertTo-HtmlSafe $_.Type)</td><td><code>$(ConvertTo-HtmlSafe $_.Indicator)</code></td><td>$(ConvertTo-HtmlSafe $_.Detail)</td></tr>"
        }) -join "`n"
        $iocHtml = @"
<h2 class="section">🚨 Indicateurs de compromission ($($state.IOCFindings.Count))</h2>
<div class="card">
<table>
  <thead><tr><th>Sévérité</th><th>Type</th><th>Indicateur</th><th>Détail</th></tr></thead>
  <tbody>$iocRows</tbody>
</table>
</div>
"@
    }

    # Timeline
    $totalDur = ($state.Timeline | Where-Object { $null -ne $_.Duration } | Measure-Object -Property Duration -Sum).Sum
    if (-not $totalDur -or $totalDur -le 0) { $totalDur = 1 }
    $timelineHtml = ""
    if ($state.Timeline.Count -gt 0) {
        $tlItems = ($state.Timeline | Sort-Object Start | ForEach-Object {
            $dur = if ($_.Duration) { Format-Duration $_.Duration } else { "…" }
            $pct = if ($_.Duration) { [Math]::Max(2, ($_.Duration / $totalDur) * 100) } else { 2 }
            $statusCls = if ($_.Status -eq "Done") { "ok" } elseif ($_.Status -eq "Failed") { "err" } else { "warn" }
            @"
<div class="tl-row">
  <div class="tl-name">$(ConvertTo-HtmlSafe $_.Name)</div>
  <div class="tl-cat">$(ConvertTo-HtmlSafe $_.Category)</div>
  <div class="tl-bar"><div class="tl-bar-fill tl-$statusCls" style="width:$pct%"></div></div>
  <div class="tl-dur">$dur</div>
</div>
"@
        }) -join "`n"
        $timelineHtml = @"
<h2 class="section">⏱️ Timeline d'exécution</h2>
<div class="card">
  <div class="timeline">$tlItems</div>
</div>
"@
    }

    # CIS benchmark
    $cisHtml = ""
    if ($state.Metrics.ContainsKey('CIS')) {
        $cis = $state.Metrics.CIS
        $cisRows = ($cis.Checks | ForEach-Object {
            $available = if ($_.PSObject.Properties['Available']) { [bool]$_.Available } else { $true }
            $icon = if (-not $available) { "➖" } elseif ($_.Pass) { "✅" } else { "❌" }
            $cls = if (-not $available) { "skip" } elseif ($_.Pass) { "ok" } else { "err" }
            "<tr><td class='status $cls' style='width:50px'>$icon</td><td>$(ConvertTo-HtmlSafe $_.Name)</td><td><small>$(ConvertTo-HtmlSafe $_.Detail)</small></td></tr>"
        }) -join "`n"
        $cisHtml = @"
<h2 class="section">🔒 Mini-benchmark CIS ($($cis.Passed)/$($cis.Total) — $($cis.Percent)%)</h2>
<div class="card">
  <div class="bar-bg" style="margin-bottom:1rem"><div class="bar-fill" style="width:$($cis.Percent)%;background:$(Get-ScoreColor $cis.Percent)">$($cis.Percent)%</div></div>
  <table>
    <thead><tr><th style='width:50px'>État</th><th>Contrôle</th><th>Détail</th></tr></thead>
    <tbody>$cisRows</tbody>
  </table>
</div>
"@
    }

    # Defender card
    $defHtml = ""
    if ($state.Metrics.ContainsKey('Defender')) {
        $def = $state.Metrics.Defender
        $defHtml = @"
<div class="mini-card">
  <div class="mini-title">🛡️ Windows Defender</div>
  <div class="mini-grid">
    <div><span class='k'>RTP</span><span class='v'>$(if ($def.RTP) { '✅' } else { '❌' })</span></div>
    <div><span class='k'>AV</span><span class='v'>$(if ($def.AV) { '✅' } else { '❌' })</span></div>
    <div><span class='k'>Tamper</span><span class='v'>$(if ($def.TamperProtected) { '✅' } else { '❌' })</span></div>
    <div><span class='k'>Sig age</span><span class='v'>$($def.SignatureAge)j</span></div>
    <div><span class='k'>Quick scan</span><span class='v'>$($def.QuickScanAge)j</span></div>
    <div><span class='k'>Full scan</span><span class='v'>$($def.FullScanAge)j</span></div>
  </div>
</div>
"@
    }

    # Network card
    $netHtml = ""
    if ($state.Metrics.ContainsKey('Network')) {
        $n = $state.Metrics.Network
        $connRows = ($n.Connectivity | ForEach-Object {
            $icon = if ($_.Reachable) { "✅" } else { "❌" }
            $lat = if ($_.LatencyMs) { "$($_.LatencyMs) ms" } else { "—" }
            "<tr><td>$(ConvertTo-HtmlSafe $_.Target)</td><td>$icon</td><td>$(ConvertTo-HtmlSafe $lat)</td></tr>"
        }) -join "`n"
        $netHtml = @"
<h2 class="section">🌐 Réseau</h2>
<div class="card">
  <div class="mini-grid mini-grid-wide">
    <div><span class='k'>Latence moy.</span><span class='v'>$($n.AvgLatency) ms</span></div>
    <div><span class='k'>DNS</span><span class='v'>$($n.DnsSuccess)</span></div>
    <div><span class='k'>Interfaces up</span><span class='v'>$($n.ActiveAdapters.Count)</span></div>
    <div><span class='k'>IPv6</span><span class='v'>$(if ($n.IPv6Active) { 'Actif' } else { 'Inactif' })</span></div>
  </div>
  <table style='margin-top:1rem'>
    <thead><tr><th>Cible</th><th>Statut</th><th>Latence</th></tr></thead>
    <tbody>$connRows</tbody>
  </table>
</div>
"@
    }

    # Startup programs
    $startupHtml = ""
    if ($state.Metrics.ContainsKey('Startup') -and $state.Metrics.Startup.Count -gt 0) {
        $startRows = ($state.Metrics.Startup | ForEach-Object {
            "<tr><td><span class='badge badge-info'>$(ConvertTo-HtmlSafe $_.Scope)</span></td><td>$(ConvertTo-HtmlSafe $_.Name)</td><td><code class='truncate'>$(ConvertTo-HtmlSafe $_.Command)</code></td></tr>"
        }) -join "`n"
        $startupHtml = @"
<h2 class="section">🚀 Programmes au démarrage ($($state.Metrics.Startup.Count))</h2>
<div class="card">
<table>
  <thead><tr><th>Emplacement</th><th>Nom</th><th>Commande</th></tr></thead>
  <tbody>$startRows</tbody>
</table>
</div>
"@
    }

    # Battery card
    $batHtml = ""
    if ($state.Metrics.ContainsKey('Battery')) {
        $b = $state.Metrics.Battery
        $batHtml = @"
<div class="mini-card">
  <div class="mini-title">🔋 Batterie</div>
  <div class="mini-grid">
    <div><span class='k'>Charge</span><span class='v'>$($b.Charge)%</span></div>
    <div><span class='k'>Usure</span><span class='v'>$(if ($b.Wear -ne $null) { "$($b.Wear)%" } else { '—' })</span></div>
    <div><span class='k'>Capa design</span><span class='v'>$(if ($b.DesignCapmWh) { "$([Math]::Round($b.DesignCapmWh/1000,1)) Wh" } else { '—' })</span></div>
    <div><span class='k'>Capa actuelle</span><span class='v'>$(if ($b.FullCapmWh) { "$([Math]::Round($b.FullCapmWh/1000,1)) Wh" } else { '—' })</span></div>
  </div>
</div>
"@
    }

    # Remédiations AutoFix et sauvegarde préalable
    $remediationHtml = ""
    if ($state.Metrics.ContainsKey('Remediations') -and $state.Metrics.Remediations.Count -gt 0) {
        $remediationRows = ($state.Metrics.Remediations | ForEach-Object {
            $statusIcon = if ($_.Success) { '✅' } else { '❌' }
            $restart = if ($_.RestartRequired) { 'Oui' } else { 'Non' }
            "<tr><td>$statusIcon</td><td>$(ConvertTo-HtmlSafe $_.Action)</td><td>$(ConvertTo-HtmlSafe $_.Target)</td><td>$(ConvertTo-HtmlSafe $_.Before)</td><td>$(ConvertTo-HtmlSafe $_.After)</td><td>$restart</td></tr>"
        }) -join "`n"
        $backupInfo = ""
        if ($state.Metrics.ContainsKey('AutoFixSafety')) {
            $safety = $state.Metrics.AutoFixSafety
            $backupCreated = $safety.ContainsKey('BackupCreated') -and [bool]$safety.BackupCreated
            $ready = $safety.ContainsKey('Ready') -and [bool]$safety.Ready
            $backupLabel = if ($backupCreated) {
                "<code>$(ConvertTo-HtmlSafe $safety.BackupPath)</code>"
            } else { '<strong>échec</strong>' }
            $backupInfo = "<p class='finding-detail'>Sauvegarde: $backupLabel · Point de restauration: $(if ($safety.RestorePointCreated) { 'créé' } else { 'indisponible' }) · AutoFix: $(if ($ready) { 'autorisé' } else { 'bloqué' })</p>"
        }
        $remediationHtml = @"
<h2 class="section">🛠️ Remédiations appliquées</h2>
<div class="card">
  $backupInfo
  <table>
    <thead><tr><th>État</th><th>Action</th><th>Cible</th><th>Avant</th><th>Après</th><th>Redémarrage</th></tr></thead>
    <tbody>$remediationRows</tbody>
  </table>
</div>
"@
    }

    # Bannières d'exécution
    $dryBanner = ""
    if ($state.DryRun) {
        $dryBanner = '<div class="dry-banner">⚠ MODE DRY-RUN — Aucune modification n''a été effectuée</div>'
    }
    $statusBanner = ""
    if ([bool](Get-ReportingStateValue $state 'TimedOut' $false)) {
        $statusBanner = '<div class="run-banner run-error">⏱ Exécution interrompue par le délai global — les résultats sont partiels</div>'
    } elseif ([bool](Get-ReportingStateValue $state 'Partial' $false)) {
        $statusBanner = '<div class="run-banner run-warning">⚠ Exécution partielle — certains contrôles ont été ignorés ou n''ont pas abouti</div>'
    } elseif (-not [bool](Get-ReportingStateValue $state 'Success' $true)) {
        $statusBanner = '<div class="run-banner run-error">❌ Exécution terminée avec erreur — consultez les résultats et le journal</div>'
    }

    # Counts
    $ok    = @($state.Results.Values | Where-Object { $_.Status -eq "OK" }).Count
    $warn  = @($state.Results.Values | Where-Object { $_.Status -eq "WARN" }).Count
    $err   = @($state.Results.Values | Where-Object { $_.Status -eq "ERROR" }).Count
    $skip  = @($state.Results.Values | Where-Object { $_.Status -eq "SKIP" }).Count
    $safeComputer = ConvertTo-HtmlSafe $env:COMPUTERNAME
    $safeUser = ConvertTo-HtmlSafe $env:USERNAME
    $safeVersion = ConvertTo-HtmlSafe $Version
    $safeDuration = ConvertTo-HtmlSafe $durationStr
    $safeOsCaption = ConvertTo-HtmlSafe $os.Caption
    $safeOsVersion = ConvertTo-HtmlSafe $os.Version
    $safeCpu = ConvertTo-HtmlSafe $cpu.Substring(0, [Math]::Min(64, $cpu.Length))
    $safeLogFile = ConvertTo-HtmlSafe $state.LogFile
    $safeProfile = ConvertTo-HtmlSafe (Get-ReportingStateValue $state 'Profile' 'Unknown')
    $nonceBytes = New-Object byte[] 18
    $rng = [System.Security.Cryptography.RandomNumberGenerator]::Create()
    try { $rng.GetBytes($nonceBytes) } finally { $rng.Dispose() }
    $cspNonce = [Convert]::ToBase64String($nonceBytes)

    # Now assemble
    $html = @"
<!DOCTYPE html>
<html lang="fr">
<head>
<meta charset="UTF-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; script-src 'nonce-$cspNonce'; img-src data:; connect-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<title>Sentinel Report — $safeComputer — $(Get-Date -Format 'dd/MM/yyyy HH:mm')</title>
<style>
  :root {
    --bg: #0a0b0f;
    --bg-card: #141620;
    --bg-elev: #1a1d2a;
    --border: #262a3a;
    --text: #e5e7eb;
    --text-dim: #9ca3af;
    --text-mute: #6b7280;
    --accent: #00d4aa;
    --accent-glow: #00d4aa44;
    --blue: #60a5fa;
    --amber: #f59e0b;
    --red: #ef4444;
    --pink: #fb7185;
    --purple: #a78bfa;
    --grad-header: linear-gradient(135deg, #00d4aa 0%, #60a5fa 50%, #a78bfa 100%);
  }
  * { box-sizing: border-box; }
  body {
    font-family: 'Inter', 'Segoe UI', system-ui, -apple-system, sans-serif;
    background: var(--bg);
    color: var(--text);
    margin: 0;
    padding: 0;
    line-height: 1.6;
    background-image:
      radial-gradient(circle at 15% 20%, rgba(0,212,170,0.08) 0%, transparent 40%),
      radial-gradient(circle at 85% 80%, rgba(96,165,250,0.06) 0%, transparent 40%);
    min-height: 100vh;
  }

  .container { max-width: 1400px; margin: 0 auto; padding: 2rem 2.5rem; }

  /* ====== HEADER ====== */
  .header {
    background: linear-gradient(135deg, #141620 0%, #1a1d2a 100%);
    border: 1px solid var(--border);
    border-radius: 16px;
    padding: 2rem 2.5rem;
    margin-bottom: 2rem;
    position: relative;
    overflow: hidden;
  }
  .header::before {
    content: '';
    position: absolute;
    top: 0; left: 0; right: 0; height: 3px;
    background: var(--grad-header);
  }
  .header-content { display: flex; align-items: center; justify-content: space-between; gap: 2rem; flex-wrap: wrap; }
  .header-left h1 {
    font-size: 1.8rem; margin: 0 0 0.25rem; font-weight: 700;
    background: var(--grad-header);
    -webkit-background-clip: text; background-clip: text; color: transparent;
    letter-spacing: -0.5px;
  }
  .header-sub { color: var(--text-dim); font-size: 0.9rem; font-family: 'JetBrains Mono', 'Consolas', monospace; }

  /* ====== GLOBAL SCORE GAUGE ====== */
  .score-gauge { display: flex; align-items: center; gap: 1.5rem; }
  .gauge-svg { width: 140px; height: 140px; }
  .gauge-track { fill: none; stroke: #1e2030; stroke-width: 12; }
  .gauge-fill { fill: none; stroke-width: 12; stroke-linecap: round; transform: rotate(-90deg); transform-origin: 50% 50%; filter: drop-shadow(0 0 8px currentColor); }
  .gauge-text { text-anchor: middle; dominant-baseline: middle; font-weight: 800; font-family: 'JetBrains Mono', monospace; }
  .gauge-info .gauge-label { font-size: 0.72rem; color: var(--text-mute); text-transform: uppercase; letter-spacing: 2px; }
  .gauge-info .gauge-status { font-size: 1.4rem; font-weight: 700; margin-top: 0.2rem; }
  .delta { display: inline-block; margin-left: 0.5rem; font-size: 0.85rem; font-weight: 600; padding: 2px 8px; border-radius: 4px; }
  .delta.up   { color: #00d4aa; background: #00d4aa22; }
  .delta.down { color: #ef4444; background: #ef444422; }
  .delta.flat { color: #6b7280; background: #6b728022; }

  /* ====== CATEGORY SCORES ====== */
  .scores-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(180px, 1fr));
    gap: 1rem;
    margin-bottom: 2rem;
  }
  .score-card {
    background: var(--bg-card);
    border: 1px solid var(--border);
    border-radius: 12px;
    padding: 1.1rem 1.25rem;
    position: relative;
    overflow: hidden;
    transition: transform 0.15s, border-color 0.15s;
  }
  .score-card:hover { transform: translateY(-2px); border-color: #3a3f55; }
  .score-card::after {
    content: '';
    position: absolute; left: 0; top: 0; bottom: 0; width: 4px;
    background: var(--card-color, var(--accent));
  }
  .score-card .label { font-size: 0.7rem; color: var(--text-mute); text-transform: uppercase; letter-spacing: 1.5px; }
  .score-card .value { font-size: 2.2rem; font-weight: 800; margin-top: 0.35rem; font-family: 'JetBrains Mono', monospace; color: var(--card-color); line-height: 1; }
  .score-card .sub { font-size: 0.7rem; color: var(--text-mute); margin-top: 0.3rem; }

  /* ====== META CARDS ====== */
  .meta-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(180px, 1fr));
    gap: 0.75rem;
    margin-bottom: 2rem;
  }
  .meta-card {
    background: var(--bg-card); border: 1px solid var(--border);
    border-radius: 10px; padding: 0.85rem 1.1rem;
  }
  .meta-card .label { font-size: 0.7rem; color: var(--text-mute); text-transform: uppercase; letter-spacing: 1.5px; }
  .meta-card .value { font-size: 1rem; color: var(--text); font-weight: 600; margin-top: 0.25rem; }

  /* ====== SECTIONS ====== */
  h2.section {
    font-size: 1.15rem;
    color: var(--text);
    margin: 2.5rem 0 1rem;
    font-weight: 600;
    border-left: 3px solid var(--accent);
    padding-left: 0.8rem;
  }

  /* ====== CARDS ====== */
  .card {
    background: var(--bg-card);
    border: 1px solid var(--border);
    border-radius: 12px;
    padding: 1.5rem;
  }
  .mini-card {
    background: var(--bg-card); border: 1px solid var(--border);
    border-radius: 10px; padding: 1rem 1.2rem;
  }
  .mini-title { font-size: 0.85rem; color: var(--text); font-weight: 600; margin-bottom: 0.6rem; }
  .mini-grid { display: grid; grid-template-columns: repeat(2, 1fr); gap: 0.4rem 1.2rem; }
  .mini-grid-wide { grid-template-columns: repeat(auto-fit, minmax(140px, 1fr)); }
  .mini-grid .k { color: var(--text-mute); font-size: 0.75rem; display: block; }
  .mini-grid .v { color: var(--text); font-size: 0.95rem; font-weight: 500; display: block; font-family: 'JetBrains Mono', monospace; }

  .side-cards { display: grid; grid-template-columns: repeat(auto-fit, minmax(280px, 1fr)); gap: 1rem; margin: 1rem 0; }

  /* ====== TABLES ====== */
  table { width: 100%; border-collapse: collapse; }
  th {
    background: var(--bg-elev);
    color: var(--text-mute);
    text-align: left;
    padding: 0.6rem 0.9rem;
    font-size: 0.72rem;
    text-transform: uppercase;
    letter-spacing: 1.2px;
    border-bottom: 1px solid var(--border);
    font-weight: 600;
  }
  td { padding: 0.55rem 0.9rem; border-bottom: 1px solid var(--border); font-size: 0.88rem; }
  tr:hover td { background: rgba(255,255,255,0.02); }
  tr:last-child td { border-bottom: none; }
  code { background: #10121a; padding: 2px 6px; border-radius: 4px; font-family: 'JetBrains Mono', 'Consolas', monospace; font-size: 0.8rem; color: var(--blue); }
  code.truncate { max-width: 400px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; display: inline-block; vertical-align: middle; }

  .status.ok   { color: #00d4aa; font-weight: 600; }
  .status.warn { color: #f59e0b; font-weight: 600; }
  .status.err  { color: #ef4444; font-weight: 600; }
  .status.info { color: #60a5fa; font-weight: 600; }
  .status.skip { color: #6b7280; }

  .bar-bg { background: #0f1118; border-radius: 6px; height: 22px; overflow: hidden; border: 1px solid var(--border); }
  .bar-fill {
    height: 100%; border-radius: 5px; text-align: center; font-size: 0.72rem;
    color: #0a0b0f; font-weight: 700; line-height: 22px; min-width: 30px;
    transition: width 0.4s;
  }

  /* ====== BADGES ====== */
  .badge {
    display: inline-block; padding: 2px 8px; border-radius: 10px;
    font-size: 0.7rem; font-weight: 600; letter-spacing: 0.5px;
  }
  .badge-ok { background: #00d4aa22; color: #00d4aa; }
  .badge-err { background: #ef444422; color: #ef4444; }
  .badge-info { background: #60a5fa22; color: #60a5fa; }

  .sev-badge {
    display: inline-block; padding: 2px 10px; border-radius: 4px;
    font-size: 0.7rem; font-weight: 700; letter-spacing: 1px; margin-right: 6px;
    text-transform: uppercase;
  }
  .sev-critical { background: #ef4444; color: white; }
  .sev-high     { background: #f59e0b; color: #111; }
  .sev-medium   { background: #fbbf24; color: #111; }
  .sev-low      { background: #60a5fa; color: white; }
  .sev-info     { background: #6b7280; color: white; }

  /* ====== FINDINGS ====== */
  .sev-summary { margin-bottom: 1rem; }
  .findings-list { display: grid; gap: 0.65rem; }
  .finding {
    background: #0f1118; border: 1px solid var(--border); border-left: 3px solid;
    border-radius: 8px; padding: 0.7rem 1rem;
  }
  .finding-critical { border-left-color: #ef4444; }
  .finding-high { border-left-color: #f59e0b; }
  .finding-medium { border-left-color: #fbbf24; }
  .finding-low { border-left-color: #60a5fa; }
  .finding-info { border-left-color: #6b7280; }
  .finding-head { display: flex; align-items: center; gap: 0.5rem; flex-wrap: wrap; }
  .finding-title { font-weight: 600; }
  .finding-cat { font-size: 0.7rem; color: var(--text-mute); text-transform: uppercase; letter-spacing: 1px; background: #1a1d2a; padding: 2px 8px; border-radius: 10px; }
  .finding-detail { color: var(--text-dim); font-size: 0.82rem; margin-top: 0.3rem; font-family: 'JetBrains Mono', monospace; word-break: break-all; }

  /* ====== TIMELINE ====== */
  .timeline { display: grid; gap: 0.4rem; }
  .tl-row {
    display: grid; grid-template-columns: minmax(180px, 1fr) 100px 1fr 80px;
    gap: 1rem; align-items: center; font-size: 0.85rem;
  }
  .tl-cat { font-size: 0.7rem; color: var(--text-mute); text-transform: uppercase; }
  .tl-bar { background: #0f1118; height: 16px; border-radius: 3px; overflow: hidden; }
  .tl-bar-fill { height: 100%; border-radius: 3px; }
  .tl-bar-fill.tl-ok { background: #00d4aa; }
  .tl-bar-fill.tl-warn { background: #f59e0b; }
  .tl-bar-fill.tl-err { background: #ef4444; }
  .tl-dur { color: var(--text-mute); font-family: 'JetBrains Mono', monospace; font-size: 0.78rem; text-align: right; }

  /* ====== DRY-RUN BANNER ====== */
  .dry-banner {
    background: linear-gradient(90deg, #a78bfa, #ec4899);
    color: white; text-align: center; padding: 0.8rem;
    border-radius: 10px; font-weight: 700; letter-spacing: 1.5px;
    margin-bottom: 1.5rem; box-shadow: 0 8px 24px rgba(167,139,250,0.25);
  }
  .run-banner {
    margin-bottom: 1rem;
    padding: .9rem 1rem;
    border: 1px solid;
    border-radius: 10px;
    font-weight: 700;
  }
  .run-error { background: rgba(239,68,68,.12); border-color: rgba(239,68,68,.55); color: #fca5a5; }
  .run-warning { background: rgba(245,158,11,.12); border-color: rgba(245,158,11,.55); color: #fcd34d; }

  /* ====== TAB / FILTER CONTROLS ====== */
  .controls { display: flex; gap: 0.5rem; margin-bottom: 1rem; flex-wrap: wrap; align-items: center; }
  .btn {
    background: var(--bg-elev); color: var(--text-dim); border: 1px solid var(--border);
    padding: 0.4rem 0.9rem; border-radius: 8px; cursor: pointer;
    font-size: 0.8rem; font-weight: 500; transition: all 0.15s;
  }
  .btn:hover, .btn.active { background: var(--accent); color: #0a0b0f; border-color: var(--accent); font-weight: 700; }
  input.search {
    background: var(--bg-elev); color: var(--text); border: 1px solid var(--border);
    padding: 0.45rem 0.9rem; border-radius: 8px; font-size: 0.85rem;
    outline: none; flex: 1; min-width: 200px;
  }
  input.search:focus { border-color: var(--accent); }

  /* ====== FOOTER ====== */
  .footer {
    margin-top: 3rem;
    padding: 1.5rem 0 1rem;
    border-top: 1px solid var(--border);
    color: var(--text-mute);
    font-size: 0.75rem;
    text-align: center;
    font-family: 'JetBrains Mono', monospace;
  }

  /* ====== HISTORY CHART ====== */
  .hist-chart { height: 200px; width: 100%; }

  /* ====== PRINT ====== */
  @media print {
    body { background: white; color: black; }
    .card, .score-card, .mini-card, .meta-card, .header { background: white; color: black; border: 1px solid #ccc; page-break-inside: avoid; }
    .controls, .btn { display: none !important; }
    h1, h2.section { color: black; }
    .dry-banner { background: #fce7f3; color: black; }
  }

  /* ====== RESPONSIVE ====== */
  @media (max-width: 768px) {
    .container { padding: 1rem; }
    .header-content { flex-direction: column; align-items: flex-start; }
    .tl-row { grid-template-columns: 1fr; gap: 0.2rem; }
    .tl-bar { margin-left: 0; }
  }
</style>
</head>
<body>
<div class="container">
  $statusBanner
  $dryBanner

  <!-- ==================== HEADER ==================== -->
  <div class="header">
    <div class="header-content">
      <div class="header-left">
        <h1>⚡ Sentinel Maintenance Report</h1>
        <div class="header-sub">
          $safeComputer · $safeUser · v$safeVersion · Profil $safeProfile · $safeDuration · $(Get-Date -Format 'dd/MM/yyyy HH:mm:ss')
        </div>
      </div>
      <div class="score-gauge">
        <svg class="gauge-svg" viewBox="0 0 120 120">
          <circle class="gauge-track" cx="60" cy="60" r="50"/>
          <circle class="gauge-fill" cx="60" cy="60" r="50"
                  stroke="$globalColor"
                  stroke-dasharray="$([Math]::Round($global * 3.14)) 314"/>
          <text class="gauge-text" x="60" y="60" font-size="28" fill="$globalColor">$global</text>
          <text class="gauge-text" x="60" y="82" font-size="9" fill="#6b7280">/ 100</text>
        </svg>
        <div class="gauge-info">
          <div class="gauge-label">Score global</div>
          <div class="gauge-status" style="color:$globalColor">$globalLabel $scoreDelta</div>
        </div>
      </div>
    </div>
  </div>

  <!-- ==================== CATEGORY SCORES ==================== -->
  <div class="scores-grid">
    <div class="score-card" style="--card-color: $(Get-ScoreColor $sc.Security)">
      <div class="label">🛡️ Sécurité</div>
      <div class="value">$($sc.Security)</div>
      <div class="sub">$(Get-ScoreLabel $sc.Security)</div>
    </div>
    <div class="score-card" style="--card-color: $(Get-ScoreColor $sc.Performance)">
      <div class="label">⚡ Performance</div>
      <div class="value">$($sc.Performance)</div>
      <div class="sub">$(Get-ScoreLabel $sc.Performance)</div>
    </div>
    <div class="score-card" style="--card-color: $(Get-ScoreColor $sc.Reliability)">
      <div class="label">🔧 Fiabilité</div>
      <div class="value">$($sc.Reliability)</div>
      <div class="sub">$(Get-ScoreLabel $sc.Reliability)</div>
    </div>
    <div class="score-card" style="--card-color: $(Get-ScoreColor $sc.Storage)">
      <div class="label">💾 Stockage</div>
      <div class="value">$($sc.Storage)</div>
      <div class="sub">$(Get-ScoreLabel $sc.Storage)</div>
    </div>
  </div>

  <!-- ==================== SYSTEM META ==================== -->
  <div class="meta-grid">
    <div class="meta-card"><div class="label">OS</div><div class="value">$safeOsCaption</div></div>
    <div class="meta-card"><div class="label">Build</div><div class="value">$safeOsVersion</div></div>
    <div class="meta-card"><div class="label">CPU</div><div class="value">$safeCpu</div></div>
    <div class="meta-card"><div class="label">RAM</div><div class="value">$ramFreeGB / $ramTotalGB GB ($ramUsedPct% used)</div></div>
    <div class="meta-card"><div class="label">Uptime</div><div class="value">$uptimeStr</div></div>
    <div class="meta-card"><div class="label">Type</div><div class="value">$(if ($isLaptop) { '💻 Laptop' } else { '🖥️ Desktop' })</div></div>
    <div class="meta-card"><div class="label">Durée script</div><div class="value">$durationStr</div></div>
    <div class="meta-card"><div class="label">OK/Warn/Err</div><div class="value"><span style='color:#00d4aa'>$ok</span> / <span style='color:#f59e0b'>$warn</span> / <span style='color:#ef4444'>$err</span></div></div>
  </div>

  <!-- ==================== HISTORY CHART ==================== -->
  $(if ($History.Count -ge 2) {
    @"
<h2 class="section">📈 Historique ($($History.Count) runs)</h2>
<div class="card">
  <canvas id="histChart" class="hist-chart"></canvas>
</div>
"@
  } else { "" })

  <!-- ==================== SECURITY & IOC ==================== -->
  $secHtml
  $iocHtml
  $cisHtml
  $remediationHtml

  <!-- ==================== HEALTH CARDS ==================== -->
  <h2 class="section">🩺 Santé système</h2>
  <div class="side-cards">
    $defHtml
    $batHtml
  </div>

  $smartHtml
  $netHtml
  $startupHtml

  <!-- ==================== TIMELINE ==================== -->
  $timelineHtml

  <!-- ==================== DISKS ==================== -->
  <h2 class="section">💽 État des volumes</h2>
  <div class="card">
    <table>
      <thead><tr><th>Volume</th><th>Type</th><th>Total</th><th>Utilisé</th><th>Libre</th><th>Utilisation</th></tr></thead>
      <tbody>$disksHtml</tbody>
    </table>
  </div>

  <!-- ==================== RESULTS ==================== -->
  <h2 class="section">📋 Résultats détaillés ($($state.Results.Count))</h2>
  <div class="card">
    <div class="controls">
      <input type="text" class="search" id="resultSearch" placeholder="🔍 Rechercher...">
      <button class="btn active" data-filter="all">Tous</button>
      <button class="btn" data-filter="ok">✅ OK</button>
      <button class="btn" data-filter="warn">⚠️ Warn</button>
      <button class="btn" data-filter="err">❌ Err</button>
      <button class="btn" data-filter="info">ℹ️ Info</button>
      <button class="btn" data-filter="skip">⏭️ Skip</button>
      <button class="btn" id="printReport" type="button">🖨️ Imprimer / PDF</button>
      <button class="btn" id="copyFindings" type="button">📋 Copier findings</button>
    </div>
    <table id="resultsTable">
      <thead><tr><th style="width:40%">Opération</th><th>Résultat</th></tr></thead>
      <tbody>$resultRows</tbody>
    </table>
  </div>

  <div class="footer">
    Généré par Windows-Maintenance v$safeVersion "Sentinel" — Mathis Martini<br>
    $(Get-Date -Format 'dddd dd MMMM yyyy à HH:mm:ss') · PID $PID<br>
    <code>$safeLogFile</code>
  </div>
</div>

<script nonce="$cspNonce">
  // Filtre + recherche
  const rows = document.querySelectorAll('#resultsTable tbody tr');
  const buttons = document.querySelectorAll('.btn[data-filter]');
  const search = document.getElementById('resultSearch');
  let currentFilter = 'all';

  function applyFilters() {
    const term = search.value.toLowerCase();
    rows.forEach(r => {
      const matchFilter = (currentFilter === 'all') || r.dataset.status === currentFilter;
      const matchSearch = !term || r.textContent.toLowerCase().includes(term);
      r.style.display = (matchFilter && matchSearch) ? '' : 'none';
    });
  }

  buttons.forEach(btn => {
    btn.addEventListener('click', () => {
      buttons.forEach(b => b.classList.remove('active'));
      btn.classList.add('active');
      currentFilter = btn.dataset.filter;
      applyFilters();
    });
  });
  search.addEventListener('input', applyFilters);

  // Copier findings
  async function copyReportFindings() {
    const findings = Array.from(document.querySelectorAll('.finding')).map(f => {
      const sev = f.querySelector('.sev-badge')?.textContent || '';
      const title = f.querySelector('.finding-title')?.textContent || '';
      const detail = f.querySelector('.finding-detail')?.textContent || '';
      return '[' + sev.trim() + '] ' + title + (detail ? ' — ' + detail : '');
    }).join('\n');
    const value = findings || '(aucun finding)';
    try {
      await navigator.clipboard.writeText(value);
    } catch (_) {
      const area = document.createElement('textarea');
      area.value = value;
      area.style.position = 'fixed';
      area.style.opacity = '0';
      document.body.appendChild(area);
      area.select();
      document.execCommand('copy');
      area.remove();
    }
    alert('Findings copiés (' + value.split('\n').length + ' lignes)');
  }
  document.getElementById('printReport')?.addEventListener('click', () => window.print());
  document.getElementById('copyFindings')?.addEventListener('click', copyReportFindings);

  // Chart historique — SVG inline (pas de dépendance)
  const history = $historyJson;
  if (history.length >= 2) {
    const canvas = document.getElementById('histChart');
    if (canvas) {
      const ctx = canvas.getContext('2d');
      const rect = canvas.parentElement.getBoundingClientRect();
      canvas.width = rect.width;
      canvas.height = 200;
      const w = canvas.width, h = canvas.height;
      const pad = 30;
      const W = w - pad * 2, H = h - pad * 2;

      ctx.fillStyle = '#0f1118';
      ctx.fillRect(0, 0, w, h);

      // Grid
      ctx.strokeStyle = '#262a3a';
      ctx.lineWidth = 1;
      for (let i = 0; i <= 4; i++) {
        const y = pad + (H / 4) * i;
        ctx.beginPath(); ctx.moveTo(pad, y); ctx.lineTo(w - pad, y); ctx.stroke();
        ctx.fillStyle = '#6b7280';
        ctx.font = '10px JetBrains Mono, monospace';
        ctx.textAlign = 'right';
        ctx.fillText((100 - i * 25), pad - 5, y + 3);
      }

      // Lines: global, sec, perf, rel, storage
      const series = [
        { key: 'g', color: '#00d4aa', label: 'Global', width: 2.5 },
        { key: 's', color: '#ef4444', label: 'Sécurité', width: 1.5 },
        { key: 'p', color: '#f59e0b', label: 'Perf', width: 1.5 },
        { key: 'r', color: '#60a5fa', label: 'Fiab', width: 1.5 },
        { key: 'd', color: '#a78bfa', label: 'Disk', width: 1.5 }
      ];
      const n = history.length;

      series.forEach(s => {
        ctx.strokeStyle = s.color;
        ctx.lineWidth = s.width;
        ctx.beginPath();
        history.forEach((p, i) => {
          const x = pad + (W * i) / (n - 1);
          const y = pad + H - (H * p[s.key]) / 100;
          if (i === 0) ctx.moveTo(x, y); else ctx.lineTo(x, y);
        });
        ctx.stroke();

        // Points
        ctx.fillStyle = s.color;
        history.forEach((p, i) => {
          const x = pad + (W * i) / (n - 1);
          const y = pad + H - (H * p[s.key]) / 100;
          ctx.beginPath(); ctx.arc(x, y, 2.5, 0, Math.PI * 2); ctx.fill();
        });
      });

      // Legend
      let lx = pad;
      series.forEach(s => {
        ctx.fillStyle = s.color;
        ctx.fillRect(lx, h - 12, 10, 3);
        ctx.fillStyle = '#9ca3af';
        ctx.font = '10px JetBrains Mono, monospace';
        ctx.textAlign = 'left';
        ctx.fillText(s.label, lx + 14, h - 8);
        lx += ctx.measureText(s.label).width + 35;
      });
    }
  }
</script>
</body>
</html>
"@

    [System.IO.File]::WriteAllText($Path, $html, [System.Text.UTF8Encoding]::new($false))
    Write-Log "Rapport HTML: $Path" "OK"
}

Export-ModuleMember -Function *
