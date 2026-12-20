"""Document consistency checks only; does not execute game mechanics."""
from pathlib import Path
from collections import Counter
import json, tempfile, shutil, subprocess, sys
root = Path(__file__).resolve().parent
rows = json.loads((root / 'talents.json').read_text(encoding='utf-8'))['talents']
assert len(rows) == 1044
assert Counter(r['source'] for r in rows) == {'shop':228,'wave':681,'boss':135}
assert Counter(r['rarity'] for r in rows) == {'C':77,'U':207,'R':310,'E':315,'L':135}
# Four variants of a shop family are one display name; other duplicate names in the same scope are forbidden.
keys = [(r['scope'],r['name']) for r in rows if r['source'] != 'shop' or r['rarity'] == 'C']
assert len(set(keys)) == len(keys)
by = {(r['scope'],r['name']):r for r in rows if r['source'] != 'shop'}
def card(scope,name,*terms,level=None):
    r=by[scope,name]
    for t in terms: assert t in r['effect'], (name,t)
    if level is not None: assert r['max_level']==level
    return r
for name in ['Быстрые руки','Тяжёлый удар','Полная самоотдача','Боевой азарт','Рациональный подход','Последний рывок']:
    assert ('common',name) not in by
card('common','Охотник на преподавателей','+125%','−25%',level=1)
card('common','Свобода выбора','4 предложения вместо 3','не влияет на магазин/боссов')
for name in ['Боевой опыт','Закалённый студент','Лёгкий шаг']: card('common',name,'включая предыдущие')
card('deployer','Двойное вооружение','+1 ствол',level=5)
card('deployer','Четырёхствольная батарея','+4 ствола','максимум 10',level=1)
card('deployer','Мегаструктура','комплектов 8 типов','сервер +20% отдельно')
card('deployer','Центральный сервер','30с')
card('deployer','Ускорение монтажа','−3с','не влияет на отключение сервера',level=5)
card('pusher','Низкий порог','минимум 3',level=5)
card('pusher','Заразный резонанс','исходной атаки по всем путям')
card('pusher','Цепной резонанс','предел 1 единица')
card('patcher','Дополнительная доза','ещё одну дозу',level=5)
card('patcher','Идеальная формула','×12')
card('patcher','Побочные эффекты','ПКМ безопасен')
card('patcher','Вирусная репликация','5 заражений','независимую копию','копия не реплицируется')
card('orchestrator','Неограниченная плазма','Снимает лимит')
for name in ['Интерференция','Сведение лучей','Нарастающее проникновение']:
    assert ('compiler',name) not in by
assert not any(r['scope']=='patcher' and r['source']=='shop' and 'размер' in r['name'].lower() and 'шприц' in r['name'].lower() for r in rows)
spec=(root/'01_Спецификация.md').read_text(encoding='utf-8')
for t in ['150 / 300 / 500','4500','3 + 2','Свобода выбора','Голосование не отнимает время перерыва','1+5+4','+140%, по два = +280%, по три = +420%','отключаются на 30с','фактической площади','одна атака не может вызвать разрыв','25% обычных, при ПКМ 10%','(1+1)×2×3 = 12','нет иммунитета к другим вирусам','около 20 самостоятельных атак','около 8 перемещений','5–7 угроз','Ryzen 5 3400G','WebGL2','Rust','без выбранного персонажа']:
    assert t in spec,t
assert not list(root.glob('*Разработчик_[12]*'))
for f in root.glob('*.md'):
    if f.name=='06_Повторная_проверка.md': continue
    text=f.read_text(encoding='utf-8')
    assert 'разработчиком №2' not in text and 'реальные механики №1' not in text
# Rebuild in isolated directory, compare exact outputs; no changes to shipped IDs or docs.
with tempfile.TemporaryDirectory() as d:
    d=Path(d)
    for n in ('catalog_source.txt','build_catalog.py'):
        shutil.copyfile(root/n,d/n)
    subprocess.run([sys.executable,str(d/'build_catalog.py')],check=True,capture_output=True)
    for n in ('talents.json','02_Каталог_талантов.md'):
        assert (root/n).read_bytes()==(d/n).read_bytes(),n
print('OK: revision invariants, scope names, counts, reproducible JSON/Markdown. No game mechanics tested.')
