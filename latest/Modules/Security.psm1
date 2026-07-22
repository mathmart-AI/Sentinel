# ============================================================
# Security.psm1 - Security Audit + IOC Detection + Mini-CIS
# ============================================================

function Test-AutoFixEnabled {
    $state = Get-State
    if (-not $state.AutoFix -or $state.DryRun) { return $false }
    if (-not $state.Metrics.ContainsKey('AutoFixSafety')) { return $false }
    if (-not $state.Metrics.AutoFixSafety.ContainsKey('Ready')) { return $false }
    return [bool]$state.Metrics.AutoFixSafety.Ready
}

function Get-SafePropertyValue {
    param($InputObject, [string]$Name, $Default = $null)
    if ($null -eq $InputObject) { return $Default }
    $property = $InputObject.PSObject.Properties[$Name]
    if ($property) { return $property.Value }
    return $Default
}

function Add-RemediationRecord {
    param(
        [string]$Action,
        [string]$Target,
        $Before,
        $After,
        [bool]$Success,
        [bool]$RestartRequired = $false,
        [string]$Detail = ""
    )

    $state = Get-State
    if (-not $state.Metrics.ContainsKey('Remediations')) {
        $state.Metrics.Remediations = [System.Collections.ArrayList]::new()
    }
    [void]$state.Metrics.Remediations.Add([PSCustomObject]@{
        Time            = Get-Date
        Action          = $Action
        Target          = $Target
        Before          = $Before
        After           = $After
        Success         = $Success
        RestartRequired = $RestartRequired
        Detail          = $Detail
    })
}

function Initialize-SecurityRemediationSafety {
    <#
    .SYNOPSIS Sauvegarde l'état des réglages touchés et tente un point de restauration avant AutoFix.
    #>
    $state = Get-State
    if (-not $state.AutoFix -or $state.DryRun) { return }
    if ($state.Metrics.ContainsKey('AutoFixSafety')) { return }

    $logDir = Split-Path -Parent $state.LogFile
    $backupPath = Join-Path $logDir "security-backup_$(Get-Date -Format 'yyyyMMdd_HHmmss').json"
    $backup = [ordered]@{
        Timestamp = (Get-Date).ToString('o')
        Computer  = $env:COMPUTERNAME
        Firewall  = @()
        Defender  = $null
        SMBv1     = $null
        Registry  = [ordered]@{}
    }

    try {
        $backup.Firewall = @(Get-NetFirewallProfile -ErrorAction SilentlyContinue |
            Select-Object Name, Enabled, DefaultInboundAction, DefaultOutboundAction)
        $backup.Defender = Get-MpPreference -ErrorAction SilentlyContinue |
            Select-Object DisableRealtimeMonitoring, DisableBehaviorMonitoring
        $smb = Get-SmbServerConfiguration -ErrorAction SilentlyContinue
        if ($smb) { $backup.SMBv1 = $smb.EnableSMB1Protocol }

        $registryTargets = @(
            @{ Key = 'UAC'; Path = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System'; Name = 'EnableLUA' }
            @{ Key = 'NLA'; Path = 'HKLM:\SYSTEM\CurrentControlSet\Control\Terminal Server\WinStations\RDP-Tcp'; Name = 'UserAuthentication' }
            @{ Key = 'AutoRun'; Path = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\Explorer'; Name = 'NoDriveTypeAutoRun' }
            @{ Key = 'LLMNR'; Path = 'HKLM:\SOFTWARE\Policies\Microsoft\Windows NT\DNSClient'; Name = 'EnableMulticast' }
        )
        foreach ($item in $registryTargets) {
            $value = Get-ItemProperty -Path $item.Path -Name $item.Name -ErrorAction SilentlyContinue
            $backup.Registry[$item.Key] = @{
                Path   = $item.Path
                Name   = $item.Name
                Exists = [bool]$value
                Value  = if ($value) { $value.($item.Name) } else { $null }
            }
        }

        $json = $backup | ConvertTo-Json -Depth 8
        [System.IO.File]::WriteAllText($backupPath, $json, [System.Text.UTF8Encoding]::new($false))
    } catch {
        Write-Log "Sauvegarde AutoFix partielle: $_" "WARN"
    }

    $restorePointCreated = $false
    $createRestorePoint = Get-ConfigValue -Path 'security.createRestorePointBeforeAutoFix' -Default $true
    if ($createRestorePoint -and (Get-Command Checkpoint-Computer -ErrorAction SilentlyContinue)) {
        try {
            Checkpoint-Computer -Description "Sentinel pre-AutoFix" -RestorePointType MODIFY_SETTINGS -ErrorAction Stop
            $restorePointCreated = $true
        } catch {
            Write-Log "Point de restauration indisponible: $($_.Exception.Message)" "WARN"
        }
    }

    $backupCreated = Test-Path -LiteralPath $backupPath -PathType Leaf
    $allowWithoutBackup = [bool](Get-ConfigValue -Path 'security.allowAutoFixWithoutBackup' -Default $false)
    $ready = $backupCreated -or $allowWithoutBackup
    $state.Metrics.AutoFixSafety = @{
        BackupPath          = $backupPath
        BackupCreated       = $backupCreated
        RestorePointCreated = $restorePointCreated
        Ready               = $ready
        OverrideUsed        = (-not $backupCreated -and $allowWithoutBackup)
    }
    if ($backupCreated) {
        Add-Result -Key "Protection AutoFix" -Status "OK" -Message "✅ Sauvegarde créée: $backupPath"
    } elseif ($allowWithoutBackup) {
        Add-Result -Key "Protection AutoFix" -Status "WARN" -Message "⚠️ Sauvegarde indisponible — poursuite autorisée explicitement par la configuration"
    } else {
        Add-Result -Key "Protection AutoFix" -Status "ERROR" -Message "❌ Sauvegarde impossible — remédiations AutoFix bloquées"
    }
}

function Invoke-FirewallAudit {
    Write-Log "Audit Firewall..." "STEP"
    try {
        $state = Get-State
        $profiles = Get-NetFirewallProfile -ErrorAction Stop
        $disabled = $profiles | Where-Object { -not $_.Enabled }
        if ($disabled) {
            $names = ($disabled | ForEach-Object { $_.Name }) -join ', '
            if (Test-AutoFixEnabled) {
                Write-Log "Auto-Fix: Activation des profils pare-feu..." "INFO"
                $disabled | Set-NetFirewallProfile -Enabled True -ErrorAction Stop
                $remaining = @(Get-NetFirewallProfile -ErrorAction Stop | Where-Object { -not $_.Enabled })
                $success = ($remaining.Count -eq 0)
                Add-RemediationRecord -Action 'EnableFirewallProfiles' -Target $names -Before $false -After $success -Success $success
                if ($success) {
                    Add-Result -Key "Firewall Windows" -Status "OK" -Message "✅ Profils réactivés automatiquement: $names"
                } else {
                    Add-SecurityFinding -Title "Firewall désactivé" -Severity "High" -Detail "Profil(s): $names" -Category "Firewall" -ScoreCategory Security
                    Add-Result -Key "Firewall Windows" -Status "ERROR" -Message "❌ Réactivation incomplète: $names"
                }
            } else {
                Add-SecurityFinding -Title "Firewall désactivé" -Severity "High" -Detail "Profil(s): $names" -Category "Firewall" -ScoreCategory Security
                Add-Result -Key "Firewall Windows" -Status "ERROR" -Message "❌ Profil(s) désactivé(s): $names"
            }
        } else {
            Add-Result -Key "Firewall Windows" -Status "OK" -Message "✅ Tous profils actifs"
        }

        # Count rules
        $rules = Get-NetFirewallRule -Enabled True -ErrorAction SilentlyContinue
        $state.Metrics.FirewallRules = $rules.Count
    } catch {
        Add-Result -Key "Firewall Windows" -Status "WARN" -Message "⚠️ Audit impossible"
    }
}

function Invoke-DefenderAudit {
    Write-Log "Audit Windows Defender..." "STEP"
    try {
        $status = if (Get-Command Get-MpComputerStatus -ErrorAction SilentlyContinue) {
            Get-MpComputerStatus -ErrorAction SilentlyContinue
        } else { $null }

        # Détection AV tiers enregistré dans Windows Security Center
        $state = Get-State
        $thirdPartyAV = $null
        try {
            $registeredAV = Get-CimInstance -Namespace root\SecurityCenter2 -ClassName AntiVirusProduct -ErrorAction SilentlyContinue
            $thirdPartyAV = @($registeredAV | Where-Object {
                if ($_.displayName -match 'Windows Defender|Microsoft Defender') { return $false }
                $stateByte = ([int64]$_.productState -shr 8) -band 0xFF
                return (($stateByte -band 0x10) -ne 0)
            })
        } catch {}
        $hasThirdPartyAV = ($thirdPartyAV -and $thirdPartyAV.Count -gt 0)
        $thirdPartyNames = if ($hasThirdPartyAV) { ($thirdPartyAV | ForEach-Object { $_.displayName }) -join ', ' } else { "" }

        if (-not $status) {
            if ($hasThirdPartyAV) {
                $state.Metrics.Defender = @{ Available = $false; ThirdPartyAV = $thirdPartyNames }
                Add-Result -Key "Windows Defender" -Status "OK" -Message "✅ Microsoft Defender passif/indisponible — AV tiers actif: $thirdPartyNames"
            } else {
                Add-Result -Key "Windows Defender" -Status "WARN" -Message "⚠️ État antivirus indisponible et aucun AV tiers actif détecté"
                Add-SecurityFinding -Title "État antivirus non vérifiable" -Severity "Medium" -Detail "Ni Microsoft Defender ni un antivirus tiers actif n'a pu être confirmé" -Category "AntiVirus" -ScoreCategory Security
            }
            return
        }

        if ($hasThirdPartyAV) {
            Write-Log "AV tiers détecté : $thirdPartyNames — Defender en mode passif" "INFO"
        }

        $issues = @()

        if (-not $status.RealTimeProtectionEnabled) {
            if ($hasThirdPartyAV) {
                # Defender en mode passif géré par AV tiers : pas une vraie menace
                Add-SecurityFinding -Title "Defender RTP délégué à AV tiers" -Severity "Info" -Detail $thirdPartyNames -Category "AntiVirus"
                $issues += "RTP délégué ($thirdPartyNames)"
            } elseif (Test-AutoFixEnabled) {
                Write-Log "Auto-Fix: Tentative réactivation Defender RTP..." "INFO"
                $before = $status.RealTimeProtectionEnabled
                try {
                    Set-MpPreference -DisableRealtimeMonitoring $false -ErrorAction Stop
                    $status = Get-MpComputerStatus -ErrorAction SilentlyContinue
                }  catch {}
                $fixed = [bool]$status.RealTimeProtectionEnabled
                Add-RemediationRecord -Action 'EnableDefenderRTP' -Target 'Microsoft Defender' -Before $before -After $fixed -Success $fixed
                if (-not $status.RealTimeProtectionEnabled) {
                    Add-SecurityFinding -Title "Defender temps-réel désactivé" -Severity "Critical" -Category "AntiVirus" -ScoreCategory Security
                    $issues += "RTP off (réactivation échouée)"
                } else {
                    $issues += "RTP réactivé (AutoFix ✅)"
                }
            } else {
                Add-SecurityFinding -Title "Defender temps-réel désactivé" -Severity "Critical" -Category "AntiVirus" -ScoreCategory Security
                $issues += "RTP off"
            }
        }

        if (-not $status.AntivirusEnabled) {
            if ($hasThirdPartyAV) {
                Add-SecurityFinding -Title "Defender AV délégué à AV tiers" -Severity "Info" -Detail $thirdPartyNames -Category "AntiVirus"
                $issues += "AV délégué ($thirdPartyNames)"
            } else {
                Add-SecurityFinding -Title "Defender AV désactivé" -Severity "Critical" -Category "AntiVirus" -ScoreCategory Security
                $issues += "AV off"
            }
        }

        if ($status.AntivirusSignatureAge -gt 7) {
            if (Test-AutoFixEnabled) {
                Write-Log "Auto-Fix: Mise à jour signatures Defender..." "INFO"
                $beforeAge = $status.AntivirusSignatureAge
                try {
                    Update-MpSignature -ErrorAction Stop
                    $status = Get-MpComputerStatus -ErrorAction SilentlyContinue
                    $updated = ($status.AntivirusSignatureAge -le 7)
                    Add-RemediationRecord -Action 'UpdateDefenderSignatures' -Target 'Microsoft Defender' -Before $beforeAge -After $status.AntivirusSignatureAge -Success $updated
                    if ($status.AntivirusSignatureAge -le 7) {
                        $issues += "Signatures mises à jour (AutoFix ✅)"
                    } else {
                        Add-SecurityFinding -Title "Signatures Defender obsolètes" -Severity "Medium" -Detail "$($status.AntivirusSignatureAge) jours" -Category "AntiVirus"
                        $issues += "Sig vieilles ($($status.AntivirusSignatureAge)j)"
                    }
                } catch {
                    Add-SecurityFinding -Title "Signatures Defender obsolètes" -Severity "Medium" -Detail "$($status.AntivirusSignatureAge) jours" -Category "AntiVirus"
                    $issues += "Sig vieilles ($($status.AntivirusSignatureAge)j)"
                }
            } else {
                Add-SecurityFinding -Title "Signatures Defender obsolètes" -Severity "Medium" -Detail "$($status.AntivirusSignatureAge) jours" -Category "AntiVirus"
                $issues += "Sig vieilles ($($status.AntivirusSignatureAge)j)"
            }
        }

        if ($status.QuickScanAge -gt 7) {
            $issues += "Quick scan vieux ($($status.QuickScanAge)j)"
        }

        if (-not $status.IsTamperProtected) {
            $sev = if ($hasThirdPartyAV) { "Info" } else { "Medium" }
            Add-SecurityFinding -Title "Tamper Protection désactivée" -Severity $sev -Category "AntiVirus"
            if (-not $hasThirdPartyAV) { $issues += "Tamper Protection off" }
        }

        if (-not $status.BehaviorMonitorEnabled) {
            if ($hasThirdPartyAV) {
                Add-SecurityFinding -Title "Behavior Monitor délégué à AV tiers" -Severity "Info" -Category "AntiVirus"
            } elseif (Test-AutoFixEnabled) {
                $fixed = $false
                try {
                    Set-MpPreference -DisableBehaviorMonitoring $false -ErrorAction Stop
                    $status = Get-MpComputerStatus -ErrorAction SilentlyContinue
                    $fixed = [bool]$status.BehaviorMonitorEnabled
                } catch {
                    $fixed = $false
                }
                Add-RemediationRecord -Action 'EnableBehaviorMonitor' -Target 'Microsoft Defender' -Before $false -After $fixed -Success $fixed
                if ($fixed) {
                    Write-Log "Auto-Fix: Behavior Monitor réactivé" "INFO"
                } else {
                    Add-SecurityFinding -Title "Behavior Monitor désactivé" -Severity "Medium" -Category "AntiVirus" -ScoreCategory Security
                    $issues += "Behavior Monitor off"
                }
            } else {
                Add-SecurityFinding -Title "Behavior Monitor désactivé" -Severity "Medium" -Category "AntiVirus" -ScoreCategory Security
                $issues += "Behavior Monitor off"
            }
        }

        if ($issues.Count -eq 0 -and -not $hasThirdPartyAV) {
            Add-Result -Key "Windows Defender" -Status "OK" -Message "✅ Actif, signatures $($status.AntivirusSignatureAge)j"
        } elseif ($hasThirdPartyAV) {
            Add-Result -Key "Windows Defender" -Status "OK" -Message "✅ Mode passif — AV tiers actif: $thirdPartyNames"
        } else {
            Add-Result -Key "Windows Defender" -Status "WARN" -Message "⚠️ $($issues -join ' / ')"
        }

        $state.Metrics.Defender = @{
            RTP             = $status.RealTimeProtectionEnabled
            AV              = $status.AntivirusEnabled
            SignatureAge    = $status.AntivirusSignatureAge
            QuickScanAge    = $status.QuickScanAge
            FullScanAge     = $status.FullScanAge
            TamperProtected = $status.IsTamperProtected
            Version         = $status.AMEngineVersion
            ThirdPartyAV    = $thirdPartyNames
        }
    } catch {
        Add-Result -Key "Windows Defender" -Status "WARN" -Message "⚠️ Audit impossible: $_"
    }
}

function Invoke-LocalAdminAudit {
    Write-Log "Audit comptes admin locaux..." "STEP"
    try {
        $adminGroup = Get-LocalGroup -SID 'S-1-5-32-544' -ErrorAction SilentlyContinue
        $groupName = if ($adminGroup) { $adminGroup.Name } else { 'Administrators' }
        $admins = Get-LocalGroupMember -Group $groupName -ErrorAction SilentlyContinue
        if (-not $admins) {
            Add-Result -Key "Comptes admin" -Status "WARN" -Message "⚠️ Lecture impossible"
            return
        }

        $adminNames = @($admins | ForEach-Object { $_.Name })
        $configuredExpected = @(Get-ConfigValue -Path 'security.expectedLocalAdmins' -Default @())
        $expected = @('Administrator', 'Administrateur', $env:USERNAME) + $configuredExpected
        $unexpected = @($admins | Where-Object {
            $n = $_.Name.Split('\')[-1]
            $isExpected = @($expected | Where-Object { $_ -and $n -ieq $_ }).Count -gt 0
            $isBuiltInAdministrator = ($_.SID -and [string]$_.SID.Value -match '-500$')
            (-not $isExpected) -and (-not $isBuiltInAdministrator) -and
                $_.PrincipalSource -eq "Local" -and $_.ObjectClass -eq "User"
        })

        $hasFindings = $false
        if ($unexpected.Count -gt 0) {
            $names = ($unexpected | ForEach-Object { $_.Name }) -join ', '
            Add-SecurityFinding -Title "Comptes admin locaux non-standards" -Severity "Medium" -Detail $names -Category "Accounts" -ScoreCategory Security
            $hasFindings = $true
        }

        $guest = Get-LocalUser -ErrorAction SilentlyContinue |
            Where-Object { $_.SID -and [string]$_.SID.Value -match '-501$' } |
            Select-Object -First 1
        if ($guest -and $guest.Enabled) {
            Add-SecurityFinding -Title "Compte Invité activé" -Severity "High" -Category "Accounts" -ScoreCategory Security
            $hasFindings = $true
        }

        # Comptes avec password jamais expiré
        $users = Get-LocalUser -ErrorAction SilentlyContinue | Where-Object { $_.Enabled }
        $noExpiry = @($users | Where-Object { $_.PasswordNeverExpires })
        if ($noExpiry.Count -gt 0) {
            $names = ($noExpiry | ForEach-Object { $_.Name }) -join ', '
            Add-SecurityFinding -Title "Mots de passe sans expiration" -Severity "Low" -Detail "$($noExpiry.Count) compte(s): $names" -Category "Accounts" -ScoreCategory Security
            $hasFindings = $true
        }

        Add-Result -Key "Comptes admin" -Status $(if ($hasFindings) { 'WARN' } else { 'OK' }) `
            -Message $(if ($hasFindings) { "⚠️ $($adminNames.Count) membre(s), écarts détectés" } else { "✅ $($adminNames.Count) membre(s)" }) `
            -Metadata @{ Members = $adminNames; Expected = $expected }
    } catch {
        Add-Result -Key "Comptes admin" -Status "ERROR" -Message "❌ $_"
    }
}

function Invoke-ScheduledTasksAudit {
    Write-Log "Audit tâches planifiées..." "STEP"
    try {
        $tasks = Get-ScheduledTask -ErrorAction SilentlyContinue
        if (-not $tasks) { return }

        $suspiciousPatterns = @(
            '\\AppData\\(?!Local\\Microsoft)', '\\Temp\\', '\\Users\\Public\\',
            'powershell.*-enc', 'powershell.*hidden', 'powershell.*bypass',
            '-encodedcommand', 'downloadstring', 'iex\s*\(', 'IWR ',
            'mshta', 'rundll32.*javascript', 'cmd\.exe.*\/c.*powershell',
            'bitsadmin.*transfer', 'certutil.*-urlcache'
        )
        $dangerousCommandPatterns = @(
            'powershell.*-enc', 'powershell.*hidden', 'powershell.*bypass',
            '-encodedcommand', 'downloadstring', 'iex\s*\(', 'IWR ',
            'mshta', 'rundll32.*javascript', 'cmd\.exe.*\/c.*powershell',
            'bitsadmin.*transfer', 'certutil.*-urlcache'
        )

        # Apps légitimes connues qui s'installent dans AppData
        $appWhitelist = @(
            'PowerToys', 'Discord', 'Spotify', 'Steam', 'EpicGamesLauncher',
            'Riot', 'Battle.net', 'Teams', 'Slack', '1Password', 'Bitwarden',
            'Cursor', 'Brave', 'Vivaldi', 'Opera', 'Notion', 'Obsidian',
            'Signal', 'Telegram', 'WhatsApp', 'Figma', 'Postman', 'Insomnia',
            'TablePlus', 'Hyper', 'WindowsTerminal', 'GitHub Desktop', 'GitHubDesktop',
            'Logi', 'Razer', 'SteelSeries', 'Corsair', 'NZXT'
        ) + @(Get-ConfigValue -Path 'security.scheduledTaskWhitelist' -Default @())

        $flagged = [System.Collections.ArrayList]::new()
        $flaggedKeys = [System.Collections.Generic.HashSet[string]]::new([System.StringComparer]::OrdinalIgnoreCase)
        foreach ($t in $tasks) {
            if ($t.State -eq "Disabled") { continue }
            try {
                $actions = $t.Actions
                foreach ($a in $actions) {
                    $cmd = "$($a.Execute) $($a.Arguments)"
                    foreach ($p in $suspiciousPatterns) {
                        if ($cmd -match $p) {
                            # Une whitelist de nom ou d'argument serait contournable. Elle
                            # n'est valable que pour le chemin du binaire signé et jamais
                            # lorsqu'une commande dangereuse est présente.
                            $isWhitelisted = $false
                            $hasDangerousCommand = @($dangerousCommandPatterns | Where-Object { $cmd -match $_ }).Count -gt 0
                            if (-not $hasDangerousCommand) {
                                $exePath = [Environment]::ExpandEnvironmentVariables([string]$a.Execute).Trim('"')
                                foreach ($app in $appWhitelist) {
                                    if ([string]::IsNullOrWhiteSpace([string]$app)) { continue }
                                    if ($exePath -and $exePath -match [regex]::Escape([string]$app)) {
                                        if (Test-Path -LiteralPath $exePath -PathType Leaf) {
                                            $signature = Get-AuthenticodeSignature -FilePath $exePath -ErrorAction SilentlyContinue
                                            $isWhitelisted = ($signature -and $signature.Status -eq 'Valid')
                                        }
                                        break
                                    }
                                }
                            }
                            if ($isWhitelisted) { break }

                            $taskKey = "$($t.TaskPath)$($t.TaskName)"
                            if ($flaggedKeys.Add($taskKey)) {
                                [void]$flagged.Add([PSCustomObject]@{
                                    Name    = $t.TaskName
                                    Path    = $t.TaskPath
                                    Command = $cmd
                                    Pattern = $p
                                    Author  = $t.Author
                                })
                            }
                            break
                        }
                    }
                }
            } catch {}
        }

        if ($flagged.Count -gt 0) {
            foreach ($f in $flagged) {
                Add-SecurityFinding -Title "Tâche planifiée suspecte: $($f.Name)" -Severity "High" -Detail "Pattern: $($f.Pattern) | Cmd: $($f.Command.Substring(0, [Math]::Min(120, $f.Command.Length)))" -Category "Persistence" -ScoreCategory Security
                Add-IOCFinding -Type "ScheduledTask" -Indicator $f.Name -Detail $f.Command -Severity "High"
            }
            Add-Result -Key "Tâches planifiées" -Status "WARN" -Message "⚠️ $($flagged.Count) tâche(s) suspecte(s)"
        } else {
            Add-Result -Key "Tâches planifiées" -Status "OK" -Message "✅ $($tasks.Count) tâche(s) scannée(s)"
        }
    } catch {
        Add-Result -Key "Tâches planifiées" -Status "WARN" -Message "⚠️ Audit impossible"
    }
}

function Invoke-IOCDetection {
    Write-Log "Détection IOC (persistence, shell, Run keys)..." "STEP"
    $found = 0

    # 1. Run / RunOnce keys
    $runKeys = @(
        "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Run"
        "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\RunOnce"
        "HKLM:\SOFTWARE\Wow6432Node\Microsoft\Windows\CurrentVersion\Run"
        "HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Run"
        "HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\RunOnce"
    )
    $candidatePatterns = @('\\AppData\\Local\\Temp\\', '\\Users\\Public\\', '\\ProgramData\\[^\\]*\.exe$', '\.vbs["\s]*$', '\.hta["\s]*$') +
        @(Get-ConfigValue -Path 'security.customIocPatterns' -Default @())
    $suspPaths = @()
    foreach ($candidatePattern in $candidatePatterns) {
        if ([string]::IsNullOrWhiteSpace([string]$candidatePattern)) { continue }
        try {
            [void][regex]::new([string]$candidatePattern)
            $suspPaths += [string]$candidatePattern
        } catch {
            Write-Log "Pattern IOC ignoré (regex invalide): $candidatePattern" "WARN"
        }
    }

    foreach ($key in $runKeys) {
        if (-not (Test-Path $key)) { continue }
        try {
            $props = Get-ItemProperty $key -ErrorAction SilentlyContinue
            if (-not $props) { continue }
            $props.PSObject.Properties | Where-Object {
                $_.Name -notmatch '^PS' -and $_.Value -is [string]
            } | ForEach-Object {
                foreach ($sp in $suspPaths) {
                    if ($_.Value -match $sp) {
                        Add-IOCFinding -Type "Registry-Run" -Indicator "$key\$($_.Name)" -Detail $_.Value -Severity "High"
                        Add-SecurityFinding -Title "Entrée Run suspecte: $($_.Name)" -Severity "High" -Detail $_.Value -Category "Persistence"
                        $found++
                        break
                    }
                }
            }
        } catch {}
    }

    # 2. Shell hijacking (winlogon)
    try {
        $winlogon = Get-ItemProperty "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon" -ErrorAction SilentlyContinue
        if ($winlogon) {
            if ($winlogon.Shell -and $winlogon.Shell -notmatch '^explorer\.exe\s*$') {
                Add-IOCFinding -Type "Registry-Shell" -Indicator "Winlogon\Shell" -Detail $winlogon.Shell -Severity "Critical"
                Add-SecurityFinding -Title "Shell Winlogon modifié" -Severity "Critical" -Detail $winlogon.Shell -Category "Persistence"
            }
            $expectedUserinit = ('^{0}\\system32\\userinit\.exe,?\s*$' -f [regex]::Escape($env:windir))
            if ($winlogon.Userinit -and $winlogon.Userinit -notmatch $expectedUserinit) {
                Add-IOCFinding -Type "Registry-Userinit" -Indicator "Winlogon\Userinit" -Detail $winlogon.Userinit -Severity "Critical"
                Add-SecurityFinding -Title "Userinit modifié" -Severity "Critical" -Detail $winlogon.Userinit -Category "Persistence"
            }
        }
    } catch {}

    # 3. WMI Event Consumers (APT classic)
    try {
        $consumers = Get-CimInstance -Namespace root\subscription -ClassName __EventConsumer -ErrorAction SilentlyContinue
        if ($consumers) {
            foreach ($c in $consumers) {
                # ignore les MS standards
                if ($c.Name -match '^(BVTConsumer|SCM Event Log Consumer)$') { continue }
                $consumerText = $c | Out-String
                $commandLine = Get-SafePropertyValue -InputObject $c -Name 'CommandLineTemplate' -Default ''
                $scriptText = Get-SafePropertyValue -InputObject $c -Name 'ScriptText' -Default ''
                $commandText = "$commandLine $scriptText $consumerText"
                $suspiciousConsumer = $commandText -match '(?i)powershell|cmd\.exe|mshta|rundll32|regsvr32|AppData\\Local\\Temp|Users\\Public|EncodedCommand|DownloadString'
                $severity = if ($suspiciousConsumer) { 'High' } else { 'Info' }
                Add-IOCFinding -Type "WMI-Consumer" -Indicator $c.Name -Detail $commandText.Substring(0, [Math]::Min(240, $commandText.Length)) -Severity $severity
                Add-SecurityFinding -Title "WMI Event Consumer non-standard: $($c.Name)" -Severity $severity -Detail $(if ($suspiciousConsumer) { 'Commande potentiellement dangereuse' } else { 'Vérification manuelle recommandée' }) -Category "Persistence" -ScoreCategory Security
            }
        }
    } catch {}

    # 4. Processus depuis localisations suspectes
    try {
        $procs = Get-CimInstance Win32_Process -ErrorAction SilentlyContinue
        $suspProcPaths = @('\\AppData\\Local\\Temp\\.*\.exe$', '\\Users\\Public\\.*\.exe$', '\\ProgramData\\.*\.exe$')
        foreach ($p in $procs) {
            if (-not $p.ExecutablePath) { continue }
            foreach ($pattern in $suspProcPaths) {
                if ($p.ExecutablePath -match $pattern) {
                    # Une marque dans le chemin ne suffit pas: le binaire connu
                    # doit aussi porter une signature Authenticode valide.
                    if ($p.ExecutablePath -match 'Microsoft|Google\\Chrome|Mozilla|Zoom|Teams|Slack|Discord|Spotify|Dropbox|OneDrive') {
                        $knownSignature = Get-AuthenticodeSignature -FilePath $p.ExecutablePath -ErrorAction SilentlyContinue
                        if ($knownSignature -and $knownSignature.Status -eq 'Valid') { continue }
                    }
                    $severity = "Medium"
                    if ($p.ExecutablePath -match '\\ProgramData\\') {
                        $signature = Get-AuthenticodeSignature -FilePath $p.ExecutablePath -ErrorAction SilentlyContinue
                        if ($signature -and $signature.Status -eq 'Valid') { continue }
                        # ProgramData héberge aussi des applications légitimes :
                        # un binaire non signé y mérite revue, pas une alerte forte.
                        $severity = "Low"
                    }
                    Add-IOCFinding -Type "Process" -Indicator "$($p.Name) (PID $($p.ProcessId))" -Detail $p.ExecutablePath -Severity $severity
                    Add-SecurityFinding -Title "Processus lancé depuis un emplacement sensible: $($p.Name)" -Severity $severity -Detail $p.ExecutablePath -Category "Persistence" -ScoreCategory Security
                    break
                }
            }
        }
    } catch {}

    $state = Get-State
    if ($state.IOCFindings.Count -eq 0) {
        Add-Result -Key "Détection IOC" -Status "OK" -Message "✅ Aucun indicateur suspect"
    } else {
        Add-Result -Key "Détection IOC" -Status "WARN" -Message "⚠️ $($state.IOCFindings.Count) indicateur(s) à examiner"
    }
}

function Invoke-DefenderThreatHistoryAudit {
    Write-Log "Historique des menaces antivirus..." "STEP"
    if (-not (Get-Command Get-MpThreat -ErrorAction SilentlyContinue)) {
        Add-Result -Key "Menaces antivirus" -Status "SKIP" -Message "⏭️ Microsoft Defender indisponible"
        return
    }

    try {
        $days = [int](Get-ConfigValue -Path 'security.threatHistoryDays' -Default 30)
        $catalog = @(Get-MpThreat -ErrorAction SilentlyContinue)
        $active = @($catalog | Where-Object { [bool](Get-SafePropertyValue $_ 'IsActive' $false) })
        $recent = @()
        if (Get-Command Get-MpThreatDetection -ErrorAction SilentlyContinue) {
            $cutoff = (Get-Date).AddDays(-[Math]::Max(1, $days))
            $recent = @(Get-MpThreatDetection -ErrorAction SilentlyContinue | Where-Object {
                $detected = Get-SafePropertyValue $_ 'InitialDetectionTime' $null
                $detected -and $detected -ge $cutoff
            })
        }

        foreach ($threat in $active) {
            $name = Get-SafePropertyValue $threat 'ThreatName' "ID $(Get-SafePropertyValue $threat 'ThreatID' 'inconnu')"
            Add-SecurityFinding -Title "Menace antivirus active: $name" -Severity "Critical" -Detail "Microsoft Defender signale une menace non résolue" -Category "AntiVirus" -ScoreCategory Security
        }

        $state = Get-State
        $state.Metrics.ThreatHistory = @{ Active = $active.Count; Recent = $recent.Count; Days = $days }
        if ($active.Count -gt 0) {
            Add-Result -Key "Menaces antivirus" -Status "ERROR" -Message "❌ $($active.Count) menace(s) active(s), $($recent.Count) détection(s) récente(s)"
        } elseif ($recent.Count -gt 0) {
            Add-Result -Key "Menaces antivirus" -Status "INFO" -Message "ℹ️ $($recent.Count) détection(s) traitée(s) sur ${days}j"
        } else {
            Add-Result -Key "Menaces antivirus" -Status "OK" -Message "✅ Aucune menace active ou récente"
        }
    } catch {
        Add-Result -Key "Menaces antivirus" -Status "WARN" -Message "⚠️ Historique indisponible: $($_.Exception.Message)"
    }
}

function Invoke-SmbShareAudit {
    Write-Log "Audit des partages SMB..." "STEP"
    if (-not (Get-Command Get-SmbShare -ErrorAction SilentlyContinue)) {
        Add-Result -Key "Partages SMB" -Status "SKIP" -Message "⏭️ Cmdlets SMB indisponibles"
        return
    }

    try {
        $expectedShares = @(Get-ConfigValue -Path 'security.expectedSmbShares' -Default @())
        $broadPrincipals = @('Everyone', 'Tout le monde', 'ANONYMOUS LOGON', 'OUVERTURE DE SESSION ANONYME')
        $anonymousPrincipals = @('ANONYMOUS LOGON', 'OUVERTURE DE SESSION ANONYME')
        foreach ($sidValue in @('S-1-1-0', 'S-1-5-7')) {
            try {
                $sid = [System.Security.Principal.SecurityIdentifier]::new($sidValue)
                $translated = $sid.Translate([System.Security.Principal.NTAccount]).Value
                if ($translated) {
                    $broadPrincipals += $translated
                    if ($sidValue -eq 'S-1-5-7') { $anonymousPrincipals += $translated }
                }
            } catch {}
        }
        # Un partage attendu doit tout de même être audité: l'allowlist porte
        # sur son existence, jamais sur ses permissions.
        $shares = @(Get-SmbShare -ErrorAction Stop | Where-Object { -not [bool]$_.Special })
        $issues = [System.Collections.ArrayList]::new()

        foreach ($share in $shares) {
            $access = @(Get-SmbShareAccess -Name $share.Name -ErrorAction SilentlyContinue)
            foreach ($entry in $access) {
                $accountName = [string]$entry.AccountName
                $broadPrincipal = @($broadPrincipals | Where-Object { $accountName -ieq $_ }).Count -gt 0
                $writeAccess = $entry.AccessRight -in @('Full', 'Change')
                if ($broadPrincipal -and $writeAccess -and $entry.AccessControlType -eq 'Allow') {
                    [void]$issues.Add("$($share.Name): $($entry.AccountName)=$($entry.AccessRight)")
                    $isAnonymous = @($anonymousPrincipals | Where-Object { $accountName -ieq $_ }).Count -gt 0
                    $severity = if ($isAnonymous) { 'High' } else { 'Medium' }
                    Add-SecurityFinding -Title "Partage SMB trop permissif: $($share.Name)" -Severity $severity -Detail "$($entry.AccountName): $($entry.AccessRight)" -Category "NetworkExposure" -ScoreCategory Security
                }
            }
        }

        $state = Get-State
        $state.Metrics.SmbShares = @($shares | ForEach-Object {
            $shareName = $_.Name
            [PSCustomObject]@{
                Name        = $shareName
                Path        = $_.Path
                Description = $_.Description
                EncryptData = $_.EncryptData
                Expected    = @($expectedShares | Where-Object { $_ -and $shareName -ieq $_ }).Count -gt 0
            }
        })
        if ($issues.Count -gt 0) {
            Add-Result -Key "Partages SMB" -Status "WARN" -Message "⚠️ $($issues.Count) permission(s) large(s): $($issues -join ' / ')"
        } else {
            Add-Result -Key "Partages SMB" -Status "OK" -Message "✅ $($shares.Count) partage(s) utilisateur contrôlé(s)"
        }
    } catch {
        Add-Result -Key "Partages SMB" -Status "WARN" -Message "⚠️ Audit impossible: $($_.Exception.Message)"
    }
}

function Invoke-RdpExposureAudit {
    Write-Log "Audit exposition RDP..." "STEP"
    try {
        function Test-RdpPortFilter {
            param(
                [object[]]$LocalPorts,
                [int]$RdpPort = 3389
            )
            foreach ($portValue in @($LocalPorts)) {
                foreach ($token in ([string]$portValue -split ',')) {
                    $candidate = $token.Trim()
                    if ($candidate -in @('Any', '*')) { return $true }
                    if ($candidate -match '^\d+$' -and [int]$candidate -eq $RdpPort) { return $true }
                    if ($candidate -match '^(\d+)-(\d+)$') {
                        if ([int]$matches[1] -le $RdpPort -and [int]$matches[2] -ge $RdpPort) { return $true }
                    }
                }
            }
            return $false
        }

        $rdp = Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Terminal Server' -Name fDenyTSConnections -ErrorAction Stop
        if ($rdp.fDenyTSConnections -eq 1) {
            Add-Result -Key "Exposition RDP" -Status "OK" -Message "✅ RDP désactivé"
            return
        }

        $nla = Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Terminal Server\WinStations\RDP-Tcp' -ErrorAction SilentlyContinue
        $nlaEnabled = ([int](Get-SafePropertyValue -InputObject $nla -Name 'UserAuthentication' -Default 0) -eq 1)
        $rdpPortValue = [int](Get-SafePropertyValue -InputObject $nla -Name 'PortNumber' -Default 3389)
        $rdpPort = if ($rdpPortValue -ge 1 -and $rdpPortValue -le 65535) { $rdpPortValue } else { 3389 }
        $publiclyOpen = $false
        $rules = @(Get-NetFirewallRule -Enabled True -Direction Inbound -Action Allow -ErrorAction SilentlyContinue)
        foreach ($rule in $rules) {
            $serviceFilter = $rule | Get-NetFirewallServiceFilter -ErrorAction SilentlyContinue
            $portFilters = @($rule | Get-NetFirewallPortFilter -ErrorAction SilentlyContinue)
            $targetsRdpService = @($serviceFilter | Where-Object { $_.Service -eq 'TermService' }).Count -gt 0
            $targetsRdpPort = Test-RdpPortFilter -LocalPorts @($portFilters | ForEach-Object { $_.LocalPort }) -RdpPort $rdpPort
            if (-not $targetsRdpService -and -not $targetsRdpPort) { continue }
            $filters = @($rule | Get-NetFirewallAddressFilter -ErrorAction SilentlyContinue)
            if (@($filters | Where-Object {
                $remoteAddresses = @($_.RemoteAddress)
                @($remoteAddresses | Where-Object { $_ -in @('Any', '*', '0.0.0.0/0', '::/0') }).Count -gt 0
            }).Count -gt 0) {
                $publiclyOpen = $true
                break
            }
        }

        if (-not $nlaEnabled) {
            Add-SecurityFinding -Title "RDP actif sans NLA" -Severity "High" -Detail "Network Level Authentication désactivée" -Category "NetworkExposure" -ScoreCategory Security
        }
        if ($publiclyOpen) {
            Add-SecurityFinding -Title "RDP autorisé depuis toute adresse" -Severity "Medium" -Detail "Limiter les règles pare-feu à un VPN ou sous-réseau de confiance" -Category "NetworkExposure" -ScoreCategory Security
        }

        if ($nlaEnabled -and -not $publiclyOpen) {
            Add-Result -Key "Exposition RDP" -Status "OK" -Message "✅ RDP actif sur le port $rdpPort, NLA et filtrage réseau présents"
        } else {
            Add-Result -Key "Exposition RDP" -Status "WARN" -Message "⚠️ RDP actif sur le port $rdpPort — NLA=$nlaEnabled, exposition large=$publiclyOpen"
        }
    } catch {
        Add-Result -Key "Exposition RDP" -Status "WARN" -Message "⚠️ Audit indisponible"
    }
}

function Invoke-CisMiniBenchmark {
    <#
    .SYNOPSIS Mini audit CIS-like (≈15 points de hardening).
    #>
    Write-Log "Mini-benchmark CIS..." "STEP"
    $state = Get-State
    $checks = [System.Collections.ArrayList]::new()

    function Add-CisCheck {
        param($Name, $Pass, $Detail = "", $Severity = "Medium", [bool]$Available = $true)
        [void]$checks.Add([PSCustomObject]@{
            Name     = $Name
            Pass     = $Pass
            Detail   = $Detail
            Severity = $Severity
            Available = $Available
        })
        if ($Available -and -not $Pass) {
            Add-SecurityFinding -Title "CIS: $Name" -Severity $Severity -Detail $Detail -Category "Hardening" -ScoreCategory Security
        }
    }

    # 1. SMBv1 désactivé
    try {
        $smb1 = Get-SmbServerConfiguration -ErrorAction SilentlyContinue
        $pass = ($null -ne $smb1 -and -not $smb1.EnableSMB1Protocol)
        if (-not $pass -and (Test-AutoFixEnabled)) {
            $before = if ($smb1) { $smb1.EnableSMB1Protocol } else { $null }
            Write-Log "Auto-Fix: Désactivation SMBv1..." "INFO"
            Set-SmbServerConfiguration -EnableSMB1Protocol $false -Force -Confirm:$false -ErrorAction Stop
            $smb1 = Get-SmbServerConfiguration -ErrorAction Stop
            $pass = -not $smb1.EnableSMB1Protocol
            Add-RemediationRecord -Action 'DisableSMBv1' -Target 'SMB Server' -Before $before -After $smb1.EnableSMB1Protocol -Success $pass -RestartRequired $true
        }
        Add-CisCheck "SMBv1 désactivé" $pass "SMBv1 vulnérable (EternalBlue)" "High"
    } catch { Add-CisCheck "SMBv1 désactivé" $false "Contrôle indisponible" "Info" $false }

    # 2. UAC activé
    try {
        $uac = Get-ItemProperty "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System" -Name EnableLUA -ErrorAction SilentlyContinue
        $uacValue = Get-SafePropertyValue $uac 'EnableLUA' $null
        $pass = ($uacValue -eq 1)
        if (-not $pass -and (Test-AutoFixEnabled)) {
            Write-Log "Auto-Fix: Activation UAC..." "INFO"
            Set-ItemProperty -Path "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System" -Name "EnableLUA" -Value 1 -Force
            $afterUac = Get-ItemProperty "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System" -Name EnableLUA -ErrorAction SilentlyContinue
            $pass = ($afterUac.EnableLUA -eq 1)
            Add-RemediationRecord -Action 'EnableUAC' -Target 'EnableLUA' -Before $(Get-SafePropertyValue $uac 'EnableLUA' $null) -After $(Get-SafePropertyValue $afterUac 'EnableLUA' $null) -Success $pass -RestartRequired $true
        }
        Add-CisCheck "UAC activé" $pass "Contrôle compte utilisateur" "High"
    } catch { Add-CisCheck "UAC activé" $false "Contrôle indisponible" "Info" $false }

    # 3. BitLocker OS
    try {
        if (-not (Get-Command Get-BitLockerVolume -ErrorAction SilentlyContinue)) {
            Add-CisCheck "BitLocker (OS drive)" $false "Cmdlet indisponible sur cette édition" "Info" $false
        } else {
            $bl = Get-BitLockerVolume -MountPoint $env:SystemDrive -ErrorAction SilentlyContinue
            $bitlockerOn = $bl -and ($bl.ProtectionStatus -eq 'On')
            Add-CisCheck "BitLocker (OS drive)" $bitlockerOn "Chiffrement volume système" "High"
        }
    } catch {
        Add-CisCheck "BitLocker (OS drive)" $false "Contrôle indisponible" "Info" $false
    }

    # 4. Ecran de veille verrouillé
    try {
        $scr = Get-ItemProperty "HKCU:\Control Panel\Desktop" -ErrorAction SilentlyContinue
        Add-CisCheck "Verrouillage à l'écran de veille" (($scr.ScreenSaveActive -eq "1") -and ($scr.ScreenSaverIsSecure -eq "1")) "Lock on resume" "Low"
    } catch { Add-CisCheck "Verrouillage à l'écran de veille" $false "Contrôle indisponible" "Info" $false }

    # 5. PowerShell execution policy
    try {
        $ep = Get-ExecutionPolicy -List | Where-Object { $_.Scope -eq "LocalMachine" }
        Add-CisCheck "PS ExecutionPolicy LocalMachine" ($ep.ExecutionPolicy -in @("Restricted","AllSigned","RemoteSigned")) "Actuel: $($ep.ExecutionPolicy)" "Medium"
    } catch { Add-CisCheck "PS ExecutionPolicy LocalMachine" $false "Contrôle indisponible" "Info" $false }

    # 6. RDP désactivé (contrôle contextuel s'il est explicitement utilisé)
    $rdpDisabled = $null
    try {
        $ts = Get-ItemProperty "HKLM:\SYSTEM\CurrentControlSet\Control\Terminal Server" -Name fDenyTSConnections -ErrorAction SilentlyContinue
        if (-not $ts) {
            Add-CisCheck "RDP désactivé si inutile" $false "Contrôle indisponible" "Info" $false
        } else {
            $rdpDisabled = ($ts.fDenyTSConnections -eq 1)
            if ($rdpDisabled) {
                Add-CisCheck "RDP désactivé si inutile" $true "Remote Desktop désactivé" "Medium"
            } else {
                # L'usage de RDP n'est pas en soi une vulnérabilité. NLA et le
                # filtrage pare-feu sont contrôlés séparément.
                Add-CisCheck "RDP désactivé si inutile" $false "RDP actif — contrôle contextuel" "Info" $false
            }
        }
    } catch { Add-CisCheck "RDP désactivé si inutile" $false "Contrôle indisponible" "Info" $false }

    # 7. NLA pour RDP
    try {
        if ($null -eq $rdpDisabled) {
            Add-CisCheck "Network Level Authentication RDP" $false "État RDP indisponible" "Info" $false
        } elseif ($rdpDisabled -eq $true) {
            Add-CisCheck "Network Level Authentication RDP" $true "Sans objet: RDP désactivé" "Medium"
        } else {
        $nla = Get-ItemProperty "HKLM:\SYSTEM\CurrentControlSet\Control\Terminal Server\WinStations\RDP-Tcp" -Name UserAuthentication -ErrorAction SilentlyContinue
        if ($nla) {
            $pass = ($nla.UserAuthentication -eq 1)
            if (-not $pass -and (Test-AutoFixEnabled)) {
                Write-Log "Auto-Fix: Activation NLA RDP..." "INFO"
                Set-ItemProperty -Path "HKLM:\SYSTEM\CurrentControlSet\Control\Terminal Server\WinStations\RDP-Tcp" -Name "UserAuthentication" -Value 1 -Force
                $afterNla = Get-ItemProperty "HKLM:\SYSTEM\CurrentControlSet\Control\Terminal Server\WinStations\RDP-Tcp" -Name UserAuthentication -ErrorAction SilentlyContinue
                $pass = ($afterNla.UserAuthentication -eq 1)
                Add-RemediationRecord -Action 'EnableRdpNLA' -Target 'RDP-Tcp' -Before $nla.UserAuthentication -After $afterNla.UserAuthentication -Success $pass
            }
            Add-CisCheck "Network Level Authentication RDP" $pass "NLA requis" "Medium"
        } else {
            Add-CisCheck "Network Level Authentication RDP" $false "Contrôle indisponible" "Info" $false
        }
        }
    } catch { Add-CisCheck "Network Level Authentication RDP" $false "Contrôle indisponible" "Info" $false }

    # 8. Autorun USB
    try {
        $ar = Get-ItemProperty "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\Explorer" -Name NoDriveTypeAutoRun -ErrorAction SilentlyContinue
        $pass = ($ar -and $ar.NoDriveTypeAutoRun -ge 0xFF)
        if (-not $pass -and (Test-AutoFixEnabled)) {
            Write-Log "Auto-Fix: Désactivation AutoRun..." "INFO"
            if (-not (Test-Path "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\Explorer")) { New-Item -Path "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\Explorer" -Force | Out-Null }
            Set-ItemProperty -Path "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\Explorer" -Name "NoDriveTypeAutoRun" -Value 255 -Force
            $afterAr = Get-ItemProperty "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\Explorer" -Name NoDriveTypeAutoRun -ErrorAction SilentlyContinue
            $pass = ($afterAr.NoDriveTypeAutoRun -ge 0xFF)
            Add-RemediationRecord -Action 'DisableAutoRun' -Target 'NoDriveTypeAutoRun' -Before $(if ($ar) { $ar.NoDriveTypeAutoRun } else { $null }) -After $afterAr.NoDriveTypeAutoRun -Success $pass
        }
        Add-CisCheck "Autorun USB désactivé" $pass "Prévention malware USB" "Medium"
    } catch { Add-CisCheck "Autorun USB désactivé" $false "Contrôle indisponible" "Info" $false }

    # 9. LLMNR désactivé
    try {
        $llmnr = Get-ItemProperty "HKLM:\SOFTWARE\Policies\Microsoft\Windows NT\DNSClient" -Name EnableMulticast -ErrorAction SilentlyContinue
        $pass = ($llmnr -and $llmnr.EnableMulticast -eq 0)
        if (-not $pass -and (Test-AutoFixEnabled)) {
            Write-Log "Auto-Fix: Désactivation LLMNR..." "INFO"
            if (-not (Test-Path "HKLM:\SOFTWARE\Policies\Microsoft\Windows NT\DNSClient")) { New-Item -Path "HKLM:\SOFTWARE\Policies\Microsoft\Windows NT\DNSClient" -Force | Out-Null }
            Set-ItemProperty -Path "HKLM:\SOFTWARE\Policies\Microsoft\Windows NT\DNSClient" -Name "EnableMulticast" -Value 0 -Force
            $afterLlmnr = Get-ItemProperty "HKLM:\SOFTWARE\Policies\Microsoft\Windows NT\DNSClient" -Name EnableMulticast -ErrorAction SilentlyContinue
            $pass = ($afterLlmnr.EnableMulticast -eq 0)
            Add-RemediationRecord -Action 'DisableLLMNR' -Target 'EnableMulticast' -Before $(if ($llmnr) { $llmnr.EnableMulticast } else { $null }) -After $afterLlmnr.EnableMulticast -Success $pass
        }
        Add-CisCheck "LLMNR désactivé" $pass "LLMNR poisoning (Responder)" "Medium"
    } catch {
        if (Test-AutoFixEnabled) {
            if (-not (Test-Path "HKLM:\SOFTWARE\Policies\Microsoft\Windows NT\DNSClient")) { New-Item -Path "HKLM:\SOFTWARE\Policies\Microsoft\Windows NT\DNSClient" -Force | Out-Null }
            Set-ItemProperty -Path "HKLM:\SOFTWARE\Policies\Microsoft\Windows NT\DNSClient" -Name "EnableMulticast" -Value 0 -Force
            $afterLlmnr = Get-ItemProperty "HKLM:\SOFTWARE\Policies\Microsoft\Windows NT\DNSClient" -Name EnableMulticast -ErrorAction SilentlyContinue
            $fixed = ($afterLlmnr.EnableMulticast -eq 0)
            Add-RemediationRecord -Action 'DisableLLMNR' -Target 'EnableMulticast' -Before $null -After $afterLlmnr.EnableMulticast -Success $fixed
            Add-CisCheck "LLMNR désactivé" $fixed "Auto-Fix appliqué" "Medium"
        } else {
            Add-CisCheck "LLMNR désactivé" $false "Contrôle indisponible" "Info" $false
        }
    }

    # 10. NetBIOS TCP/IP
    try {
        $adapters = Get-CimInstance Win32_NetworkAdapterConfiguration -Filter "IPEnabled=True" -ErrorAction SilentlyContinue
        $netbiosOff = $true
        foreach ($a in $adapters) { if ($a.TcpipNetbiosOptions -ne 2) { $netbiosOff = $false; break } }
        Add-CisCheck "NetBIOS over TCP/IP désactivé" $netbiosOff "NBNS poisoning" "Medium"
    } catch { Add-CisCheck "NetBIOS over TCP/IP désactivé" $false "Contrôle indisponible" "Info" $false }

    # 11. Credential Guard
    try {
        $dg = Get-CimInstance -ClassName Win32_DeviceGuard -Namespace root\Microsoft\Windows\DeviceGuard -ErrorAction SilentlyContinue
        $credOn = $dg -and ($dg.SecurityServicesRunning -contains 1)
        Add-CisCheck "Credential Guard actif" $credOn "Protège LSASS" "Medium"
    } catch { Add-CisCheck "Credential Guard actif" $false "Contrôle indisponible" "Info" $false }

    # 12. TPM
    try {
        $tpm = Get-Tpm -ErrorAction SilentlyContinue
        Add-CisCheck "TPM présent et activé" ($tpm -and $tpm.TpmPresent -and $tpm.TpmReady) "Hardware Security Module" "Medium"
    } catch { Add-CisCheck "TPM présent et activé" $false "Contrôle indisponible" "Info" $false }

    # 13. Secure Boot
    try {
        $sb = Confirm-SecureBootUEFI -ErrorAction SilentlyContinue
        Add-CisCheck "Secure Boot activé" ([bool]$sb) "Protection boot kit" "Medium"
    } catch { Add-CisCheck "Secure Boot activé" $false "Contrôle indisponible" "Info" $false }

    # 14. Windows Update service automatique
    try {
        $wu = Get-Service wuauserv -ErrorAction SilentlyContinue
        Add-CisCheck "Service Windows Update" ($wu -and $wu.StartType -ne "Disabled") "Patches sécurité" "Low"
    } catch { Add-CisCheck "Service Windows Update" $false "Contrôle indisponible" "Info" $false }

    # 15. Mot de passe local complexity policy
    try {
        $secpol = (secedit /export /cfg "$env:TEMP\secpol_$PID.cfg" /quiet) 2>&1
        $cfg = Get-Content "$env:TEMP\secpol_$PID.cfg" -ErrorAction SilentlyContinue
        if ($cfg) {
            $complex = ($cfg | Select-String "PasswordComplexity\s*=\s*1").Count -gt 0
            $minLenLine = $cfg | Select-String "MinimumPasswordLength" | Select-Object -First 1
            $minLen = if ($minLenLine -and $minLenLine.Line -match '=\s*(\d+)') { [int]$matches[1] } else { 0 }
            Add-CisCheck "Password complexity" $complex "Policy local" "Low"
            Add-CisCheck "Password min length ≥ 8" ($minLen -ge 8) "Actuel: $minLen" "Low"
        } else {
            Add-CisCheck "Password complexity" $false "Export secedit indisponible" "Info" $false
            Add-CisCheck "Password min length ≥ 8" $false "Export secedit indisponible" "Info" $false
        }
        Remove-Item "$env:TEMP\secpol_$PID.cfg" -Force -ErrorAction SilentlyContinue
    } catch {
        Add-CisCheck "Password complexity" $false "Contrôle indisponible" "Info" $false
        Add-CisCheck "Password min length ≥ 8" $false "Contrôle indisponible" "Info" $false
    }

    # 16. Protection LSA (RunAsPPL)
    try {
        $lsa = Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Lsa' -Name RunAsPPL -ErrorAction SilentlyContinue
        Add-CisCheck "Protection LSA (RunAsPPL)" ($lsa -and $lsa.RunAsPPL -in @(1,2)) "Protège LSASS contre l'injection" "Medium"
    } catch { Add-CisCheck "Protection LSA (RunAsPPL)" $false "Contrôle indisponible" "Info" $false }

    $assessed = @($checks | Where-Object { $_.Available })
    $passed = @($assessed | Where-Object Pass).Count
    $total  = $assessed.Count
    $unknown = $checks.Count - $total
    $pct    = if ($total -gt 0) { [Math]::Round(($passed / $total) * 100) } else { 0 }

    Add-Result -Key "Mini-CIS Benchmark" -Status $(if ($pct -ge 80) { "OK" } elseif ($pct -ge 60) { "WARN" } else { "ERROR" }) `
        -Message "$(if ($pct -ge 80) { '✅' } elseif ($pct -ge 60) { '⚠️' } else { '❌' }) $passed/$total contrôles évalués ($pct%), $unknown indisponible(s)" `
        -Metadata @{ Checks = $checks; Passed = $passed; Total = $total; Unknown = $unknown }

    # Impact score sécurité
    $state.Metrics.CIS = @{ Passed = $passed; Total = $total; Unknown = $unknown; Percent = $pct; Checks = $checks }
}

Export-ModuleMember -Function *
