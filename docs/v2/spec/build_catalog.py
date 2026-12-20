import json, pathlib, collections
root=pathlib.Path(__file__).parent
labels={'common':'Общие','spammer':'Спамер','autocomplete':'Автокомплит','context':'Контекст','orchestrator':'Оркестратор','compiler':'Компилятор','deployer':'Деплойер','pusher':'Пушер','patcher':'Патчер'}
rarities=['C','U','R','E','L']; sources={'shop':'Магазин','wave':'Обычная волна','boss':'Преподаватель'}
rows=[]; idx=collections.Counter(); scope=source=None
for line in (root/'catalog_source.txt').read_text(encoding="utf-8").splitlines():
    if not line or line.startswith('#'):continue
    if line.startswith('@'):
        scope,source=line[1:].split('|');continue
    parts=line.split('|')
    def add(rarity,levels,name,effect,requires,group=None):
        idx[scope,source]+=1
        rows.append(dict(id=f'{scope}.{source}.{idx[scope,source]:03}',scope=scope,source=source,rarity=rarity,max_level=levels,name=name,effect=effect,requires_text=requires,shop_family=group,implementation_status='design'))
    if source=='shop':
        name,values,*req=parts; values=values.split(';');assert len(values)==4,(line,values)
        for r,v in zip(rarities,values):add(r,None,name,v,req[0] if req else '',name)
    else:
        r,l,name,effect,*req=parts;add(r,None if l=='∞' else int(l),name,effect,req[0] if req else '')
(root/'talents.json').write_text(json.dumps({'schema_version':1,'status':'design; requirements are text, not executable','rarity':dict(zip(rarities,['обычное','необычное','редкое','эпическое','легендарное'])),'talents':rows},ensure_ascii=False,indent=2)+'\n',encoding="utf-8",newline='\n')
count=collections.Counter((x['scope'],x['rarity']) for x in rows)
sc=collections.Counter((x['scope'],x['source']) for x in rows)
out=['# Каталог талантов «Сессия» v2.1','', 'Рабочий реестр, сгенерированный из `catalog_source.txt`; JSON содержит те же записи. C/U/R/E/L = обычное/необычное/редкое/эпическое/легендарное. ∞ / null = без игрового лимита уровней. Магазинные семейства разворачиваются в четыре самостоятельных записи редкости; это не четыре разных механики. ID стабильны в пределах данной версии: не перенумеровывать после начала реализации. Уровни одного магазинного семейства действуют совместно. Требования пока текстовые, их нужно преобразовать в проверяемые capability/ID условия. Параметры, которые не были согласованы или нуждаются в проверке, см. в журнале. Карточка не допускается к релизу, пока её описание не соответствует фактическому эффекту.', '', '## Сводка','', '| Пул | C | U | R | E | L | Всего | Магазин | Волна | Босс |','|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|']
for s,n in labels.items():
    cs=[count[s,r] for r in rarities];out.append('| '+n+' | '+' | '.join(map(str,cs+[sum(cs)]+[sc[s,k] for k in sources]))+' |')
cs=[sum(count[s,r] for s in labels) for r in rarities];out.append('| **Всего** | '+' | '.join(map(str,cs+[sum(cs)]+[sum(sc[s,k] for s in labels) for k in sources]))+' |')
out += ['','В счёт входят все уровневые карточки по одному разу, не сумма возможных уровней. Проекты разработчика (15) — отдельная система, не входят. Это размер проектного реестра, не гарантия сбалансированного выпадения; после реализации проверять доступный пул на конкретных стадиях.', '']
for s,n in labels.items():
    out += ['## '+n,'']
    for src,slabel in sources.items():
        out+=['### '+slabel,'']
        rs=[x for x in rows if x['scope']==s and x['source']==src]
        if src=='shop':
            out += ['| Семейство | C | U | R | E | Условие |','|---|---|---|---|---|---|']
            for i in range(0,len(rs),4):
                g=rs[i:i+4];out.append('| '+' | '.join([g[0]['name']]+[x['effect'] for x in g]+[g[0]['requires_text'] or '—'])+' |')
        else:
            out += ['| ID | Редкость | Уровней | Название | Эффект | Условие |','|---|---|---:|---|---|---|']
            for x in rs:out.append('| '+' | '.join([x['id'],x['rarity'],str(x['max_level'] or '∞'),x['name'],x['effect'],x['requires_text'] or '—'])+' |')
        out.append('')
(root/'02_Каталог_талантов.md').write_text('\n'.join(out)+'\n',encoding='utf-8',newline='\n')
print('count',len(rows),'rarities',cs,'sources',collections.Counter(x['source'] for x in rows))
for s in labels:print(s,[count[s,r] for r in rarities],sum(count[s,r] for r in rarities))
