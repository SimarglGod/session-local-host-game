# CI fixture for the bundled clean-Windows report reviewer.
param([Parameter(Mandatory=$true)][string]$PackageRoot)
$ErrorActionPreference = 'Stop'
$case = Join-Path ([System.IO.Path]::GetTempPath()) ('session-summary-' + [guid]::NewGuid())
New-Item -ItemType Directory -Path $case | Out-Null
try {
  function Row([int]$At, [string]$Phase, [bool]$Visible, [bool]$Paused, [int]$Players, [int]$Fps) {
    return @{
      seconds=1; at=$At; phase=$Phase; visible=$Visible; paused=$Paused; players=$Players; fps=$Fps
      session=2; mode='campaign'; map='twin'; quality='high'; host=$true; resumes=1; activeGapMs=30
      server=@{tick_p95_us=800;tick_p99_us=1500}
    }
  }
  $rows=@(
    (Row 1 'practice' $true $false 8 56),
    (Row 2 'practice' $true $false 8 60),
    (Row 3 'practice' $true $true 8 1),
    (Row 4 'practice' $false $false 8 1),
    (Row 5 'practice' $true $false 7 20),
    (Row 6 'shop' $true $false 8 3)
  )
  $report=@{
    build='2.1.3 fixture';hz=64;me=1
    viewport=@(1920,1080);renderer='webgl2';scale=1;fpsLimit=60;benchLog=$rows
  }
  $report | ConvertTo-Json -Depth 8 | Set-Content -Encoding UTF8 (Join-Path $case 'session-2-384.json')
  $data = & (Join-Path $PackageRoot 'review-playtest.ps1') -Reports $case | ConvertFrom-Json
  if (!$data.fullBench -or $data.secondsMeasured -ne 6 -or $data.secondsVisibleInBattle -ne 3 -or
      $data.secondsVisibleInBattleWithEight -ne 2 -or $data.fpsMedianInEightPlayerWindows -ne 56 -or
      $data.windowsWithHostDiagnostics -ne 2 -or $data.hostP99WorstWindowInMs -ne 1.5) {
    throw ('Unexpected review result: ' + ($data | ConvertTo-Json -Depth 6))
  }
  Write-Host 'PASS packaged reviewer separates two visible eight-player combat windows'
} finally {
  Remove-Item -LiteralPath $case -Recurse -Force
}
