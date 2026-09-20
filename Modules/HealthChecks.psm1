# ============================================================
# HealthChecks.psm1 - System Integrity & Health
# ============================================================

function Test-PendingReboot {
    $pending = $false
    $reasons = @()

    $keys = @(
        @{ Path = "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Component Based Servicing\RebootPending"; Reason = "Component Based Servicing" }
        @{ Path = "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsUpdate\Auto Update\RebootRequired"; Reason = "Windows Update" }
        @{ Path = "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Component Based Servicing\PackagesPending"; Reason = "Packages Pending" }
    )
    foreach ($k in $keys) {
        if (Test-Path $k.Path) { $pending = $true; $reasons += $k.Reason }
    }

    try {
        $pfro = Get-ItemProperty "HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager" -Name PendingFileRenameOperations -ErrorAction SilentlyContinue
        if ($pfro -and $pfro.PendingFileRenameOperations) {
            $pending = $true; $reasons += "Pending File Rename"
        }
    } catch {}

    try {
        $ccm = (New-Object -ComObject Microsoft.Update.SystemInfo -ErrorAction SilentlyContinue)
        if ($ccm -and $ccm.RebootRequired) { $pending = $true; $reasons += "Microsoft.Update" }
    } catch {}

    return @{ Pending = $pending; Reasons = $reasons }
}

function Invoke-HealthNativeCommand {
    param(
        [Parameter(Mandatory = $true)][string]$FilePath,
        [string[]]$Arguments = @()
    )

    $LASTEXITCODE = $null
    $output = & $FilePath @Arguments 2>&1 | Out-String
    $exitCode = $LASTEXITCODE
    if ($null -eq $exitCode) { $exitCode = 0 }

    return [PSCustomObject]@{
        Output   = ($output -replace "`0", "").Trim()
        ExitCode = [int64]$exitCode
    }
}

function Invoke-DismCheck {
    param(
        [switch]$DryRun,
        [bool]$Repair = $true
    )
    Write-Log "Vérification DISM..." "STEP"

    # CheckHealth est un audit read-only. En DryRun, seule la réparation est
    # neutralisée afin de conserver un diagnostic utile.
    if ($DryRun) { $Repair = $false }

    # /English évite de dépendre de la langue d'affichage de Windows.
    $check = Invoke-HealthNativeCommand -FilePath "dism.exe" -Arguments @(
        "/Online", "/Cleanup-Image", "/CheckHealth", "/English"
    )
    Write-Log $check.Output "DEBUG"
    $metadata = @{ ExitCode = $check.ExitCode }
    $exitAccepted = ($check.ExitCode -in @(0, 3010))
    $healthyPattern = '(?i)(no component store corruption detected|aucun endommagement du magasin de composants|keine besch.digung des komponentenspeichers|no se detect. corrupci.n en el almac.n de componentes)'
    $unrepairablePattern = '(?i)(component store cannot be repaired|magasin de composants.+(?:ne peut pas|n.est pas).+r.par|komponentenspeicher kann nicht repariert|almac.n de componentes no se puede reparar)'
    $repairablePattern = '(?i)(component store (?:is )?repairable|magasin de composants est r.parable|komponentenspeicher kann repariert|almac.n de componentes se puede reparar)'

    if ($exitAccepted -and $check.Output -match $healthyPattern) {
        Add-Result -Key "DISM /CheckHealth" -Status "OK" -Message "✅ Magasin de composants intègre" -Metadata $metadata
        return $true
    }

    if ($exitAccepted -and $check.Output -match $unrepairablePattern) {
        Add-Result -Key "DISM /CheckHealth" -Status "ERROR" -Message "❌ Magasin de composants non réparable" -Metadata $metadata
        Add-SecurityFinding -Title "Magasin de composants non réparable" -Severity "High" -Detail "Une source de réparation Windows peut être nécessaire" -Category "Reliability" -ScoreCategory "Reliability"
        return $false
    }

    if ($exitAccepted -and $check.Output -match $repairablePattern) {
        if (-not $Repair) {
            $reason = if ($DryRun) { "audit DryRun, aucune réparation" } else { "réparation désactivée" }
            Add-Result -Key "DISM /CheckHealth" -Status "WARN" -Message "⚠️ Corruption réparable détectée ($reason)" -Metadata $metadata
            Add-SecurityFinding -Title "Magasin de composants Windows corrompu" -Severity "Medium" -Detail "DISM indique qu'une réparation est nécessaire ($reason)" -Category "Reliability" -ScoreCategory "Reliability"
            return $false
        }

        Add-Result -Key "DISM /CheckHealth" -Status "WARN" -Message "⚠️ Corruption réparable — lancement RestoreHealth" -Metadata $metadata
        $restore = Invoke-HealthNativeCommand -FilePath "dism.exe" -Arguments @(
            "/Online", "/Cleanup-Image", "/RestoreHealth", "/English"
        )
        Write-Log $restore.Output "DEBUG"
        $restoreMetadata = @{ ExitCode = $restore.ExitCode }
        if (($restore.ExitCode -in @(0, 3010)) -and ($restore.Output -match '(?i)(restore operation completed successfully|operation completed successfully|completed successfully|op.ration de restauration a r.ussi|restaurierungsvorgang wurde erfolgreich|operaci.n de restauraci.n se complet.)' -or $restore.ExitCode -eq 0)) {
            $message = if ($restore.ExitCode -eq 3010) { "✅ Réparé — redémarrage requis" } else { "✅ Réparé" }
            Add-Result -Key "DISM /RestoreHealth" -Status "OK" -Message $message -Metadata $restoreMetadata
            Add-SecurityFinding -Title "Magasin de composants réparé par DISM" -Severity "Info" -Detail "La corruption détectée a été réparée" -Category "Reliability" -ScoreCategory "Reliability"
            return $true
        } else {
            Add-Result -Key "DISM /RestoreHealth" -Status "ERROR" -Message "❌ Échec réparation (code $($restore.ExitCode))" -Metadata $restoreMetadata
            Add-SecurityFinding -Title "Échec de réparation DISM" -Severity "High" -Detail "Code DISM: $($restore.ExitCode)" -Category "Reliability" -ScoreCategory "Reliability"
        }
        return $false
    }

    if ($check.ExitCode -notin @(0, 3010)) {
        Add-Result -Key "DISM /CheckHealth" -Status "ERROR" -Message "❌ DISM a échoué (code $($check.ExitCode))" -Metadata $metadata
    } else {
        Add-Result -Key "DISM /CheckHealth" -Status "WARN" -Message "⚠️ DISM terminé, résultat non reconnu" -Metadata $metadata
    }
    return $false
}

function Invoke-SfcCheck {
    param([switch]$DryRun)
    Write-Log "Vérification SFC..." "STEP"

    # /verifyonly vérifie tous les fichiers protégés sans les réparer.
    $sfcMode = if ($DryRun) { "/verifyonly" } else { "/scannow" }
    $resultKey = if ($DryRun) { "SFC /verifyonly" } else { "SFC" }
    $scan = Invoke-HealthNativeCommand -FilePath "sfc.exe" -Arguments @($sfcMode)
    $out = $scan.Output
    Write-Log $out "DEBUG"
    $metadata = @{ ExitCode = $scan.ExitCode }

    # SFC ne propose pas de commutateur /English : les motifs couvrent les
    # formulations Windows les plus courantes et le code natif sert de garde-fou.
    $noViolation = '(?i)(did not find any integrity violations|aucune violation d.integrit|keine integrit.tsverletzungen|ninguna infracci.n de integridad)'
    $repaired = '(?i)(found corrupt files and successfully repaired|fichiers endommag.s.+r.par|besch.digte dateien.+erfolgreich repariert|archivos da.ados.+repar. correctamente)'
    $notRepaired = '(?i)(found corrupt files but was unable to fix|n.a pas pu.+r.par|konnte einige.+nicht reparieren|no pudo reparar)'
    $violationsFound = '(?i)(found integrity violations|a d.tect. des violations d.integrit|integrit.tsverletzungen gefunden|encontr. infracciones de integridad)'
    $cannotRun = '(?i)(could not perform the requested operation|n.a pas pu effectuer l.op.ration demand.e|angeforderte vorgang konnte nicht ausgef.hrt|no pudo realizar la operaci.n solicitada)'

    if ($out -match $noViolation) {
        Add-Result -Key $resultKey -Status "OK" -Message "✅ Aucune violation" -Metadata $metadata
        return $true
    } elseif ($out -match $repaired) {
        Add-Result -Key $resultKey -Status "OK" -Message "✅ Violations détectées et réparées" -Metadata $metadata
        Add-SecurityFinding -Title "Fichiers système réparés par SFC" -Severity "Info" -Detail "SFC a corrigé des violations d'intégrité" -Category "Reliability" -ScoreCategory "Reliability"
        return $true
    } elseif ($out -match $notRepaired) {
        Add-Result -Key $resultKey -Status "ERROR" -Message "❌ Des fichiers restent non réparés" -Metadata $metadata
        Add-SecurityFinding -Title "Fichiers système non réparés" -Severity "High" -Detail "Consulter CBS.log puis relancer DISM/SFC" -Category "Reliability" -ScoreCategory "Reliability"
    } elseif ($out -match $violationsFound) {
        Add-Result -Key $resultKey -Status "WARN" -Message "⚠️ Violations d'intégrité détectées (audit sans réparation)" -Metadata $metadata
        Add-SecurityFinding -Title "Violations d'intégrité des fichiers système" -Severity "Medium" -Detail "SFC /verifyonly a détecté des violations" -Category "Reliability" -ScoreCategory "Reliability"
    } elseif ($out -match $cannotRun -or $scan.ExitCode -ne 0) {
        Add-Result -Key $resultKey -Status "ERROR" -Message "❌ Impossible d'exécuter SFC (code $($scan.ExitCode))" -Metadata $metadata
    } else {
        Add-Result -Key $resultKey -Status "WARN" -Message "⚠️ SFC terminé, résultat non reconnu" -Metadata $metadata
    }
    return $false
}

function Get-DiskTypeFromPartition {
    param($Partition)
    try {
        $disk = Get-Disk -Number $Partition.DiskNumber -ErrorAction SilentlyContinue
        if (-not $disk) { return "Unknown" }
        $phys = Get-PhysicalDisk -ErrorAction SilentlyContinue | Where-Object { $_.DeviceId -eq $disk.Number.ToString() -or $_.DeviceId -eq $disk.Number }
        if ($phys) { return $phys.MediaType }
        return "Unknown"
    } catch { return "Unknown" }
}

function Invoke-SmartHealthCheck {
    Write-Log "Santé SMART des disques..." "STEP"

    $disks = Get-PhysicalDisk -ErrorAction SilentlyContinue
    if (-not $disks) {
        Add-Result -Key "SMART disques" -Status "WARN" -Message "⚠️ Aucun disque détecté"
        return
    }

    $issues = 0
    $metrics = @()

    foreach ($d in $disks) {
        $info = @{
            Number         = $d.DeviceId
            Model          = $d.FriendlyName
            MediaType      = $d.MediaType
            Size           = [Math]::Round($d.Size / 1GB, 1)
            HealthStatus   = $d.HealthStatus
            OperationalStatus = $d.OperationalStatus
        }

        if ($d.HealthStatus -ne "Healthy") {
            Add-SecurityFinding -Title "Disque non-healthy: $($d.FriendlyName)" -Severity "High" -Detail "HealthStatus: $($d.HealthStatus)" -Category "Storage" -ScoreCategory "Storage"
            $issues++
        }

        try {
            $rel = $d | Get-StorageReliabilityCounter -ErrorAction SilentlyContinue
            if ($rel) {
                $info.Temperature    = $rel.Temperature
                $info.PowerOnHours   = $rel.PowerOnHours
                $info.ReadErrors     = $rel.ReadErrorsTotal
                $info.WriteErrors    = $rel.WriteErrorsTotal
                $info.Wear           = $rel.Wear

                if ($null -ne $rel.Temperature -and $rel.Temperature -gt 70) {
                    Add-SecurityFinding -Title "Disque trop chaud: $($d.FriendlyName)" -Severity "High" -Detail "$($rel.Temperature)°C" -Category "Storage" -ScoreCategory "Storage"
                    $issues++
                }
                if ($null -ne $rel.Wear -and $rel.Wear -gt 80) {
                    Add-SecurityFinding -Title "Usure SSD élevée: $($d.FriendlyName)" -Severity "High" -Detail "Wear: $($rel.Wear)%" -Category "Storage" -ScoreCategory "Storage"
                    $issues++
                }
                if (($rel.ReadErrorsTotal -gt 0) -or ($rel.WriteErrorsTotal -gt 0)) {
                    Add-SecurityFinding -Title "Erreurs I/O détectées: $($d.FriendlyName)" -Severity "Medium" -Detail "Read:$($rel.ReadErrorsTotal) Write:$($rel.WriteErrorsTotal)" -Category "Storage" -ScoreCategory "Storage"
                    $issues++
                }
            }
        } catch {}

        $metrics += $info
    }

    $state = Get-State
    $state.Metrics.Disks = $metrics

    if ($issues -eq 0) {
        Add-Result -Key "SMART disques" -Status "OK" -Message "✅ $($disks.Count) disque(s) sains" -Metadata @{ Disks = $metrics }
    } else {
        Add-Result -Key "SMART disques" -Status "WARN" -Message "⚠️ $issues problème(s) détecté(s)" -Metadata @{ Disks = $metrics }
    }
}

function Invoke-EventLogAudit {
    Write-Log "Audit des évènements critiques (7j)..." "STEP"
    try {
        $crit = Get-WinEvent -FilterHashtable @{
            LogName   = 'System'
            Level     = 1,2
            StartTime = (Get-Date).AddDays(-7)
        } -ErrorAction SilentlyContinue -MaxEvents 50

        if (-not $crit -or $crit.Count -eq 0) {
            Add-Result -Key "Event Log System" -Status "OK" -Message "✅ Aucun event critique (7j)"
            return
        }

        $grouped = $crit | Group-Object ProviderName, Id | Sort-Object Count -Descending | Select-Object -First 10
        $details = ($grouped | ForEach-Object { "$($_.Group[0].ProviderName)/$($_.Group[0].Id)×$($_.Count)" }) -join ", "

        Add-Result -Key "Event Log System" -Status "WARN" -Message "⚠️ $($crit.Count) event(s) Error/Critical" -Metadata @{ Top = $details }

        if ($crit.Count -gt 20) {
            Add-SecurityFinding -Title "Nombreux évènements critiques système" -Severity "Medium" -Detail "$($crit.Count) events en 7j - Top: $details" -Category "Reliability" -ScoreCategory "Reliability"
        }
    } catch {
        Add-Result -Key "Event Log System" -Status "ERROR" -Message "❌ Lecture impossible"
    }
}

function Invoke-PendingRebootCheck {
    Write-Log "Détection redémarrage en attente..." "STEP"
    $r = Test-PendingReboot
    if ($r.Pending) {
        Add-Result -Key "Redémarrage en attente" -Status "WARN" -Message "⚠️ Reboot requis: $($r.Reasons -join ', ')"
        Add-SecurityFinding -Title "Redémarrage en attente" -Severity "Low" -Detail ($r.Reasons -join ', ') -Category "Reliability" -ScoreCategory "Reliability"
    } else {
        Add-Result -Key "Redémarrage en attente" -Status "OK" -Message "✅ Aucun reboot requis"
    }
}

function Get-BatteryCapacityData {
    $designCapacity = [double]0
    $fullCapacity = [double]0

    # Les classes WMI sont indépendantes de la langue du rapport HTML.
    try {
        $staticData = @(Get-CimInstance -Namespace "root\wmi" -ClassName BatteryStaticData -ErrorAction Stop)
        $fullData = @(Get-CimInstance -Namespace "root\wmi" -ClassName BatteryFullChargedCapacity -ErrorAction Stop)

        foreach ($item in $staticData) {
            if ($item.DesignedCapacity -gt 0 -and [double]$item.DesignedCapacity -lt [uint32]::MaxValue) { $designCapacity += [double]$item.DesignedCapacity }
        }
        foreach ($item in $fullData) {
            if ($item.FullChargedCapacity -gt 0 -and [double]$item.FullChargedCapacity -lt [uint32]::MaxValue) { $fullCapacity += [double]$item.FullChargedCapacity }
        }
    } catch {
        Write-Log "Capacité batterie WMI indisponible: $_" "DEBUG"
    }

    if ($designCapacity -gt 0 -and $fullCapacity -gt 0) {
        return @{ Design = $designCapacity; Full = $fullCapacity; Source = "WMI" }
    }

    # Repli powercfg pour les firmwares qui n'exposent pas root\wmi.
    $reportPath = Join-Path $env:TEMP "battery-report-$(Get-Random).html"
    try {
        $report = Invoke-HealthNativeCommand -FilePath "powercfg.exe" -Arguments @(
            "/batteryreport", "/output", $reportPath, "/duration", "1"
        )
        if ($report.ExitCode -ne 0 -or -not (Test-Path $reportPath)) { return $null }

        $content = Get-Content $reportPath -Raw -ErrorAction Stop
        $plain = [regex]::Replace($content, '(?is)<[^>]+>', '|') -replace '&nbsp;', ' '
        $designPattern = '(?is)(DESIGN CAPACITY|CAPACIT[ÉE] NOMINALE|DESIGNKAPAZIT.T|CAPACIDAD DE DISE.O).{0,250}?([0-9][0-9\s,\.]*)\s*mWh'
        $fullPattern = '(?is)(FULL CHARGE CAPACITY|CAPACIT[ÉE] DE CHARGE COMPL.TE|VOLLST.NDIGE LADEKAPAZIT.T|CAPACIDAD DE CARGA COMPLETA).{0,250}?([0-9][0-9\s,\.]*)\s*mWh'

        if ($plain -match $designPattern) {
            $designCapacity = [double]($matches[2] -replace '[^0-9]', '')
        }
        if ($plain -match $fullPattern) {
            $fullCapacity = [double]($matches[2] -replace '[^0-9]', '')
        }
        if ($designCapacity -gt 0 -and $fullCapacity -gt 0) {
            return @{ Design = $designCapacity; Full = $fullCapacity; Source = "powercfg" }
        }
    } catch {
        Write-Log "Lecture du rapport batterie impossible: $_" "DEBUG"
    } finally {
        Remove-Item $reportPath -Force -ErrorAction SilentlyContinue
    }

    return $null
}

function Invoke-BatteryCheck {
    if (-not (Test-IsLaptop)) {
        Add-Result -Key "Batterie" -Status "SKIP" -Message "⏭️ Machine fixe"
        return
    }
    Write-Log "Analyse batterie..." "STEP"
    try {
        $batteries = @(Get-CimInstance -ClassName Win32_Battery -ErrorAction SilentlyContinue)
        if ($batteries.Count -eq 0) {
            Add-Result -Key "Batterie" -Status "SKIP" -Message "⏭️ Pas de batterie détectée"
            return
        }

        $capacity = Get-BatteryCapacityData
        $designCap = if ($capacity) { [double]$capacity.Design } else { $null }
        $fullCap = if ($capacity) { [double]$capacity.Full } else { $null }

        $wearPct = $null
        if ($null -ne $designCap -and $null -ne $fullCap -and $designCap -gt 0) {
            $wearPct = [Math]::Round([Math]::Min(100, [Math]::Max(0, 100 - (($fullCap / $designCap) * 100))), 1)
        }

        $chargeValues = @($batteries | Where-Object { $null -ne $_.EstimatedChargeRemaining } | ForEach-Object { [double]$_.EstimatedChargeRemaining })
        $chargePct = if ($chargeValues.Count -gt 0) {
            [Math]::Round(($chargeValues | Measure-Object -Average).Average, 0)
        } else { $null }

        $status = if ($wearPct -eq $null) { "INFO" }
                  elseif ($wearPct -gt 70) { "ERROR" }
                  elseif ($wearPct -gt 40) { "WARN" }
                  else { "OK" }

        $msg = if ($wearPct -ne $null) {
            "Charge actuelle: $(if ($null -ne $chargePct) { "$chargePct%" } else { "inconnue" }) | Usure: $wearPct% ($([Math]::Round($fullCap/1000))/$([Math]::Round($designCap/1000)) Wh)"
        } else {
            "Charge actuelle: $(if ($null -ne $chargePct) { "$chargePct%" } else { "inconnue" }) | Capacité maximale indisponible"
        }

        Add-Result -Key "Batterie" -Status $status -Message "$(if ($status -eq 'OK') {'✅'} elseif ($status -eq 'WARN') {'⚠️'} elseif ($status -eq 'ERROR') {'❌'} else {'ℹ️'}) $msg"

        if ($null -ne $wearPct -and $wearPct -gt 40) {
            Add-SecurityFinding -Title "Usure batterie: $wearPct%" -Severity ($(if ($wearPct -gt 70) { "High" } else { "Medium" })) -Detail "Envisager un diagnostic ou un remplacement" -Category "Hardware" -ScoreCategory "Reliability"
        }

        $state = Get-State
        $state.Metrics.Battery = @{
            Charge       = $chargePct
            Wear         = $wearPct
            DesignCapmWh = $designCap
            FullCapmWh   = $fullCap
            CapacitySource = if ($capacity) { $capacity.Source } else { $null }
            BatteryCount = $batteries.Count
        }
    } catch {
        Add-Result -Key "Batterie" -Status "WARN" -Message "⚠️ Analyse échouée: $_"
    }
}

function Get-DiskInventory {
    <#
    .SYNOPSIS Inventaire disques + type correctement détecté.
    #>
    $volumes = Get-Volume | Where-Object { $_.DriveLetter -and $_.DriveType -eq 'Fixed' }
    $result = foreach ($v in $volumes) {
        $partition = Get-Partition -DriveLetter $v.DriveLetter -ErrorAction SilentlyContinue
        $mediaType = "Unknown"
        if ($partition) {
            try {
                $disk = Get-Disk -Number $partition.DiskNumber -ErrorAction SilentlyContinue
                if ($disk) {
                    $phys = Get-PhysicalDisk | Where-Object { $_.DeviceId -eq $disk.Number.ToString() }
                    if ($phys) { $mediaType = $phys.MediaType }
                }
            } catch {}
        }
        [PSCustomObject]@{
            Letter    = $v.DriveLetter
            Label     = $v.FileSystemLabel
            TotalGB   = [Math]::Round($v.Size / 1GB, 1)
            FreeGB    = [Math]::Round($v.SizeRemaining / 1GB, 1)
            UsedGB    = [Math]::Round(($v.Size - $v.SizeRemaining) / 1GB, 1)
            UsedPct   = if ($v.Size -gt 0) { [Math]::Round(($v.Size - $v.SizeRemaining) / $v.Size * 100, 1) } else { 0 }
            MediaType = $mediaType
            FileSystem = $v.FileSystem
        }
    }
    return $result
}

function Invoke-DiskSpaceCheck {
    <#
    .SYNOPSIS Contrôle l'espace libre des volumes fixes avec des seuils configurables.
    #>
    Write-Log "Contrôle espace disque..." "STEP"

    $minimumFreeGB = [double](Get-ConfigValue -Path "cleanup.minimumFreeSpaceGB" -Default 20)
    $maximumUsedPercent = [double](Get-ConfigValue -Path "cleanup.maximumUsedSpacePercent" -Default 90)
    $volumes = @(Get-DiskInventory)

    if ($volumes.Count -eq 0) {
        Add-Result -Key "Espace disque" -Status "WARN" -Message "⚠️ Aucun volume fixe lisible"
        return
    }

    $issues = @()
    foreach ($volume in $volumes) {
        $reasons = @()
        if ($volume.FreeGB -lt $minimumFreeGB) {
            $reasons += "libre $($volume.FreeGB) Go < $minimumFreeGB Go"
        }
        if ($volume.UsedPct -ge $maximumUsedPercent) {
            $reasons += "utilisé $($volume.UsedPct)% >= $maximumUsedPercent%"
        }
        if ($reasons.Count -eq 0) { continue }

        $severity = if ($volume.UsedPct -ge 98 -or $volume.FreeGB -lt 1) {
            "Critical"
        } elseif ($volume.UsedPct -ge 95 -or $volume.FreeGB -lt 5) {
            "High"
        } else {
            "Medium"
        }
        $detail = "Volume $($volume.Letter): $($reasons -join ', ')"
        $issues += $detail
        Add-SecurityFinding -Title "Espace disque faible sur $($volume.Letter):" -Severity $severity -Detail $detail -Category "Storage" -ScoreCategory "Storage"
    }

    $state = Get-State
    $state.Metrics.DiskSpace = $volumes
    if ($issues.Count -eq 0) {
        $summary = ($volumes | ForEach-Object { "$($_.Letter): $($_.FreeGB) Go libres" }) -join " | "
        Add-Result -Key "Espace disque" -Status "OK" -Message "✅ $summary" -Metadata @{ Volumes = $volumes; MinimumFreeGB = $minimumFreeGB; MaximumUsedPercent = $maximumUsedPercent }
    } else {
        Add-Result -Key "Espace disque" -Status "WARN" -Message "⚠️ $($issues.Count) volume(s) sous le seuil" -Metadata @{ Volumes = $volumes; Issues = $issues; MinimumFreeGB = $minimumFreeGB; MaximumUsedPercent = $maximumUsedPercent }
    }
}

Export-ModuleMember -Function *
