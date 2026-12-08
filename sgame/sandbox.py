# -*- coding: utf-8 -*-
"""Песочница: команды разработчика для проверки механик, билдов и нагрузки.

Включается режимом «Песочница» в лобби: волны не идут, врагов создаёт игрок.
"""
import math

from . import upgrades
from .defs import E_SMALL, EF_BOSS
from .enemies.core import ETYPES
from .upgrades import UPS, UP_LIST, eligible, give

SCENARIOS = {
    'A': dict(players=1, enemies=100, pb=200, eb=300),
    'B': dict(players=4, enemies=300, pb=800, eb=1200),
    'C': dict(players=8, enemies=500, pb=2000, eb=3000),
    'D': dict(players=8, enemies=1000, pb=4000, eb=6000),
}
REFILL_PER_TICK = 240     # сколько сущностей песочница добирает за один тик: всплески сглажены,
                          # но сценарий D (около 150 снарядов в тик на замену) держится полностью


def _hold_position(w, enemy, dt):
    enemy.vx = enemy.vy = 0.0


class Sandbox:
    def __init__(self, w):
        self.w = w
        self.load = None
        self.god = False
        self.play_wave = False

    def command(self, p, m):
        w = self.w
        cmd = m.get('cmd')
        if cmd == 'give':
            uid = m.get('id')
            upgrade = UPS.get(uid)
            if upgrade is not None and (upgrade.cls is None or upgrade.cls == p.cls):
                levels = max(1, min(100, int(m.get('n', 1))))
                if upgrade.max is not None:
                    levels = max(0, min(levels, upgrade.max - p.ups.get(uid, 0)))
                if not levels:
                    p.msgs.append({'t': 'nope', 'msg': 'Достигнут максимальный уровень: ' + upgrade.name})
                    return
                for _ in range(levels):
                    give(w, p, uid)
                p.msgs.append(w.you_msg(p))
            else:
                p.msgs.append({'t': 'nope', 'msg': 'Для этого класса недоступно улучшение ' + str(uid)})
        elif cmd == 'rand':
            n = max(1, min(500, int(m.get('n', 10) or 10)))
            for _ in range(n):
                # A grant can unlock or invalidate other upgrades, including unlimited ones.
                pool = [u for u in UP_LIST if eligible(p, u)]
                if not pool:
                    break
                u = pool[w.rnd.randrange(len(pool))]
                give(w, p, u.id)
            p.msgs.append(w.you_msg(p))
        elif cmd == 'upall':
            cls = m.get('cls') or p.cls
            if cls != p.cls:
                p.msgs.append({'t': 'nope', 'msg': 'Таланты можно выдать только своему классу'})
                return
            for u in UP_LIST:
                if u.cls == p.cls and u.kind == 'legendary' and eligible(p, u):
                    give(w, p, u.id)
            p.msgs.append(w.you_msg(p))
        elif cmd == 'enemy':
            tid = int(m.get('type', 0) or 0)
            n = max(1, min(3000, int(m.get('n', 10) or 10)))
            if 0 <= tid < len(ETYPES) and not (ETYPES[tid].flags & EF_BOSS):
                offset = m.get('offset')
                if isinstance(offset, list) and len(offset) == 2 and n == 1:
                    dx, dy = offset
                    if not all(isinstance(v, (int, float)) and abs(v) <= 650 for v in offset):
                        return
                    pos = w.nav.nearest_free(p.x + dx, p.y + dy, ETYPES[tid].r)
                    health = m.get('hp_scale', 50.0)
                    if pos is not None and isinstance(health, (int, float)) and 0.25 <= health <= 50.0:
                        target = w.spawn_enemy(tid, *pos, None, 0, hp_mul=health)
                        if target is not None and m.get('hold_position') is True:
                            target.beh = _hold_position
                    return
                for _ in range(n):
                    if m.get('near') is True:
                        x, y = self.spot(195.0, 250.0, ETYPES[tid].r, center=(p.x, p.y))
                    else:
                        x, y = self.spot(350.0, 1100.0)
                    w.spawn_enemy(tid, x, y, None, 0, hp_mul=50.0)
        elif cmd == 'destroy_structure':
            target = next((s for s in w.structs if s.id == m.get('id') and s.owner is p and not s.dead), None)
            if target is not None:
                w.hurt_unit(target, target.max_hp * 10)
        elif cmd == 'defeat_enemy':
            target = next((e for e in w.enemies if e.id == m.get('id') and not e.dead), None)
            if target is not None:
                w.kill_enemy(target, None)
        elif cmd == 'boss':
            from .bosses import BOSSES
            from .director import BOSS_HP
            st = max(1, min(9, int(m.get('stage', 1) or 1))) - 1
            b = BOSSES[st]
            tid = [d.id for d in ETYPES if (d.flags & EF_BOSS) and d.fam == st]
            if b is not None and tid:
                x, y = self.boss_position(p, b.r * b.scale)
                e = w.spawn_enemy(tid[0], x, y, None, 0, hp_mul=BOSS_HP, scale=b.scale)
                if e is None:
                    return
                b.start(w, e, ())
                w.fx.append(('boss', e.type, e.id))
                attack = m.get('attack')
                if isinstance(attack, str) and attack in b.attacks:
                    e.d.update(atk=attack, at=0.0, dur=b.attacks[attack][1], rep={})
                    w.fx.append(('boss_atk', e.id, attack))
        elif cmd == 'wave':
            from .world import TOTAL_WAVES
            self.load = None
            self.play_wave = True
            w.dir.wave = max(1, min(TOTAL_WAVES, int(m.get('wave', 1)))) - 1
            w.start_wave()
        elif cmd == 'reset':
            w.player_dmg_mul = 1.0
            w.start()
        elif cmd == 'clear':
            self.play_wave = False
            w.enemies = []
            w._enemy_hash_dirty = True
            w.bosses = []
            w.clear_hostile_projectiles()
            w.zones = [z for z in w.zones if z.team == 0]
            w.zone_aftermath = type(w.zone_aftermath)(item for item in w.zone_aftermath if item[2].team == 0)
            w.areas = [a for a in w.areas if a.team == 0]
            w.links = []
            w.fronts = [f for f in w.fronts if f.team == 0]
            w.beams = [b for b in w.beams if b.team == 0]
            w.st_enemies = []
        elif cmd == 'scenario':
            name = m.get('name')
            if name in SCENARIOS:
                sc = SCENARIOS[name]
                self.load = dict(sc)
                w.hp_mul = 1000.0        # противники не умирают: нагрузка держится ровной
                self._fill_bots(sc['players'] - len([q for q in w.plist if q.online or q.bot]))
        elif cmd == 'stop':
            self.load = None
        elif cmd == 'god':
            self.god = not self.god
            w.player_dmg_mul = 0.02 if self.god else 1.0
            p.msgs.append({'t': 'nope', 'msg': 'Бессмертие: ' + ('включено' if self.god else 'выключено')})
        elif cmd == 'stat':
            k = m.get('k')
            v = max(0.1, min(1000.0, float(m.get('v', 1) or 1)))
            key = {'dmg': 'dmg_mul', 'hp': 'hp_pct', 'speed': 'speed_pct', 'rate': 'rate_pct'}.get(k)
            if key:
                p.mods[key] = v if key == 'dmg_mul' else (v - 1.0) * 100.0
                w.recalc(p)
                p.hp = p.max_hp
                p.msgs.append(w.you_msg(p))
        elif cmd == 'money':
            # выдать валюту для проверки экономики (магазин, передачи)
            n = max(0, min(1000000, int(m.get('n', 500) or 0)))
            p.wallet += n
            p.msgs.append(w.you_msg(p))

    def boss_position(self, p, radius):
        """По возможности ставит преподавателя в видимой части той же аудитории."""
        w = self.w
        for distance in (310.0, 245.0, 385.0):
            for i in range(16):
                angle = p.aim + i * math.tau / 16.0
                x = p.x + math.cos(angle) * distance
                y = p.y + math.sin(angle) * distance
                if w.nav.is_free(x, y, radius + 8.0) and w.nav.los(p.x, p.y, x, y):
                    return x, y
        return self.spot(380.0, 700.0, radius + 8.0)

    def spot(self, rmin, rmax, radius=16.0, center=None):
        """Свободная точка на расстоянии rmin..rmax от ближайшего игрока."""
        w = self.w
        dev = w.devs[0] if w.devs else None
        cx, cy = center if center is not None else (dev.x, dev.y) if dev else (w.map_w / 2, w.map_h / 2)
        for _ in range(30):
            a = w.rnd.random() * math.pi * 2
            r = w.rnd.uniform(rmin, rmax)
            x = cx + math.cos(a) * r
            y = cy + math.sin(a) * r
            if w.nav.is_free(x, y, radius):
                return x, y
        return w.map_w / 2, w.map_h / 2

    def _fill_bots(self, n):
        w = self.w
        from .classes.base import CLASS_ORDER
        for _ in range(max(0, n)):
            if len(w.plist) >= 8:
                break
            cls = next((c for c in CLASS_ORDER if w.free_class(c)), CLASS_ORDER[0])
            w.add_player('bot%d' % w.next_pid, 'Бот-песочница', cls, bot=True)

    def step(self):
        """Поддерживает нагрузку сценария: число противников и снарядов."""
        sc = self.load
        if not sc:
            return
        w = self.w
        rnd = w.rnd
        tid = 0
        for d in ETYPES:
            if d.cost > 0 and not (d.flags & EF_BOSS):
                tid = d.id
                break
        alive = len(w.enemies)
        n = 0
        while alive < sc['enemies'] and n < REFILL_PER_TICK:
            x, y = self.spot(200.0, 1600.0)
            w.spawn_enemy(tid, x, y, None, 0)
            alive += 1
            n += 1
        from .entities import make_ctx
        p = w.plist[0] if w.plist else None
        cx = make_ctx(p, 'primary') if p is not None else None
        n = 0
        while len(w.eb) < sc['eb'] and n < REFILL_PER_TICK:
            x, y = self.spot(100.0, 1500.0)
            a = rnd.random() * 6.283
            w.efire(E_SMALL, x, y, math.cos(a) * 220.0, math.sin(a) * 220.0, 1.0, life=5.0)
            n += 1
        n = 0
        while cx is not None and len(w.pb) < sc['pb'] and n < REFILL_PER_TICK:
            x, y = self.spot(100.0, 1500.0)
            a = rnd.random() * 6.283
            n += 1
            w.fire(0, x, y, math.cos(a) * 500.0, math.sin(a) * 500.0, 0.0, cx)
