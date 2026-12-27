# CI fixture for the bundled clean-Windows report reviewer.
param([Parameter(Mandatory=$true)][string]$PackageRoot)
$ErrorActionPreference = 'Stop'
$case = Join-Path ([System.IO.Path]::GetTempPath()) ('session-summary-' + [guid]::NewGuid())
New-Item -ItemType Directory -Path $case | Out-Null
try {
  function Row([int]$At, [string]$Phase, [bool]$Visible, [bool]$Paused, [int]$Players, [int]$Fps) {
    return @{
      seconds=1; at=$At; phase=$Phase; visible=$Visible; paused=$Paused; players=$Players; fps=$Fps
      onlinePlayers=$Players; onlineMin=$Players; socketOpen=$true; socketContinuous=$true
      session=2; mode='campaign'; map='twin'; quality='high'; host=$true; resumes=1; activeGapMs=30
      server=@{tick_p95_us=800;tick_p99_us=1500;tick_interval_max_us=24500;tick_late_max_us=8500}
      receiveGapsMs=@(16); ms=@{gap=@{count=1;p95=16;max=16}}
    }
  }
  $rows=@(
    (Row 1 'practice' $true $false 8 56),
    (Row 2 'practice' $true $false 8 60),
    (Row 3 'practice' $true $true 8 1),
    (Row 4 'practice' $false $false 8 1),
    (Row 5 'practice' $true $false 7 20),
    (Row 6 'shop' $true $false 8 3),
    (Row 7 'practice' $true $false 8 9),
    (Row 8 'practice' $true $false 8 8),
    (Row 9 'practice' $true $false 8 7),
    (Row 10 'practice' $true $false 8 6)
  )
  # Same eight slots, but known loss of a peer (including a transient loss)
  # or the observer's socket invalidates the eight-connected window.
  $rows[6].onlinePlayers=7; $rows[6].onlineMin=7
  $rows[7].onlineMin=7
  $rows[8].socketOpen=$false; $rows[8].socketContinuous=$false
  $rows[9].socketContinuous=$false
  $rows[0].receiveGapsMs=@(14,320)
  $rows[0].ms.gap=@{count=2;p95=320;max=320}
  $rows[6].receiveGapsMs=@(450)
  $rows[6].ms.gap=@{count=1;p95=450;max=450}
  $rows[8].activeGapMs=1800
  $report=@{
    build='2.1.3 fixture';hz=64;me=1
    viewport=@(1920,1080);renderer='webgl2';scale=1;fpsLimit=60;benchLog=$rows
  }
  $report | ConvertTo-Json -Depth 8 | Set-Content -Encoding UTF8 (Join-Path $case 'session-2-384.json')
  $data = & (Join-Path $PackageRoot 'review-playtest.ps1') -Reports $case | ConvertFrom-Json
  if (!$data.fullBench -or $data.secondsMeasured -ne 10 -or $data.secondsVisibleInBattle -ne 7 -or
      $data.onlineEvidence -ne 'online-sampled' -or $data.secondsVisibleInBattleRosterEight -ne 6 -or
      $data.secondsVisibleInBattleWithKnownDisconnect -ne 4 -or
      $data.secondsVisibleInBattleWithEight -ne 2 -or $data.fpsMedianInEightPlayerWindows -ne 56 -or
      $data.windowsWithHostDiagnostics -ne 2 -or $data.hostP99WorstWindowInMs -ne 1.5 -or
      $data.receiveGapSamples -ne 3 -or $data.receiveGapP95InMs -ne 320 -or
      $data.receiveGapP95AllVisibleBattleInMs -ne 450 -or $data.lastPacketAgeP95InMs -ne 30 -or
      $data.lastPacketAgeMaxAllVisibleBattleInMs -ne 1800 -or
      $data.hostTickIntervalMaxInMs -ne 24.5 -or $data.hostTickLateMaxInMs -ne 8.5) {
    throw ('Unexpected review result: ' + ($data | ConvertTo-Json -Depth 6))
  }
  $rows[0].Remove('receiveGapsMs')
  $report | ConvertTo-Json -Depth 8 | Set-Content -Encoding UTF8 (Join-Path $case 'session-2-384.json')
  $partial = & (Join-Path $PackageRoot 'review-playtest.ps1') -Reports $case | ConvertFrom-Json
  if ($null -ne $partial.receiveGapP95InMs -or $partial.receiveGapIncompleteWindows -ne 1 -or
      $partial.receiveGapWorstWindowP95InMs -ne 320 -or $partial.receiveGapMaxInMs -ne 320) {
    throw 'Missing raw intervals must not be reconstructed from packet age or per-window percentiles.'
  }
  $legacyRows=@($rows | ForEach-Object {$r=$_.Clone();foreach ($field in @('onlinePlayers','onlineMin','socketOpen','socketContinuous')) {$r.Remove($field)}; $r})
  $legacy=$report.Clone(); $legacy.benchLog=$legacyRows
  $legacy | ConvertTo-Json -Depth 8 | Set-Content -Encoding UTF8 (Join-Path $case 'session-legacy.json')
  # Windows PowerShell 5 returns the JSON array as a single pipeline item.
  $reports = & (Join-Path $PackageRoot 'review-playtest.ps1') -Reports $case | ConvertFrom-Json
  $legacyData = $reports | Where-Object {$_.report -eq 'session-legacy.json'}
  if (@($legacyData).Count -ne 1) {throw 'Expected exactly one legacy report.'}
  if ($legacyData.onlineEvidence -ne 'roster-only' -or $legacyData.secondsVisibleInBattleRosterEight -ne 6 -or
      $legacyData.secondsVisibleInBattleWithEight -ne 0 -or $legacyData.windowsWithHostDiagnostics -ne 0) {
    throw ('Legacy roster-only report was counted as verified online: ' + ($legacyData | ConvertTo-Json -Depth 6))
  }
  Write-Host 'PASS packaged reviewer separates actual online, disconnected and legacy roster-only windows'
} finally {
  Remove-Item -LiteralPath $case -Recurse -Force
}
