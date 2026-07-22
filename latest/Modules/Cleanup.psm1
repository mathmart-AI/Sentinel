# ============================================================
# Cleanup.psm1 - Disk cleanup with accurate delta tracking
# ============================================================

function Test-CleanupPathWithinBase {
    param([string]$Path, [string]$BasePath)
    if ([string]::IsNullOrWhiteSpace($Path) -or [string]::IsNullOrWhiteSpace($BasePath)) { return $false }
    try {
        $trimChars = [char[]]@('\', '/')
        $normalizedPath = [System.IO.Path]::GetFullPath($Path).TrimEnd($trimChars)
        $normalizedBase = [System.IO.Path]::GetFullPath($BasePath).TrimEnd($trimChars)
        if ($normalizedPath.Equals($normalizedBase, [System.StringComparison]::OrdinalIgnoreCase)) { return $true }
        $basePrefix = $normalizedBase + [System.IO.Path]::DirectorySeparatorChar
        return $normalizedPath.StartsWith($basePrefix, [System.StringComparison]::OrdinalIgnoreCase)
    } catch { return $false }
}

function Test-CustomCleanupPathAllowed {
    param(
        [string]$Path,
        [switch]$AllowOutsideUserProfile
    )
    try { $fullPath = [System.IO.Path]::GetFullPath($Path) } catch { return $false }

    if ($env:OS -eq 'Windows_NT') {
        # Pas de chemins UNC/device ni d'alias DOS 8.3 : ils pourraient
        # contourner les comparaisons avec Windows/Program Files/ProgramData.
        if ($fullPath -match '^\\\\') { return $false }
        if ($fullPath -match '(?i)(^|\\)[^\\]*~\d') { return $false }
    }

    $driveRoot = [System.IO.Path]::GetPathRoot($fullPath)
    if ($fullPath.TrimEnd('\') -eq $driveRoot.TrimEnd('\')) { return $false }

    # Zones qui ne doivent jamais être pilotées par une entrée custom.
    $userProfilesRoot = if ($env:USERPROFILE) { Split-Path -Parent $env:USERPROFILE } else { $null }
    $blockedBases = @($env:windir, $env:SystemRoot, $env:ProgramFiles, ${env:ProgramFiles(x86)}, $env:ProgramW6432, $env:ProgramData) |
        Where-Object { -not [string]::IsNullOrWhiteSpace([string]$_) } |
        Select-Object -Unique
    foreach ($blockedBase in $blockedBases) {
        if (Test-CleanupPathWithinBase -Path $fullPath -BasePath $blockedBase) { return $false }
    }

    $userBases = @($env:USERPROFILE, $env:LOCALAPPDATA) |
        Where-Object { -not [string]::IsNullOrWhiteSpace([string]$_) }
    foreach ($userBase in $userBases) {
        if ($fullPath.TrimEnd('\').Equals(([System.IO.Path]::GetFullPath($userBase)).TrimEnd('\'), [System.StringComparison]::OrdinalIgnoreCase)) {
            return $false
        }
    }
    foreach ($userBase in $userBases) {
        if (Test-CleanupPathWithinBase -Path $fullPath -BasePath $userBase) { return $true }
    }

    # Ne jamais permettre à une configuration custom de traverser un autre
    # profil utilisateur, même avec l'opt-in hors profil.
    if ($userProfilesRoot -and (Test-CleanupPathWithinBase -Path $fullPath -BasePath $userProfilesRoot)) { return $false }

    return [bool]$AllowOutsideUserProfile
}

function Test-CleanupPathHasReparsePoint {
    param([Parameter(Mandatory = $true)][string]$Path)

    try {
        $fullPath = [System.IO.Path]::GetFullPath($Path)
        if ($env:OS -ne 'Windows_NT') {
            # Sentinel ne nettoie que Windows. Sur les hôtes de validation Unix,
            # /var peut lui-même être un lien système; contrôler la cible suffit
            # à exercer le contrat sans rendre les self-tests impossibles.
            $unixItem = Get-Item -LiteralPath $fullPath -Force -ErrorAction Stop
            return [bool]($unixItem.Attributes -band [System.IO.FileAttributes]::ReparsePoint)
        }
        $root = [System.IO.Path]::GetPathRoot($fullPath)
        if ([string]::IsNullOrWhiteSpace($root)) { return $true }

        $current = $root
        $separatorChars = [char[]]@(
            [System.IO.Path]::DirectorySeparatorChar,
            [System.IO.Path]::AltDirectorySeparatorChar
        )
        $relativePath = $fullPath.Substring($root.Length)
        foreach ($segment in $relativePath.Split($separatorChars, [System.StringSplitOptions]::RemoveEmptyEntries)) {
            $current = Join-Path $current $segment
            $item = Get-Item -LiteralPath $current -Force -ErrorAction Stop
            if ($item.Attributes -band [System.IO.FileAttributes]::ReparsePoint) { return $true }
        }
        return $false
    } catch {
        # En cas de doute sur la résolution physique du chemin, ne rien nettoyer.
        Write-Log "Validation anti-reparse impossible pour ${Path}: $($_.Exception.Message)" "WARN"
        return $true
    }
}

function Test-CleanupDeletionTargetSafe {
    param(
        [Parameter(Mandatory = $true)][string]$RootPath,
        [Parameter(Mandatory = $true)][string]$TargetPath,
        [switch]$Directory,
        [long]$ExpectedLength = -1,
        [datetime]$ExpectedLastWriteTimeUtc = [datetime]::MinValue,
        [datetime]$MaximumLastWriteTimeUtc = [datetime]::MaxValue
    )

    if (-not (Test-CleanupPathWithinBase -Path $TargetPath -BasePath $RootPath)) { return $false }
    if (Test-CleanupPathHasReparsePoint -Path $TargetPath) { return $false }

    try {
        $item = Get-Item -LiteralPath $TargetPath -Force -ErrorAction Stop
        if ([bool]$item.PSIsContainer -ne [bool]$Directory) { return $false }
        if ($item.Attributes -band [System.IO.FileAttributes]::ReparsePoint) { return $false }
        if (-not $Directory) {
            if ($ExpectedLength -ge 0 -and [long]$item.Length -ne $ExpectedLength) { return $false }
            if ($ExpectedLastWriteTimeUtc -ne [datetime]::MinValue -and
                $item.LastWriteTimeUtc.Ticks -ne $ExpectedLastWriteTimeUtc.Ticks) { return $false }
            if ($item.LastWriteTimeUtc -gt $MaximumLastWriteTimeUtc) { return $false }
        }
        return $true
    } catch {
        return $false
    }
}

function Get-SafeCleanupInventory {
    param([Parameter(Mandatory = $true)][string]$RootPath)

    $files = [System.Collections.ArrayList]::new()
    $directories = [System.Collections.ArrayList]::new()
    $pending = [System.Collections.Generic.Stack[string]]::new()
    $pending.Push($RootPath)

    while ($pending.Count -gt 0) {
        $currentPath = $pending.Pop()
        foreach ($item in @(Get-ChildItem -LiteralPath $currentPath -Force -ErrorAction SilentlyContinue)) {
            if ($item.PSIsContainer) {
                # Ne jamais traverser une jonction ou un lien symbolique. Le
                # nettoyage doit rester physiquement sous son chemin de départ.
                if ($item.Attributes -band [System.IO.FileAttributes]::ReparsePoint) {
                    Write-Log "Lien de répertoire ignoré: $($item.FullName)" "DEBUG"
                    continue
                }
                [void]$directories.Add($item)
                $pending.Push($item.FullName)
                continue
            }
            if ($item.Attributes -band [System.IO.FileAttributes]::ReparsePoint) { continue }
            [void]$files.Add($item)
        }
    }

    return [PSCustomObject]@{
        Files       = $files
        Directories = $directories
    }
}

function Get-CleanupFailureCount {
    $state = Get-State
    if (-not $state.Metrics.ContainsKey('CleanupFailureCount')) { return 0 }
    return [int]$state.Metrics.CleanupFailureCount
}

function Add-CleanupFailure {
    param([string]$Path, [string]$Reason)
    $state = Get-State
    if (-not $state.Metrics.ContainsKey('CleanupFailureCount')) {
        $state.Metrics.CleanupFailureCount = 0
    }
    if (-not $state.Metrics.ContainsKey('CleanupFailureExamples')) {
        $state.Metrics.CleanupFailureExamples = [System.Collections.ArrayList]::new()
    }
    $state.Metrics.CleanupFailureCount = [int]$state.Metrics.CleanupFailureCount + 1
    if ($state.Metrics.CleanupFailureExamples.Count -lt 20) {
        [void]$state.Metrics.CleanupFailureExamples.Add([PSCustomObject]@{
            Path   = $Path
            Reason = $Reason
        })
    }
}

function Invoke-SafeCleanup {
    <#
    .SYNOPSIS Nettoie un dossier en mesurant le delta réel.
    #>
    param(
        [string]$Path,
        [string]$Name,
        [switch]$DryRun,
        [string[]]$Exclude = @(),
        [string[]]$Include = @('*'),
        [int]$MinimumAgeHours = 0
    )
    if ([string]::IsNullOrWhiteSpace($Path) -or -not (Test-Path -LiteralPath $Path -PathType Container)) {
        Write-Log "$Name : chemin absent, skip" "DEBUG"
        return 0
    }

    # Le chemin racine lui-même, ou l'un de ses parents, ne doit pas être une
    # jonction/un lien. Sinon un chemin apparemment sûr pourrait viser ailleurs.
    if (Test-CleanupPathHasReparsePoint -Path $Path) {
        Write-Log "$Name : chemin contenant une jonction ou un lien symbolique, skip ($Path)" "WARN"
        if (-not $DryRun) { Add-CleanupFailure -Path $Path -Reason 'Racine de nettoyage liée ou jonctionnée refusée' }
        return 0
    }

    # Une configuration erronée ne doit jamais transformer un nettoyage en
    # suppression de la racine d'un volume.
    $resolvedPath = (Resolve-Path -LiteralPath $Path -ErrorAction SilentlyContinue).Path
    if (-not $resolvedPath) {
        if (-not $DryRun) { Add-CleanupFailure -Path $Path -Reason 'Résolution du chemin impossible après validation' }
        return 0
    }
    $pathRoot = [System.IO.Path]::GetPathRoot($resolvedPath)
    if ($resolvedPath.TrimEnd('\') -eq $pathRoot.TrimEnd('\')) {
        Write-Log "$Name : refus de nettoyer une racine de volume ($resolvedPath)" "ERROR"
        if (-not $DryRun) { Add-CleanupFailure -Path $resolvedPath -Reason 'Racine de volume interdite' }
        return 0
    }

    $inventory = Get-SafeCleanupInventory -RootPath $resolvedPath
    $cutoff = (Get-Date).AddHours(-[Math]::Max(0, $MinimumAgeHours))
    $files = @($inventory.Files | Where-Object {
        if ($MinimumAgeHours -gt 0 -and $_.LastWriteTime -gt $cutoff) { return $false }

        $included = $false
        foreach ($pattern in $Include) {
            if ($_.Name -like $pattern -or $_.FullName -like $pattern) { $included = $true; break }
        }
        if (-not $included) { return $false }

        foreach ($pattern in $Exclude) {
            if ($_.FullName -like "*$pattern*") { return $false }
        }
        return $true
    })
    $before = [double](($files | Measure-Object -Property Length -Sum).Sum)
    if ($null -eq $before) { $before = 0 }

    if ($DryRun) {
        Write-Log "[DRY-RUN] $Name : $(Format-Bytes $before) seraient nettoyés" "INFO"
        return $before
    }

    foreach ($file in $files) {
        $targetSafetyParameters = @{
            RootPath = $resolvedPath
            TargetPath = $file.FullName
            ExpectedLength = [long]$file.Length
            ExpectedLastWriteTimeUtc = [datetime]$file.LastWriteTimeUtc
            MaximumLastWriteTimeUtc = [datetime]$cutoff.ToUniversalTime()
        }
        if (-not (Test-CleanupDeletionTargetSafe @targetSafetyParameters)) {
            Add-CleanupFailure -Path $file.FullName -Reason 'Cible modifiée, déplacée ou devenue un lien avant suppression'
            Write-Log "$Name : cible devenue non sûre, conservée ($($file.Name))" "WARN"
            continue
        }
        try {
            # Seconde validation au plus près de la primitive de suppression.
            if (-not (Test-CleanupDeletionTargetSafe @targetSafetyParameters)) {
                throw 'La cible a changé pendant la validation de sécurité'
            }
            Remove-Item -LiteralPath $file.FullName -Force -ErrorAction Stop
        } catch {
            Add-CleanupFailure -Path $file.FullName -Reason $_.Exception.Message
            Write-Log "$Name : fichier conservé ($($file.Name)): $($_.Exception.Message)" "DEBUG"
        }
    }

    # Supprimer uniquement les dossiers devenus vides. Aucun -Recurse ici :
    # un élément exclu ou nouvellement créé reste donc protégé.
    $directories = @($inventory.Directories | Sort-Object { $_.FullName.Length } -Descending)
    foreach ($directory in $directories) {
        try {
            if (-not (Test-CleanupDeletionTargetSafe -RootPath $resolvedPath -TargetPath $directory.FullName -Directory)) {
                throw 'Dossier modifié, déplacé ou devenu une jonction avant suppression'
            }
            if (-not @(Get-ChildItem -LiteralPath $directory.FullName -Force -ErrorAction Stop) -and
                (Test-CleanupDeletionTargetSafe -RootPath $resolvedPath -TargetPath $directory.FullName -Directory)) {
                Remove-Item -LiteralPath $directory.FullName -Force -ErrorAction Stop
            }
        } catch {
            Add-CleanupFailure -Path $directory.FullName -Reason $_.Exception.Message
            Write-Log "$Name : dossier vide conservé ($($directory.Name)): $($_.Exception.Message)" "DEBUG"
        }
    }

    $remaining = [double](($files | Where-Object { Test-Path -LiteralPath $_.FullName } | Measure-Object -Property Length -Sum).Sum)
    if ($null -eq $remaining) { $remaining = 0 }
    $freed  = [Math]::Max(0, $before - $remaining)
    Write-Log "$Name : libéré $(Format-Bytes $freed)" "OK"
    return $freed
}

function Invoke-DiskCleanup {
    param([switch]$DryRun)
    Write-Log "Nettoyage disque..." "STEP"
    $failureCountBefore = Get-CleanupFailureCount
    $totalBytes = [double]0
    $minimumAgeHours = [int](Get-ConfigValue -Path "cleanup.minimumItemAgeHours" -Default 24)
    $windowsUpdateAgeHours = [int](Get-ConfigValue -Path "cleanup.windowsUpdateCacheMinimumAgeHours" -Default 168)
    $skipSystemTemp = [bool](Get-ConfigValue -Path "cleanup.skipSystemTemp" -Default $false)
    $includeDiagnosticArtifacts = [bool](Get-ConfigValue -Path "cleanup.includeDiagnosticArtifacts" -Default $false)

    # Temp utilisateur
    $totalBytes += Invoke-SafeCleanup -Path "$env:TEMP" -Name "Temp utilisateur" -DryRun:$DryRun -MinimumAgeHours $minimumAgeHours
    # Temp Windows
    if (-not $skipSystemTemp) {
        $totalBytes += Invoke-SafeCleanup -Path "$env:windir\Temp" -Name "Temp Windows" -DryRun:$DryRun -MinimumAgeHours $minimumAgeHours
    }
    # Thumbnails
    $totalBytes += Invoke-SafeCleanup -Path "$env:LOCALAPPDATA\Microsoft\Windows\Explorer" -Name "Thumbnails" -DryRun:$DryRun -Include @('thumbcache_*.db')
    # SoftwareDistribution Download
    $totalBytes += Invoke-SafeCleanup -Path "$env:windir\SoftwareDistribution\Download" -Name "Windows Update cache" -DryRun:$DryRun -MinimumAgeHours $windowsUpdateAgeHours

    # Ces artefacts sont précieux pour diagnostiquer les pannes. Ils ne sont
    # inclus qu'après opt-in explicite.
    if ($includeDiagnosticArtifacts) {
        $diagnosticAgeHours = [int](Get-ConfigValue -Path "cleanup.diagnosticArtifactsMinimumAgeHours" -Default 168)
        $totalBytes += Invoke-SafeCleanup -Path "$env:windir\Prefetch" -Name "Prefetch" -DryRun:$DryRun -MinimumAgeHours $diagnosticAgeHours
        $totalBytes += Invoke-SafeCleanup -Path "$env:windir\Logs\CBS" -Name "CBS Logs" -DryRun:$DryRun -MinimumAgeHours $diagnosticAgeHours
        $totalBytes += Invoke-SafeCleanup -Path "$env:windir\Minidump" -Name "Crash dumps" -DryRun:$DryRun -MinimumAgeHours $diagnosticAgeHours
        $totalBytes += Invoke-SafeCleanup -Path "$env:ProgramData\Microsoft\Windows\WER" -Name "Windows Error Reporting" -DryRun:$DryRun -MinimumAgeHours $diagnosticAgeHours
    } else {
        Write-Log "Artefacts diagnostic conservés (cleanup.includeDiagnosticArtifacts=false)" "DEBUG"
    }

    # Chemins additionnels : uniquement ceux explicitement configurés.
    $customPaths = @(Get-ConfigValue -Path "cleanup.customTempPaths" -Default @())
    $allowCustomOutside = [bool](Get-ConfigValue -Path "cleanup.allowCustomPathsOutsideUserProfile" -Default $false)
    foreach ($customPath in $customPaths) {
        $expandedPath = [Environment]::ExpandEnvironmentVariables([string]$customPath)
        if (Test-CustomCleanupPathAllowed -Path $expandedPath -AllowOutsideUserProfile:$allowCustomOutside) {
            $totalBytes += Invoke-SafeCleanup -Path $expandedPath -Name "Cache personnalisé" -DryRun:$DryRun -MinimumAgeHours $minimumAgeHours
        } else {
            Write-Log "Cache personnalisé refusé (hors périmètre sûr): $expandedPath" "WARN"
            if (-not $DryRun) { Add-CleanupFailure -Path $expandedPath -Reason 'Chemin personnalisé hors périmètre sûr' }
        }
    }

    # Corbeille
    $emptyRecycleBin = [bool](Get-ConfigValue -Path "cleanup.emptyRecycleBin" -Default $false)
    if (-not $DryRun -and $emptyRecycleBin) {
        try {
            Clear-RecycleBin -Force -ErrorAction Stop
            Write-Log "Corbeille vidée" "OK"
        } catch {
            Add-CleanupFailure -Path 'Corbeille' -Reason $_.Exception.Message
            Write-Log "Corbeille non vidée: $($_.Exception.Message)" "WARN"
        }
    } elseif ($DryRun -and $emptyRecycleBin) {
        Write-Log "[DRY-RUN] La corbeille serait vidée (taille non incluse)" "INFO"
    }

    $state = Get-State
    $failureCount = (Get-CleanupFailureCount) - $failureCountBefore
    if ($DryRun) {
        Add-Result -Key "Nettoyage disque" -Status "SKIP" -Message "⏭️ DryRun — $(Format-Bytes $totalBytes) seraient supprimés" -Metadata @{ BytesWouldFree = $totalBytes; IncludesRecycleBin = $false }
        $state.Metrics.SpaceWouldFree = $totalBytes
    } elseif ($failureCount -gt 0) {
        Add-Result -Key "Nettoyage disque" -Status "WARN" -Message "⚠️ Libéré : $(Format-Bytes $totalBytes), $failureCount élément(s) conservé(s)" -Metadata @{ BytesFreed = $totalBytes; FailedItems = $failureCount }
        $state.Metrics.SpaceFreed = $totalBytes
    } else {
        Add-Result -Key "Nettoyage disque" -Status "OK" -Message "✅ Libéré : $(Format-Bytes $totalBytes)" -Metadata @{ BytesFreed = $totalBytes }
        $state.Metrics.SpaceFreed = $totalBytes
    }
}

function Invoke-BrowserCacheCleanup {
    param([switch]$DryRun)
    Write-Log "Nettoyage caches navigateurs..." "STEP"
    $failureCountBefore = Get-CleanupFailureCount

    $chromiumRoots = @(
        @{ Name = "Chrome"; Path = "$env:LOCALAPPDATA\Google\Chrome\User Data" }
        @{ Name = "Edge"; Path = "$env:LOCALAPPDATA\Microsoft\Edge\User Data" }
        @{ Name = "Brave"; Path = "$env:LOCALAPPDATA\BraveSoftware\Brave-Browser\User Data" }
        @{ Name = "Vivaldi"; Path = "$env:LOCALAPPDATA\Vivaldi\User Data" }
    )
    $cacheNames = @('Cache', 'Code Cache', 'GPUCache')
    $minimumAgeHours = [int](Get-ConfigValue -Path "cleanup.browserCacheMinimumAgeHours" -Default 1)

    $totalBytes = [double]0
    foreach ($browser in $chromiumRoots) {
        if (-not (Test-Path -LiteralPath $browser.Path)) { continue }
        $profiles = @(Get-ChildItem -LiteralPath $browser.Path -Directory -Force -ErrorAction SilentlyContinue | Where-Object {
            $profilePath = $_.FullName
            @($cacheNames | Where-Object { Test-Path -LiteralPath (Join-Path $profilePath $_) }).Count -gt 0
        })
        foreach ($profile in $profiles) {
            foreach ($cacheName in $cacheNames) {
                $cachePath = Join-Path $profile.FullName $cacheName
                if (Test-Path -LiteralPath $cachePath) {
                    $totalBytes += Invoke-SafeCleanup -Path $cachePath -Name "$($browser.Name) $cacheName [$($profile.Name)]" -DryRun:$DryRun -MinimumAgeHours $minimumAgeHours
                }
            }
        }
    }

    # Firefox : tous les profils, y compris les profils ESR ou personnalisés.
    $firefoxProfiles = "$env:LOCALAPPDATA\Mozilla\Firefox\Profiles"
    if (Test-Path -LiteralPath $firefoxProfiles) {
        Get-ChildItem -LiteralPath $firefoxProfiles -Directory -ErrorAction SilentlyContinue | ForEach-Object {
            $cachePath = Join-Path $_.FullName "cache2"
            if (Test-Path -LiteralPath $cachePath) {
                $totalBytes += Invoke-SafeCleanup -Path $cachePath -Name "Firefox Cache [$($_.Name)]" -DryRun:$DryRun -MinimumAgeHours $minimumAgeHours
            }
        }
    }

    $state = Get-State
    $failureCount = (Get-CleanupFailureCount) - $failureCountBefore
    if ($DryRun) {
        Add-Result -Key "Caches navigateurs" -Status "SKIP" -Message "⏭️ DryRun — $(Format-Bytes $totalBytes) seraient supprimés" -Metadata @{ BytesWouldFree = $totalBytes }
        $state.Metrics.BrowserCacheWouldFree = $totalBytes
        if (-not $state.Metrics.ContainsKey("SpaceWouldFree")) { $state.Metrics.SpaceWouldFree = 0 }
        $state.Metrics.SpaceWouldFree = [double]$state.Metrics.SpaceWouldFree + $totalBytes
    } elseif ($failureCount -gt 0) {
        Add-Result -Key "Caches navigateurs" -Status "WARN" -Message "⚠️ Libéré : $(Format-Bytes $totalBytes), $failureCount élément(s) conservé(s)" -Metadata @{ BytesFreed = $totalBytes; FailedItems = $failureCount }
        $state.Metrics.BrowserCacheFreed = $totalBytes
        if (-not $state.Metrics.ContainsKey("SpaceFreed")) { $state.Metrics.SpaceFreed = 0 }
        $state.Metrics.SpaceFreed = [double]$state.Metrics.SpaceFreed + $totalBytes
    } else {
        Add-Result -Key "Caches navigateurs" -Status "OK" -Message "✅ Libéré : $(Format-Bytes $totalBytes)" -Metadata @{ BytesFreed = $totalBytes }
        $state.Metrics.BrowserCacheFreed = $totalBytes
        if (-not $state.Metrics.ContainsKey("SpaceFreed")) { $state.Metrics.SpaceFreed = 0 }
        $state.Metrics.SpaceFreed = [double]$state.Metrics.SpaceFreed + $totalBytes
    }
}

function Invoke-Defragmentation {
    param([switch]$DryRun)
    Write-Log "Défragmentation / TRIM..." "STEP"

    if ($DryRun) {
        Add-Result -Key "Défragmentation" -Status "SKIP" -Message "⏭️ Mode DryRun"
        return
    }

    $disks = @(Get-DiskInventory)
    $success = 0
    $analyzed = 0
    $failures = @()
    foreach ($d in $disks) {
        try {
            if ($d.MediaType -eq 'SSD') {
                Write-Log "TRIM sur $($d.Letter): (SSD)" "STEP"
                Optimize-Volume -DriveLetter $d.Letter -ReTrim -ErrorAction Stop | Out-Null
            } elseif ($d.MediaType -eq 'HDD') {
                Write-Log "Defrag sur $($d.Letter): (HDD)" "STEP"
                Optimize-Volume -DriveLetter $d.Letter -Defrag -ErrorAction Stop | Out-Null
            } else {
                # Type inconnu : analyser seulement, ne jamais supposer que TRIM
                # convient au support.
                Write-Log "Analyse de $($d.Letter): (type inconnu, aucune optimisation automatique)" "INFO"
                Optimize-Volume -DriveLetter $d.Letter -Analyze -ErrorAction Stop | Out-Null
                $analyzed++
                continue
            }
            $success++
        } catch {
            Write-Log "Optimize-Volume $($d.Letter): $_" "WARN"
            $failures += "$($d.Letter): $($_.Exception.Message)"
        }
    }
    if ($disks.Count -eq 0) {
        Add-Result -Key "Défragmentation/TRIM" -Status "SKIP" -Message "⏭️ Aucun volume fixe"
    } elseif ($failures.Count -eq 0) {
        Add-Result -Key "Défragmentation/TRIM" -Status "OK" -Message "✅ $success volume(s) optimisé(s), $analyzed analysé(s)" -Metadata @{ Optimized = $success; AnalyzedOnly = $analyzed }
    } else {
        Add-Result -Key "Défragmentation/TRIM" -Status "WARN" -Message "⚠️ $success optimisé(s), $analyzed analysé(s), $($failures.Count) échec(s)" -Metadata @{ Optimized = $success; AnalyzedOnly = $analyzed; Failures = $failures }
    }
}

Export-ModuleMember -Function *
