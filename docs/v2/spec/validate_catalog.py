"""Structural check only. Python standard library, no game implementation or balance test."""
import collections, json, pathlib
p=pathlib.Path(__file__).with_name('talents.json')
d=json.loads(p.read_text(encoding='utf-8')); rows=d['talents']
scopes={'common','spammer','autocomplete','context','orchestrator','compiler','deployer','pusher','patcher'}
assert set(r['scope'] for r in rows)==scopes
assert len({r['id'] for r in rows})==len(rows)
assert len({(r['scope'],r['source'],r['rarity'],r['name']) for r in rows})==len(rows)
assert len({(r['scope'],r['name']) for r in rows if r['source']=='boss'})==135
boss=collections.Counter(); shop=collections.defaultdict(list); by=collections.Counter()
for r in rows:
    assert r['name'].strip() and r['effect'].strip()
    assert r['source'] in {'shop','wave','boss'} and r['rarity'] in 'CUREL'
    assert (r['rarity']=='L')==(r['source']=='boss')
    assert r['max_level'] is None or (type(r['max_level']) is int and r['max_level']>0)
    assert r['id'].startswith(r['scope']+'.'+r['source']+'.')
    if r['source']=='boss':
        assert r['max_level']==1;boss[r['scope']]+=1
    if r['source']=='shop':shop[r['scope'],r['shop_family']].append(r['rarity'])
    by[r['rarity']]+=1
assert boss=={s:15 for s in scopes}
assert all(sorted(rs)==sorted('CURE') for rs in shop.values())
print('OK: structural checks only.')
print('Cards:',len(rows),'shop families:',len(shop),'legendary:',sum(boss.values()))
print('By rarity:',dict(by))
print('By source:',dict(collections.Counter(r['source'] for r in rows)))
