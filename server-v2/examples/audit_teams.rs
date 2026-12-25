//! Executable campaign survey uses only real commands and intermission choices.
mod audit_route;
use serde_json::{Value, json};
use session_server::game::{Command, Game, HZ};
use std::collections::{BTreeMap, BTreeSet};
// Opt-in evidence only: stream actual authoritative campaign snapshots to
// disk at four samples per simulated second, plus the terminal battle state.
struct BossReplay {
    dir: std::path::PathBuf,
    streams: BTreeMap<u32, std::io::BufWriter<std::fs::File>>,
    terminal: BTreeSet<u32>,
}
impl BossReplay {
    fn open() -> Option<Self> {
        std::env::var_os("SESSION_AUDIT_BOSS_REPLAY_DIR").map(|dir| {
            let dir = std::path::PathBuf::from(dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self {
                dir,
                streams: BTreeMap::new(),
                terminal: BTreeSet::new(),
            }
        })
    }

    fn sample(&mut self, g: &Game, wave: u32) {
        use std::io::Write;
        if g.wave != wave || wave % 4 != 0 || wave == 0 || wave > 36 {
            return;
        }
        let terminal = matches!(g.phase, "reward" | "shop" | "won" | "lost");
        if terminal {
            if !self.terminal.insert(wave) {
                return;
            }
        } else if g.phase != "practice" || g.tick % 16 != 0 {
            return;
        }
        let stream = self.streams.entry(wave).or_insert_with(|| {
            let mut file = std::io::BufWriter::new(
                std::fs::File::create(self.dir.join(format!("wave-{wave:02}.ndjson"))).unwrap(),
            );
            serde_json::to_writer(&mut file, &g.welcome(1)).unwrap();
            file.write_all(b"\n").unwrap();
            file
        });
        serde_json::to_writer(&mut *stream, &g.snapshot()).unwrap();
        stream.write_all(b"\n").unwrap();
        if terminal {
            stream.flush().unwrap();
        }
    }
}

const PARTY: [&str; 8] = [
    "context",
    "spammer",
    "compiler",
    "autocomplete",
    "orchestrator",
    "deployer",
    "pusher",
    "patcher",
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Policy {
    Baseline,
    TwinLane,
    TwinCleanup,
    TwinScreen,
    Balanced,
    Budgeted,
    Defensive,
    Unfocused,
    WithoutInfiniteCompiler,
    WithoutArmyVolley,
}
impl Policy {
    fn parse(name: &str) -> Self {
        match name {
            "baseline" => Self::Baseline,
            "twin-lane" => Self::TwinLane,
            "twin-cleanup" => Self::TwinCleanup,
            "twin-screen" => Self::TwinScreen,
            "balanced" => Self::Balanced,
            "budgeted" => Self::Budgeted,
            "defensive" => Self::Defensive,
            "unfocused" => Self::Unfocused,
            "without-infinite-compiler" => Self::WithoutInfiniteCompiler,
            "without-army-volley" => Self::WithoutArmyVolley,
            _ => panic!("unknown audit policy: {name}"),
        }
    }

    fn twin_radius(self, wave: u32, active: usize, remaining: u32) -> Option<f32> {
        match self {
            Self::TwinLane => Some(340.),
            // Preserve the baseline opening and boss tactics. Use a deeper
            // lane sweep only when all remaining ordinary enemies are live.
            Self::TwinCleanup
                if wave % 4 != 0 && active > 0 && active as u32 == remaining && active <= 60 =>
            {
                Some(900.)
            }
            _ => None,
        }
    }

    fn avoids(self, key: &str) -> bool {
        self == Self::WithoutInfiniteCompiler && key == "compiler.boss.001"
            || self == Self::WithoutArmyVolley && army_volley(key)
    }
}

fn army_volley(key: &str) -> bool {
    matches!(
        key,
        "orchestrator.wave.013" | "orchestrator.wave.020" | "orchestrator.wave.041"
    )
}

#[test]
fn denying_army_volley_cards_uses_other_real_offers_when_available() {
    let list = [
        json!("orchestrator.wave.013"),
        json!("orchestrator.wave.020"),
        json!("orchestrator.wave.041"),
        json!("orchestrator.wave.080"),
    ];
    let score = |key: &str| if army_volley(key) { 2 } else { 1 };
    assert!(army_volley(choose(&list, Policy::Baseline, score)));
    assert_eq!(
        choose(&list, Policy::WithoutArmyVolley, score),
        "orchestrator.wave.080"
    );
    assert!(army_volley(choose(
        &list[..3],
        Policy::WithoutArmyVolley,
        score
    )));
}

fn choose<'a>(cards: &'a [Value], policy: Policy, score: impl Fn(&str) -> u32) -> &'a str {
    let ids = || cards.iter().map(|k| k.as_str().unwrap());
    if policy == Policy::Unfocused {
        return ids().next().unwrap();
    }
    ids()
        .filter(|&key| !policy.avoids(key))
        .max_by_key(|key| score(key))
        // No artificial grant or skipped reward: use a real offer if all
        // permitted options were excluded (and record that outcome).
        .or_else(|| ids().max_by_key(|key| score(key)))
        .unwrap()
}

fn hp_goal(policy: Policy, wave: u32) -> u64 {
    match policy {
        Policy::Balanced | Policy::Budgeted => 100 + 90 * u64::from(wave),
        Policy::Defensive => 100 + 140 * u64::from(wave),
        _ => 400,
    }
}

fn support_role(role: &str) -> bool {
    matches!(role, "context" | "orchestrator" | "deployer" | "patcher")
}

fn build_priority(policy: Policy, key: &str, role: &str, hp: u64, wave: u32) -> Option<u32> {
    if !matches!(
        policy,
        Policy::Balanced | Policy::Budgeted | Policy::Defensive
    ) {
        return None;
    }
    let defensive = policy == Policy::Defensive;
    let low = hp < hp_goal(policy, wave);
    let n = key.rsplit('.').next().unwrap().parse::<u32>().unwrap();
    if key.starts_with("common.shop.") {
        return Some(match n {
            5..=8 if low => 160 + n,
            9..=16 if defensive || low => 130 + n,
            33..=44 if support_role(role) || defensive => 105 + n / 4,
            1..=4 | 21..=24 if !defensive => 100 + n,
            25..=32 if support_role(role) => 105 + n / 4,
            5..=8 => 95 + n,
            _ => 80 + n / 4,
        });
    }
    let score = match key {
        "common.wave.020" | "common.wave.014" if low => 160,
        "common.boss.003" | "common.boss.014" if low => 160,
        "common.boss.001" | "common.boss.007" | "common.boss.009" if defensive => 150,
        "common.wave.012" | "common.wave.013" | "common.wave.019" if defensive => 145,
        "common.boss.011" | "common.boss.012" | "common.boss.010" if defensive => 145,
        "context.wave.047"
        | "context.wave.048"
        | "context.wave.049"
        | "context.wave.050"
        | "context.wave.051"
        | "context.wave.052"
        | "context.wave.053"
        | "orchestrator.wave.022"
        | "orchestrator.wave.023"
        | "orchestrator.wave.026"
        | "orchestrator.wave.028"
        | "orchestrator.wave.031"
        | "orchestrator.wave.034"
        | "deployer.wave.003"
        | "deployer.wave.004"
        | "deployer.wave.005"
        | "patcher.wave.014"
        | "patcher.wave.015"
        | "patcher.wave.016" => 135,
        "common.wave.011" | "common.wave.021" => 30,
        "common.boss.005" | "common.boss.013" if defensive => 60,
        "common.boss.005" | "common.boss.013" => 120,
        _ if key.starts_with(role) => 100,
        _ => 90,
    };
    Some(score)
}

fn shop_focus(policy: Policy, role: &str, hp: u64, wave: u32, tx: u64) -> &'static str {
    match policy {
        Policy::Unfocused => "any",
        Policy::Defensive => "defense",
        Policy::Budgeted if wave <= 3 && hp < 250 => "defense",
        Policy::Budgeted if wave <= 3 => "attack",
        Policy::Budgeted if hp < hp_goal(policy, wave) && tx % 2 == 0 => "defense",
        Policy::Budgeted if support_role(role) && tx % 3 == 2 => "special",
        Policy::Budgeted => "attack",
        Policy::Balanced if hp < hp_goal(policy, wave) => "defense",
        Policy::Balanced if tx % 3 == 2 || support_role(role) => "special",
        Policy::Balanced => "attack",
        _ if hp < 400 => "defense",
        _ => "attack",
    }
}

fn shop_price(policy: Policy, wave: u32, wallet: u64) -> Option<u32> {
    let desired = if policy == Policy::Budgeted {
        match wave {
            1..=4 => 150,
            5..=12 => 300,
            _ => 500,
        }
    } else {
        150
    };
    (wallet >= u64::from(desired)).then_some(desired)
}

#[test]
fn build_policies_use_real_offers_and_declared_shop_focus() {
    let offered = [
        json!("common.wave.021"),
        json!("common.wave.020"),
        json!("context.wave.050"),
    ];
    let choice = |p| {
        choose(&offered, p, |k| {
            build_priority(p, k, "context", 100, 20).unwrap_or(0)
        })
    };
    assert_eq!(choice(Policy::Balanced), "common.wave.020");
    assert_eq!(choice(Policy::Defensive), "common.wave.020");
    assert_eq!(choice(Policy::Unfocused), "common.wave.021");
    assert_eq!(shop_price(Policy::Budgeted, 5, 150), None);
    assert_eq!(shop_price(Policy::Budgeted, 6, 300), Some(300));
    assert_eq!(shop_price(Policy::Budgeted, 13, 500), Some(500));
    assert_eq!(
        shop_focus(Policy::Balanced, "spammer", 1000, 20, 0),
        "defense"
    );
    assert_eq!(
        shop_focus(Policy::Balanced, "context", 2500, 20, 0),
        "special"
    );
    assert_eq!(
        shop_focus(Policy::Baseline, "spammer", 400, 20, 0),
        "attack"
    );
}

fn lane_target(foes: &[Value], goal: (f32, f32), midpoint: f32) -> Option<(f32, f32)> {
    let (x, y) = goal;
    foes.iter()
        .map(point)
        .filter(|&(e, _)| (e < midpoint) == (x < midpoint))
        .min_by(|a, b| {
            (a.0 - x)
                .hypot(a.1 - y)
                .total_cmp(&(b.0 - x).hypot(b.1 - y))
        })
}

fn screen_target(foes: &[Value], goal: (f32, f32), midpoint: f32) -> Option<(f32, f32)> {
    // Prioritize an actual UFO in our lane, whose projectile is the dominant
    // recorded base damage. Fall back to the nearest other lane threat.
    foes.iter()
        .filter(|e| (point(e).0 < midpoint) == (goal.0 < midpoint))
        .min_by(|a, b| {
            let priority = |e: &Value| {
                let (x, y) = point(e);
                let d = (x - goal.0).hypot(y - goal.1);
                (if e["art"] == "ufo" { 0. } else { 500. }) + d
            };
            priority(a).total_cmp(&priority(b))
        })
        .map(point)
}

fn screen_point(goal: (f32, f32), target: (f32, f32)) -> (f32, f32) {
    // Move between the objective and threat using the normal input path.
    // Never aim from the opposite side of the objective into its own cover.
    let dx = target.0 - goal.0;
    let dy = target.1 - goal.1;
    let d = dx.hypot(dy).max(1.);
    let reach = (d * 0.65).min(210.);
    (goal.0 + dx * reach / d, goal.1 + dy * reach / d)
}

#[test]
fn twin_screen_prioritizes_own_lane_projectiles_and_never_overshoots() {
    let foes = [
        json!({"art":"debris","x":100,"y":100}),
        json!({"art":"ufo","x":225,"y":100}),
        json!({"art":"ufo","x":510,"y":100}),
    ];
    let goal = (50., 100.);
    let target = screen_target(&foes, goal, 400.).unwrap();
    assert_eq!(target, (225., 100.));
    let screen = screen_point(goal, target);
    assert!(screen.0 > goal.0 && screen.0 < target.0);
    assert_eq!(screen_point(goal, (1000., 100.)), (260., 100.));
    assert_eq!(screen_target(&foes, (500., 100.), 400.), Some((510., 100.)));
}

#[test]
fn audit_policies_change_only_the_declared_choices() {
    let cards = json!(["compiler.wave.001", "compiler.boss.001"]);
    let score = |k: &str| if k == "compiler.boss.001" { 100 } else { 1 };
    let list = cards.as_array().unwrap();
    assert_eq!(choose(list, Policy::Baseline, score), "compiler.boss.001");
    assert_eq!(choose(list, Policy::TwinLane, score), "compiler.boss.001");
    assert_eq!(
        choose(list, Policy::TwinCleanup, score),
        "compiler.boss.001"
    );
    assert_eq!(Policy::TwinCleanup.twin_radius(5, 30, 50), None);
    assert_eq!(Policy::TwinCleanup.twin_radius(5, 30, 30), Some(900.));
    assert_eq!(Policy::TwinCleanup.twin_radius(4, 1, 1), None);
    assert_eq!(Policy::TwinLane.twin_radius(5, 30, 30), Some(340.));
    assert_eq!(
        choose(list, Policy::WithoutInfiniteCompiler, score),
        "compiler.wave.001"
    );
    assert_eq!(
        choose(&list[1..], Policy::WithoutInfiniteCompiler, score),
        "compiler.boss.001"
    );
    let foes = json!([{"x":175,"y":0},{"x":302,"y":1},{"x":90,"y":0}]);
    let foes = foes.as_array().unwrap();
    assert_eq!(lane_target(foes, (100., 0.), 200.), Some((90., 0.)));
    assert_eq!(lane_target(foes, (300., 0.), 200.), Some((302., 1.)));
}

fn point(e: &Value) -> (f32, f32) {
    (
        e["x"].as_f64().unwrap() as f32,
        e["y"].as_f64().unwrap() as f32,
    )
}

#[derive(Default)]
struct ExamAudit {
    boss: Option<u64>,
    first_seen: u64,
    last_seen: u64,
    previous_id: u64,
    killed_at: Option<u64>,
    damage: BTreeMap<u64, [f64; 2]>,
}
impl ExamAudit {
    fn sample(&mut self, snapshot: &Value) {
        let tick = snapshot["tick"].as_u64().unwrap();
        if self.boss.is_none() {
            self.boss = snapshot["enemies"]
                .as_array()
                .unwrap()
                .iter()
                .find(|e| e["art"] == "chistoe_zlo")
                .and_then(|e| e["id"].as_u64());
            if self.boss.is_some() {
                self.first_seen = tick;
            }
        }
        let Some(boss) = self.boss else { return };
        self.last_seen = tick;
        for event in snapshot["events"].as_array().unwrap() {
            let id = event["id"].as_u64().unwrap();
            if id <= self.previous_id {
                continue;
            }
            self.previous_id = id;
            if event["target"].as_u64() != Some(boss) {
                continue;
            }
            let hit_at = event["tick"].as_u64().unwrap();
            if event["kind"] == "enemy_defeated" {
                self.killed_at = Some(hit_at);
            } else if event["kind"] == "enemy_hit" {
                let values = self
                    .damage
                    .entry(event["actor"].as_u64().unwrap())
                    .or_default();
                let amount = event["amount"].as_f64().unwrap();
                values[0] += amount;
                if hit_at.saturating_sub(self.first_seen) < 3 * HZ as u64 {
                    values[1] += amount;
                }
            }
        }
    }
    fn result(&self, party: &[&str]) -> Option<Value> {
        let boss = self.boss?;
        let ticks = self
            .killed_at
            .unwrap_or(self.last_seen)
            .saturating_sub(self.first_seen);
        let seconds = ticks as f64 / HZ as f64;
        let damage: Vec<_> = self
            .damage
            .iter()
            .map(|(&id, &[total, opening])| {
                let class = id.checked_sub(1).and_then(|i| party.get(i as usize));
                json!({"actor":id,"class":class,"credited_damage":total,"first_3s":opening,
                "damage_per_second":(seconds>0.).then(|| total/seconds)})
            })
            .collect();
        Some(
            json!({"boss":boss,"first_seen":self.first_seen,"killed_at":self.killed_at,
            "last_seen":self.last_seen,"seconds_from_first_seen":seconds,"by_owner":damage}),
        )
    }
}

#[derive(Default)]
struct ObjectiveTrace {
    actors: BTreeMap<u64, String>,
    previous_id: u64,
    hits: Vec<Value>,
    samples: Vec<Value>,
    player_damage: BTreeMap<(u64, u64, String), (u64, f64)>,
    downs: Vec<Value>,
    trace_players: bool,
}
impl ObjectiveTrace {
    fn sample(&mut self, snapshot: &Value, mut objective_hits: Vec<Value>) {
        let wave = snapshot["wave"].as_u64().unwrap();
        let tick = snapshot["tick"].as_u64().unwrap();
        for row in snapshot["enemies"].as_array().into_iter().flatten() {
            if let (Some(id), Some(art)) = (row["id"].as_u64(), row["art"].as_str()) {
                self.actors.insert(id, art.into());
            }
        }
        for (collection, owner, label) in [
            ("bullets", "owner", "projectile"),
            ("threats", "source", "threat"),
        ] {
            for row in snapshot[collection].as_array().into_iter().flatten() {
                if collection == "bullets" && row["kind"] != "hostile" {
                    continue;
                }
                if let Some(id) = row["id"].as_u64() {
                    let source = row[owner].as_u64().and_then(|id| self.actors.get(&id));
                    let name =
                        source.map_or_else(|| label.to_string(), |name| format!("{label}:{name}"));
                    if !self.actors.contains_key(&id) || source.is_some() {
                        self.actors.insert(id, name);
                    }
                }
            }
        }
        for event in snapshot["events"].as_array().into_iter().flatten() {
            let id = event["id"].as_u64().unwrap();
            if id <= self.previous_id {
                continue;
            }
            self.previous_id = id;
            let source = event["actor"].as_u64().and_then(|id| self.actors.get(&id));
            if self.trace_players && event["target"].as_u64().is_some_and(|p| p <= 8) {
                if event["kind"] == "player_hit" {
                    let row = self
                        .player_damage
                        .entry((
                            wave,
                            event["target"].as_u64().unwrap(),
                            source.cloned().unwrap_or_else(|| "unknown".into()),
                        ))
                        .or_default();
                    row.0 += 1;
                    row.1 += event["amount"].as_f64().unwrap_or_default();
                }
                if event["kind"] == "down" {
                    self.downs.push(
                        json!({"tick":event["tick"],"wave_at_sample":wave,"player":event["target"],
                        "actor":event["actor"],"source":source}),
                    );
                }
            }
        }
        let mut damaged = false;
        for mut hit in objective_hits.drain(..) {
            if hit["amount"].as_f64().unwrap_or_default() <= 0. {
                continue;
            }
            damaged = true;
            hit["wave_at_sample"] = json!(wave);
            self.hits.push(hit);
        }
        if damaged || tick % (4 * HZ as u64) == 0 || snapshot["phase"] == "lost" {
            let goals: Vec<_> = snapshot["objectives"].as_array().into_iter().flatten()
                .filter(|o| o["critical"] == true).map(|o| {
                    let (x,y) = point(o);
                    let near = |row: &&Value| {
                        if row["hp"].as_f64().unwrap_or_default()<=0. {return false;}
                        let (u,v)=point(row);
                        (x-u).hypot(y-v)<=300.
                    };
                    let players: Vec<_> = snapshot["players"].as_array().into_iter().flatten().filter(near)
                        .map(|r| r["id"].clone()).collect();
                    let hostiles=snapshot["enemies"].as_array().into_iter().flatten().filter(near).count();
                    json!({"id":o["id"],"hp":o["hp"],"point":[x,y],"players_r300":players,"enemies_r300":hostiles})
                }).collect();
            self.samples
                .push(json!({"tick":tick,"wave":wave,"phase":snapshot["phase"],"goals":goals}));
        }
    }
}

#[derive(Default)]
struct SourceDamage {
    hits: u64,
    lost_hp: f64,
    absorbed: f64,
    largest_raw: f64,
    largest_hp: f64,
    executors: BTreeSet<u64>,
}

impl SourceDamage {
    fn record(&mut self, hp: f64, shield: f64, raw: f64, executor: u64) {
        self.hits += 1;
        self.lost_hp += hp;
        self.absorbed += shield;
        self.largest_raw = self.largest_raw.max(raw);
        self.largest_hp = self.largest_hp.max(hp);
        self.executors.insert(executor);
    }
}

#[derive(Default)]
struct ExamWindow {
    damage: SourceDamage,
    raw_sum: f64,
    modified_sum: f64,
    armor_sum: f64,
}

#[derive(Default)]
struct ExamTrace {
    boss: Option<u64>,
    opening_hp: Option<f64>,
    opened_at: Option<u64>,
    windows: BTreeMap<(u64, u64, String), ExamWindow>,
    casts: Vec<Value>,
    drops: u64,
    damage: BTreeMap<(u64, String), SourceDamage>,
    building_executors: BTreeMap<(u64, u64), u64>,
    building_damage: BTreeMap<(u64, Option<u64>), SourceDamage>,
    levels: Option<Value>,
    army_experience: Option<Value>,
    fixed_health: Option<Value>,
    mutation_intervention: Option<Value>,
    positive_mutation_offense: Option<Value>,
    condition_samples: Vec<Value>,
}

impl ExamTrace {
    fn start(&mut self, g: &mut Game, view: &Value) {
        if self.boss.is_some() {
            return;
        }
        let Some(boss) = view["enemies"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["art"] == "chistoe_zlo")
        else {
            return;
        };
        self.boss = boss["id"].as_u64();
        self.opening_hp = boss["hp"].as_f64();
        self.opened_at = Some(g.tick as u64);
        self.levels = Some(g.offline_talent_levels());
        if let Ok(value) = std::env::var("SESSION_AUDIT_EXAM_FIXED_HEALTH") {
            let ratio = value.parse::<u32>().expect("invalid fixed HP ratio");
            let applied = g
                .offline_exam_fixed_health(ratio)
                .expect("fixed HP must be applied at the untouched offline exam opening");
            assert_eq!(applied["boss"].as_u64(), self.boss);
            assert_eq!(applied["original_hp"].as_f64(), self.opening_hp);
            self.opening_hp = applied["candidate_hp"].as_f64();
            self.fixed_health = Some(applied);
        }
        let mode = std::env::var("SESSION_AUDIT_EXAM_ARMY_EXPERIENCE").ok();
        let mode = mode.as_deref().unwrap_or_else(|| {
            if std::env::var_os("SESSION_AUDIT_EXAM_DISABLE_ARMY_EXPERIENCE").is_some() {
                "disabled"
            } else {
                "natural"
            }
        });
        self.army_experience = g.offline_exam_army_experience(mode);
        if std::env::var_os("SESSION_AUDIT_EXAM_DISABLE_MUTATION_BROADENING").is_some() {
            self.mutation_intervention = Some(
                g.offline_exam_disable_mutation_broadening()
                    .expect("mutation control requires an offline exam opening"),
            );
        }
        if let Ok(mode) = std::env::var("SESSION_AUDIT_EXAM_POSITIVE_MUTATION_OFFENSE") {
            self.positive_mutation_offense = Some(
                g.offline_exam_positive_mutation_offense(&mode)
                    .expect("positive mutation control requires an untouched offline exam opening"),
            );
        }
        if let Some(sample) = g.offline_exam_conditions() {
            self.condition_samples.push(sample);
        }
        g.start_offline_combat_trace();
    }

    fn collect(&mut self, dropped: u64, rows: Vec<Value>) {
        self.drops += dropped;
        let Some(boss) = self.boss else { return };
        for row in rows {
            if row["kind"] == "offline_building" {
                self.building_executors.insert(
                    (
                        row["owner"].as_u64().unwrap(),
                        row["executor"].as_u64().unwrap(),
                    ),
                    row["profile"].as_u64().unwrap(),
                );
                continue;
            }
            if row["kind"] == "exam_cast" && row["actor"].as_u64() == Some(boss) {
                self.casts.push(row);
                continue;
            }
            if row["kind"] != "impact" || row["target"].as_u64() != Some(boss) {
                continue;
            }
            let hp = row["hp"].as_f64().unwrap();
            let shield = row["shield"].as_f64().unwrap();
            if hp + shield <= 0. {
                continue;
            }
            let owner = row["owner"].as_u64().unwrap();
            let executor = row["executor"].as_u64().unwrap();
            let attack = row["attack"].as_str().unwrap();
            let raw = row["raw"].as_f64().unwrap();
            if let Some((tick, start)) = row["tick"].as_u64().zip(self.opened_at) {
                let second = tick.saturating_sub(start) / u64::from(HZ);
                let window = self
                    .windows
                    .entry((second, owner, attack.to_owned()))
                    .or_default();
                window.damage.record(hp, shield, raw, executor);
                window.raw_sum += raw;
                window.modified_sum += row["modified"].as_f64().unwrap_or(raw);
                window.armor_sum += row["armor"].as_f64().unwrap_or_default();
            }
            self.damage
                .entry((owner, attack.to_owned()))
                .or_default()
                .record(hp, shield, raw, executor);
            if attack == "building" {
                let profile = self.building_executors.get(&(owner, executor)).copied();
                self.building_damage
                    .entry((owner, profile))
                    .or_default()
                    .record(hp, shield, raw, executor);
            }
        }
    }

    fn result(&self) -> Option<Value> {
        let boss = self.boss?;
        let damage: Vec<_> = self.damage.iter().map(|((owner,attack), d)| json!({
            "owner":owner,"attack":attack,"hits":d.hits,"lost_hp":d.lost_hp,
            "absorbed_shield":d.absorbed,"largest_raw":d.largest_raw,"largest_hp":d.largest_hp,
            "executor_ids":d.executors.len(),
        })).collect();
        let structures: Vec<_> = self.building_damage.iter().map(|((owner,profile), d)| json!({
            "owner":owner,"profile":profile,"hits":d.hits,"lost_hp":d.lost_hp,
            "absorbed_shield":d.absorbed,"largest_hp":d.largest_hp,"executor_ids":d.executors.len(),
        })).collect();
        let windows: Vec<_> = self
            .windows
            .iter()
            .map(|((second, owner, attack), w)| {
                json!({
                    "second":second,"owner":owner,"attack":attack,"hits":w.damage.hits,
                    "lost_hp":w.damage.lost_hp,"absorbed_shield":w.damage.absorbed,
                    "executors":w.damage.executors.len(),"raw_sum":w.raw_sum,
                    "modified_sum":w.modified_sum,"armor_sum":w.armor_sum,
                })
            })
            .collect();
        Some(json!({"boss":boss,"opening_sample_hp":self.opening_hp,
            "opening_tick":self.opened_at,"cast_events":self.casts,"per_second":windows,
            "army_experience":self.army_experience,
            "fixed_health":self.fixed_health,"mutation_intervention":self.mutation_intervention,
            "positive_mutation_offense":self.positive_mutation_offense,
            "condition_samples":self.condition_samples,
            "dropped_rows":self.drops,"talents":self.levels,"by_attack":damage,
            "building_by_profile":structures}))
    }
}

#[test]
fn exam_trace_separates_agent_and_plasma_and_counts_only_actual_losses() {
    let mut trace = ExamTrace {
        boss: Some(98),
        ..Default::default()
    };
    let impact = |kind, target, hp, shield, executor| {
        json!({"kind":"impact","owner":5,
        "attack":kind,"target":target,"hp":hp,"shield":shield,"raw":500., "executor":executor})
    };
    trace.collect(
        0,
        vec![
            impact("agent", 98, 55., 10., 11),
            impact("plasma", 98, 4., 0., 5),
            impact("agent", 97, 10., 0., 11),
            impact("agent", 98, 0., 0., 12),
        ],
    );
    trace.collect(
        0,
        vec![
            impact("agent", 98, 7., 0., 11),
            impact("agent", 98, 6., 0., 12),
        ],
    );
    let result = trace.result().unwrap();
    let rows = result["by_attack"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["lost_hp"], 68.);
    assert_eq!(rows[0]["absorbed_shield"], 10.);
    assert_eq!(rows[0]["executor_ids"], 2);
    assert_eq!(rows[0]["hits"], 3);
    assert_eq!(rows[1]["lost_hp"], 4.);
}

#[test]
fn exam_windows_report_authoritative_casts_hits_and_applied_damage() {
    let mut trace = ExamTrace {
        boss: Some(98),
        opened_at: Some(100),
        ..Default::default()
    };
    let hit = |tick, executor, hp| {
        json!({"kind":"impact","owner":5,"attack":"agent","target":98,"tick":tick,
        "hp":hp,"shield":0.,"raw":20.,"modified":45.,"armor":10.,"executor":executor})
    };
    trace.collect(
        0,
        vec![
            hit(100, 4, 41.),
            hit(163, 5, 41.),
            json!({"kind":"exam_cast","actor":98,"target":2,"tick":164}),
            json!({"kind":"exam_cast","actor":97,"target":9,"tick":165}),
            hit(164, 4, 33.),
        ],
    );
    let result = trace.result().unwrap();
    assert_eq!(result["cast_events"].as_array().unwrap().len(), 1);
    let rows = result["per_second"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["second"], 0);
    assert_eq!(rows[0]["hits"], 2);
    assert_eq!(rows[0]["executors"], 2);
    assert_eq!(rows[0]["raw_sum"], 40.);
    assert_eq!(rows[0]["modified_sum"], 90.);
    assert_eq!(rows[0]["armor_sum"], 20.);
    assert_eq!(rows[1]["second"], 1);
    assert_eq!(rows[1]["lost_hp"], 33.);
}

#[test]
fn exam_records_exact_building_profiles_without_guessing_an_unseen_executor() {
    let mut trace = ExamTrace {
        boss: Some(98),
        ..Default::default()
    };
    let def = |executor, profile| json!({"kind":"offline_building","executor":executor,"owner":6,"profile":profile});
    let impact = |executor, hp| {
        json!({"kind":"impact","owner":6,"attack":"building","target":98,
        "hp":hp,"shield":0.,"raw":500.,"executor":executor})
    };
    trace.collect(
        0,
        vec![
            def(11, 2),
            impact(11, 5.),
            def(12, 1),
            impact(12, 7.),
            impact(15, 9.),
        ],
    );
    trace.collect(0, vec![impact(11, 13.)]);
    let result = trace.result().unwrap();
    assert_eq!(result["by_attack"][0]["lost_hp"], 34.);
    let rows = result["building_by_profile"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    assert!(rows[0]["profile"].is_null());
    assert_eq!(rows[0]["lost_hp"], 9.);
    assert_eq!(rows[1]["profile"], 1);
    assert_eq!(rows[1]["lost_hp"], 7.);
    assert_eq!(rows[2]["profile"], 2);
    assert_eq!(rows[2]["lost_hp"], 18.);
    assert_eq!(rows[2]["executor_ids"], 1);
}

#[test]
fn exam_audit_counts_overlapping_snapshots_once() {
    let mut audit = ExamAudit::default();
    let hit = |id, tick, actor, target, amount| json!({"id":id,"tick":tick,"actor":actor,"target":target,"kind":"enemy_hit","amount":amount});
    let first = hit(9, 100, 1, 80, 10.);
    audit.sample(&json!({"tick":100,"enemies":[{"id":80,"art":"chistoe_zlo"}],"events":[first]}));
    audit.sample(
        &json!({"tick":120,"enemies":[{"id":80,"art":"chistoe_zlo"}],
        "events":[first,hit(10,110,1,81,999.),hit(11,120,2,80,7.)]}),
    );
    audit.sample(
        &json!({"tick":320,"enemies":[],"events":[hit(12,300,1,80,30.),
        {"id":13,"tick":310,"actor":1,"target":80,"kind":"enemy_defeated","amount":0.}]}),
    );
    let result = audit.result(&["context", "spammer"]).unwrap();
    assert_eq!(result["killed_at"], 310);
    assert_eq!(result["by_owner"][0]["credited_damage"].as_f64(), Some(40.));
    assert_eq!(result["by_owner"][0]["first_3s"].as_f64(), Some(10.));
    assert_eq!(result["by_owner"][1]["credited_damage"].as_f64(), Some(7.));
}

// A wall-clock sample of the authoritative step alone. The real audit still
// takes its usual snapshots and uses exactly the same commands and seeds.
fn step_distribution(mut nanos: Vec<u64>) -> Value {
    nanos.sort_unstable();
    let percentile =
        |p: usize| nanos[(nanos.len() * p).div_ceil(100).saturating_sub(1)] as f64 / 1000.;
    json!({
        "ticks":nanos.len(),
        "p50_us":percentile(50), "p95_us":percentile(95), "p99_us":percentile(99),
        "max_us":percentile(100),
        "over_64hz_budget":nanos.iter().filter(|&&n| n > 1_000_000_000 / HZ as u64).count(),
    })
}

#[test]
fn authoritative_profile_uses_nearest_rank_and_the_unrounded_tick_budget() {
    let v = step_distribution(vec![16_000_000, 15_625_001, 15_625_000, 1_000]);
    assert_eq!(v["ticks"], 4);
    assert_eq!(v["p50_us"], 15625.);
    assert_eq!(v["p95_us"], 16000.);
    assert_eq!(v["over_64hz_budget"], 2);
}

fn campaign(
    map: &str,
    party: &[&str],
    difficulty: u8,
    diagnostics: bool,
    detailed: bool,
    seed: u64,
    policy: Policy,
) -> Value {
    let size = party.len();
    let mut g = Game::default();
    g.set_offline_campaign_seed(seed).unwrap();
    let beta_rules = std::env::var("SESSION_AUDIT_BETA_RULES").as_deref() == Ok("1");
    let support_hunt = std::env::var("SESSION_AUDIT_SUPPORT_HUNT").as_deref() == Ok("1");
    g.set_offline_beta_rules(beta_rules).unwrap();
    let opening_period = std::env::var("SESSION_AUDIT_OPENING_PERIOD").map_or(HZ, |s| {
        s.parse().expect("invalid opening deployment period")
    });
    g.set_offline_opening_spawn_period(opening_period).unwrap();
    let party_count = std::env::var("SESSION_AUDIT_PARTY_COUNT").unwrap_or_default();
    g.set_offline_opening_party_count(matches!(party_count.as_str(), "1" | "all"))
        .unwrap();
    g.set_offline_party_count_all(party_count == "all").unwrap();
    let twin_solo_lane = std::env::var("SESSION_AUDIT_TWIN_SOLO_LANE").map_or(0, |v| {
        v.parse::<u8>().expect("invalid Twin solo lane variant")
    });
    g.set_offline_twin_solo_lane(twin_solo_lane).unwrap();
    for id in 1..=size as u32 {
        g.join(id).unwrap();
    }
    let config =
        serde_json::from_value(json!({"op":"configure","map":map,"mode":"campaign"})).unwrap();
    g.command(1, 1, config).unwrap();
    g.command(1, 1, Command::Difficulty { value: difficulty })
        .unwrap();
    for (i, &role) in party.iter().enumerate() {
        let id = i as u32 + 1;
        g.command(id, 1, Command::Select { class: role.into() })
            .unwrap();
        g.command(id, 1, Command::Ready { value: true }).unwrap();
    }
    g.command(1, 1, Command::Start).unwrap();
    assert_eq!(g.phase, "practice");
    let guard_variant = std::env::var("SESSION_AUDIT_GUARD_ROUTE")
        .map_or(0, |v| v.parse::<u32>().expect("invalid guard variant"));
    assert!(guard_variant <= 2);
    let routed_guard = guard_variant > 0 && map == "twin" && size >= 4;
    let solo_route = map == "twin"
        && size == 1
        && std::env::var("SESSION_AUDIT_SOLO_ROUTE").as_deref() == Ok("1");
    let boss_dodge = std::env::var("SESSION_AUDIT_BOSS_DODGE").as_deref() == Ok("1");
    let dodge_route = boss_dodge.then(|| {
        let welcome = g.welcome(1);
        let info = &welcome["maps"][map];
        let first = &info["devs"][0];
        let goal = (
            first[1].as_f64().unwrap() as f32,
            first[2].as_f64().unwrap() as f32,
        );
        audit_route::DefenseRoute::new(info, goal)
    });
    let route_map =
        (routed_guard || solo_route || beta_rules).then(|| g.welcome(1)["maps"][map].clone());
    let defense_routes = route_map.as_ref().map(|info| {
        let goals: Vec<_> = info["devs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| (v[1].as_f64().unwrap() as f32, v[2].as_f64().unwrap() as f32))
            .collect();
        goals
            .into_iter()
            .map(|goal| audit_route::DefenseRoute::new(info, goal))
            .collect::<Vec<_>>()
    });
    let mut pursuit: Vec<Option<((f32, f32), audit_route::DefenseRoute)>> =
        (0..size).map(|_| None).collect();
    let mut waves = vec![];
    let mut last_wave = 0;
    let mut start = 0;
    let mut seq = 0;
    let mut purchases = 0;
    let mut votes = 0;
    let mut choices = 0;
    let mut infinite_offers = 0;
    let (mut volley_offers, mut volley_choices) = (0, 0);
    let mut measured_steps: Option<BTreeMap<u32, Vec<u64>>> =
        std::env::var_os("SESSION_AUDIT_STEP_PROFILE")
            .is_some()
            .then(BTreeMap::new);
    let mut infinite_choices = 0;
    let mut side = 0;
    let mut exam = ExamAudit::default();
    let mut trace = ExamTrace::default();
    let trace_players = std::env::var_os("SESSION_AUDIT_PLAYERS").is_some();
    let mut objective_trace = (trace_players
        || std::env::var_os("SESSION_AUDIT_OBJECTIVES").is_some())
    .then(|| ObjectiveTrace {
        trace_players,
        ..Default::default()
    });
    if objective_trace.is_some() {
        g.start_offline_objective_trace();
    }
    let mut census_gap = None;
    let inspect = std::env::var_os("SESSION_AUDIT_WAVE_CENSUS").is_some();
    let horizon = std::env::var("SESSION_AUDIT_MAX_SECONDS").map_or(3600u32, |s| {
        s.parse().expect("invalid audit horizon (seconds)")
    });
    assert!((1..=14400).contains(&horizon));

    let mut kills = vec![];
    let balance_profile = std::env::var_os("SESSION_AUDIT_BALANCE_PROFILE").is_some();
    let mut boss_replay = BossReplay::open();
    let mut milestones = Vec::new();
    let mut phase_ticks: BTreeMap<String, u32> = BTreeMap::new();
    let priority = |k: &str, hp: u64| {
        let n = k.rsplit('.').next().unwrap().parse::<u32>().unwrap();
        match k {
            "common.wave.021" | "common.boss.005" | "common.boss.013" => 110,
            "context.boss.015" | "context.boss.008" | "context.wave.015" | "context.wave.004"
            | "context.wave.019" | "context.wave.023" => 98,
            "compiler.wave.001" | "spammer.wave.028" | "orchestrator.wave.050" => 97,
            "common.wave.020" if hp < 400 => 96,
            k if k.starts_with("common.shop.") => match n {
                5..=8 if hp < 500 => 120 + n,
                21..=24 => 80 + n,
                1..=4 => 98 + n,
                9..=16 => 70 + n,
                _ => 55,
            },
            k if k.starts_with("common.wave.") && n >= 17 => 0,
            k if k.starts_with("common.") => 65,
            _ => 85,
        }
    };
    for _ in 0..HZ * horizon {
        if matches!(g.phase, "won" | "lost") {
            break;
        }
        let wave = g.wave;
        if balance_profile {
            *phase_ticks.entry(g.phase.into()).or_default() += 1;
        }
        if g.phase == "practice" && wave != last_wave {
            last_wave = wave;
            start = g.tick;
            if balance_profile && matches!(wave, 5 | 12 | 20 | 32 | 36) {
                let state = g.snapshot();
                milestones.push(json!({"wave":wave,"tick":g.tick,"players":state["players"],
                    "objectives":state["objectives"],"choices":choices,"purchases":purchases,
                    "projects":g.run.projects,"phase_ticks":phase_ticks}));
            }
            if inspect {
                let (active, pending, remaining) = g.offline_enemy_census();
                eprintln!(
                    "wave {wave} starts at {start}: {active} active + {pending} pending = {remaining}"
                );
            }
            assert_eq!(g.run.projects.len() as u32, wave / 4);
            if detailed && wave == 36 {
                let view = g.snapshot();
                trace.start(&mut g, &view);
            }
        }
        if matches!(g.phase, "reward" | "shop") && waves.len() < wave as usize {
            assert_eq!(g.run.remaining, 0);
            if beta_rules {
                // Projected authored roster income is a ceiling, not a static grant.
                // Expirations, friendly losses and self-destructs are not paid kills.
                assert!(g.run.credited <= g.run.budget);
            } else {
                assert_eq!(g.run.budget, g.run.credited);
            }
            waves.push(g.tick - start);
        }
        if matches!(g.phase, "shop" | "vote" | "reward") || g.run.vote_wave != 0 {
            let view = g.snapshot();
            for row in view["players"].as_array().unwrap() {
                let id = row["id"].as_u64().unwrap() as u32;
                let hp = row["max_hp"].as_u64().unwrap();
                let role = party[id as usize - 1];
                let cmd = if let Some(cards) = row["offer"]["choices"].as_array() {
                    let best = choose(cards, policy, |k| {
                        build_priority(policy, k, role, hp, wave).unwrap_or_else(|| priority(k, hp))
                    });
                    infinite_offers += cards.iter().any(|k| k == "compiler.boss.001") as u32;
                    infinite_choices += (best == "compiler.boss.001") as u32;
                    volley_offers +=
                        cards.iter().any(|k| k.as_str().is_some_and(army_volley)) as u32;
                    volley_choices += army_volley(best) as u32;
                    choices += 1;
                    Command::Choose {
                        offer: row["offer"]["id"].as_u64().unwrap() as u32,
                        talent: best.into(),
                    }
                } else if (g.phase == "vote" || g.run.vote_wave != 0) && row["vote"].is_null() {
                    assert_eq!(g.run.ballot.len(), 3);
                    votes += 1;
                    Command::Vote {
                        wave: if g.run.vote_wave == 0 {
                            wave
                        } else {
                            g.run.vote_wave
                        },
                        project: *g
                            .run
                            .ballot
                            .iter()
                            .max_by_key(|&&j| {
                                [50, 90, 75, 20, 45, 0, 80, 85, 40, 0, 70, 65, 52, 60, 55]
                                    [j as usize]
                            })
                            .unwrap(),
                    }
                } else if g.phase == "shop" && row["confirmed"] == false {
                    if let Some(price) = shop_price(policy, wave, row["wallet"].as_u64().unwrap()) {
                        purchases += 1;
                        Command::Buy {
                            wave,
                            tx: row["last_tx"].as_u64().unwrap() as u32 + 1,
                            price,
                            focus: shop_focus(
                                policy,
                                role,
                                hp,
                                wave,
                                row["last_tx"].as_u64().unwrap(),
                            )
                            .into(),
                        }
                    } else {
                        Command::Continue { wave }
                    }
                } else {
                    continue;
                };
                g.command(id, g.session, cmd).unwrap();
            }
        }
        if g.phase == "practice" && g.tick % 8 == 0 {
            seq += 1;
            let view = g.snapshot();
            if diagnostics && wave == 36 {
                exam.sample(&view);
            }
            let goals: Vec<_> = view["objectives"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|o| o["critical"] == true)
                .map(point)
                .collect();
            let foes = view["enemies"].as_array().unwrap();
            let patrol = size == 1 && goals.len() == 2;
            for (i, &role) in party.iter().enumerate() {
                let id = i as u32 + 1;
                let p = &g.players[&id];
                let (x, y) = (p.x, p.y);
                let (ox, oy) = if patrol {
                    // Hold a side while threats remain there. Cross only after securing it.
                    let danger = |j: usize| {
                        foes.iter()
                            .map(point)
                            .any(|(x, _)| (x - goals[j].0).abs() < 1200.)
                    };
                    if twin_solo_lane > 0 && wave % 4 != 0 {
                        // This is a fixed authored schedule, not a read of
                        // hidden pending enemies. The player would get the
                        // same side announcement if the trial were adopted.
                        side = if twin_solo_lane == 3 {
                            (wave - (wave - 1) / 4) as usize % 2
                        } else {
                            wave as usize % 2
                        };
                    } else if !danger(side) && danger(1 - side) {
                        side = 1 - side;
                    }
                    goals[side]
                } else {
                    goals[i % goals.len()]
                };
                let nearest = foes.iter().map(point).min_by(|a, b| {
                    (a.0 - x)
                        .hypot(a.1 - y)
                        .total_cmp(&(b.0 - x).hypot(b.1 - y))
                });
                let radius = if goals.len() == 2 && size > 1 {
                    policy.twin_radius(wave, foes.len(), g.run.remaining)
                } else {
                    None
                };
                let lane = radius
                    .and_then(|_| lane_target(foes, (ox, oy), (goals[0].0 + goals[1].0) / 2.));
                let screen = if policy == Policy::TwinScreen && goals.len() == 2 && wave % 4 != 0 {
                    screen_target(foes, (ox, oy), (goals[0].0 + goals[1].0) / 2.)
                } else {
                    None
                };
                // In the diagnostic variant, retain two guards per lane.
                // Other players may engage a teacher, unless their own base
                // is threatened. The baseline aiming and movement is unchanged.
                let lane_enemy = if beta_rules && goals.len() == 1 {
                    foes.iter().map(point).min_by(|a, b| {
                        (a.0 - ox)
                            .hypot(a.1 - oy)
                            .total_cmp(&(b.0 - ox).hypot(b.1 - oy))
                    })
                } else {
                    (routed_guard || solo_route)
                        .then(|| lane_target(foes, (ox, oy), (goals[0].0 + goals[1].0) / 2.))
                        .flatten()
                };
                let threatened = lane_enemy.is_some_and(|(x, y)| (x - ox).hypot(y - oy) < 720.);
                let cleanup = (routed_guard && guard_variant == 2 || beta_rules)
                    && wave % 4 != 0
                    && !foes.is_empty()
                    && (foes.len() <= 12
                        || beta_rules
                            && support_hunt
                            && foes.iter().all(|e| {
                                matches!(e["art"].as_str(), Some("scheduler" | "nfirewall"))
                            }))
                    && foes.len() as u32 == g.run.remaining;
                let guard = routed_guard
                    && (i < 2
                        || (4..6).contains(&i)
                        || !cleanup && (threatened || wave % 4 != 0 && g.run.remaining > 2))
                    || beta_rules
                        && goals.len() == 1
                        && size >= 4
                        && matches!(role, "context" | "deployer")
                        && (wave % 4 == 0 || g.run.remaining > 2 && !cleanup);
                let (tx, ty) = if guard || cleanup || solo_route {
                    lane_enemy.or(nearest)
                } else {
                    screen.or(lane).or(nearest)
                }
                .unwrap_or((ox, oy));
                let a = g.tick as f32 * 0.038 + i as f32 * 2.4;
                let (cx, cy) = if let Some(target) = screen {
                    screen_point((ox, oy), target)
                } else if let Some((tx, ty)) = lane {
                    let dist = (tx - ox).hypot(ty - oy).max(1.);
                    let reach = dist.min(radius.unwrap());
                    (ox + (tx - ox) * reach / dist, oy + (ty - oy) * reach / dist)
                } else if patrol
                    && (ox - x).abs() < 450.
                    && (tx - ox).abs() < 650.
                    && nearest.is_some()
                {
                    (tx, ty)
                } else if (wave % 4 == 0 || g.run.remaining <= 2) && nearest.is_some() {
                    (tx, ty)
                } else {
                    (ox, oy)
                };
                let orbit = if screen.is_some() { 30. } else { 82. };
                let (mut mx, mut my) = (cx + a.cos() * orbit, cy + a.sin() * orbit);
                if guard {
                    let route = &defense_routes.as_ref().unwrap()[i % goals.len()];
                    let anchor = screen_point((ox, oy), lane_enemy.unwrap_or((ox, oy)));
                    let desired = (anchor.0 + a.cos() * 30., anchor.1 + a.sin() * 30.);
                    (mx, my) = if (x - ox).hypot(y - oy) <= 300. && route.clear((x, y), desired) {
                        desired
                    } else {
                        route.waypoint((x, y)).unwrap_or((ox, oy))
                    };
                } else if cleanup {
                    let route = &defense_routes.as_ref().unwrap()[i % goals.len()];
                    let desired = (tx + a.cos() * 82., ty + a.sin() * 82.);
                    (mx, my) = if route.clear((x, y), desired) {
                        desired
                    } else {
                        let cached = &mut pursuit[i];
                        if cached
                            .as_ref()
                            .is_none_or(|(goal, _)| (goal.0 - tx).hypot(goal.1 - ty) > 100.)
                        {
                            *cached = Some((
                                (tx, ty),
                                audit_route::DefenseRoute::new(
                                    route_map.as_ref().unwrap(),
                                    (tx, ty),
                                ),
                            ));
                        }
                        cached
                            .as_ref()
                            .unwrap()
                            .1
                            .waypoint((x, y))
                            .unwrap_or((tx, ty))
                    };
                }
                if solo_route && wave % 4 != 0 {
                    let route = &defense_routes.as_ref().unwrap()[side];
                    if !route.clear((x, y), (mx, my)) {
                        (mx, my) = route.waypoint((x, y)).unwrap_or((ox, oy));
                    }
                }
                if beta_rules && !guard {
                    // New marked rooms require real pursuit through doors.
                    // Aim only at a visible snapshot enemy; never inspect
                    // the private pending roster or move through a wall.
                    let route = &defense_routes.as_ref().unwrap()[i % goals.len()];
                    if !route.clear((x, y), (mx, my)) {
                        let target = (cx, cy);
                        let cached = &mut pursuit[i];
                        if cached.as_ref().is_none_or(|(goal, _)| {
                            (goal.0 - target.0).hypot(goal.1 - target.1) > 120.
                        }) {
                            *cached = Some((
                                target,
                                audit_route::DefenseRoute::new(route_map.as_ref().unwrap(), target),
                            ));
                        }
                        (mx, my) = cached
                            .as_ref()
                            .unwrap()
                            .1
                            .waypoint((x, y))
                            .unwrap_or(target);
                    }
                }
                let dx = mx - x;
                let dy = my - y;
                let d = dx.hypot(dy).max(if guard || cleanup || solo_route {
                    48.
                } else {
                    1.
                });
                let (dx, dy) = if wave % 4 == 0
                    && p.hp > 0.
                    && let Some(route) = &dodge_route
                {
                    if !guard && nearest.is_some() {
                        let role_row = &view["players"][i];
                        let range = if role == "context" {
                            (role_row["aura"].as_f64().unwrap_or(100.) as f32 * 0.72)
                                .clamp(82., 180.)
                        } else {
                            210.
                        };
                        let distance = (x - tx).hypot(y - ty).max(1.);
                        let radial = ((x - tx) / distance, (y - ty) / distance);
                        let desired = (
                            tx + radial.0 * range - radial.1 * 35.,
                            ty + radial.1 * range + radial.0 * 35.,
                        );
                        if route.clear((x, y), desired) {
                            (mx, my) = desired;
                        }
                    }
                    let speed = match role {
                        "context" => 252.,
                        "spammer" => 240.,
                        "autocomplete" => 245.,
                        // Compiler's channeling has an intentional walk penalty.
                        "compiler" => 40.,
                        "orchestrator" => 272.,
                        "deployer" => 218.,
                        "pusher" => 232.,
                        _ => 238.,
                    };
                    route.dodge_direction(&view, (x, y), (mx, my), speed)
                } else {
                    (dx / d, dy / d)
                };
                let builder = matches!(role, "deployer" | "orchestrator");
                let input = Command::Input {
                    seq,
                    dx,
                    dy,
                    angle: (ty - y).atan2(tx - x),
                    cursor: if builder {
                        130.
                    } else {
                        (tx - x).hypot(ty - y).min(450.)
                    },
                    fire: if builder {
                        g.tick % HZ == 0
                    } else {
                        nearest.is_some()
                    },
                    reload: false,
                    action: None,
                    shift: false,
                    secondary: nearest.is_some()
                        && (role != "patcher"
                            || view["players"][i]["gauges"]["experiment"][0]
                                .as_u64()
                                .unwrap_or(0)
                                > 0
                            || view["players"][i]["gauges"]["alt_stock"][0]
                                .as_u64()
                                .unwrap_or(0)
                                > 0
                            || view["players"][i]["secondary_until"]
                                .as_u64()
                                .unwrap_or(u64::MAX)
                                <= u64::from(g.tick)),
                    interact: true,
                };
                g.command(id, g.session, input).unwrap();
            }
        }
        if let Some(steps) = measured_steps.as_mut().filter(|_| g.phase == "practice") {
            let at = std::time::Instant::now();
            g.step();
            let elapsed = at.elapsed().as_nanos() as u64;
            steps.entry(wave).or_default().push(elapsed);
        } else {
            g.step();
        }
        if let Some(replay) = &mut boss_replay {
            replay.sample(&g, wave);
        }
        if inspect && g.phase == "practice" {
            let (active, pending, remaining) = g.offline_enemy_census();
            if census_gap.is_none() && active + pending != remaining as usize {
                census_gap = Some(json!({"tick":g.tick,"wave":g.wave,"alive":active,
                    "pending":pending,"remaining":remaining}));
                eprintln!("first census gap: {}", census_gap.as_ref().unwrap());
            }
        }
        if let Some(trace) = &mut objective_trace
            && (g.tick % (HZ / 2) == 0 || g.phase == "lost")
            && trace.samples.last().and_then(|v| v["tick"].as_u64()) != Some(g.tick as u64)
        {
            trace.sample(&g.snapshot(), g.drain_offline_objective_trace());
        }
        if trace.boss.is_some() {
            if g.tick % HZ == 0
                && let Some(sample) = g.offline_exam_conditions()
                && trace
                    .condition_samples
                    .last()
                    .and_then(|v| v["tick"].as_u64())
                    != Some(g.tick as u64)
            {
                trace.condition_samples.push(sample);
            }
            let (dropped, rows) = g.drain_offline_combat_trace();
            trace.collect(dropped, rows);
        }
    }

    {
        if !matches!(g.phase, "won" | "lost") {
            let v = g.snapshot();
            eprintln!(
                "TIMEOUT {map} {difficulty} party {size} wave {} remaining {} at {:?} vs {:?}",
                g.wave,
                g.run.remaining,
                v["players"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(point)
                    .collect::<Vec<_>>(),
                v["enemies"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .take(6)
                    .map(|e| (&e["art"], point(e)))
                    .collect::<Vec<_>>()
            );
        }
        if g.phase == "won" {
            assert_eq!(waves.len(), 36);
            assert_eq!(votes, 9 * size);
            assert_eq!(choices, 36 * size + purchases);
        }
        let final_state = g.snapshot();
        for player in final_state["players"].as_array().unwrap() {
            kills.push(player["stats"]["score"]["defeated"].clone());
        }
        let goals: Vec<_> = final_state["objectives"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|o| o["critical"] == true)
            .map(|o| o["hp"].clone())
            .collect();
        println!(
            "{map} {difficulty} party={size} {} wave={} ticks={}",
            g.phase, g.wave, g.tick
        );
        let mut result = json!({"map":map,"difficulty":difficulty,"size":size,"phase":g.phase,"wave":g.wave,"tick":g.tick,"kills":kills,"wave_ticks":waves,
        "projects":g.run.projects,"votes":votes,"purchases":purchases,"choices":choices,"objective_hp":goals});
        result["routed_guard"] = json!(routed_guard);
        result["guard_variant"] = json!(guard_variant);
        result["boss_dodge"] = json!(boss_dodge);
        result["solo_route"] = json!(solo_route);
        result["twin_solo_lane"] = json!(twin_solo_lane);
        result["compiler_infinite"] = json!({"offered":infinite_offers,"chosen":infinite_choices});
        if std::env::var_os("SESSION_AUDIT_VOLLEY_SUMMARY").is_some() {
            let cards: serde_json::Map<String, Value> = final_state["players"]
                .as_array()
                .unwrap()
                .iter()
                .flat_map(|p| p["levels"].as_object().into_iter().flatten())
                .filter(|(key, _)| army_volley(key))
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect();
            result["army_volley"] = json!({
                "offered":volley_offers,"chosen":volley_choices,"final_levels":cards,
            });
        }

        if diagnostics {
            if g.wave == 36 {
                exam.sample(&final_state);
            }
            let critical_zero = goals.iter().any(|hp| hp.as_f64() == Some(0.));
            let all_players_zero = final_state["players"]
                .as_array()
                .unwrap()
                .iter()
                .all(|p| p["hp"].as_f64() == Some(0.));
            result["diagnostics"] = json!({"critical_zero":critical_zero,
                "all_players_zero":all_players_zero,"exam":exam.result(party)});
        }
        if inspect {
            let (alive, pending, remaining) = g.offline_enemy_census();
            result["wave_census"] = json!({"active":alive,"pending":pending,
                "remaining":remaining,"first_gap":census_gap,"wave_started":start,"horizon_seconds":horizon,
                "enemies":final_state["enemies"].as_array().unwrap().iter().take(6).collect::<Vec<_>>()});
        }
        if let Some(mut steps) = objective_trace {
            let pending = g.drain_offline_objective_trace();
            if !pending.is_empty()
                || steps.samples.last().and_then(|v| v["tick"].as_u64()) != Some(g.tick as u64)
            {
                steps.sample(&final_state, pending);
            }
            result["objective_trace"] =
                json!({"period_ticks":HZ/2,"hits":steps.hits,"samples":steps.samples});
            if steps.trace_players {
                let damage: Vec<_> = steps.player_damage.into_iter().map(|((wave,id,source),(hits,lost))|
                    json!({"wave_at_sample":wave,"player":id,"source":source,"hits":hits,"hp_lost":lost})).collect();
                result["player_trace"] = json!({"damage":damage,"downs":steps.downs});
            }
        }
        if let Some(steps) = measured_steps {
            let total = steps
                .values()
                .flat_map(|samples| samples.iter().copied())
                .collect::<Vec<_>>();
            let summary = (!total.is_empty()).then(|| step_distribution(total));
            let per_wave = steps
                .into_iter()
                .map(|(wave, nanos)| {
                    let mut row = step_distribution(nanos);
                    row["wave"] = json!(wave);
                    row
                })
                .collect::<Vec<_>>();
            result["authoritative_step"] = json!({"summary":summary,"waves":per_wave,
                "only_game_step":true,"network_and_browser_included":false});
        }
        if balance_profile {
            result["phase_ticks"] = json!(phase_ticks);
            result["milestones"] = json!(milestones);
            result["final_snapshot"] = json!(final_state);
            result["welcome"] = g.welcome(1);
        }
        if let Some(data) = trace.result() {
            result["exam_trace"] = data;
        }
        result
    }
}

fn scenario_difficulties(value: Option<&str>, normal_only: bool) -> Vec<u8> {
    let difficulty = match value {
        Some("easy") => Some(0),
        Some("normal") => Some(1),
        Some("hard") => Some(2),
        Some("nightmare") => Some(3),
        None => None,
        Some(_) => panic!("SESSION_AUDIT_DIFFICULTY must be easy, normal, hard, or nightmare"),
    };
    assert!(
        !normal_only || difficulty.is_none_or(|d| d == 1),
        "NORMAL_ONLY is incompatible with a different difficulty"
    );
    difficulty.map_or_else(
        || if normal_only { vec![1] } else { vec![0, 1] },
        |d| vec![d],
    )
}

#[test]
fn difficulty_filter_preserves_the_original_scenario_matrix() {
    assert_eq!(scenario_difficulties(None, false), [0, 1]);
    assert_eq!(scenario_difficulties(None, true), [1]);
    for (i, label) in ["easy", "normal", "hard", "nightmare"].iter().enumerate() {
        assert_eq!(scenario_difficulties(Some(label), false), [i as u8]);
    }
    assert!(std::panic::catch_unwind(|| scenario_difficulties(Some("hard"), true)).is_err());
    assert!(std::panic::catch_unwind(|| scenario_difficulties(Some("typo"), false)).is_err());
}

fn main() {
    let path = std::env::args().nth(1).expect("output JSON");
    let diagnostics = std::env::var_os("SESSION_AUDIT_DIAGNOSTICS").is_some();
    let detailed = std::env::var_os("SESSION_AUDIT_EXAM_TRACE").is_some();
    let seed =
        std::env::var("SESSION_AUDIT_SEED").map_or(211, |s| s.parse().expect("invalid audit seed"));
    let map_filter = std::env::var("SESSION_AUDIT_MAP").ok();
    let size_filter = std::env::var("SESSION_AUDIT_PARTY")
        .ok()
        .map(|v| v.parse::<usize>().expect("party size"));
    let policy_name = std::env::var("SESSION_AUDIT_POLICY").unwrap_or_else(|_| "baseline".into());
    let policy = Policy::parse(&policy_name);
    let order = std::env::var("SESSION_AUDIT_PARTY_ORDER").ok();
    let party = order.as_ref().map_or_else(
        || PARTY.to_vec(),
        |value| {
            let party: Vec<_> = value.split(',').collect();
            assert!(
                party.len() == PARTY.len()
                    && party.iter().all(|role| PARTY.contains(role))
                    && party.iter().collect::<BTreeSet<_>>().len() == PARTY.len(),
                "party order must list every class exactly once"
            );
            party
        },
    );
    let mut rows = vec![];
    let difficulty_filter = std::env::var("SESSION_AUDIT_DIFFICULTY").ok();
    for d in scenario_difficulties(
        difficulty_filter.as_deref(),
        std::env::var_os("NORMAL_ONLY").is_some(),
    ) {
        for m in ["campus", "complex", "twin"] {
            for n in 1..=8 {
                if map_filter.as_deref().is_some_and(|x| x != m)
                    || size_filter.is_some_and(|x| x != n)
                {
                    continue;
                }
                rows.push((d, m, n));
            }
        }
    }
    assert!(!rows.is_empty(), "no audit scenarios matched the filters");
    if std::env::var_os("SESSION_AUDIT_BOSS_REPLAY_DIR").is_some() {
        assert_eq!(rows.len(), 1, "one natural campaign per replay directory");
    }
    let mut output = vec![];
    for chunk in rows.chunks(4) {
        std::thread::scope(|scope| {
            let jobs: Vec<_> = chunk
                .iter()
                .map(|&(d, m, n)| {
                    let group = &party[..n];
                    scope.spawn(move || campaign(m, group, d, diagnostics, detailed, seed, policy))
                })
                .collect();
            for j in jobs {
                output.push(j.join().unwrap());
            }
        });
    }
    let rows = output;
    let opening_period = std::env::var("SESSION_AUDIT_OPENING_PERIOD").map_or(HZ, |s| {
        s.parse().expect("invalid opening deployment period")
    });
    let report = json!({"seed":seed,"policy":policy_name,"party_order":party,"hz":HZ,
        "offline_opening_spawn_period":opening_period,
        "offline_beta_rules":std::env::var("SESSION_AUDIT_BETA_RULES").as_deref()==Ok("1"),"support_hunt":std::env::var("SESSION_AUDIT_SUPPORT_HUNT").as_deref()==Ok("1"),"offline_opening_party_count":matches!(std::env::var("SESSION_AUDIT_PARTY_COUNT").as_deref(),Ok("1"|"all")),
        "offline_party_count_all":std::env::var("SESSION_AUDIT_PARTY_COUNT").as_deref()==Ok("all"),"runs":rows});
    std::fs::write(path, serde_json::to_string_pretty(&report).unwrap() + "\n").unwrap();
}
