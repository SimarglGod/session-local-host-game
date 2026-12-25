# Beta 4 — live break, shop and currency

The five-player field test identified the old static quota, freeze, and
unclaimed package problem. This implementation changes authoritative behavior,
not only the page's appearance.

## Continuous field

The exact server phase labels remain `practice`, `shop`, `countdown`,
`reward`, and `vote`. The current campaign's break phases use the same
64 Hz step as combat: valid input, movement, attacks, reload, cooldowns,
healing, agents, class construction, projectile/effect expiry and snapshots.
Wave deployment and completion are disabled during a break. The countdown's
last tick is fully simulated before the next wave's initial deployment.

Old wave-only transient effects are retired exactly once when entering
the break. Friendly projectiles remain live and abilities created in the
break retain their expiry and identity at the start of battle. Per-wave
passives reset at the next deployment. Historical explicit offline
calibration retains the old frozen schedule.

## Decision and transaction rules

The shop tab can be opened anytime. Buying and transfers are accepted
server-side **only during shop phase**, at the original prices 150/300/500
(discounts still apply). This interprets the earlier approved between-wave
shop as the purchase window; the tab itself is always available in the UI.
A player cannot submit a second package purchase while an offer is pending.

A purchased package keeps its exact offer ID and choices after the shop
closes, on reconnect, and during the following waves. It has no deadline,
and may be chosen during live simulation. Readiness is permitted while a
paid package is open. Later free rewards queue behind it and are drawn
only after the earlier choice. Wave and legendary free offers retain their
existing 45-second timeout (now real simulation time), and project votes
retain a 20-second timeout. The last campaign reward is finalized before
the result, as before.

## Economy

No fixed award on wave entry or completion. Scheduled enemies award
shared base kill currency only when the authoritative damage path records
an enemy defeat attributed to a player. A scheduled enemy costs one base
coin at authored weight up to 160 (cost up to 1.6), otherwise two;
the ranged UFO, siege Dbrat and phasing Phantom (cost 1.7) are complex threats,
bosses award their legendary choice and no scheduled coin weight.
Temporary children, copies, summons and split pieces have zero weight.
Self-destruction, expiration and defeat of a controlled ally are not
player kills and pay nothing. Each dead entity ID is accounted exactly
once per wave.

Every player, including the downed, support and disconnected reserved
slots, receives the same deterministic personal share. A fractional
remainder carries across ticks and waves. The share is not linked to
wallet balance, clear time, HP or DPS. A fixed party-size factor offsets
the larger authored group and a stage factor moderates income at the
much larger late-wave populations. Difficulty adjusts for the existing
population multipliers. The current rate per base coin, in ten-thousandths
of a personal coin, is:

```
party = [190,117,91,76,66,60,55,51][party_size - 1]
difficulty = [500,100,90,80][difficulty_index]
stage = (wave - 1) / 4
rate = max(1, floor(party * difficulty * 100 / (100 + 40 * stage)))
```

The existing wire fields `run.budget` and `run.credited` mean projected
maximum from the initial roster and actual kill-earned currency,
respectively. No end-of-wave adjustment pays any difference. A project's
explicit one-time funding bonus remains an authored project benefit, not
a static wave subsidy. The first three ordinary waves should yield about
one medium package in a typical normal party with successful kills,
and the higher end of the campaign should allow roughly one premium
package per ordinary wave. These are calibration targets; the maximum
projection is not a promise of live earned income. Enemy self-destruction
and the natural loss rate reduce actual rewards. Human playtest balance
remains decisive.

## Verification

Rust progression regression now exercises actual command input, movement,
primary/alternate fire, the active break clock and delayed deployment;
exact paid offer identity and one-time debit across countdown and battle;
subsequent rewards queued behind the bought offer; temporary agent cast
in a break surviving into battle; authoritative lethal enemy impact,
shared credit, child/no-kill exclusions, and repeat accounting idempotency.
The legacy synthetic progression route credits fixture deaths through
the same event-based accounting and checks actual projected maximum.
The roster survey writes `campaign-income-beta4.json` when
`FINISH_EVIDENCE` is set; run this against the integrated roster.

### Integrated calibration witness

With the final Beta 4 opening swarm weighting and current currency curves together,
the deterministic roster's projected maximum is:

| Normal party | Waves 1–3, before teacher I | Wave 35 |
|---:|---:|---:|
| 1 | 345 | 813 |
| 2 | 323 | 811 |
| 3 | 326 | 809 |
| 4 | 324 | 810 |
| 5 | 323 | 797 |
| 6 | 325 | 803 |
| 7 | 325 | 803 |
| 8 | 325 | 802 |

All 32 combinations of difficulty and party size are in
`campaign-income-projected.json`. This instrumented plan-only probe is
not a played currency survey: actual income requires observed hostile
player kills, and self-destruction/escape must not be paid. The five-user
Normal opening target permits one medium package if roughly 93% of the
projected value is actually earned; the late target permits a premium
package plus limited surplus. The final build must retain the curve
bounds in the integrated Rust regression.

A separate actual Linux server WebSocket controller, on Campus Easy
as solo Context, completed waves 1 and 2 using only ordinary input and
transactions. It observed live kill credits during each fight, 57 in
wave 1 and 114 in wave 2. The wallet was unchanged while walking and
casting LMB during each shop. Movement was 39.375 world units in both
witnesses, and the authoritative primary cooldown advanced. The player
paid 150 from its earned 171 coins; the paid offer ID 147 with its same
three cards persisted through the countdown and was selected in the third
battle, leaving 21 coins. No scenario, grant, HP edit, or synthetic
reward was used. See `campaign-income-live-easy.json` and the focused
entry-point test `tests/finish-beta4-economy-live.cjs`. This is a bot
witness of actual protocol/clock/transaction behavior, not a human
balance or physical LAN acceptance. The receipt names the exact copied
Linux server executable by SHA-256; it is not necessarily the eventual
final Windows source/build.
