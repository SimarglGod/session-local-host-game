# -*- coding: utf-8 -*-
"""Сетевой протокол: бинарные снимки состояния и сообщения JSON.

Снимок (little-endian) содержит только то, что нужно рисовать:
  * игроков, противников, агентов, сооружения, защищаемые объекты;
  * зоны, области, связи, фронты волн, лучи;
  * «сложные» снаряды (самонаведение, отражения, ускорение) — простые передаются событиями
    появления и исчезновения, клиент достраивает их траекторию сам;
  * события эффектов (попадания, взрывы, объявления).
Позиции — uint16 с шагом 1/8 px (до 8191 px), скорости — int16 с шагом 1/8 px/с.
"""
import heapq
import struct
from itertools import chain

from .classes.base import CLASSES, CLASS_ORDER
from .abilities import definitions
from .config import ATTACK_VISUAL_TIME, TICK_HZ, SNAP_EVERY, DIFFICULTIES, PACK_COST, PACK_RARITY
from .economy import valid_tx
from .defs import EF_BOSS, EF_DEAD, EF_ELITE, EF_GHOST, EF_SHIELD, EF_SUMMONED, PKINDS
from .units import AS_GUARD
from .enemies.core import ETYPES
from .hazards import BF_CASCADE, ZF_CANCELLED, ZONE_AFTERGLOW
from .maps import MAP_ORDER, get_map
from .upgrades import UP_LIST
from .units import ST_NAMES, ST_R
from .classes.deployer import DP_DEPLOY_R

MAGIC = 0x53
VERSION = 7
P8 = 8.0
TAU = 6.283185307179586
AUX_KINDS = ('power', 'service', 'compute', 'storage')
ENEMY_FACING = {
    'reptiloid': 'right', 'dbrat': 'right', 'dbelephant': 'left',
    'badlaunch': 'velocity', 'cursor': 'velocity', 'pointer': 'velocity',
}
MAX_ALLY_CPX = 512       # союзные эффекты можно приближённо отрисовать при переполнении
MAX_CASCADE_VISUALS = 256

PHASES = ('lobby', 'countdown', 'wave', 'break', 'victory', 'defeat')
PHASE_ID = {p: i for i, p in enumerate(PHASES)}

S_HEADER = struct.Struct('<BBBBIdBBHHfHBB')
S_PLAYER = struct.Struct('<HHHhhBBBBffffBBBBBffffIBHHf')
S_ENEMY = struct.Struct('<IHHHBBBBBB')
S_AGENT = struct.Struct('<IBHHHBBB')
S_STRUCT = struct.Struct('<IBBHHBBBBB')
S_DEV = struct.Struct('<BBHHfffB')
S_ZONE = struct.Struct('<IBBBHHHHHBBHHB')
S_AREA = struct.Struct('<IBBBHHHB')
S_LINK = struct.Struct('<IBBIIB')
S_FRONT = struct.Struct('<IBBHHBHHHH')
S_BEAM = struct.Struct('<IBBHHHHBB')
S_BEAM_MUZZLE = struct.Struct('<Hhh')
S_MARK = struct.Struct('<BBHHHB')
S_CPX = struct.Struct('<IHHhhBBB')
S_PSPAWN = struct.Struct('<IBBBHHhh')
S_PDESPAWN = struct.Struct('<IBHH')
S_H2 = struct.Struct('<H')
S_B = struct.Struct('<B')
S_F = struct.Struct('<f')
S_F3 = struct.Struct('<fff')
S_F5 = struct.Struct('<fffff')

# события: имя -> (код, формат); 'T' — строка (длина + utf-8)
FX = {
    'hit': (1, '<fffH'),
    'kill': (2, '<ffHB'),
    'boom': (3, '<fffB'),
    'strike': (4, '<fffBB'),
    'hurt': (5, '<HfB'),
    'down': (6, '<H'),
    'dead': (7, '<H'),
    'revive': (8, '<H'),
    'cast': (9, '<HB'),
    'reload': (10, '<H'),
    'as': (11, '<HHH'),
    'pulse': (12, '<fffB'),
    'link': (13, '<ffffB'),
    'ann': (14, '<T'),
    'text': (15, '<ffBT'),
    'wave': (16, '<HBB'),
    'boss': (17, '<HI'),
    'boss_atk': (18, '<IT'),
    'bossdead': (19, '<ffH'),
    'project': (20, '<H'),
    'win': (21, '<'),
    'lose': (22, '<'),
    'go': (23, '<'),
    'break': (24, '<'),
    'unit_die': (25, '<ffB'),
    'dev_hit': (26, '<Bf'),
    'warn': (27, '<fffB'),
    'teleport': (29, '<Hffff'),
    'pick': (30, '<H'),
    'shop': (31, '<HB'),
    'give': (32, '<HHI'),
    'shot': (33, '<H'),
    'chat': (34, '<HT'),
    'ping': (35, '<Hff'),
    'ready': (36, '<HB'),
    'upgrade': (37, '<HBB'),
}
# для записей со строкой: числовая часть пакуется одним вызовом, строка добавляется в конец
FX_STRUCT = {}
for _k, (_c, _f) in FX.items():
    if 'T' not in _f:
        FX_STRUCT[_k] = (_c, struct.Struct(_f), False)
    elif _f.endswith('T'):
        FX_STRUCT[_k] = (_c, struct.Struct(_f[:-1]), True)
    else:
        FX_STRUCT[_k] = None
FX_QUIZ = 28
FX_GENERIC = 99
S_I = struct.Struct('<I')
S_H = struct.Struct('<H')

# виды областей и связей могут задаваться строками: имя -> индекс (таблица отправляется клиенту)
KIND_IDS = {}


def kid(v):
    if type(v) is int:
        return v & 0xFF
    k = KIND_IDS.get(v)
    if k is None:
        k = KIND_IDS[v] = len(KIND_IDS) + 1
    return k


def kind_msg():
    return {'t': 'ak', 'k': [''] + list(KIND_IDS)}


def _u16(v):
    v = int(v * P8)
    return 0 if v < 0 else (65535 if v > 65535 else v)


def _i16(v):
    v = int(v * P8)
    return -32768 if v < -32768 else (32767 if v > 32767 else v)


def _u8(v):
    v = int(v)
    return 0 if v < 0 else (255 if v > 255 else v)


def _ang8(a):
    return _u8((a % TAU) / TAU * 256.0)


def _s(s):
    b = str(s).encode('utf-8')[:255]
    return bytes((len(b),)) + b


def _f(v):
    """Число -> float32 (с защитой от NaN/переполнения)."""
    v = float(v)
    if v != v:
        v = 0.0
    elif v > 3.0e38:
        v = 3.0e38
    elif v < -3.0e38:
        v = -3.0e38
    return v


def _pack_fx(ev):
    """Кодирует одно событие. Неизвестные и нестандартные события уходят как имя + числа.
    Событие никогда не теряется: иначе счётчик событий в снимке разойдётся с фактическим."""
    name = ev[0]
    try:
        if name == 'quiz':
            # (x, y, r, вопрос, варианты, правильный, угол)
            out = [S_B.pack(FX_QUIZ), S_F3.pack(_f(ev[1]), _f(ev[2]), _f(ev[3])), _s(ev[4]),
                   S_B.pack(len(ev[5]))]
            for a in ev[5]:
                out.append(_s(a))
            out.append(S_B.pack(_u8(ev[6])))
            out.append(S_F.pack(_f(ev[7])))
            return b''.join(out)
        ent = FX_STRUCT.get(name)
        if ent is not None:
            code, st, tail = ent
            vals = []
            payload = ev[1:]
            if tail:
                payload = [value for value in payload if not isinstance(value, str)]
            for a, c in zip(payload, st.format.lstrip('<')):
                if c == 'f':
                    vals.append(_f(a))
                elif c == 'B':
                    vals.append(_u8(a))
                elif c == 'H':
                    vals.append(int(a) & 0xFFFF)
                elif c == 'I':
                    vals.append(int(a) & 0xFFFFFFFF)
                else:
                    vals.append(a)
            res = S_B.pack(code) + st.pack(*vals)
            if tail:
                res += _s(next((a for a in ev[1:] if isinstance(a, str)), ''))
            return res
    except (struct.error, TypeError, ValueError):
        pass
    try:
        nums = [_f(a) for a in ev[1:] if isinstance(a, (int, float)) and not isinstance(a, bool)][:32]
        return S_B.pack(FX_GENERIC) + _s(name) + S_B.pack(len(nums)) + b''.join(S_F.pack(v) for v in nums)
    except Exception:  # noqa: BLE001
        return S_B.pack(FX_GENERIC) + _s(str(name)[:200]) + S_B.pack(0)


def build_snapshot(w):
    """Собирает бинарный снимок мира. Очищает накопленные события снарядов и эффектов."""
    out = []
    ap = out.append
    ph = PHASE_ID.get(w.phase, 0)
    d = w.dir
    ap(S_HEADER.pack(MAGIC, VERSION, 0, 0, w.tick & 0xFFFFFFFF, w.time, ph, _u8(d.stage), d.wave & 0xFFFF,
                     d.cycle & 0xFFFF, _f(w.phase_t), min(65535, max(0, d.left)), 1 if w.paused else 0, 0))
    # ---- игроки
    plist = w.plist
    attack_scale = 255.0 / ATTACK_VISUAL_TIME
    ap(S_B.pack(len(plist)))
    cls_idx = {c: i for i, c in enumerate(CLASS_ORDER)}
    for p in plist:
        inp = p.inp
        fl = (1 if p.downed else 0) | (2 if p.dead else 0) | (4 if not p.online else 0) | \
             (8 if (inp['fire'] and not p.downed and not p.dead) else 0) | (16 if p.dash_t > 0.0 else 0) | \
             (32 if p.inv > 0.0 else 0) | (64 if inp['alt'] else 0) | (128 if p.barrier > 0.0 else 0)
        hud = p.cdef.hud(w, p)
        cd = p.cd
        cdm = p.cdmax
        ap(S_PLAYER.pack(
            p.id & 0xFFFF, _u16(p.x), _u16(p.y), _i16(p.vx), _i16(p.vy), _ang8(p.aim), cls_idx.get(p.cls, 0), fl,
            _u8((p.attack_until - w.time) * attack_scale),
            _f(p.hp), _f(p.max_hp), _f(p.barrier), _f(p.wallet),
            _u8(cd['alt'] / cdm['alt'] * 255.0) if cd['alt'] > 0.0 else 0,
            _u8(cd['shift'] / cdm['shift'] * 255.0) if cd['shift'] > 0.0 else 0,
            _u8(cd['q'] / cdm['q'] * 255.0) if cd['q'] > 0.0 else 0,
            _u8(p.rev * 255.0), _u8(max(0.0, p.bleed) / 30.0 * 255.0),
            _f(hud[0] if len(hud) > 0 else 0.0), _f(hud[1] if len(hud) > 1 else 0.0),
            _f(hud[2] if len(hud) > 2 else 0.0), _f(hud[3] if len(hud) > 3 else 0.0),
            p.seq & 0xFFFFFFFF, *p.cdef.controls(w, p)))
    # ---- противники
    recs = []
    for e in w.enemies:
        fl = e.fl
        if fl & EF_DEAD or e.dead or e.hp <= 0.0:
            continue
        st = e.st
        sb = res = 0
        if st:
            if 'burn' in st:
                sb |= 1
            if 'poison' in st:
                sb |= 2
            if 'slow' in st:
                sb |= 4
            if 'stun' in st or 'root' in st or 'paral' in st:
                sb |= 8
            if 'hypno' in st:
                sb |= 16
            if 'vuln' in st or 'amp' in st:
                sb |= 32
            if 'res' in st:
                sb |= 64
                res = st['res'][2]
            if 'mark' in st:
                sb |= 128
        f = (1 if fl & EF_ELITE else 0) | (2 if fl & EF_BOSS else 0) | (4 if fl & EF_SUMMONED else 0) | \
            (8 if fl & EF_GHOST else 0) | (16 if fl & EF_SHIELD else 0) | (32 if e.flash > 0.0 else 0) | \
            (64 if e.tele > 0.0 else 0) | (128 if e.shield > 0.0 else 0)
        recs.append(S_ENEMY.pack(e.id & 0xFFFFFFFF, e.type & 0xFFFF, _u16(e.x), _u16(e.y),
                                 max(1, _u8(e.hp / e.max_hp * 255.0)), f, sb, _u8(e.r),
                                 _u8((e.attack_until - w.time) * attack_scale), _u8(res)))
    ap(S_H2.pack(len(recs)))
    ap(b''.join(recs))
    # ---- агенты
    recs = []
    for a in w.agents:
        if a.dead:
            continue
        modules = a.kind | (AS_GUARD if a.d.get('guard') else 0)
        recs.append(S_AGENT.pack(a.id & 0xFFFFFFFF, a.owner.id & 0xFF, modules & 0xFFFF, _u16(a.x), _u16(a.y),
                                 _u8(a.hp / a.max_hp * 255.0) if a.hp > 0.0 else 0,
                                 (1 if a.super else 0) | (2 if a.flash > 0.0 else 0) | (4 if a.follow is not None else 0) |
                                 (8 if a.d.get('elite_drone') else 0),
                                 _ang8(a.ang)))
    ap(S_H2.pack(len(recs)))
    ap(b''.join(recs))
    # ---- сооружения
    recs = []
    for s in w.structs:
        if s.dead:
            continue
        recs.append(S_STRUCT.pack(s.id & 0xFFFFFFFF, s.owner.id & 0xFF, s.kind & 0xFF, _u16(s.x), _u16(s.y),
                                  _u8(s.hp / s.max_hp * 255.0) if s.hp > 0.0 else 0,
                                  (1 if s.flash > 0.0 else 0) | (2 if s.temp > 0.0 else 0) |
                                  (4 if s.net >= 0 else 0) | (8 if s.d.get('shut') else 0) |
                                  (int(s.d.get('heat', 0.0) * 0.75 + 0.5) << 4),
                                  _u8(s.lvl), _u8(s.d.get('boost_glow', 0.0) * 255.0), _ang8(s.ang)))
    ap(S_H2.pack(len(recs)))
    ap(b''.join(recs))
    # ---- защищаемые объекты
    devs = w.devs
    ap(S_B.pack(len(devs)))
    for dv in devs:
        ki = 0 if dv.kind == 'dev' else 1 + AUX_KINDS.index(dv.kind)
        ap(S_DEV.pack(dv.id & 0xFF, ki, _u16(dv.x), _u16(dv.y), _f(dv.hp), _f(dv.max_hp), _f(dv.shield),
                      (1 if dv.dead else 0) | (2 if dv.flash > 0.0 else 0) | (4 if dv.shield > 0.0 else 0)))
    # ---- зоны
    aftermath = [(z, w.time - started, ZONE_AFTERGLOW, state)
                 for started, state, z in w.zone_aftermath if w.time - started < ZONE_AFTERGLOW]
    zones = aftermath + [(z, z.t, z.delay, 0) for z in w.zones if not z.fl & ZF_CANCELLED]
    ap(S_H2.pack(min(65535, len(zones))))
    for z, age, duration, state in zones[:65535]:
        ap(S_ZONE.pack(z.id & 0xFFFFFFFF, z.shape & 0xFF, z.team & 0xFF, kid(z.kind), _u16(z.x), _u16(z.y),
                       _u16(z.r), _u16(z.w), _u16(z.h), _ang8(z.ang), _u8(z.arc / TAU * 256.0),
                       min(65535, max(0, int(age * 1000.0))), min(65535, int(duration * 1000.0)), state))
    # ---- области
    ar = [a for a in w.areas if a.life > 0.0]
    ap(S_H2.pack(min(65535, len(ar))))
    for a in ar[:65535]:
        ap(S_AREA.pack(a.id & 0xFFFFFFFF, kid(a.kind), a.team & 0xFF, a.owner.id & 0xFF if a.owner else 0,
                       _u16(a.x), _u16(a.y), _u16(a.r), _u8(min(1.0, a.life / 3.0) * 255.0)))
    # ---- связи
    lk = w.links
    ap(S_H2.pack(min(65535, len(lk))))
    for l in lk[:65535]:
        ap(S_LINK.pack(l.id & 0xFFFFFFFF, kid(l.kind), l.team & 0xFF, getattr(l.a, 'id', 0) & 0xFFFFFFFF,
                       getattr(l.b, 'id', 0) & 0xFFFFFFFF, 255))
    # ---- фронты
    fr = w.fronts
    ap(S_H2.pack(min(65535, len(fr))))
    for f in fr[:65535]:
        ap(S_FRONT.pack(f.id & 0xFFFFFFFF, f.team & 0xFF, kid(f.kind), _u16(f.x), _u16(f.y), _ang8(f.ang),
                        _u16(f.dist), _u16(f.width), _u16(f.maxd), _u16(f.speed)))
    # ---- лучи
    bm = w.beams
    if len(bm) > MAX_CASCADE_VISUALS:
        visible = []
        cascades = 0
        for b in reversed(bm):
            if b.fl & BF_CASCADE:
                if cascades >= MAX_CASCADE_VISUALS:
                    continue
                cascades += 1
            visible.append(b)
        bm = visible[::-1]
    ap(S_H2.pack(min(65535, len(bm))))
    for b in bm[:65535]:
        muzzle = b.d.get('muzzle') if b.owner is not None and b.d else None
        art = ((b.d.get('glow', 0) << 1) | (64 if b.d.get('mirror') else 0)) if b.d else 0
        ap(S_BEAM.pack(b.id & 0xFFFFFFFF, b.team | art | (0x80 if muzzle else 0), kid(b.kind), _u16(b.x0), _u16(b.y0), _u16(b.x1),
                       _u16(b.y1), _u8(b.width), _u8(min(1.0, b.life / 0.2) * 255.0)))
        if muzzle:
            ap(S_BEAM_MUZZLE.pack(b.owner.id & 0xFFFF, _i16(muzzle[0]), _i16(muzzle[1])))
    # ---- визуальные метки классов (ауры, орбитальные шары и т. п.)
    mk = w.marks
    ap(S_H2.pack(min(65535, len(mk))))
    for m in mk[:65535]:
        ap(S_MARK.pack(m[0] & 0xFF, kid(m[1]), _u16(m[2]), _u16(m[3]), _u16(m[4]), _u8(m[5] * 255.0)))
    # ---- сложные снаряды
    cpx = [p for p in w.pb if p.snap]
    if len(cpx) > MAX_ALLY_CPX:
        pl = w.plist

        def _near(p):
            if not pl:
                return 0.0
            return min((p.x - q.x) ** 2 + (p.y - q.y) ** 2 for q in pl)

        cpx = heapq.nsmallest(MAX_ALLY_CPX, cpx, key=_near)
    hostile = [p for p in w.eb if p.snap]
    ap(S_H2.pack(len(cpx) + len(hostile)))
    for team, projectiles in enumerate((cpx, hostile)):
        for p in projectiles:
            ap(S_CPX.pack(p.id & 0xFFFFFFFF, _u16(p.x), _u16(p.y), _i16(p.vx), _i16(p.vy),
                          p.kind & 0xFF, team, _u8(p.r)))
    # ---- появления и исчезновения снарядов: (id, вид, команда, x, y, vx, vy, r)
    # Начальная позиция в пакете соответствует времени снимка, а не более раннему spawn.
    gone = {it[0] for it in w.pdespawn}
    fresh = {it[0] for it in w.pspawn if it[0] not in gone}
    ps = [(p.id, p.kind, p.team, p.x, p.y, p.vx, p.vy, p.r)
          for p in chain(w.pb, w.eb) if p.id in fresh] if fresh else []
    ap(S_H2.pack(min(65535, len(ps))))
    for it in ps[:65535]:
        ap(S_PSPAWN.pack(it[0] & 0xFFFFFFFF, it[1] & 0xFF, it[2] & 0xFF, _u8(it[7]), _u16(it[3]), _u16(it[4]),
                         _i16(it[5]), _i16(it[6])))
    pd = w.pdespawn
    ap(S_H2.pack(min(65535, len(pd))))
    for it in pd[:65535]:
        ap(S_PDESPAWN.pack(it[0] & 0xFFFFFFFF, it[1] & 0xFF, _u16(it[2]), _u16(it[3])))
    w.pspawn = []
    w.pdespawn = []
    # ---- события
    fxs = w.fx
    ap(S_H2.pack(min(65535, len(fxs))))
    ap(b''.join(_pack_fx(ev) for ev in fxs[:65535]))
    w.fx = []
    ns = getattr(w, 'netstat', None)
    if ns is not None:
        pj = w.proj
        ap(S_F5.pack(_f(ns.get('tick_ms', 0.0)), _f(ns.get('snap_ms', 0.0)), _f(ns.get('kbps', 0.0)),
                     _f(pj.prog / pj.need if pj.need > 0 else 0.0), _f(pj.done)))
    return b''.join(out)


def world_defs(w):
    """Таблицы определений карты для клиента."""
    m = w.map
    return {
        'w': m['w'], 'h': m['h'], 'gw': m['gw'], 'gh': m['gh'], 'cell': 40,
        'rects': m['rects'], 'decals': m['decals'],
        'devs': [[k, x, y] for k, x, y in m['devs']],
        'spawns': m['spawns'],
    }


def static_defs():
    from .bosses import BOSSES

    return {
        'pk': [[d['name'], d['r'], d['shape'], d['color'], d.get('ch', '')] for d in PKINDS],
        'et': [[d.id, d.key, d.name, d.fam, d.r, d.sprite, d.flags, d.role, ENEMY_FACING.get(d.key, 'fixed')]
               for d in ETYPES],
        'skills': definitions(),
        'cls': [[c, CLASSES[c].name, CLASSES[c].color, CLASSES[c].desc, CLASSES[c].role] for c in CLASS_ORDER],
        'maps': [[n, get_map(n)['title']] for n in MAP_ORDER],
        'modes': [['session', 'Сессия'], ['endless', 'Вечная сессия'], ['sandbox', 'Песочница']],
        'build': {'range': DP_DEPLOY_R, 'types': list(zip(ST_NAMES, ST_R))},
        'bossAttacks': [list(b.attacks) for b in BOSSES],
        'economy': {'prices': list(PACK_COST), 'rarities': PACK_RARITY},
        'stages': 9,
        'ups': len(UP_LIST),
        'ver': VERSION,
        'timing': {'simulationHz': TICK_HZ, 'snapshotHz': TICK_HZ / SNAP_EVERY},
        'difficulties': list(DIFFICULTIES),
    }


def lobby_msg(w, host):
    taken = {}
    for p in w.plist:
        if p.online or p.bot:
            taken[p.cls] = p.id
    return {'t': 'lobby', 'host': host, 'cfg': w.cfg, 'phase': w.phase, 'paused': w.paused,
            'players': [{'id': p.id, 'name': p.name, 'cls': p.cls, 'bot': p.bot, 'online': p.online,
                         'ready': p.ready} for p in sorted(w.plist, key=lambda q: q.id)],
            'taken': taken}


def handle_msg(w, p, m, is_host):
    """Обработка сообщения клиента (кроме входа и лобби). Возвращает True, если нужен ответ лобби."""
    t = m.get('t')
    if t == 'in':
        w.set_input(p, m)
    elif t == 'pick':
        if not w.pick(p, m.get('k'), m.get('s')):
            p.msgs.append({'t': 'nope', 'msg': 'Это улучшение уже недоступно'})
            p.msgs.append(w.pending_cards(p) if p.cards else {'t': 'cards', 'c': None, 'src': ''})
    elif t == 'buy':
        if w.phase != 'break' and not (w.sbx is not None and w.phase == 'wave'):
            p.msgs.append({'t': 'nope', 'msg': 'Магазин работает в перерыве или песочнице'})
        elif not valid_tx(m.get('tx')) or not w.eco.buy(p, m.get('pack'), m.get('tx')):
            p.msgs.append({'t': 'nope', 'msg': 'Покупка недоступна'})
        else:
            p.msgs.append(w.you_msg(p))
    elif t == 'give':
        if not valid_tx(m.get('tx')) or not w.eco.transfer(p, m.get('to'), m.get('n'), m.get('tx')):
            p.msgs.append({'t': 'nope', 'msg': 'Передача не выполнена'})
        else:
            q = w.players.get(m.get('to'))
            p.msgs.append(w.you_msg(p))
            if q is not None:
                q.msgs.append(w.you_msg(q))
    elif t == 'ready':
        p.ready = bool(m.get('v'))
        w.fx.append(('ready', p.id, 1 if p.ready else 0))
        return True
    elif t == 'chat':
        msg = m.get('msg')
        if isinstance(msg, str):
            msg = ' '.join(msg.split())[:160]
            if msg:
                w.fx.append(('chat', p.id, msg))
    elif t == 'ping':
        w.fx.append(('ping', p.id, p.x, p.y))
    elif t == 'pause' and is_host and w.phase == 'break':
        w.paused = not w.paused
        return True
    elif t == 'sbx':
        if w.sbx is None or not is_host:
            p.msgs.append({'t': 'nope', 'msg': 'Команды F2 доступны хосту в запущенной песочнице'})
            return False
        players = len(w.plist)
        w.sbx.command(p, m)
        return len(w.plist) != players
    return False
