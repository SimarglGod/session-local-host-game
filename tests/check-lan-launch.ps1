param([Parameter(Mandatory=$true)][string]$PackageRoot)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath $PackageRoot).Path
$launcher = Join-Path $root 'start-lan.ps1'
[void][scriptblock]::Create((Get-Content -LiteralPath $launcher -Raw))
$ip = @([System.Net.NetworkInformation.NetworkInterface]::GetAllNetworkInterfaces() | Where-Object { $_.OperationalStatus -eq 'Up' -and $_.NetworkInterfaceType -ne 'Loopback' } | ForEach-Object { $_.GetIPProperties().UnicastAddresses } | Where-Object { $_.Address.AddressFamily -eq 'InterNetwork' -and ![System.Net.IPAddress]::IsLoopback($_.Address) }) | Select-Object -First 1
if (!$ip) { throw 'Windows runner has no active IPv4 interface for LAN launch.' }
$address = $ip.Address.ToString()
# Acquire a free local port and release before the launch (CI isolation).
$listener = [System.Net.Sockets.TcpListener]::new($ip.Address,0)
$listener.Start(); $port = $listener.LocalEndpoint.Port; $listener.Stop()
$before = @(Get-ChildItem -LiteralPath $root -Directory -Filter 'measurement-*' | ForEach-Object FullName)
$log = Join-Path $root 'lan-launch-test.log'
$errors = Join-Path $root 'lan-launch-test-errors.log'
$hostProcess = Start-Process powershell.exe -WindowStyle Hidden -ArgumentList @('-NoLogo','-NoProfile','-ExecutionPolicy','Bypass','-File',('"'+$launcher+'"'),'-Address',$address,'-Port',$port) -WorkingDirectory $root -PassThru -RedirectStandardOutput $log -RedirectStandardError $errors
try {
    $url = "http://${address}:${port}/v2/?bench"
    $ready=$false
    for ($i=0;$i -lt 45;$i++) {
        if ($hostProcess.HasExited) { throw (Get-Content -LiteralPath $errors -Raw) }
        try { $req=[System.Net.HttpWebRequest]::Create($url);$req.Proxy=$null;$req.Timeout=1000;$r=$req.GetResponse();$ready=([int]$r.StatusCode -eq 200);$r.Close() } catch {}
        if ($ready) { break }
        Start-Sleep -Milliseconds 250
    }
    if (!$ready) { throw 'LAN IPv4 launch did not reach HTTP 200.' }
    $measurement = Get-ChildItem -LiteralPath $root -Directory -Filter 'measurement-*' | Where-Object { $_.FullName -notin $before } | Select-Object -First 1
    if (!$measurement) { throw 'Missing measurement directory.' }
    for($i=0;$i -lt 30;$i++) {
        if ((Test-Path (Join-Path $measurement.FullName 'process.csv')) -and (Test-Path (Join-Path $measurement.FullName 'live-bench.jsonl'))) { break }
        Start-Sleep -Milliseconds 250
    }
    foreach($file in @('system.json','process.csv','live-bench.jsonl')) { if (!(Test-Path (Join-Path $measurement.FullName $file))) {throw "Missing $file"} }
    $system = Get-Content -LiteralPath (Join-Path $measurement.FullName 'system.json') -Raw | ConvertFrom-Json
    $expected = (Get-FileHash -LiteralPath (Join-Path $root 'session-server.exe') -Algorithm SHA256).Hash
    if ($system.binarySHA256 -ne $expected) { throw 'Launcher did not record the exact executable SHA-256.' }
    foreach ($field in @('os','cpu','gpu')) {
        if ($null -eq $system.PSObject.Properties[$field]) { throw "Missing system inventory field: $field" }
    }
    if (!(Get-Content -LiteralPath $log -Raw).Contains($url)) { throw 'Launcher did not print the measured LAN URL.' }
    Write-Host "PASS packaged LAN launcher on assigned IPv4, HTTP 200 and auto logs (Windows software runner)."
} finally {
    # PowerShell 7 runs in CI. Stop only the launcher we created and its child.
    if (!$hostProcess.HasExited) {
        if ($PSVersionTable.PSVersion.Major -ge 7) {
            $hostProcess.Kill($true)
        } else {
            Get-CimInstance Win32_Process -Filter "name = 'session-server.exe' and ParentProcessId = $($hostProcess.Id)" |
                Where-Object { $_.CommandLine -like "*${address}:${port}*" } |
                ForEach-Object { Stop-Process -Id $_.ProcessId -ErrorAction SilentlyContinue }
            if (!$hostProcess.HasExited) { $hostProcess.Kill() }
        }
        [void]$hostProcess.WaitForExit(5000)
    }
    $hostProcess.Dispose()
}
