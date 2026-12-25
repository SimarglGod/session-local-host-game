# Select a real IPv4 interface and reuse the original, tested measurement host.
param([string]$Address, [ValidateRange(1,65535)][int]$Port=8088)
$ErrorActionPreference = 'Stop'

# A Windows PowerShell child can inherit PowerShell 7's module search path.
# Prefer this runtime's own inbox modules, including CIM and utility cmdlets.
if ($PSVersionTable.PSEdition -eq 'Desktop') {
    $env:PSModulePath = "$PSHOME\Modules;$env:PSModulePath"
}
$addresses = @()
foreach ($adapter in [System.Net.NetworkInformation.NetworkInterface]::GetAllNetworkInterfaces()) {
    if ($adapter.OperationalStatus -ne 'Up' -or $adapter.NetworkInterfaceType -eq 'Loopback') { continue }
    $props = $adapter.GetIPProperties()
    foreach ($unicast in $props.UnicastAddresses) {
        $ip = $unicast.Address
        if ($ip.AddressFamily -ne 'InterNetwork' -or [System.Net.IPAddress]::IsLoopback($ip)) { continue }
        $gateway = @($props.GatewayAddresses | Where-Object { $_.Address.AddressFamily -eq 'InterNetwork' -and $_.Address.ToString() -ne '0.0.0.0' }).Count -gt 0
        $addresses += [pscustomobject]@{ IP = $ip.ToString(); Adapter = $adapter.Name; Gateway = $gateway }
    }
}
$addresses = @($addresses | Sort-Object @{Expression='Gateway';Descending=$true}, Adapter, IP)
Write-Host 'Session 2.1.3 Beta 4 - LAN for 8 players'
Write-Host 'Use a trusted local network only. Do not expose this server to the Internet.'
if ($addresses.Count -eq 0) { throw 'No active LAN IPv4 address found. Connect to Wi-Fi or Ethernet and try again.' }
for ($i=0; $i -lt $addresses.Count; $i++) {
    Write-Host ('[{0}] {1} ({2})' -f ($i+1), $addresses[$i].IP, $addresses[$i].Adapter)
}
if ($Address) {
    $selected = $addresses | Where-Object { $_.IP -eq $Address } | Select-Object -First 1
    if (!$selected) { throw 'The requested IPv4 is not assigned to an active local interface.' }
} elseif ($addresses.Count -eq 1) { $selected = $addresses[0] }
else {
    do {
        $answer = Read-Host 'Select the number for your Wi-Fi or Ethernet LAN (Enter = 1)'
        if ([string]::IsNullOrWhiteSpace($answer)) { $answer = '1' }
        $number = 0
        $valid = [int]::TryParse($answer, [ref]$number) -and $number -ge 1 -and $number -le $addresses.Count
    } until ($valid)
    $selected = $addresses[$number-1]
}
if (!$PSBoundParameters.ContainsKey('Port')) {
    $answer = Read-Host 'Port (Enter = 8088)'
    if (-not [string]::IsNullOrWhiteSpace($answer)) {
        if (-not [int]::TryParse($answer,[ref]$Port) -or $Port -lt 1 -or $Port -gt 65535) { throw 'Invalid port.' }
    }
}
Write-Host 'Launching LAN host with telemetry; keep this window open.'
Write-Host 'After the server starts, the host must open the printed URL first.'
Write-Host 'All 7 other players open the same URL in their browsers.'
Write-Host 'If Windows Firewall prompts, allow only trusted private networks.'
& (Join-Path $PSScriptRoot 'measure.ps1') -Address $selected.IP -Port $port
