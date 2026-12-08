# Bug-hunt: Python 3.10.5 / 64 Hz

Branch: python-3.10.5-review. Main is the repository's default branch; the fix/upgrade-playtest branch was merged into main as PR #1 before this review. No master branch exists. This review is isolated from main.

| # | Finding | Change / verification |
|---|---|---|
| 1 | Projectile interpolation used negative elapsed time; spawn coordinates could also be from an earlier simulation step than the snapshot timestamp. | Use live coordinates when serializing fresh projectiles and clamp client elapsed to zero. Immediate local aim uses the rendered player. Server and client regression tests. Radial attacks intentionally emit in all directions. |
| 2 | Prior subtick change failed the talents browser job. | Remove subtick; one fixed 64 Hz simulation step per loop with 32 Hz snapshots by default. No catch-up batches; overload is observable. |
| 3 | No connected players could allow network deltas to accumulate; backpressure dropped deltas for individual clients; query buffers and pools retained references. | Clear unsent deltas without recipients, disconnect and reseed slow clients, release query buffers and cap pools. Overrun and slow-client counters. Full long-duration soak still needed. |
| 4 | Reward state could become stale across lobby/rejoin; modal stacking and input focus could hide the panel. | C and button request authoritative cards_state, explicit close, visible empty state, lobby reset, prioritised panel; test click/hotkey and shop purchase in a browser. |
| 5 | Revive left bleed and revision data stale; HUD depended on render-loop success. | Clear revive state, update downed panel from each snapshot, clear on lobby and revival. |
| 6 | Boss HUD was render-loop dependent. | Exclude dead/zero-HP bosses from snapshot; live boss health quantizes to at least 1; rebuild boss bars from current authoritative enemy set. |
| 7 | Wave difficulty tracked historical maximum player count. | Recalculate active roster at each wave, four selectable difficulty multipliers, scaled concurrent enemy cap. Preliminary balance; no full eight-class/36-wave balancing claim. |
| 8 | Entities had duplicated slots. | EntityBase, LivingEntity and MovingEntity; retain compact slots and existing concrete classes. |
| 9 | Physics already normalizes diagonals and uses a scalar speed. | Use actual canvas bounds for equal world-to-screen scale and fix input scheduling; verify equal cardinal displacement. Perception needs playtest, not an arbitrary Y-axis speed boost. |

## Python compatibility
Target exactly 3.10.5 in CI; no pip dependencies. Runtime imports are audited against sys.stdlib_module_names and compiled with the 3.10 grammar. The browser regression uses the installed Chrome/Chromium binary via CDP and Python stdlib. Historical 30 Hz fixed-count tests remain separate; the new regression suite runs at 64 Hz. Existing optional Playwright evidence files are not used by the new branch's CI.

## Validation
See GitHub Actions for results. No real local browser or long-session measurements are asserted here. For a full stress review, compare /status counters, p95/p99 tick duration, active entity counts and memory during a 30+ minute run; budget is 15.625 ms per tick. Snapshot rate is 32 Hz by default to preserve bandwidth. 
