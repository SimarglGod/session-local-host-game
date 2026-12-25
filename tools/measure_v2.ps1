# Explicitly run on the Windows host, from the extracted game.
param([System.Net.IPAddress]$Address = '127.0.0.1', [ValidateRange(1,65535)][int]$Port = 8088)
$ErrorActionPreference = 'Stop'
if ($Address.AddressFamily -ne 'InterNetwork' -or $Address.IPAddressToString -eq '0.0.0.0') {throw 'Use one local IPv4 address.'}
$exe = Join-Path $PSScriptRoot 'session-server.exe'
$dir = Join-Path $PSScriptRoot ('measurement-' + (Get-Date -Format yyyyMMdd-HHmmss-fff))
New-Item -ItemType Directory -Path $dir | Out-Null
$info = [ordered]@{
  date = (Get-Date).ToUniversalTime().ToString('o')
  binarySHA256 = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash
  os = Get-CimInstance Win32_OperatingSystem -ErrorAction SilentlyContinue | Select-Object Caption, Version, TotalVisibleMemorySize
  cpu = Get-CimInstance Win32_Processor -ErrorAction SilentlyContinue | Select-Object Name, NumberOfLogicalProcessors
  gpu = Get-CimInstance Win32_VideoController -ErrorAction SilentlyContinue | Select-Object Name, DriverVersion, CurrentHorizontalResolution, CurrentVerticalResolution
}
$info | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $dir 'system.json') -Encoding UTF8
$endpoint = "$($Address.IPAddressToString):$Port"
$previousTelemetry = $env:SESSION_TELEMETRY_DIR
$env:SESSION_TELEMETRY_DIR = $dir
try {
    $server = Start-Process -FilePath $exe -ArgumentList $endpoint -WorkingDirectory $PSScriptRoot -WindowStyle Hidden -PassThru -RedirectStandardError (Join-Path $dir 'server-errors.txt') -RedirectStandardOutput (Join-Path $dir 'startup.txt')
} finally {
    $env:SESSION_TELEMETRY_DIR = $previousTelemetry
}
try {
  Start-Sleep -Seconds 1
  if ($server.HasExited) {throw "Cannot listen on $endpoint. See server-errors.txt"}
  Write-Host "Open http://$endpoint/v2/?bench on each computer. Shift+F3 exports the browser report."
  Write-Host "Server measurements in $dir (including automatic live-bench.jsonl). Press Ctrl+C to stop."
  while (!$server.HasExited) {
    $server.Refresh()
    [pscustomobject]@{
      utc=(Get-Date).ToUniversalTime().ToString('o')
      cpuSeconds=$server.TotalProcessorTime.TotalSeconds
      privateBytes=$server.PrivateMemorySize64
      workingSetBytes=$server.WorkingSet64
      threads=$server.Threads.Count
    } | Export-Csv -LiteralPath (Join-Path $dir 'process.csv') -Append -NoTypeInformation -Encoding UTF8
    Start-Sleep -Seconds 5
  }
} finally {
  if (!$server.HasExited) { $server.Kill() }
  $server.Dispose()
}
