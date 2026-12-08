# -*- coding: utf-8 -*-
"""Система улучшений: реестр, зависимости, умное взвешивание, выдача.

Архитектура:
  * каждое улучшение — запись Up: числовые моды (mods) и/или собственный обработчик (apply);
  * моды прибавляются к p.mods и вступают в силу при пересчёте характеристик;
  * хуки на события (попадание, убийство, получение урона, ...) регистрируются в apply()
    через p.hooks[событие].append(функция) — сигнатура h(w, p, ctx, a, b, c);
  * улучшение может требовать другие (req) и иметь теги (tags) для мягкого взвешивания.
"""
import random

UF_ANNOUNCE = 1     # сообщить всей команде при получении
UF_NO_SHOP = 2      # не выпадает в магазине (только за проекты/боссов)
UF_NO_FREE = 4      # не выпадает в бесплатном наборе за волну
UF_COOP = 8         # механика требует союзника в составе

UPS = {}
UP_LIST = []
VISUAL_TAGS = (
    frozenset(('aura', 'orb', 'res', 'wave')),
    frozenset(('beam', 'proj', 'missile', 'multi', 'chain', 'pierce')),
    frozenset(('def', 'shield', 'barrier', 'heal', 'armor')),
    frozenset(('drone', 'agent', 'unit', 'net', 'struct')),
    frozenset(('poison', 'toxin', 'drug', 'burn')),
)


class Up:
    __slots__ = ('id', 'name', 'desc', 'cls', 'rar', 'kind', 'max', 'req', 'tags', 'mods', 'apply', 'weight', 'fl')

    def __init__(self, id, name, desc, cls=None, rar=0, kind='base', max=1, req=None, tags=(),
                 mods=None, apply=None, weight=1.0, fl=0):
        self.id = id
        self.name = name
        self.desc = desc
        self.cls = cls
        self.rar = rar
        self.kind = kind
        self.max = max
        self.req = req
        self.tags = tuple(tags)
        self.mods = mods
        self.apply = apply
        self.weight = weight
        self.fl = fl
        if id in UPS:
            raise ValueError('дубль улучшения: ' + id)
        UPS[id] = self
        UP_LIST.append(self)


def up(id, name, desc, cls=None, rar=0, kind='base', max=1, req=None, tags=(), mods=None, apply=None,
       weight=1.0, fl=0):
    return Up(id, name, desc, cls, rar, kind, max, req, tags, mods, apply, weight, fl)


def eligible(p, u):
    if u.cls is not None and u.cls != p.cls:
        return False
    if u.max is not None and p.ups.get(u.id, 0) >= u.max:
        return False
    r = u.req
    if r is not None:
        if callable(r):
            if not r(p):
                return False
        else:
            for rid in r:
                if p.ups.get(rid, 0) <= 0:
                    return False
    return True


def give(w, p, uid):
    """Выдаёт один уровень улучшения. Возвращает новый уровень."""
    u = UPS[uid]
    lvl = p.ups.get(uid, 0) + 1
    p.ups[uid] = lvl
    p.up_list.append(uid)
    if u.mods:
        m = p.mods
        for k, v in u.mods.items():
            m[k] = m.get(k, 0.0) + v
    for t in u.tags:
        p.tags[t] = p.tags.get(t, 0) + 1
    old = p.max_hp
    w.recalc(p)
    if p.max_hp > old and not p.downed and not p.dead:
        p.hp += p.max_hp - old
    if u.apply is not None:
        u.apply(w, p, lvl)
    if u.rar >= 2 or u.kind in ('unlock', 'tradeoff', 'unique'):
        theme = next((i for i, tags in enumerate(VISUAL_TAGS, 1) if tags.intersection(u.tags)), 0)
        w.fx.append(('upgrade', p.id, u.rar, theme))
    if u.fl & UF_ANNOUNCE:
        w.announce('%s берёт «%s»!' % (p.name, u.name))
    return lvl


def _affinity(p, u):
    if not u.tags:
        return 1.0
    mx = 0
    for t in u.tags:
        c = p.tags.get(t, 0)
        if c > mx:
            mx = c
    return 1.0 + 0.3 * (mx if mx < 8 else 8)


def candidates(p, dist=None, shop=False, w=None):
    flags = UF_NO_SHOP if shop else UF_NO_FREE
    if w is not None and not any(q is not p and (q.online or q.bot) for q in w.plist):
        flags |= UF_COOP
    allowed = {rarity for rarity, weight in dist if weight > 0} if shop and dist else None
    return [u for u in UP_LIST if not u.fl & flags and (allowed is None or u.rar in allowed) and eligible(p, u)]


def roll(w, p, n=3, dist=None, shop=False):
    """n разных предложений. dist — [(редкость, вес), ...]; None — любые доступные."""
    rnd = w.rnd
    cand = candidates(p, dist, shop, w)
    by_rar = {}
    for u in cand:
        by_rar.setdefault(u.rar, []).append(u)
    out = []
    for _ in range(n):
        pool = None
        if dist:
            # разыгрываем редкость; если таких нет — перераспределяем между доступными
            rarities = [(r, wt) for r, wt in dist if wt > 0 and by_rar.get(r)]
            tot = sum(wt for _, wt in rarities)
            if tot > 0:
                x = rnd.random() * tot
                pool = by_rar[rarities[-1][0]]
                for r, wt in rarities:
                    x -= wt
                    if x <= 0:
                        pool = by_rar[r]
                        break
        if not pool:
            pool = [u for u in cand if u not in out]
        if not pool:
            break
        tw = 0.0
        ws = []
        for u in pool:
            wt = u.weight * _affinity(p, u)
            ws.append(wt)
            tw += wt
        x = rnd.random() * tw
        pick = pool[-1]
        for u, wt in zip(pool, ws):
            x -= wt
            if x <= 0:
                pick = u
                break
        out.append(pick)
        by_rar[pick.rar].remove(pick)
    return out


def card(u, p):
    """Карточка улучшения для клиента."""
    lvl = p.ups.get(u.id, 0)
    return [u.id, u.name, u.desc.replace('{n}', str(lvl + 1)), u.rar, u.kind, lvl, u.max or 0, u.cls or '']


def cards_msg(p, ups, src):
    return {'t': 'cards', 'src': src, 's': p.card_set, 'c': [card(u, p) for u in ups]}


def rarity_counts():
    c = {}
    for u in UP_LIST:
        c[u.rar] = c.get(u.rar, 0) + 1
    return c
