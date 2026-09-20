# ============================================================
# Updates.psm1 - Windows + package managers (safe)
# ============================================================

function Invoke-UpdateNativeCommand {
    param(
        [Parameter(Mandatory = $true)][string]$FilePath,
        [string[]]$Arguments = @(),
        [int64[]]$SuccessExitCodes = @(0)
    )

    try {
        $LASTEXITCODE = $null
        $output = & $FilePath @Arguments 2>&1 | Out-String
        $exitCode = $LASTEXITCODE
        if ($null -eq $exitCode) { $exitCode = 0 }
        Write-Log $output.Trim() "DEBUG"
        return [PSCustomObject]@{
            ExitCode = [int64]$exitCode
            Output = $output.Trim()
            Success = ([int64]$exitCode -in $SuccessExitCodes)
        }
    } catch {
        return [PSCustomObject]@{
            ExitCode = -1
            Output = $_.Exception.Message
            Success = $false
        }
    }
}

function Get-ConfiguredUpdateExclusions {
    return @(Get-ConfigValue -Path "updates.excludedUpdates" -Default @('Preview', 'Insider'))
}

function Test-UpdateExcluded {
    param($Update, [string[]]$Patterns)
    $title = [string]$Update.Title
    foreach ($pattern in $Patterns) {
        if ([string]::IsNullOrWhiteSpace([string]$pattern)) { continue }
        if ($title.IndexOf([string]$pattern, [System.StringComparison]::OrdinalIgnoreCase) -ge 0) { return $true }
    }
    return $false
}

function Test-IsDriverUpdate {
    param($Update)
    $categories = @()
    $categoryProperty = $Update.PSObject.Properties['Categories']
    if ($categoryProperty) { $categories = @($categoryProperty.Value) }
    $categoryText = @($categories | ForEach-Object {
        $nameProperty = $_.PSObject.Properties['Name']
        if ($nameProperty) { $nameProperty.Value } else { [string]$_ }
    }) -join ' '
    return (([string]$Update.Title -match '(?i)\b(driver|pilote)\b') -or $categoryText -match '(?i)\b(drivers?|pilotes?)\b')
}

function Test-InstalledUpdateEvidence {
    param($Result)
    $values = @()
    foreach ($propertyName in @('Result', 'Status', 'State', 'OperationResult')) {
        $property = $Result.PSObject.Properties[$propertyName]
        if ($property) { $values += [string]$property.Value }
    }
    $evidence = $values -join ' '
    return ($evidence -match '(?i)(installed|succeeded|success|r.ussi|install.)')
}

function Set-UpdateActivity {
    param([string]$Source, [int]$Attempted = 0)
    $state = Get-State
    if (-not $state.Metrics.ContainsKey("UpdateActivity") -or $null -eq $state.Metrics.UpdateActivity) {
        $state.Metrics.UpdateActivity = @{}
    }
    $state.Metrics.UpdateActivity[$Source] = @{ Attempted = $Attempted; Time = Get-Date }
}

function Invoke-WindowsUpdate {
    param([switch]$DryRun)
    Write-Log "Windows Update..." "STEP"

    try {
        if (-not (Get-Module -ListAvailable -Name PSWindowsUpdate)) {
            if ($DryRun) {
                Add-Result -Key "Windows Update" -Status "SKIP" -Message "⏭️ DryRun — PSWindowsUpdate absent, aucun module installé"
                return
            }
            $installModule = [bool](Get-ConfigValue -Path "updates.installPSWindowsUpdateIfMissing" -Default $false)
            if (-not $installModule) {
                Add-Result -Key "Windows Update" -Status "SKIP" -Message "⏭️ PSWindowsUpdate absent et installation automatique désactivée"
                return
            }
            Write-Log "Installation PSWindowsUpdate..." "INFO"
            Install-Module -Name PSWindowsUpdate -Force -Scope CurrentUser -AllowClobber -ErrorAction Stop
            if (-not (Get-Module -ListAvailable -Name PSWindowsUpdate)) { throw "PSWindowsUpdate reste introuvable après installation" }
        }

        Import-Module PSWindowsUpdate -ErrorAction Stop
        $available = @(Get-WindowsUpdate -ErrorAction Stop)
        $patterns = @(Get-ConfiguredUpdateExclusions)
        $includeDrivers = [bool](Get-ConfigValue -Path "updates.includeDrivers" -Default $false)
        $notTitlePatterns = @($patterns | Where-Object { -not [string]::IsNullOrWhiteSpace([string]$_) } | ForEach-Object { [regex]::Escape([string]$_) })
        # Les pilotes sont toujours gérés par Invoke-DriverUpdate afin d'éviter
        # un second passage et de conserver un résultat distinct.
        $updateFilter = @{ UpdateType = 'Software' }
        if ($notTitlePatterns.Count -gt 0) { $updateFilter.NotTitle = '(?i)(' + ($notTitlePatterns -join '|') + ')' }

        $selected = @(Get-WindowsUpdate @updateFilter -ErrorAction Stop)
        $excluded = @()
        foreach ($update in $available) {
            $reason = $null
            if (Test-UpdateExcluded -Update $update -Patterns $patterns) {
                $reason = "motif d'exclusion"
            } elseif (Test-IsDriverUpdate -Update $update) {
                $reason = if ($includeDrivers) { "géré séparément" } else { "pilotes désactivés" }
            }

            if ($reason) {
                $excluded += [PSCustomObject]@{ Title = $update.Title; Reason = $reason }
            }
        }

        $metadata = @{
            Available = $available.Count
            Selected = $selected.Count
            Excluded = $excluded
            IncludeDrivers = $includeDrivers
        }
        if ($DryRun) {
            Add-Result -Key "Windows Update" -Status "SKIP" -Message "⏭️ DryRun — $($selected.Count) MAJ candidate(s), $($excluded.Count) exclue(s)" -Metadata $metadata
            return
        }
        if ($selected.Count -eq 0) {
            $message = if ($available.Count -eq 0) { "✅ Système à jour" } else { "✅ Aucune MAJ après exclusions ($($excluded.Count) exclue(s))" }
            Add-Result -Key "Windows Update" -Status "OK" -Message $message -Metadata $metadata
            return
        }

        Write-Log "$($selected.Count) mise(s) à jour sélectionnée(s)" "INFO"
        Set-UpdateActivity -Source "WindowsUpdate" -Attempted $selected.Count
        $installParameters = @{
            AcceptAll = $true
            IgnoreReboot = $true
            Confirm = $false
            ErrorAction = 'Stop'
        }
        foreach ($key in $updateFilter.Keys) { $installParameters[$key] = $updateFilter[$key] }
        $installResults = @(Install-WindowsUpdate @installParameters)
        $confirmed = @($installResults | Where-Object { Test-InstalledUpdateEvidence -Result $_ })
        $metadata.InstallResults = $installResults
        $metadata.ConfirmedInstalled = $confirmed.Count

        if ($installResults.Count -eq 0 -or $confirmed.Count -eq 0) {
            Add-Result -Key "Windows Update" -Status "WARN" -Message "⚠️ Installation lancée, mais aucune confirmation d'installation reçue" -Metadata $metadata
        } elseif ($confirmed.Count -lt $selected.Count) {
            Add-Result -Key "Windows Update" -Status "WARN" -Message "⚠️ $($confirmed.Count)/$($selected.Count) MAJ confirmée(s) installée(s)" -Metadata $metadata
        } else {
            Add-Result -Key "Windows Update" -Status "OK" -Message "✅ $($confirmed.Count) MAJ confirmée(s) installée(s)" -Metadata $metadata
        }
    } catch {
        Add-Result -Key "Windows Update" -Status "WARN" -Message "⚠️ $($_.Exception.Message)"
    }
}

function Invoke-WingetUpdate {
    param([switch]$DryRun)
    if (-not (Test-CommandExists "winget")) {
        Add-Result -Key "winget" -Status "SKIP" -Message "⏭️ Non installé"
        return
    }

    $source = [string](Get-ConfigValue -Path "updates.wingetSource" -Default "winget")
    # En DryRun, ne pas enregistrer implicitement une acceptation de licence.
    # Si la source exige un consentement préalable, l'audit retournera WARN.
    $auditArgs = @("upgrade", "--disable-interactivity")
    if (-not [string]::IsNullOrWhiteSpace($source)) { $auditArgs += @("--source", $source) }

    if ($DryRun) {
        $audit = Invoke-UpdateNativeCommand -FilePath "winget" -Arguments $auditArgs
        $noUpgrade = $audit.Output -match '(?i)(no applicable upgrade|no available upgrade|aucune mise . niveau|aucune mise à jour)'
        $status = if ($audit.Success -or $noUpgrade) { "SKIP" } else { "WARN" }
        Add-Result -Key "winget" -Status $status -Message "$(if ($status -eq 'SKIP') { '⏭️ DryRun — audit des paquets terminé' } else { "⚠️ Audit winget échoué (code $($audit.ExitCode))" })" -Metadata @{ ExitCode = $audit.ExitCode }
        return
    }

    Write-Log "winget upgrade --all..." "STEP"
    Set-UpdateActivity -Source "winget"
    $arguments = @("upgrade", "--all", "--silent", "--accept-source-agreements", "--accept-package-agreements")
    if (-not [string]::IsNullOrWhiteSpace($source)) { $arguments += @("--source", $source) }
    $result = Invoke-UpdateNativeCommand -FilePath "winget" -Arguments $arguments
    $noUpgrade = $result.Output -match '(?i)(no applicable upgrade|no available upgrade|aucune mise . niveau|aucune mise à jour)'
    if (-not $result.Success -and -not $noUpgrade) {
        Add-Result -Key "winget upgrade" -Status "WARN" -Message "⚠️ winget a échoué (code $($result.ExitCode))" -Metadata @{ ExitCode = $result.ExitCode }
    } elseif ($noUpgrade) {
        Add-Result -Key "winget upgrade" -Status "OK" -Message "✅ Aucun paquet applicable à mettre à jour" -Metadata @{ ExitCode = $result.ExitCode }
    } else {
        Add-Result -Key "winget upgrade" -Status "OK" -Message "✅ Commande winget terminée sans erreur" -Metadata @{ ExitCode = $result.ExitCode }
    }
}

function Invoke-ChocoUpdate {
    param([switch]$DryRun)
    if (-not (Test-CommandExists "choco")) {
        Add-Result -Key "chocolatey" -Status "SKIP" -Message "⏭️ Non installé"
        return
    }
    if ($DryRun) {
        $audit = Invoke-UpdateNativeCommand -FilePath "choco" -Arguments @("outdated", "--limit-output")
        $status = if ($audit.Success) { "SKIP" } else { "WARN" }
        Add-Result -Key "chocolatey" -Status $status -Message "$(if ($audit.Success) { '⏭️ DryRun — audit des paquets terminé' } else { "⚠️ Audit Chocolatey échoué (code $($audit.ExitCode))" })" -Metadata @{ ExitCode = $audit.ExitCode }
        return
    }

    Write-Log "choco upgrade all..." "STEP"
    Set-UpdateActivity -Source "chocolatey"
    $result = Invoke-UpdateNativeCommand -FilePath "choco" -Arguments @("upgrade", "all", "-y", "--no-progress") -SuccessExitCodes @(0, 1641, 3010)
    if (-not $result.Success) {
        Add-Result -Key "choco upgrade" -Status "WARN" -Message "⚠️ Chocolatey a échoué (code $($result.ExitCode))" -Metadata @{ ExitCode = $result.ExitCode }
        return
    }

    $message = "✅ Commande Chocolatey terminée sans erreur"
    if ($result.Output -match '(?i)Chocolatey upgraded\s+(\d+)(?:/\d+)?\s+packages?') {
        $message = "✅ Chocolatey confirme $($matches[1]) paquet(s) mis à jour"
    }
    if ($result.ExitCode -in @(1641, 3010)) { $message += " — redémarrage requis" }
    Add-Result -Key "choco upgrade" -Status "OK" -Message $message -Metadata @{ ExitCode = $result.ExitCode }
}

function Invoke-ScoopUpdate {
    param([switch]$DryRun)
    if (-not (Test-CommandExists "scoop")) {
        Add-Result -Key "scoop" -Status "SKIP" -Message "⏭️ Non installé"
        return
    }
    if ($DryRun) {
        $audit = Invoke-UpdateNativeCommand -FilePath "scoop" -Arguments @("status")
        $status = if ($audit.Success) { "SKIP" } else { "WARN" }
        Add-Result -Key "scoop" -Status $status -Message "$(if ($audit.Success) { '⏭️ DryRun — audit des paquets terminé' } else { "⚠️ Audit Scoop échoué (code $($audit.ExitCode))" })" -Metadata @{ ExitCode = $audit.ExitCode }
        return
    }

    Write-Log "scoop update..." "STEP"
    Set-UpdateActivity -Source "scoop"
    $selfUpdate = Invoke-UpdateNativeCommand -FilePath "scoop" -Arguments @("update")
    $packageUpdate = Invoke-UpdateNativeCommand -FilePath "scoop" -Arguments @("update", "*")
    if ($selfUpdate.Success -and $packageUpdate.Success) {
        Add-Result -Key "scoop update" -Status "OK" -Message "✅ Commandes Scoop terminées sans erreur" -Metadata @{ SelfExitCode = $selfUpdate.ExitCode; PackagesExitCode = $packageUpdate.ExitCode }
    } else {
        Add-Result -Key "scoop update" -Status "WARN" -Message "⚠️ Scoop incomplet (self=$($selfUpdate.ExitCode), packages=$($packageUpdate.ExitCode))" -Metadata @{ SelfExitCode = $selfUpdate.ExitCode; PackagesExitCode = $packageUpdate.ExitCode }
    }
}

function Get-PythonCommand {
    if (Test-CommandExists "python") { return @{ FilePath = "python"; Prefix = @() } }
    if (Test-CommandExists "py") { return @{ FilePath = "py"; Prefix = @("-3") } }
    return $null
}

function Invoke-PipSafeUpdate {
    param([switch]$DryRun)
    $updateDeveloperToolchains = [bool](Get-ConfigValue -Path "updates.updateDeveloperToolchains" -Default $false)
    if (-not $updateDeveloperToolchains) {
        Add-Result -Key "pip" -Status "SKIP" -Message "⏭️ Toolchains développeur désactivées dans la configuration"
        return
    }
    $python = Get-PythonCommand
    if (-not $python) {
        Add-Result -Key "pip" -Status "SKIP" -Message "⏭️ Python non installé"
        return
    }

    if ($DryRun) {
        $audit = Invoke-UpdateNativeCommand -FilePath $python.FilePath -Arguments @($python.Prefix + @("-m", "pip", "list", "--outdated"))
        $status = if ($audit.Success) { "SKIP" } else { "WARN" }
        Add-Result -Key "pip" -Status $status -Message "$(if ($audit.Success) { '⏭️ DryRun — audit pip terminé' } else { "⚠️ Audit pip échoué (code $($audit.ExitCode))" })" -Metadata @{ ExitCode = $audit.ExitCode }
        return
    }

    $before = Invoke-UpdateNativeCommand -FilePath $python.FilePath -Arguments @($python.Prefix + @("-m", "pip", "--version"))
    Set-UpdateActivity -Source "pip" -Attempted 1
    $update = Invoke-UpdateNativeCommand -FilePath $python.FilePath -Arguments @($python.Prefix + @("-m", "pip", "install", "--upgrade", "pip"))
    $after = Invoke-UpdateNativeCommand -FilePath $python.FilePath -Arguments @($python.Prefix + @("-m", "pip", "--version"))
    if (-not $update.Success -or -not $after.Success) {
        Add-Result -Key "pip" -Status "WARN" -Message "⚠️ Mise à jour pip non confirmée (code $($update.ExitCode))" -Metadata @{ UpdateExitCode = $update.ExitCode; VerificationExitCode = $after.ExitCode }
    } elseif ($before.Success -and $before.Output -ne $after.Output) {
        Add-Result -Key "pip" -Status "OK" -Message "✅ pip mis à jour et version revérifiée" -Metadata @{ Before = $before.Output; After = $after.Output }
    } else {
        Add-Result -Key "pip" -Status "OK" -Message "✅ pip déjà à jour (version revérifiée)" -Metadata @{ Version = $after.Output }
    }
}

function Invoke-NpmSafeUpdate {
    param([switch]$DryRun)
    $updateDeveloperToolchains = [bool](Get-ConfigValue -Path "updates.updateDeveloperToolchains" -Default $false)
    if (-not $updateDeveloperToolchains) {
        Add-Result -Key "npm" -Status "SKIP" -Message "⏭️ Toolchains développeur désactivées dans la configuration"
        return
    }
    if (-not (Test-CommandExists "npm")) {
        Add-Result -Key "npm" -Status "SKIP" -Message "⏭️ Non installé"
        return
    }
    if ($DryRun) {
        $audit = Invoke-UpdateNativeCommand -FilePath "npm" -Arguments @("outdated", "-g", "--depth=0") -SuccessExitCodes @(0, 1)
        $status = if ($audit.Success) { "SKIP" } else { "WARN" }
        Add-Result -Key "npm" -Status $status -Message "$(if ($audit.Success) { '⏭️ DryRun — audit npm terminé' } else { "⚠️ Audit npm échoué (code $($audit.ExitCode))" })" -Metadata @{ ExitCode = $audit.ExitCode }
        return
    }

    $before = Invoke-UpdateNativeCommand -FilePath "npm" -Arguments @("--version")
    Set-UpdateActivity -Source "npm" -Attempted 1
    $update = Invoke-UpdateNativeCommand -FilePath "npm" -Arguments @("install", "-g", "npm@latest")
    $after = Invoke-UpdateNativeCommand -FilePath "npm" -Arguments @("--version")
    if (-not $update.Success -or -not $after.Success) {
        Add-Result -Key "npm" -Status "WARN" -Message "⚠️ Mise à jour npm non confirmée (code $($update.ExitCode))" -Metadata @{ UpdateExitCode = $update.ExitCode; VerificationExitCode = $after.ExitCode }
    } elseif ($before.Success -and $before.Output -ne $after.Output) {
        Add-Result -Key "npm" -Status "OK" -Message "✅ npm mis à jour: $($before.Output) → $($after.Output)" -Metadata @{ Before = $before.Output; After = $after.Output }
    } else {
        Add-Result -Key "npm" -Status "OK" -Message "✅ npm déjà à jour (version $($after.Output))" -Metadata @{ Version = $after.Output }
    }
}

function Invoke-DriverUpdate {
    param([switch]$DryRun)
    $includeDrivers = [bool](Get-ConfigValue -Path "updates.includeDrivers" -Default $false)
    if (-not $includeDrivers) {
        Add-Result -Key "Drivers" -Status "SKIP" -Message "⏭️ Pilotes désactivés dans la configuration"
        return
    }
    if (-not (Get-Module -ListAvailable -Name PSWindowsUpdate)) {
        Add-Result -Key "Drivers" -Status "SKIP" -Message "⏭️ PSWindowsUpdate absent"
        return
    }

    try {
        Import-Module PSWindowsUpdate -ErrorAction Stop
        $patterns = @(Get-ConfiguredUpdateExclusions)
        $notTitlePatterns = @($patterns | Where-Object { -not [string]::IsNullOrWhiteSpace([string]$_) } | ForEach-Object { [regex]::Escape([string]$_) })
        $driverFilter = @{ MicrosoftUpdate = $true; UpdateType = 'Driver' }
        if ($notTitlePatterns.Count -gt 0) { $driverFilter.NotTitle = '(?i)(' + ($notTitlePatterns -join '|') + ')' }
        $drivers = @(Get-WindowsUpdate -MicrosoftUpdate -UpdateType Driver -ErrorAction Stop)
        $selected = @(Get-WindowsUpdate @driverFilter -ErrorAction Stop)
        if ($DryRun) {
            Add-Result -Key "Drivers" -Status "SKIP" -Message "⏭️ DryRun — $($selected.Count) pilote(s) candidat(s)" -Metadata @{ Available = $drivers.Count; Selected = $selected.Count }
            return
        }
        if ($selected.Count -eq 0) {
            Add-Result -Key "Drivers" -Status "OK" -Message "✅ Aucun pilote à mettre à jour"
            return
        }

        Set-UpdateActivity -Source "Drivers" -Attempted $selected.Count
        $installParameters = @{
            MicrosoftUpdate = $true
            UpdateType = 'Driver'
            AcceptAll = $true
            IgnoreReboot = $true
            Confirm = $false
            ErrorAction = 'Stop'
        }
        if ($notTitlePatterns.Count -gt 0) { $installParameters.NotTitle = '(?i)(' + ($notTitlePatterns -join '|') + ')' }
        $results = @(Install-WindowsUpdate @installParameters)
        $confirmed = @($results | Where-Object { Test-InstalledUpdateEvidence -Result $_ })
        if ($confirmed.Count -eq $selected.Count) {
            Add-Result -Key "Drivers" -Status "OK" -Message "✅ $($confirmed.Count) pilote(s) confirmé(s) installé(s)" -Metadata @{ Results = $results }
        } else {
            Add-Result -Key "Drivers" -Status "WARN" -Message "⚠️ $($confirmed.Count)/$($selected.Count) pilote(s) confirmé(s)" -Metadata @{ Results = $results }
        }
    } catch {
        Add-Result -Key "Drivers" -Status "WARN" -Message "⚠️ $($_.Exception.Message)"
    }
}

function Invoke-PostUpdateRebootAudit {
    $state = Get-State
    if (-not $state.Metrics.ContainsKey("UpdateActivity") -or $null -eq $state.Metrics.UpdateActivity -or $state.Metrics.UpdateActivity.Count -eq 0) {
        Add-Result -Key "Reboot après mises à jour" -Status "SKIP" -Message "⏭️ Aucune activité de mise à jour à auditer"
        return
    }

    $reboot = Test-PendingReboot
    if ($reboot.Pending) {
        Add-Result -Key "Reboot après mises à jour" -Status "WARN" -Message "⚠️ Redémarrage requis: $($reboot.Reasons -join ', ')" -Metadata @{ Reasons = $reboot.Reasons; Sources = $state.Metrics.UpdateActivity }
        $wasAlreadyPending = $false
        if ($state.Results.Contains("Redémarrage en attente")) {
            $wasAlreadyPending = ($state.Results["Redémarrage en attente"].Status -eq "WARN")
        }
        $findingAlreadyRecorded = @($state.SecurityFindings | Where-Object { $_.Title -eq "Redémarrage requis après mises à jour" }).Count -gt 0
        if (-not $wasAlreadyPending -and -not $findingAlreadyRecorded) {
            Add-SecurityFinding -Title "Redémarrage requis après mises à jour" -Severity "Low" -Detail ($reboot.Reasons -join ', ') -Category "Reliability" -ScoreCategory "Reliability"
        }
    } else {
        Add-Result -Key "Reboot après mises à jour" -Status "OK" -Message "✅ Aucun redémarrage requis" -Metadata @{ Sources = $state.Metrics.UpdateActivity }
    }
}

Export-ModuleMember -Function *
