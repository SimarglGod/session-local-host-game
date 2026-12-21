"""Cross-check release evidence against 2.1.2 and the task manifest."""
from pathlib import Path
import csv
import json

root = Path(__file__).resolve().parent
prior = root.parent / 'v212'


def get(path):
    return json.loads((root / path).read_text(encoding='utf-8-sig'))


def previous(path):
    return get(prior / path)


for name in ['teams', 'campaign', 'common-shop', 'shield-cards', 'project-probes', 'encounters']:
    assert get(name + '.json') == previous(name + '.json'), name
assert len(get('teams.json')['runs']) == 48
assert get('stages.json')['points'] == previous('stages.json')['points']
assert len(get('stages.json')['points']) == 16
for name, count in [('pressure.json', 12), ('engine.json', 9)]:
    runs = get(name)['runs']
    assert len(runs) == count
    for new, old in zip(runs, previous(name)['runs'], strict=True):
        for key in ['players', 'enemy_floor', 'bullet_floor', 'events', 'peaks', 'seconds_simulated']:
            assert new[key] == old[key], (name, key)
        assert new['seconds_simulated'] == 60
for clients in ['eight-contexts', 'eight-processes']:
    run = get('browser/' + clients + '.json')
    assert run['disconnectsBeforeRestart'] == [0] * 8
    assert sorted(c['role'] for c in run['clients']) == list(range(8))
    assert all(c['mode'] == 'webgl2' and not c['resumes'] for c in run['clients'])
for i in range(1, 4):
    run = get(f'stress-{i}/context-stress.json')
    assert run['last']['tick'] >= run['first']['tick'] + 192
    assert run['last']['resumes'] == 0 and run['last']['shapes'] == 8026
sheets = {}
for i in range(8):
    sheets.update(get(f'sheet/tab-class-{i}.json'))
with (root.parent / 'talents.csv').open(encoding='utf-8-sig') as file:
    rows = list(csv.reader(file, delimiter=';'))[1:]
assert set(sheets) == {row[0] for row in rows} and len(sheets) == 1044
assert all(len(pair) == 2 and all(r['valid'] for r in pair) for pair in sheets.values())
probes = get('orbit-probes.json')
actions = get('orbits/actions.json')
assert len(probes) == 38 and len(actions) == 10
assert set(probes) == set(actions[-1]['levels']) == set(actions[4]['levels'])
assert actions[-1]['levels'] == actions[4]['levels']
assert all(a['resumes'] == 0 for a in actions)
assert sum(len(p['measurements']) for p in probes.values()) == 108
for row in rows:
    key = row[0]
    if key not in probes:
        continue
    rec = probes[key]
    assert row[-2] == 'Пройдено'
    assert rec['above_limit_rejected'] == (row[4] != '∞')
    assert not row[7] or rec['dependency_rejected']
    assert all(abs(m['actual'] - m['expected']) < 0.01 for m in rec['measurements'])
    for i in range(1, 4):
        assert all(r['valid'] for r in get(f'stress-{i}/tab-class-2.json')[key])
layout = get('layout/layout.json')
assert len(layout) == 72
assert all(not r['overlaps'] and r['players'] == 8 and r['resumes'] == 0 and r['boxes']['chat'] for r in layout)
assert {(r['role'],tuple(r['size']),r['quality']) for r in layout} == {
    (i, size, preset) for i in range(8) for size in [(1280,720),(1366,768),(1920,1080)]
    for preset in ['low','medium','high']}
media = root.parents[1] / 'evidence' / 'v213'
clips = get(media / 'decoded.json')
assert len(clips) == 17 and all(c['changed'] and (media / c['file']).is_file() for c in clips)
print('PASS: 21 runs, 16 checkpoints, 48 campaigns, 1044 Tab entries, 108 Context checks, 72 HUD layouts, 17 clips')
