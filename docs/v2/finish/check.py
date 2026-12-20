"""python check.py для сверки состава, python check.py --final для проверки заполнения."""
from pathlib import Path
import json,csv,sys
root=Path(__file__).resolve().parent
errors=[]
for name,ids in json.loads((root/'expected.json').read_text(encoding='utf8')).items():
    with (root/(name+'.csv')).open(encoding='utf-8-sig',newline='') as f:
        header,*rows=csv.reader(f,delimiter=';')
    if sorted(r[0] for r in rows if r)!=sorted(ids):
        errors.append(name+' — изменён набор ID или есть повторы')
    passed=0
    for i,r in enumerate(rows,2):
        if len(r)!=len(header) or r[-2] not in ['Проверить','В работе','Блокер','Пройдено']:
            errors.append(f'{name} строка {i} — формат или статус')
        elif r[-2]=='Пройдено':
            if not all(v.strip() for v in r[-4:]) or (name=='enemies' and not all(s.strip() for s in r[4:8])):
                errors.append(f'{name} строка {i} — нет описания проверки')
            else:
                passed+=1
    print(name,len(rows),'пройдено',passed)
    if '--final' in sys.argv and passed!=len(ids):
        errors.append(name+' — остались открытые строки')
if errors: sys.exit('\n'.join(errors))
print('Структура проверена. Тесты игры запускаются отдельно.')
