# Движок «Сессии»: краткий справочник для разработки контента

Сервер написан на Python 3.11 без сторонних библиотек. Симуляция — фиксированный шаг
`sgame.config.DT` (30 тиков/с). Клиент (браузер) получает снимки и рисует с интерполяцией.

## 1. Правила

1. **Не редактируйте общие файлы ядра** (`combat.py`, `projectiles.py`, `hazards.py`, `enemies/core.py`,
   `bosses/core.py`, `units.py`, `players.py`, `world.py`, `defs.py`, `config.py`, `stats.py`, `upgrades.py`).
   Если не хватает возможности — реализуйте её в своём модуле (обратные вызовы, словари `d`) или
   опишите нехватку в отчёте. Мелкие обратно-совместимые дополнения ядра делаю я.
2. Контент регистрируется **сам**: модули из `sgame/classes/`, `sgame/upg/`, `sgame/enemies/`,
   `sgame/bosses/` импортируются автоматически. Достаточно создать свой файл.
3. Комментарии и тексты — на русском. Идентификаторы — латиницей, уникальные (`<класс>_l_<имя>` для талантов).
4. Никаких заглушек: механика, заявленная в описании улучшения или таланта, должна реально работать.
5. Производительность: не создавайте объекты в горячих циклах без нужды, не перебирайте `w.enemies`
   целиком — используйте `w.hash.query(...)` / `w.enemies_in(...)` / `w.nearest_enemy(...)`.
   Не делайте `O(враги × снаряды)`. Тяжёлые эффекты — не чаще, чем раз в 0,1–0,5 с.
6. Числа берите из конфига/таблиц модуля; «предварительные» значения помечайте в отчёте.

## 2. Мир `w` (объект `sgame.world.World`)

Состояние: `w.players` (dict id→Player), `w.plist` (список), `w.enemies`, `w.bosses`, `w.agents`,
`w.structs`, `w.devs`, `w.pb` / `w.eb` (союзные/вражеские снаряды), `w.zones`, `w.areas`, `w.links`,
`w.fronts`, `w.beams`, `w.fx` (события для клиента), `w.rnd` (random.Random), `w.time`, `w.tick`,
`w.nav` (сетка стен), `w.hash` (пространственный хеш противников), `w.thash` (игроки, агенты, сооружения).
Множители сложности волны: `w.hp_mul`, `w.dmg_mul`, `w.spd_mul`.

### Бой
- `w.hurt_enemy(e, dmg, ctx, x=0, y=0)` — урон по противнику (броня, уязвимость, щит, хуки попадания, гибель). Возвращает фактический урон.
- `w.kill_enemy(e, ctx)` — гибель (награды, хуки `kill`, `on_death` типа).
- `w.explode(x, y, r, dmg, ctx, kind=0, hit_players=0)` — взрыв по противникам; `hit_players` — урон по игрокам.
- `w.hurt_player(p, dmg, ctx=None, kind=0)` — урон игроку (броня `K/(K+броня)`, барьер, неуязвимость, хук `hurt`, смертельное падение → хук `lethal` → `down_player`).
- `w.heal_player(p, amount, src=None)` → `(восстановлено, избыток)`; `w.add_barrier(p, amount)`.
- `w.hurt_unit(u, dmg, ctx)` — урон агенту/сооружению; `w.hurt_dev(d, dmg, ctx)` — урон разработчику/вспомогательному объекту.
- `w.enemy_explode(e, rad, edmg, pdmg)` — взрыв противника по игрокам и союзным единицам (без наград).
- `w.add_status(ent, kind, power, dur, src=None, stacks=1, set=False)`; `w.clear_status`, `w.cleanse(ent)`, `w.has_status`.
  Статусы: `slow, stun, root, hypno, suppress, paral` (контроль), `burn, poison` (периодический урон),
  `vuln, weak, armor_down, mark, amp, shred, corr, res, dmg_down` (отрицательные),
  `dmg_up, aura_dmg, rate_up, speed_up, armor_up, cdr_up, regen_up, heal_up, invuln, thorns, resist` (положительные).
  `power` — прибавка (доля: 0,3 = +30%); `set=True` — задать значение вместо прибавления.
- `w.knock(e, dx, dy, force)`, `w.pull(e, x, y, force, stop=24)` — отталкивание/притяжение противника.
- `w.clear_enemy_bullets(x, y, r, ctx=None, convert=None)` — уничтожить вражеские снаряды; `convert(b)` — преобразовать.
- `w.reflect_bullets(x, y, r, ctx, mul=1)` — отразить вражеские снаряды в союзные.
- `w.announce(text)` — объявление всей команде.

### Снаряды
- `w.fire(kind, x, y, vx, vy, dmg, ctx, r=None, life=1.2, fl=0, pierce=0, tgt=None, turn=0, acc=0, d=None, owner=None)` — союзный снаряд.
- `w.efire(kind, x, y, vx, vy, dmg, src=None, r=None, life=4, fl=0, d=None, ctx=None, pierce=0)` — вражеский.
- Флаги `PF_*` (`sgame.defs`): `GHOST` (сквозь стены), `PIERCE`, `WALL_BOUNCE`, `ENEMY_BOUNCE`, `HOMING` (нужны `tgt`, `turn`),
  `SPLIT` (осколки; `d['when']` = `'hit'` или `'end'`, `d['sn']` — сколько), `EXPLODE` (`d['er']` радиус, `d['em']` доля урона),
  `NOCOLLIDE`, `INTERCEPT` (при попадании чистит вражеские снаряды, `d['ir']`), `PUSH` (`d['push']`), `NOCONTACT`, `ACCEL` (`acc`), `HYPNO`.
- Словарь `d` снаряда: `status` = кортеж `(kind, power, dur)` — статусы при попадании; `br` — дальность рикошета;
  `sk`, `sr`, `sa`, `sm`, `sl` — вид/размер/разброс/урон/время осколков; `wm` — множитель урона; `tick(w, p, dt)` — своё обновление;
  `inherit` — осколки наследуют модификаторы.
- Виды снарядов: `sgame.defs.pk(name, r, shape, color, **extra)` (вызывайте в своём модуле).
  Формы: `circle, ring, square, diamond, star, tri, capsule, rocket, glow, bolt, glyph (ch=...), stick, drop, blob`.

### Опасности
- `w.zone(shape, x, y, r, delay, dmg, team, src=None, kind=0, owner=None, **kw)` — предупреждаемая зона
  (`Z_CIRCLE, Z_RECT, Z_SECTOR, Z_LINE`; `kw`: `w, h, ang, arc, rep, gap, follow, d`). `team=ENEMY` бьёт игроков и союзные единицы,
  `team=ALLY` — противников. В `d`: `status`, `knock`, `pull`, `devs` (множитель урона по разработчику), `pre(w,z)`, `post(w,z)`, `on_hit(w,z,t)`.
- `w.area(kind, x, y, r, life, iv, team, fn, power=0, owner=None, src=None, **kw)` — постоянная область; `fn(w, a)` вызывается раз в `iv` с.
  Готовые: `area_damage, area_heal, area_player_status, area_intercept, area_pull, area_bend, area_weaken` (`sgame.hazards`).
- `w.front(team, x, y, ang, speed, maxd, width, dmg, ctx, kind=0, owner=None, thick=26, fl=0, d=None)` — фронт волны
  (каждая цель поражается один раз; хук `fhit`; `d['on_hit'](w, f, e)`).
- `w.beam(team, x0, y0, x1, y1, width, dps, ctx, kind=0, owner=None, life=0.2, iv=0.1, fl=0, d=None, src=None)` — луч (урон раз в `iv`).
- `w.link(a, b, kind, team, life, iv=0.5, power=0, fn=None, src=None, d=None)` — связь между сущностями (`link_danger` — урон по пересекающим).

### Единицы
- `w.spawn_agent(owner, kind, x, y, mode=AS_ROAM, follow=None, life=0, sup=False, hp_mul=1)` — агент.
  Специализации (битовая маска, сочетаются): `AS_ASSAULT, AS_HEAVY, AS_SNIPER, AS_MEDIC, AS_GUARD, AS_BUFFER, AS_SABOTAGE, AS_BOMB`; режимы `AS_ROAM, AS_FOLLOW`.
- `w.spawn_struct(owner, kind, x, y, temp=0)` — сооружение: `ST_TURRET, ST_ARTY, ST_LASER, ST_SERVICE, ST_SHIELD, ST_INTERCEPT, ST_NODE, ST_WALL`.
- `w.teleport(p, x, y)` — перемещение игрока (True, если точка доступна).

### События и хуки
Производные эффекты идут через очередь `w.evq` с бюджетом на тик. Хук: `h(w, p, ctx, a, b, c)`; регистрация —
`p.hooks.setdefault(et, []).append(fn)` (в `apply` улучшения). События:

| событие | a | b | c | когда |
|---|---|---|---|---|
| `tick` | dt | 0 | 0 | каждый тик |
| `attack` | выстрелов | 0 | 0 | залп основной атаки |
| `shot` | снаряд | — | — | синхронно при создании снаряда игрока (можно изменить) |
| `phit` | снаряд | противник | урон | синхронно при попадании снаряда |
| `hit` | противник | урон | 0 | любое попадание игрока (в очереди) |
| `kill` | противник | инфо о снаряде или None | 0 | гибель от игрока |
| `pend` | снаряд | причина | — | синхронно при исчезновении снаряда |
| `bounce` | снаряд | 0 стена / 1 противник | 0 | отражение |
| `explode` | x | y | r | взрыв игрока |
| `hurt` | урон | 0 | 0 | игрок получил урон |
| `lethal` | урон | — | — | синхронно, сигнатура `h(w, p, ctx, dmg)`; вернуть True = предотвратить падение |
| `heal` | цель | восстановлено | избыток | игрок кого-то лечил |
| `healed` | восстановлено | избыток | 0 | игрока лечили |
| `cast` | слот | 0 | 0 | применена способность |
| `reload`, `reloaded` | 0 | 0 | 0 | перезарядка |
| `status` | цель | вид | 0 | игрок наложил статус |
| `intercept` | x | y | сколько | уничтожены вражеские снаряды |
| `fhit` | фронт | противник | 0 | фронт волны поразил цель |
| `bhit` | луч | противник | урон | луч поразил цель |
| `unit_spawn`, `unit_die` | единица | 0 | 0 | агент/сооружение |
| `wave_start` | 0 | 0 | 0 | начало волны |
| `down`, `revive` | 0 / спасённый | 0 | 0 | падение / спасение |

`Ctx` (`sgame.entities`): `src` (игрок-источник), `origin` (строка: `'primary','alt','shift','q','dot','aura','orbit','agent','struct','drone','wave','res','expl','shard','echo','reflect','thorns','auto','hypno'`),
`depth` (глубина цепной реакции), `chain`, `fl` (флаги `CF_*`), `proj`, `unit`. Производный контекст: `ctx.child(origin, fl=0, x=0, y=0)`.
Глубина ограничена `MAX_CHAIN_DEPTH` — цепочки конечны.

## 3. Класс (`sgame/classes/<id>.py`)

```python
from .base import ClassDef, cast, ctx, register_class, ring, volley_angles
class X(ClassDef):
    id = 'x'; name = 'Имя'; color = '#...'; desc = '...'; role = '...'
    base = dict(max_hp=100.0, armor=0.0, regen=0.5, speed=240.0, mag=0.0, charges=0.0, proj_count=1)
    keys = ('x_key1', ...)        # классовые моды (нули при старте)
    cds = {'alt': 10.0, 'shift': 4.0, 'q': 0.0}
    def init(self, w, p): ...            # p.c — состояние класса
    def recalc(self, w, p): ...          # производные величины в p.c из p.s (характеристики) и p.mods
    def tick(self, w, p, dt): ...         # таймеры, ауры, дроны, восстановление зарядов
    def primary(self, w, p): ...         # ЛКМ (пока удерживается)
    def secondary(self, w, p): ...       # ПКМ
    def shift(self, w, p): ...           # Shift
    def q(self, w, p): ...               # Q
    def reload(self, w, p): ...          # R
    def use(self, w, p): ...             # E, если рядом нет павшего союзника
    def card_extra(self, w, p): return ()   # [(название, значение)] для панели характеристик
register_class(X())
```
- `cast(w, p, slot, base_cd)` — проверка готовности и запуск перезарядки (`p.cd[slot]`, `p.cdmax[slot]`); `ctx(w, p, origin)` — контекст атаки.
- Характеристики игрока `p.s`: `max_hp, armor, regen, speed, dmg, rate, proj_speed, proj_count, proj_size, range, mag, reload,
  charges, charge_regen, cdr, buff, debuff, cc_res, heal, barrier, lifesteal, crit, crit_mul, dmg_elite, dmg_norm`.
  Общий урон `p.s['dmg']` и частота `p.s['rate']` должны усиливать основную механику класса.
- Ввод: `p.inp` (`mx, my, aim, ax, ay, fire, alt, use`), `p.aim`, `p.ax/p.ay` — точка курсора в мире.
- Ограничение: не чаще одного срабатывания основной атаки за тик (`max(DT, 1/rate)`).

## 4. Улучшения (`sgame/upg/<класс>.py`)

```python
from ..upgrades import up
from .common import hook
up('x_dmg', 'Название', 'Описание эффекта', 'x', rar=1, kind='repeat', max=None, tags=('dmg',), mods={'x_key1': 20.0})
```
- `rar`: 0 обычное, 1 необычное, 2 редкое, 3 эпическое, 4 легендарное. `kind`: `base, unlock, dep, unique, repeat, tradeoff, legendary`.
- `max=None` — повторяемое без потолка; `max=1` — уникальное. `req` — callable(p) или кортеж id (зависимость).
- `mods` — прибавки к `p.mods` (универсальные ключи в `sgame.stats.MOD_KEYS`, классовые — в `keys` класса).
- `apply(w, p, lvl)` — свой код; хуки регистрируйте через `hook(p, 'kill', fn)` (см. `sgame/upg/spammer.py`).
- `tags` — мягкое взвешивание: развитое направление чаще выпадает.
- **У каждого класса ровно 15 легендарных талантов** (`kind='legendary', rar=4, max=1`, id `<класс>_l_*`) и 5 компромиссных
  (`kind='tradeoff', max=1`). Описание должно точно соответствовать реализации.

## 5. Противники (`sgame/enemies/fam<N>_<тема>.py`, семейство N = этап − 1)

```python
from .core import enemy, chase, ranged, charger, bomber, tank, buffer, drifter, seeker, splitter_death
E = enemy('key', 'Имя', fam, hp, spd, r, dmg, beh=chase, cost=1.0, prog=1.0, cur=1, role='swarm', **params)
```
- `role`: `swarm, ranged, elite, support, siege, special`. `cost` — цена в бюджете волны (0 — не попадает в волны).
- `tmode`: `player` (по умолчанию), `dev`, `struct`, `unit`, `nearest`; `dev_dmg` — урон по разработчику при контакте.
- Флаги: `EF_GHOST, EF_FLY, EF_NOCONTACT, EF_NOKNOCK, EF_SHIELD`; `init(w, e)`, `on_death(w, e, ctx)`, `on_hit(w, e, dmg, ctx)`.
- Поведение `beh(w, e, dt)` задаёт `e.vx, e.vy`; движение, расталкивание, контактный урон и стены — общие.
  Поля состояния: `e.t, e.t2, e.cd, e.a, e.b, e.c, e.ang, e.d` (dict), `e.tgt`, `e.los`. Помощники: `w.chase(e, spd)`, `w.move_to`,
  `w.enemy_shot(e, kind, ang, spd, dmg=None, **kw)`, `w.aim_at(e, t)`, `w.enemies_in(x, y, r, out)`, `w.nearest_enemy`.
- Боссы всегда `EF_BOSS`; призванные (`ctx` не None) не дают наград.

## 6. Преподаватели (`sgame/bosses/b<N>_<имя>.py`)

```python
from .core import BossDef, register_boss, rep, ring, fan, aimed, zone_circle, zone_sector, zone_line, zones_on_players, summons, grav_pull
class B(BossDef):
    stage = 1; key = '...'; name = '...'; discipline = '...'; r = 58.0; spd = 86.0; dmg = 22.0; color = '#...'
    attacks = {'имя': (fn, длительность_с), ...}       # fn(w, e, at, dt) -> True, когда атака закончена
    def rotation(self, w, e): return (...)              # порядок атак (может зависеть от здоровья)
register_boss(B())
```
- Босс уязвим всегда; неуязвимых фаз нет. Опасные области — только через `w.zone` с телеграфом.
- `rep(e, key, interval, at)` — повторитель внутри атаки. Состояние — в `e.d`.
- Особые атаки по порогу здоровья — один раз и только если босс жив.

## 7. Боты (`sgame/bots.py`)

Боты заполняют команду и используются во всех автоматических прогонах. Раз в три тика бот
перебирает 16 направлений и «стоять на месте»: для каждого считается стоимость (попадания
вражеских снарядов в ближайшие 0,4 с, сближение с врагами на горизонте до 0,8 с, зоны, фронты,
лучи, стены, расхождение с целью) и берётся направление с наименьшей стоимостью. Прицел — с
упреждением по скорости снаряда класса (`p.c['speed']`, если есть).

При добавлении класса укажите его в двух таблицах `sgame/bots.py`:
- `BOT_STYLE` — предпочтительная дистанция до цели и дистанция, ближе которой бот не стреляет;
- `BOT_SHIFT` — как класс использует Shift: `dash` (рывок), `burst` (отталкивание и очистка),
  `buff` (усиление), `barrier` (барьер), `swap` (обмен местами с агентом), `reflect` (отражение
  снарядов), `heal` (возврат в прошлое с лечением).

## 8. Проверка

```
python tests/content_check.py [класс]              # полнота и работоспособность
python tests/smoke.py 1 9 campus <класс> 0.05       # бот проходит 9 волн (0.05 — входящий урон по боту)
python tests/bosstest.py <этап 1..9> 60 <класс>    # бой с преподавателем
python tests/balance.py --coop 4                   # сводка баланса по всем классам
```
Спецификация игры (описания классов, талантов, противников, преподавателей):
`C:\Users\Ivan\.minimax\v2\assets\2026\12\05\14-06-40-172-asset_20261205-140640-172_2e61f6f92aa2_faefb651-Промт-убийца.md`
(классы — строки 508–1182, улучшения — 1186–1330, бестиарий — 1580–1924, цвета классов — 2101–2112).
