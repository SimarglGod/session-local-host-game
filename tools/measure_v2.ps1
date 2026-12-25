# Explicitly run on the Windows host, from the extracted game.
param([System.Net.IPAddress]$Address = '127.0.0.1', [ValidateRange(1,65535)][int]$Port = 8088)
$ErrorActionPreference = 'Stop'

# A Windows PowerShell child can inherit PowerShell 7's module search path.
# Prefer this runtime's own inbox modules, including CIM and utility cmdlets.
if ($PSVersionTable.PSEdition -eq 'Desktop') {
    $env:PSModulePath = "$PSHOME\Modules;$env:PSModulePath"
}
if ($Address.AddressFamily -ne 'InterNetwork' -or $Address.IPAddressToString -eq '0.0.0.0') {throw 'Use one local IPv4 address.'}
$exe = Join-Path $PSScriptRoot 'session-server.exe'
$dir = Join-Path $PSScriptRoot ('measurement-' + (Get-Date -Format yyyyMMdd-HHmmss-fff))
New-Item -ItemType Directory -Path $dir | Out-Null
# Compute the required executable identity without depending on Get-FileHash.
$hasher = [System.Security.Cryptography.SHA256]::Create()
$inputStream = [System.IO.File]::OpenRead($exe)
try {
    $binarySHA256 = [System.BitConverter]::ToString($hasher.ComputeHash($inputStream)).Replace('-', '')
} finally {
    $inputStream.Dispose()
    $hasher.Dispose()
}
# Hardware inventory is useful but may be unavailable on restricted Windows.
# A missing provider must never prevent the LAN server or telemetry from starting.
function Get-OptionalCimInfo {
    param([string]$Class, [string[]]$Properties)
    try {
        Get-CimInstance -ClassName $Class -ErrorAction Stop | Select-Object -Property $Properties
    } catch {
        Write-Warning "Optional hardware inventory missing ($Class): $($_.Exception.Message)"
        $null
    }
}
$info = [ordered]@{
  date = (Get-Date).ToUniversalTime().ToString('o')
  binarySHA256 = $binarySHA256
  os = Get-OptionalCimInfo 'Win32_OperatingSystem' @('Caption','Version','TotalVisibleMemorySize')
  cpu = Get-OptionalCimInfo 'Win32_Processor' @('Name','NumberOfLogicalProcessors')
  gpu = Get-OptionalCimInfo 'Win32_VideoController' @('Name','DriverVersion','CurrentHorizontalResolution','CurrentVerticalResolution')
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
