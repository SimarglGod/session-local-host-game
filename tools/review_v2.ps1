# Summarize exported Shift+F3 JSON in an explicitly selected folder. No network calls.
param([Parameter(Mandatory=$true)][string]$Reports)
$ErrorActionPreference = 'Stop'
if (!(Test-Path -LiteralPath $Reports -PathType Container)) {throw 'Expected a folder with session-*.json files.'}
$files = @(Get-ChildItem -LiteralPath $Reports -File -Filter 'session-*.json' | Sort-Object Name)
if (!$files.Count) {throw 'No session-*.json reports in the selected folder.'}
function Percentile([double[]]$Values, [double]$Ratio) {
  if (!$Values.Count) {return $null}
  $sorted = @($Values | Sort-Object)
  return [Math]::Round($sorted[[int][Math]::Ceiling($Ratio * $sorted.Count) - 1], 3)
}
function Sum-Seconds([object[]]$Rows) {
  return [Math]::Round([double](($Rows | Measure-Object -Property seconds -Sum).Sum), 1)
}
function Get-ReceiveGaps([object[]]$Rows) {
  # Age at poll time cannot substitute for the intervals between packets.
  # Pool raw intervals, never percentiles. Older/overflow windows retain
  # their individual p95/max but cannot produce a complete pooled p95.
  $values = [System.Collections.Generic.List[double]]::new()
  $missing = 0
  $worst = $null
  $maximum = $null
  foreach ($row in $Rows) {
    $gap = $row.ms.gap
    if ($null -ne $gap.p95 -and ($null -eq $worst -or $gap.p95 -gt $worst)) { $worst = $gap.p95 }
    if ($null -ne $gap.max -and ($null -eq $maximum -or $gap.max -gt $maximum)) { $maximum = $gap.max }
    if ($null -eq $row.receiveGapsMs -or $row.receiveGapsMs.Count -ne [int]$gap.count) {
      $missing++
      continue
    }
    $values.AddRange([double[]]$row.receiveGapsMs)
  }
  $p95 = $null
  if (!$missing -and $values.Count) {
    $values.Sort()
    $p95 = $values[[int][Math]::Ceiling(0.95 * $values.Count) - 1]
  }
  return @{p95=$p95;count=$values.Count;missing=$missing;worst=$worst;maximum=$maximum}
}
$results = @(
  foreach ($file in $files) {
    $report = Get-Content -LiteralPath $file.FullName -Raw -Encoding UTF8 | ConvertFrom-Json
    if (!$report.build -or !$report.hz) {throw "Not a Session export: $($file.Name)"}
    $long = $null -ne $report.benchLog
    $rows = if ($long) {@($report.benchLog)} else {@($report.historySeconds)}
    if (!$rows.Count) {throw "No measured segments: $($file.Name)"}
    $rows = @($rows | Where-Object {$_.seconds -gt 0} | Sort-Object at)
    foreach ($group in @($rows | Group-Object -Property session, mode, map, quality)) {
      $all = @($group.Group)
      $active = @($all | Where-Object {$_.phase -eq 'practice' -and $_.visible -and !$_.paused})
      $rosterEight = @($active | Where-Object {$_.players -eq 8})
      $knownOnline = @($active | Where-Object {
        $null -ne $_.onlinePlayers -and $null -ne $_.onlineMin -and
        $null -ne $_.socketOpen -and $null -ne $_.socketContinuous
      })
      $eight = @($knownOnline | Where-Object {
        $_.players -eq 8 -and $_.onlinePlayers -eq 8 -and $_.onlineMin -eq 8 -and
        $_.socketOpen -eq $true -and $_.socketContinuous -eq $true
      })
      $knownDisconnect = @($knownOnline | Where-Object {
        $_.players -eq 8 -and ($_.onlinePlayers -lt 8 -or $_.onlineMin -lt 8 -or
        $_.socketOpen -ne $true -or $_.socketContinuous -ne $true)
      })
      $allGap = Get-ReceiveGaps $active
      $server = @($eight | Where-Object {$null -ne $_.server})
      $gap = Get-ReceiveGaps $eight
      $sample = $all[0]
      [ordered]@{
        report = $file.Name
        build = $report.build
        playerSlot = $report.me
        host = [bool]$sample.host
        fullBench = $long
        renderer = $report.renderer
        viewport = $report.viewport
        renderScale = $report.scale
        fpsLimit = $report.fpsLimit
        session = $sample.session
        mode = $sample.mode
        map = $sample.map
        quality = $sample.quality
        secondsMeasured = Sum-Seconds $all
        secondsVisibleInBattle = Sum-Seconds $active
        onlineEvidence = if ($knownOnline.Count -eq 0) {'roster-only'} elseif ($knownOnline.Count -lt $active.Count) {'mixed'} else {'online-sampled'}
        secondsVisibleInBattleRosterEight = Sum-Seconds $rosterEight
        secondsVisibleInBattleWithKnownDisconnect = Sum-Seconds $knownDisconnect
        secondsVisibleInBattleWithEight = Sum-Seconds $eight
        fpsMedianInEightPlayerWindows = Percentile @($eight | ForEach-Object {$_.fps}) 0.5
        fpsP05InEightPlayerWindows = Percentile @($eight | ForEach-Object {$_.fps}) 0.05
        receiveGapP95InMs = $gap.p95
        receiveGapP95AllVisibleBattleInMs = $allGap.p95
        receiveGapSamples = $gap.count
        receiveGapIncompleteWindows = $gap.missing
        receiveGapWorstWindowP95InMs = $gap.worst
        receiveGapMaxInMs = $gap.maximum
        lastPacketAgeP95InMs = Percentile @($eight | Where-Object {$null -ne $_.activeGapMs} | ForEach-Object {$_.activeGapMs}) 0.95
        lastPacketAgeMaxAllVisibleBattleInMs = Percentile @($active | Where-Object {$null -ne $_.activeGapMs} | ForEach-Object {$_.activeGapMs}) 1
        hostTickIntervalMaxInMs = Percentile @($server | Where-Object {$null -ne $_.server.tick_interval_max_us} | ForEach-Object {$_.server.tick_interval_max_us / 1000}) 1
        hostTickLateMaxInMs = Percentile @($server | Where-Object {$null -ne $_.server.tick_late_max_us} | ForEach-Object {$_.server.tick_late_max_us / 1000}) 1
        hostP95MedianInMs = Percentile @($server | ForEach-Object {$_.server.tick_p95_us / 1000}) 0.5
        hostP99WorstWindowInMs = Percentile @($server | ForEach-Object {$_.server.tick_p99_us / 1000}) 1
        windowsWithHostDiagnostics = $server.Count
        resumeCounterStart = $all[0].resumes
        resumeCounterEnd = $all[-1].resumes
      }
    }
  }
)
ConvertTo-Json -InputObject $results -Depth 6
