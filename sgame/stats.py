# -*- coding: utf-8 -*-
"""Характеристики игрока: кэшированный пересчёт из базы класса, модов улучшений и статусов.

Порядок применения модификаторов (единый для всех):
    итог = (база + плоские прибавки) × (1 + сумма процентов) × (1 + сумма статусов)
Разные характеристики — разные множители; взаимного пересчёта нет, поэтому циклов усилений
не возникает. Производные классовые величины считает сам класс в cdef.recalc() — один проход.
"""
from .util import num
from .defs import STATUS

MOD_KEYS = (
    'hp_flat', 'hp_pct', 'armor_flat', 'armor_pct', 'regen_flat', 'regen_pct', 'speed_pct',
    'dmg_pct', 'dmg_mul', 'rate_pct', 'proj_speed_pct', 'proj_count', 'proj_size_pct', 'range_pct',
    'mag_flat', 'mag_pct', 'reload_pct', 'charge_flat', 'charge_regen_pct', 'cdr_pct',
    'buff_pct', 'debuff_pct', 'cc_res_pct', 'heal_pct', 'barrier_pct', 'lifesteal_pct',
    'crit_pct', 'crit_mul', 'dmg_elite', 'dmg_norm', 'revive_speed', 'hp_synergy', 'buff_syn', 'dev_syn',
)
STAT_KEYS = (
    'max_hp', 'armor', 'regen', 'speed', 'dmg', 'rate', 'proj_speed', 'proj_count', 'proj_size',
    'range', 'mag', 'reload', 'charges', 'charge_regen', 'cdr', 'buff', 'debuff', 'cc_res',
    'heal', 'barrier', 'lifesteal', 'crit', 'crit_mul', 'dmg_elite', 'dmg_norm',
)


def init_mods(p):
    p.mods = dict.fromkeys(MOD_KEYS, 0.0)
    for k in p.cdef.keys:
        p.mods[k] = 0.0


def recalc_stats(w, p):
    base = p.cdef.base
    m = p.mods
    st = p.st
    grid = p.grid_buffs
    s = p.s

    def bf(k):
        e = st.get(k)
        own = e[0] if e else 0.0
        shared = grid.get(k)
        return max(own, shared[0]) if shared and shared[1] > w.time else own

    s['max_hp'] = num((base['max_hp'] + m['hp_flat']) * (1.0 + m['hp_pct'] / 100.0))
    p.max_hp = s['max_hp']
    p.hp = min(p.hp, p.max_hp)
    s['armor'] = num((base.get('armor', 0.0) + m['armor_flat'] + bf('armor_up')) * (1.0 + m['armor_pct'] / 100.0))
    s['regen'] = num((base.get('regen', 0.0) + m['regen_flat'] + bf('regen_up')) * (1.0 + m['regen_pct'] / 100.0))
    # «Абсолютная выносливость»: максимальное здоровье усиливает регенерацию и барьеры
    syn = 1.0 + m['hp_synergy'] * s['max_hp'] / 10000.0
    s['regen'] *= syn
    # «Двойная эффективность»: каждый активный положительный эффект усиливает бой
    nb = 0
    if m['buff_syn']:
        for k in st:
            if STATUS[k][0] == 'buff' and k != 'invuln':
                nb += 1
        nb += sum(k not in st and until > w.time for k, (_, until) in grid.items())
    s['buff_count'] = nb
    bsyn = 1.0 + m['buff_syn'] * 0.03 * nb
    slow = 0.0
    e = st.get('slow')
    if e:
        slow = e[0]
    experiment = bf('patcher_experiment')
    s['speed'] = num(base['speed'] * (1.0 + m['speed_pct'] / 100.0)
                     * (1.0 + bf('speed_up') + 0.25 * experiment) * (1.0 - slow))
    dm = 1.0 + m['dmg_pct'] / 100.0
    if m['dmg_mul']:
        dm *= m['dmg_mul']
    # «Полная самоотдача»: низкое здоровье разработчика усиливает персонажа
    s['devotion'] = 0.0
    if m['dev_syn']:
        health = min((d.hp / d.max_hp for d in w.devs if d.kind == 'dev' and not d.dead), default=1.0)
        s['devotion'] = m['dev_syn'] * 0.6 * max(0.0, 1.0 - health)
        dm *= 1.0 + s['devotion']
    damage_buffs = sum(bf(key) for key in ('dmg_up', 'aura_dmg', 'near_dmg', 'far_dmg', 'lowhp_dmg', 'snowball_dmg'))
    s['dmg'] = num(dm * bsyn * (1.0 + damage_buffs + 0.5 * experiment) * (1.0 - bf('dmg_down')))
    s['rate'] = num((1.0 + m['rate_pct'] / 100.0) * bsyn * (1.0 + bf('rate_up') + 0.4 * experiment))
    s['proj_speed'] = num(1.0 + m['proj_speed_pct'] / 100.0)
    s['proj_count'] = max(0, int(base.get('proj_count', 1) + m['proj_count']))
    s['proj_size'] = num(1.0 + m['proj_size_pct'] / 100.0)
    s['range'] = num(1.0 + m['range_pct'] / 100.0)
    s['mag'] = num((base.get('mag', 0.0) + m['mag_flat']) * (1.0 + m['mag_pct'] / 100.0))
    s['reload'] = num(1.0 + m['reload_pct'] / 100.0)
    s['charges'] = max(0.0, base.get('charges', 0.0) + m['charge_flat'])
    s['charge_regen'] = num(1.0 + m['charge_regen_pct'] / 100.0)
    s['cdr'] = num(1.0 / ((1.0 + m['cdr_pct'] / 100.0) * (1.0 + bf('cdr_up') + 0.2 * experiment)))
    s['buff'] = num(1.0 + m['buff_pct'] / 100.0)
    s['debuff'] = num(1.0 + m['debuff_pct'] / 100.0)
    s['cc_res'] = min(0.9, m['cc_res_pct'] / 100.0)
    s['heal'] = num((1.0 + m['heal_pct'] / 100.0) * (1.0 + bf('heal_up')))
    s['barrier'] = num((1.0 + m['barrier_pct'] / 100.0) * syn)
    s['lifesteal'] = m['lifesteal_pct'] / 100.0
    s['dmg_elite'] = m['dmg_elite'] / 100.0
    s['dmg_norm'] = m['dmg_norm'] / 100.0
    s['crit'] = min(1.0, base.get('crit', 0.05) + m['crit_pct'] / 100.0)
    s['crit_mul'] = num(base.get('crit_mul', 2.0) + m['crit_mul'])
    p.cdef.recalc(w, p)
    p.dirty = False
    return s


def stat_list(p):
    """Список (ключ, значение) для панели характеристик."""
    return [(k, p.s.get(k, 0.0)) for k in STAT_KEYS]
