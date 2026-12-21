"""Run from the repository with Cargo on PATH. Only a temporary copy is instrumented."""
from pathlib import Path
import json
import os
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[3]
RESULTS = Path(__file__).resolve().parent / "v212"
RESULTS.mkdir(exist_ok=True)

def replace(source, old, new, expected=1):
    assert source.count(old) == expected, old
    return source.replace(old,new)

def survey(work):
    crate = work / "server-v2"
    source = ROOT / "server-v2"
    for directory in ["src", "data"]:
        shutil.copytree(source / directory, crate / directory)
    (work / "docs/v2/spec").mkdir(parents=True)
    shutil.copyfile(ROOT / "docs/v2/spec/talents.json",work / "docs/v2/spec/talents.json")
    # Keep both the checkout and original package artifacts untouched.
    for name in ["Cargo.toml","Cargo.lock"]:
        text=replace((source/name).read_text(encoding="utf-8"),'name = "session-server"','name = "session-survey"')
        if name=="Cargo.toml":
            text+='\n[lib]\nname = "session_server"\n'
        (crate/name).write_text(text,encoding="utf-8")
    game=crate / "src/game.rs"
    text=replace(game.read_text(encoding="utf-8"),'StdRng::seed_from_u64(211)',
        'StdRng::seed_from_u64(std::env::var("AUDIT_SEED").unwrap().parse().unwrap())',2)
    game.write_text(text, encoding="utf-8")
    driver=(source / "examples/audit_teams.rs").read_text(encoding="utf-8").split("fn main()")[0]
    driver=replace(driver,"difficulty: u8) -> Value","difficulty: u8, tactic: &str) -> Value")
    driver=replace(driver,"let mut waves = vec![];",'''let mut waves = vec![];
    let mut checkpoints=vec![];
    let mut first_hit=None;
    let mut peak_mobs=0;
    let mut peak_shots=0;
    let mut peak_near=0;
    let mut steps=0;
    let mut breaks=0;
    let mut low_hp=vec![f32::MAX;size];''')
    driver=replace(driver,"last_wave = wave;",'''last_wave = wave;
            first_hit=None;
            peak_mobs=0;peak_shots=0;peak_near=0;
            low_hp.fill(f32::MAX);''')
    driver=replace(driver,"if matches!(g.phase, \"won\" | \"lost\") {\n            break;",'''if g.phase=="lost" || g.phase=="reward" && checkpoints.len()<g.wave as usize {
            let frame=g.snapshot();
            let team:Vec<_>=frame["players"].as_array().unwrap().iter().map(|p|{
              json!({"hp":p["hp"],"max":p["max_hp"],"shield":p["protection"]["shield"],"score":p["stats"]["score"],"dead":p["dead"],"levels":p["levels"]})
            }).collect();
            let bases:Vec<_>=frame["objectives"].as_array().unwrap().iter().map(|o|o["hp"].clone()).collect();
            checkpoints.push(json!({"wave":g.wave,"phase":g.phase,"ticks":g.tick-start,"base_hp":bases,
             "first_damage_sample":first_hit,"peak_enemies":peak_mobs,"peak_hostile":peak_shots,"peak_within_180":peak_near,"minimum_hp":low_hp,
             "team":team,"purchases":purchases,"votes":votes,"break_ticks":breaks}));
            if g.phase=="lost" || g.wave==5 {break;}
        }
        steps+=1;
        if g.phase!="practice" { breaks+=1; }
        if steps>HZ*600 {
            break;''')
    driver=replace(driver,"let patrol = size",'''peak_mobs=peak_mobs.max(foes.len());
            peak_shots=peak_shots.max(view["bullets"].as_array().unwrap().iter().filter(|b|b["kind"]=="hostile").count());
            let mut near=0;
            for (j,p) in g.players.values().enumerate(){
                low_hp[j]=low_hp[j].min(p.hp);
                for e in foes{
                    let (x,y)=point(e);
                    if (p.x-x).hypot(p.y-y)<180. {near+=1;}
                }
            }
            peak_near=peak_near.max(near);
            if first_hit.is_none() && view["events"].as_array().unwrap().iter().any(|e|
                e["tick"].as_u64().unwrap()>=start as u64 && matches!(e["kind"].as_str(),Some("player_hit"|"objective_hit")) && e["amount"].as_f64().unwrap()>0.){
                first_hit=Some(g.tick-start);
            }
            let patrol = size''')
    driver=replace(driver,'shift: false,','shift: tactic=="shift" && nearest.is_some() && seq%10==1,')
    driver=replace(driver,'focus: if hp < 400','focus: if hp < 400 || tactic=="defense"')
    driver=driver.split('    {\n        if !matches!(g.phase')[0]
    driver=driver.replace("    let mut kills = vec![];","")
    driver+=r'''
    assert!(matches!(g.phase,"lost"|"reward"),"timeout {map} {difficulty} {size} {tactic}");
    json!({"map":map,"party":party,"difficulty":difficulty,"size":size,"tactic":tactic,
        "wave":g.wave,"phase":g.phase,"choices":choices,"checkpoints":checkpoints})
}
fn main(){
    let seed:u64=std::env::var("AUDIT_SEED").unwrap().parse().unwrap();
    let mut rows=vec![];
    for d in 0..=3{
        for m in ["campus","complex","twin"]{
            for n in [1,2,4,8]{
                for tactic in ["control","shift","reverse","defense"]{
                    if seed==211 && (d!=1 || tactic!="control") {continue;}
                    if d!=1 && tactic!="control" {continue;}
                    let mut party=PARTY;
                    if tactic=="reverse"{party.reverse();}
                    rows.push((d,m,n,tactic,party));
                }
            }
        }
    }
    let mut all=vec![];
    for group in rows.chunks(3){
        let jobs: Vec<_>=group.iter().map(|&(d,m,n,t,p)| std::thread::spawn(move||campaign(m,&p[..n],d,t))).collect();
        for job in jobs{all.push(job.join().unwrap());}
    }
    println!("seed {seed}, {} campaigns",all.len());
    std::fs::write(std::env::args().nth(1).unwrap(),serde_json::to_string(&json!({"seed":seed,"hz":HZ,"runs":all})).unwrap()+"\n").unwrap();
}
'''
    examples=crate / "examples"
    examples.mkdir()
    (examples / "survey.rs").write_text(driver,encoding="utf-8")
    for seed in [211, 813, 1709]:
        target=RESULTS / f"opening-{seed}.json"
        subprocess.run(["cargo","run","--offline","--locked","--release","--example","survey","--",str(target)],
                       cwd=crate,check=True,env={**os.environ,"AUDIT_SEED":str(seed)})
        if seed==211:
            full=json.loads((RESULTS/"teams.json").read_text(encoding="utf-8"))["runs"]
            for row in json.loads(target.read_text(encoding="utf-8"))["runs"]:
                original=next(r for r in full if all(r[k]==row[k] for k in ["size","map","difficulty"]))
                ticks=[v["ticks"] for v in row["checkpoints"] if v["phase"]=="reward"]
                assert ticks==original["wave_ticks"][:5],(row["map"],row["size"],ticks)
                if row["phase"]=="lost":
                    assert original["phase"]=="lost" and original["wave"]==row["wave"]

if __name__=="__main__":
    with tempfile.TemporaryDirectory(prefix="v212-survey-") as path:
        survey(Path(path))
