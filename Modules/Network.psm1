# ============================================================
# Network.psm1 - Smart network diagnostics + conditional reset
# ============================================================

function Invoke-NetworkNativeCommand {
    param(
        [Parameter(Mandatory = $true)][string]$FilePath,
        [string[]]$Arguments = @(),
        [Parameter(Mandatory = $true)][string]$Name
    )

    try {
        $LASTEXITCODE = $null
        $output = & $FilePath @Arguments 2>&1 | Out-String
        $exitCode = $LASTEXITCODE
        if ($null -eq $exitCode) { $exitCode = 0 }
        $semanticFailure = $output -match '(?i)(access is denied|failed(?:\.|:)|acc.s refus|.chec(?:\.|:)|zugriff verweigert|fehler(?:\.|:))'
        $success = ($exitCode -eq 0 -and -not $semanticFailure)
        $level = if ($success) { "DEBUG" } else { "WARN" }
        Write-Log "${Name}: code $exitCode" $level
        if ($output.Trim()) { Write-Log $output.Trim() "DEBUG" }
        return [PSCustomObject]@{
            Name = $Name
            ExitCode = [int64]$exitCode
            Output = $output.Trim()
            Success = $success
        }
    } catch {
        Write-Log "${Name}: $($_.Exception.Message)" "WARN"
        return [PSCustomObject]@{
            Name = $Name
            ExitCode = -1
            Output = $_.Exception.Message
            Success = $false
        }
    }
}

function Invoke-NetworkDiagnostic {
    <#
    .SYNOPSIS Test complet avant tout reset: latence, DNS, proxy.
    .OUTPUTS @{ NeedsReset=$bool; Issues=@(); Metrics=@{} }
    #>
    param(
        [string]$ResultKey = "Diagnostic réseau",
        [switch]$SkipFinding
    )
    Write-Log "Diagnostic réseau intelligent..." "STEP"

    $issues  = @()
    $metrics = @{}

    # 1. Connectivité / latence
    $targets = @(Get-ConfigValue -Path "network.diagnosticTargets" -Default @('8.8.8.8', '1.1.1.1', '9.9.9.9'))
    if ($targets.Count -eq 0) { $targets = @('8.8.8.8', '1.1.1.1', '9.9.9.9') }
    $pingCount = [int](Get-ConfigValue -Path "network.pingCount" -Default 3)
    if ($pingCount -lt 1 -or $pingCount -gt 10) { $pingCount = 3 }
    $latencyThreshold = [double](Get-ConfigValue -Path "network.latencyThresholdMs" -Default 100)
    $packetLossThreshold = [double](Get-ConfigValue -Path "network.packetLossThresholdPercent" -Default 20)

    $results = foreach ($t in $targets) {
        try {
            $replies = @(Test-Connection -ComputerName $t -Count $pingCount -ErrorAction SilentlyContinue)
            if ($replies.Count -gt 0) {
                $latency = ($replies | Measure-Object -Property ResponseTime -Average).Average
                $loss = [Math]::Round((1 - ($replies.Count / [double]$pingCount)) * 100, 1)
                [PSCustomObject]@{ Target = $t; Reachable = $true; Replies = $replies.Count; Sent = $pingCount; PacketLossPercent = $loss; LatencyMs = [Math]::Round($latency, 1) }
            } else {
                [PSCustomObject]@{ Target = $t; Reachable = $false; Replies = 0; Sent = $pingCount; PacketLossPercent = 100; LatencyMs = $null }
            }
        } catch {
            [PSCustomObject]@{ Target = $t; Reachable = $false; Replies = 0; Sent = $pingCount; PacketLossPercent = 100; LatencyMs = $null }
        }
    }
    $metrics.Connectivity = $results
    $reachable = @($results | Where-Object Reachable)
    if ($reachable.Count -eq 0) {
        $issues += "Aucune connectivité externe"
    } elseif ($reachable.Count -lt $results.Count) {
        $issues += "Connectivité partielle ($($reachable.Count)/$($results.Count))"
    }
    $avgLatencyRaw = ($reachable | Measure-Object LatencyMs -Average).Average
    $avgLatency = if ($null -ne $avgLatencyRaw) { [Math]::Round($avgLatencyRaw, 1) } else { $null }
    if ($null -ne $avgLatency -and $avgLatency -gt $latencyThreshold) { $issues += "Latence élevée (${avgLatency}ms > ${latencyThreshold}ms)" }
    # Une cible publique peut filtrer ICMP. Le seuil de perte porte donc sur
    # les cibles qui répondent; l'indisponibilité complète est traitée à part.
    $avgPacketLoss = if ($reachable.Count -gt 0) {
        [Math]::Round(($reachable | Measure-Object PacketLossPercent -Average).Average, 1)
    } else { 100 }
    if ($reachable.Count -gt 0 -and $avgPacketLoss -ge $packetLossThreshold) {
        $issues += "Perte de paquets élevée ($avgPacketLoss% >= $packetLossThreshold%)"
    }
    $metrics.AvgLatency = $avgLatency
    $metrics.AvgPacketLossPercent = $avgPacketLoss
    $metrics.Thresholds = @{ LatencyMs = $latencyThreshold; PacketLossPercent = $packetLossThreshold }

    # 2. Résolution DNS
    $dnsTests = @(Get-ConfigValue -Path "network.dnsResolveTargets" -Default @('google.com', 'cloudflare.com', 'microsoft.com'))
    if ($dnsTests.Count -eq 0) { $dnsTests = @('google.com', 'cloudflare.com', 'microsoft.com') }
    $dnsOk = 0
    foreach ($d in $dnsTests) {
        try {
            $r = Resolve-DnsName $d -ErrorAction SilentlyContinue -QuickTimeout
            if ($r) { $dnsOk++ }
        } catch {}
    }
    $metrics.DnsSuccess = "$dnsOk/$($dnsTests.Count)"
    if ($dnsOk -eq 0) { $issues += "Résolution DNS KO" }

    # 3. Interfaces actives
    $adapters = @(Get-NetAdapter -ErrorAction SilentlyContinue | Where-Object { $_.Status -eq 'Up' })
    $metrics.ActiveAdapters = @($adapters | Select-Object Name, LinkSpeed, MediaType)
    if ($adapters.Count -eq 0) { $issues += "Aucune interface active" }

    # 4. Proxy système
    try {
        $proxy = Get-ItemProperty "HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings" -ErrorAction SilentlyContinue
        if ($proxy -and $proxy.ProxyEnable -eq 1) {
            $metrics.Proxy = $proxy.ProxyServer
        }
    } catch {}

    # 5. IPv6
    try {
        $ipv6 = Get-NetIPInterface -AddressFamily IPv6 -ErrorAction SilentlyContinue | Where-Object ConnectionState -eq 'Connected'
        $metrics.IPv6Active = ($ipv6 -and $ipv6.Count -gt 0)
    } catch {}

    # Décision reset
    # Ne pas réinitialiser une machine sans interface active. Une cible qui
    # bloque ICMP ne suffit pas non plus si le DNS reste fonctionnel.
    $severePacketLoss = ($reachable.Count -gt 0 -and $avgPacketLoss -ge $packetLossThreshold)
    $needsReset = ($adapters.Count -gt 0) -and (($dnsOk -eq 0) -or $severePacketLoss)

    $state = Get-State
    $state.Metrics.Network = $metrics

    if ($issues.Count -eq 0) {
        Add-Result -Key $ResultKey -Status "OK" -Message "✅ Latence $(if ($null -ne $avgLatency) { "${avgLatency}ms" } else { 'n/d' }) | perte $avgPacketLoss% | DNS $dnsOk/$($dnsTests.Count)" -Metadata $metrics
    } else {
        Add-Result -Key $ResultKey -Status "WARN" -Message "⚠️ $($issues -join ' / ')" -Metadata $metrics
        if (-not $SkipFinding -and (($reachable.Count -eq 0 -and $dnsOk -eq 0) -or $dnsOk -eq 0)) {
            Add-SecurityFinding -Title "Connectivité réseau dégradée" -Severity "Medium" -Detail ($issues -join " / ") -Category "Network" -ScoreCategory "Reliability"
        }
    }

    return @{
        NeedsReset = $needsReset
        Issues     = $issues
        Metrics    = $metrics
    }
}

function Invoke-NetworkReset {
    param([switch]$Force, [switch]$DryRun)

    if ($DryRun) {
        Add-Result -Key "Reset réseau" -Status "SKIP" -Message "⏭️ Mode DryRun"
        return
    }

    $skipIfRdp = [bool](Get-ConfigValue -Path "network.skipIfRdp" -Default $true)
    if ($skipIfRdp -and -not $Force -and (Test-RemoteSession)) {
        Add-Result -Key "Reset réseau" -Status "SKIP" -Message "⏭️ Session RDP détectée (couperait la connexion)"
        return
    }

    Write-Log "Reset réseau en cours..." "WARN"

    # Backup config
    $backup = $null
    try {
        $state = Get-State
        $backupDirectory = if ($state.LogFile) { Split-Path -Parent $state.LogFile } else { $env:TEMP }
        if ([string]::IsNullOrWhiteSpace($backupDirectory)) { $backupDirectory = $env:TEMP }
        $backup = Join-Path $backupDirectory "net-backup-$(Get-Date -Format 'yyyyMMdd_HHmmss').txt"
        @(
            "=== IPCONFIG ==="
            ipconfig /all
            ""
            "=== ROUTE ==="
            route print
            ""
            "=== NETSTAT ==="
            netstat -an
        ) | Out-File $backup -Encoding UTF8
        Write-Log "Config réseau sauvegardée: $backup" "OK"
    } catch {}

    $commandResults = @()
    $commandResults += Invoke-NetworkNativeCommand -FilePath "ipconfig.exe" -Arguments @("/flushdns") -Name "Flush DNS"
    $commandResults += Invoke-NetworkNativeCommand -FilePath "netsh.exe" -Arguments @("winsock", "reset") -Name "Winsock reset"
    $commandResults += Invoke-NetworkNativeCommand -FilePath "netsh.exe" -Arguments @("int", "ip", "reset") -Name "IP stack reset"
    $commandResults += Invoke-NetworkNativeCommand -FilePath "ipconfig.exe" -Arguments @("/release") -Name "IP release"
    Start-Sleep -Seconds 2
    $commandResults += Invoke-NetworkNativeCommand -FilePath "ipconfig.exe" -Arguments @("/renew") -Name "IP renew"

    $coreFailures = @($commandResults | Where-Object { $_.Name -in @("Flush DNS", "Winsock reset", "IP stack reset") -and -not $_.Success })
    $optionalFailures = @($commandResults | Where-Object { $_.Name -in @("IP release", "IP renew") -and -not $_.Success })
    if ($coreFailures.Count -gt 0) {
        Add-Result -Key "Reset réseau" -Status "ERROR" -Message "❌ Reset incomplet: $($coreFailures.Name -join ', ')" -Metadata @{ Commands = $commandResults; Backup = $backup }
        Add-SecurityFinding -Title "Échec du reset réseau" -Severity "Medium" -Detail "Commandes en échec: $($coreFailures.Name -join ', ')" -Category "Network" -ScoreCategory "Reliability"
        return
    }

    Start-Sleep -Seconds 2
    $postDiagnostic = Invoke-NetworkDiagnostic -ResultKey "Diagnostic réseau après reset" -SkipFinding
    if ($postDiagnostic.NeedsReset -or $postDiagnostic.Issues.Count -gt 0) {
        Add-Result -Key "Reset réseau" -Status "WARN" -Message "⚠️ Reset exécuté mais la connectivité reste dégradée" -Metadata @{ Commands = $commandResults; Backup = $backup; PostDiagnostic = $postDiagnostic }
        return
    }

    $status = if ($optionalFailures.Count -gt 0) { "WARN" } else { "OK" }
    $message = if ($optionalFailures.Count -gt 0) {
        "⚠️ Stack réinitialisée; renouvellement DHCP partiel: $($optionalFailures.Name -join ', ')"
    } else {
        "✅ Stack réseau réinitialisée et connectivité revérifiée"
    }
    $backupDetail = if ($backup -and (Test-Path -LiteralPath $backup)) { "Backup: $backup" } else { "Backup non disponible" }
    Add-Result -Key "Reset réseau" -Status $status -Message $message -Metadata @{ Commands = $commandResults; Backup = $backup; PostDiagnostic = $postDiagnostic }
    Add-SecurityFinding -Title "Stack réseau réinitialisée" -Severity "Info" -Detail $backupDetail -Category "Network" -ScoreCategory "Reliability"
}

function Invoke-DnsCacheFlush {
    param([switch]$DryRun)
    if ($DryRun) {
        Add-Result -Key "Cache DNS" -Status "SKIP" -Message "⏭️ Mode DryRun"
        return
    }
    try {
        $native = Invoke-NetworkNativeCommand -FilePath "ipconfig.exe" -Arguments @("/flushdns") -Name "Flush DNS"
        $cmdletOk = $true
        if (Get-Command Clear-DnsClientCache -ErrorAction SilentlyContinue) {
            try { Clear-DnsClientCache -ErrorAction Stop } catch { $cmdletOk = $false; Write-Log "Clear-DnsClientCache: $_" "WARN" }
        }
        if ($native.Success -and $cmdletOk) {
            Add-Result -Key "Cache DNS" -Status "OK" -Message "✅ Cache DNS vidé" -Metadata @{ ExitCode = $native.ExitCode }
        } else {
            Add-Result -Key "Cache DNS" -Status "WARN" -Message "⚠️ Vidage DNS incomplet (ipconfig: $($native.ExitCode))" -Metadata @{ ExitCode = $native.ExitCode; CmdletSuccess = $cmdletOk }
        }
    } catch {
        Add-Result -Key "Cache DNS" -Status "WARN" -Message "⚠️ $_"
    }
}

Export-ModuleMember -Function *
