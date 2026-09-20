# ============================================================
# Performance.psm1 - RAM, services, startup, power
# ============================================================

function Invoke-RamFlush {
    param([switch]$Force, [switch]$DryRun)
    if ($DryRun) {
        Add-Result -Key "RAM Flush" -Status "SKIP" -Message "⏭️ Mode DryRun"
        return
    }
    if (-not $Force) {
        Add-Result -Key "RAM Flush" -Status "SKIP" -Message "⏭️ Opt-in (-ForceRAMFlush)"
        return
    }
    Write-Log "Flush RAM (opt-in)..." "STEP"
    try {
        # FreePhysicalMemory est exprimé en Ko par Win32_OperatingSystem.
        $before = (Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory / 1KB
        Add-Type -MemberDefinition @"
            [DllImport("psapi.dll")] public static extern int EmptyWorkingSet(IntPtr hProcess);
"@ -Name MemUtil -Namespace Win32 -ErrorAction SilentlyContinue
        $processes = Get-Process | Where-Object { $_.WorkingSet -gt 10MB }
        $count = 0
        foreach ($p in $processes) {
            try {
                [Win32.MemUtil]::EmptyWorkingSet($p.Handle) | Out-Null
                $count++
            } catch {}
        }
        Start-Sleep -Seconds 2
        $after = (Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory / 1KB
        $freed = [Math]::Round($after - $before, 1)
        Add-Result -Key "RAM Flush" -Status "OK" -Message "✅ $count process, +${freed} MB libre"
    } catch {
        Add-Result -Key "RAM Flush" -Status "ERROR" -Message "❌ $_"
    }
}

function Invoke-PowerPlanCheck {
    Write-Log "Vérification plan d'alimentation..." "STEP"
    try {
        $powerOutput = powercfg.exe /getactivescheme 2>&1 | Out-String
        $powerExitCode = $LASTEXITCODE
        if ($powerExitCode -ne 0) { throw "powercfg a retourné le code $powerExitCode" }
        $active = $powerOutput -replace '.*:\s*([a-f0-9\-]+)\s*\((.+?)\).*', '$2'
        $active = $active.Trim()
        $isLaptop = Test-IsLaptop

        # Sur desktop, recommander High Performance
        # Sur laptop, Balanced est préférable
        $recommendation = if ($isLaptop) { "Balanced ou Power saver" } else { "High performance ou Ultimate" }

        $status = if ($active -match "High performance|Ultimate|Hautes performances|Performances.lev") { "OK" }
                  elseif ($active -match "Balanced|Normal") { if ($isLaptop) { "OK" } else { "INFO" } }
                  else { "INFO" }

        Add-Result -Key "Plan alimentation" -Status $status -Message "$(if ($status -eq 'OK') { '✅' } else { 'ℹ️' }) $active (suggéré: $recommendation)" -Metadata @{ ExitCode = $powerExitCode }

        $state = Get-State
        $state.Metrics.PowerPlan = @{ Active = $active; IsLaptop = $isLaptop }
    } catch {
        Add-Result -Key "Plan alimentation" -Status "WARN" -Message "⚠️ Lecture impossible"
    }
}

function Invoke-StartupAnalyzer {
    Write-Log "Analyse programmes au démarrage..." "STEP"
    try {
        $locations = @(
            @{ Path = "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Run"; Scope = "HKLM" }
            @{ Path = "HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Run"; Scope = "HKCU" }
            @{ Path = "HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Run"; Scope = "HKLM x86" }
        )
        $entries = [System.Collections.ArrayList]::new()
        foreach ($loc in $locations) {
            if (Test-Path $loc.Path) {
                try {
                    $props = Get-ItemProperty $loc.Path -ErrorAction SilentlyContinue
                    if (-not $props) { continue }
                    $props.PSObject.Properties | Where-Object {
                        $_.Name -notmatch '^PS' -and $_.Value -is [string]
                    } | ForEach-Object {
                        [void]$entries.Add([PSCustomObject]@{
                            Scope   = $loc.Scope
                            Name    = $_.Name
                            Command = $_.Value
                        })
                    }
                } catch {}
            }
        }

        # Dossiers Startup
        $startupFolders = @(
            [Environment]::GetFolderPath('Startup')
            [Environment]::GetFolderPath('CommonStartup')
        )
        foreach ($f in $startupFolders) {
            if (Test-Path $f) {
                Get-ChildItem $f -ErrorAction SilentlyContinue | ForEach-Object {
                    [void]$entries.Add([PSCustomObject]@{
                        Scope   = "Folder"
                        Name    = $_.Name
                        Command = $_.FullName
                    })
                }
            }
        }

        $warningThreshold = [int](Get-ConfigValue -Path "performance.startupWarningThreshold" -Default 15)
        $criticalThreshold = [int](Get-ConfigValue -Path "performance.startupCriticalThreshold" -Default 30)
        if ($warningThreshold -lt 1) { $warningThreshold = 15 }
        if ($criticalThreshold -le $warningThreshold) { $criticalThreshold = $warningThreshold + 15 }

        $state = Get-State
        $state.Metrics.Startup = $entries
        if ($entries.Count -ge $warningThreshold) {
            $severity = if ($entries.Count -ge $criticalThreshold) { "Medium" } else { "Low" }
            Add-Result -Key "Programmes au démarrage" -Status "WARN" -Message "⚠️ $($entries.Count) entrées — démarrage potentiellement surchargé" -Metadata @{ Entries = $entries; WarningThreshold = $warningThreshold; CriticalThreshold = $criticalThreshold }
            Add-SecurityFinding -Title "Démarrage Windows surchargé" -Severity $severity -Detail "$($entries.Count) entrées automatiques détectées (seuil: $warningThreshold)" -Category "Performance" -ScoreCategory "Performance"
        } else {
            Add-Result -Key "Programmes au démarrage" -Status "INFO" -Message "ℹ️ $($entries.Count) entrée(s)" -Metadata @{ Entries = $entries; WarningThreshold = $warningThreshold; CriticalThreshold = $criticalThreshold }
        }
    } catch {
        Add-Result -Key "Programmes au démarrage" -Status "WARN" -Message "⚠️ Analyse échouée"
    }
}

function Invoke-CriticalServicesCheck {
    param(
        [switch]$DryRun,
        [switch]$Repair
    )
    Write-Log "Services critiques..." "STEP"
    $critical = @{
        'wuauserv'    = 'Windows Update'
        'BITS'        = 'Background Intelligent Transfer'
        'Dnscache'    = 'DNS Client'
        'EventLog'    = 'Windows Event Log'
        'Schedule'    = 'Task Scheduler'
        'WinDefend'   = 'Windows Defender'
        'MpsSvc'      = 'Firewall'
        'CryptSvc'    = 'Cryptographic Services'
        'TrustedInstaller' = 'Windows Modules Installer'
    }

    $issues = @()
    $remainingIssues = @()
    $repairs = @()
    $ok = 0
    foreach ($svc in $critical.Keys) {
        $s = Get-Service -Name $svc -ErrorAction SilentlyContinue
        if (-not $s) { continue }
        $shouldRun = ($s.StartType -eq 'Automatic')
        if ($s.Status -eq 'Running' -or -not $shouldRun) {
            $ok++
            continue
        }

        $issues += "$($critical[$svc]) arrêté (démarrage automatique)"
        if ($Repair -and -not $DryRun) {
            try {
                Start-Service -Name $svc -ErrorAction Stop
                $verified = Get-Service -Name $svc -ErrorAction Stop
                if ($verified.Status -eq 'Running') {
                    $repairs += "$($critical[$svc]): démarré"
                    $ok++
                } else {
                    $repairs += "$($critical[$svc]): état $($verified.Status)"
                    $remainingIssues += "$($critical[$svc]) toujours $($verified.Status)"
                }
            } catch {
                $repairs += "$($critical[$svc]): échec ($($_.Exception.Message))"
                $remainingIssues += "$($critical[$svc]) toujours arrêté"
            }
        } elseif ($DryRun) {
            $repairs += "$($critical[$svc]): serait démarré avec -Repair"
            $remainingIssues += "$($critical[$svc]) arrêté (démarrage automatique)"
        } else {
            $remainingIssues += "$($critical[$svc]) arrêté (démarrage automatique)"
        }
    }

    if ($issues.Count -eq 0) {
        Add-Result -Key "Services critiques" -Status "OK" -Message "✅ $ok services en état"
    } elseif ($remainingIssues.Count -eq 0) {
        Add-Result -Key "Services critiques" -Status "OK" -Message "✅ $($issues.Count) service(s) critique(s) réparé(s)" -Metadata @{ Mode = "réparation"; InitialIssues = $issues; Repairs = $repairs; RemainingIssues = @() }
        Add-SecurityFinding -Title "Services critiques redémarrés" -Severity "Info" -Detail ($repairs -join " / ") -Category "Reliability" -ScoreCategory "Reliability"
    } else {
        $mode = if ($DryRun) { "audit DryRun" } elseif ($Repair) { "réparation demandée" } else { "audit seul" }
        Add-Result -Key "Services critiques" -Status "WARN" -Message "⚠️ $($remainingIssues -join ' / ')" -Metadata @{ Mode = $mode; InitialIssues = $issues; Repairs = $repairs; RemainingIssues = $remainingIssues }
        Add-SecurityFinding -Title "Services automatiques critiques arrêtés" -Severity "Medium" -Detail ($remainingIssues -join " / ") -Category "Reliability" -ScoreCategory "Reliability"
    }
}

function Invoke-MemoryPressureCheck {
    <#
    .SYNOPSIS Mesure la pression mémoire réelle sans confondre cache utile et saturation.
    #>
    Write-Log "Mesure pression mémoire..." "STEP"
    try {
        $usedThreshold = [double](Get-ConfigValue -Path "performance.memoryUsedThresholdPercent" -Default 90)
        $commitThreshold = [double](Get-ConfigValue -Path "performance.commitThresholdPercent" -Default 95)
        $minimumAvailableMB = [double](Get-ConfigValue -Path "performance.minimumAvailableMemoryMB" -Default 1024)
        $pagesThreshold = [double](Get-ConfigValue -Path "performance.pagesInputPerSecondThreshold" -Default 20)

        $os = Get-CimInstance Win32_OperatingSystem -ErrorAction Stop
        $totalMB = [Math]::Round(([double]$os.TotalVisibleMemorySize / 1KB), 0)
        $fallbackAvailableMB = [Math]::Round(([double]$os.FreePhysicalMemory / 1KB), 0)

        $samples = @()
        1..3 | ForEach-Object {
            try {
                $samples += Get-CimInstance Win32_PerfFormattedData_PerfOS_Memory -ErrorAction Stop
            } catch {}
            if ($_ -lt 3) { Start-Sleep -Milliseconds 500 }
        }

        $availableValues = @($samples | Where-Object { $null -ne $_.AvailableMBytes } | ForEach-Object { [double]$_.AvailableMBytes })
        # PagesInputPersec mesure les lectures disque dues au paging (pression
        # réelle), contrairement à PagesPersec qui inclut beaucoup de défauts doux.
        $pagesValues = @($samples | Where-Object { $null -ne $_.PagesInputPersec } | ForEach-Object { [double]$_.PagesInputPersec })
        $commitValues = @($samples | Where-Object { $null -ne $_.PercentCommittedBytesInUse } | ForEach-Object { [double]$_.PercentCommittedBytesInUse })

        $availableMB = if ($availableValues.Count -gt 0) { [Math]::Round(($availableValues | Measure-Object -Average).Average, 0) } else { $fallbackAvailableMB }
        $pagesPerSecond = if ($pagesValues.Count -gt 0) { [Math]::Round(($pagesValues | Measure-Object -Average).Average, 1) } else { $null }
        $commitPercent = if ($commitValues.Count -gt 0) { [Math]::Round(($commitValues | Measure-Object -Average).Average, 1) } else { $null }
        $usedPercent = if ($totalMB -gt 0) {
            [Math]::Round([Math]::Min(100, [Math]::Max(0, (1 - ($availableMB / $totalMB)) * 100)), 1)
        } else { 0 }

        $lowAvailable = $availableMB -le $minimumAvailableMB
        $activePaging = ($null -ne $pagesPerSecond -and $pagesPerSecond -ge $pagesThreshold)
        $highCommit = ($null -ne $commitPercent -and $commitPercent -ge $commitThreshold)
        $pressure = (($usedPercent -ge $usedThreshold) -and ($lowAvailable -or $activePaging)) -or $highCommit

        $metrics = @{
            TotalMB = $totalMB
            AvailableMB = $availableMB
            UsedPercent = $usedPercent
            PagesInputPerSecond = $pagesPerSecond
            CommitPercent = $commitPercent
            Thresholds = @{
                UsedPercent = $usedThreshold
                CommitPercent = $commitThreshold
                MinimumAvailableMB = $minimumAvailableMB
                PagesInputPerSecond = $pagesThreshold
            }
        }
        $state = Get-State
        $state.Metrics.Memory = $metrics

        if ($pressure) {
            $severity = if ($availableMB -lt 256 -or ($null -ne $commitPercent -and $commitPercent -ge 98)) { "High" } else { "Medium" }
            Add-Result -Key "Pression mémoire" -Status "WARN" -Message "⚠️ RAM utilisée $usedPercent% | disponible $availableMB Mo | pages/s $(if ($null -ne $pagesPerSecond) { $pagesPerSecond } else { 'n/d' })" -Metadata $metrics
            Add-SecurityFinding -Title "Pression mémoire élevée" -Severity $severity -Detail "Utilisée: $usedPercent%, disponible: $availableMB Mo, commit: $(if ($null -ne $commitPercent) { "$commitPercent%" } else { 'n/d' })" -Category "Performance" -ScoreCategory "Performance"
        } else {
            Add-Result -Key "Pression mémoire" -Status "OK" -Message "✅ RAM utilisée $usedPercent% | disponible $availableMB Mo" -Metadata $metrics
        }
    } catch {
        Add-Result -Key "Pression mémoire" -Status "WARN" -Message "⚠️ Mesure impossible: $($_.Exception.Message)"
    }
}

function Invoke-TopProcessesSnapshot {
    Write-Log "Snapshot top process..." "STEP"
    try {
        $processes = @(Get-Process)
        $topCpu = $processes | Where-Object { $_.CPU } | Sort-Object CPU -Descending | Select-Object -First 5 -Property ProcessName,CPU,@{N='MemMB';E={[Math]::Round($_.WorkingSet64/1MB,1)}}
        $topMem = $processes | Sort-Object WorkingSet64 -Descending | Select-Object -First 5 -Property ProcessName,@{N='MemMB';E={[Math]::Round($_.WorkingSet64/1MB,1)}}
        $state = Get-State
        $state.Metrics.TopCpu = $topCpu
        $state.Metrics.TopMem = $topMem
        Add-Result -Key "Top process (CPU/RAM)" -Status "INFO" -Message "ℹ️ Snapshot capturé"
    } catch {}
}

Export-ModuleMember -Function *
