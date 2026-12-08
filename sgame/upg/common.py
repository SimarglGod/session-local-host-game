# -*- coding: utf-8 -*-
"""Универсальные улучшения (доступны всем классам) и пять универсальных легендарных талантов."""
from collections import deque

from ..upgrades import UF_COOP, up


def hook(p, et, fn):
    """Регистрирует хук события у игрока (один раз)."""
    lst = p.hooks.setdefault(et, [])
    if fn not in lst:
        lst.append(fn)


# ---------------------------------------------------------------------- хуки
def _h_hurt_speed(w, p, ctx, dmg, a, b):
    w.add_status(p, 'speed_up', 0.3, 2.0, p)


def _h_lowhp(w, p, ctx, dt, a, b):
    if p.hp < p.max_hp * 0.35:
        w.add_status(p, 'lowhp_dmg', 0.25 * p.ups['u_lowhp'], 0.6, p, set=True)
    else:
        w.clear_status(p, 'lowhp_dmg')


def _h_emerg(w, p, ctx, dt, a, b):
    if p.hp < p.max_hp * 0.3:
        w.add_status(p, 'regen_up', p.max_hp * 0.02 * p.ups['u_emerg'], 0.6, p, set=True)


def _h_adapt(w, p, ctx, dmg, a, b):
    w.add_status(p, 'armor_up', 4.0 * p.ups['u_adapt'], 4.0, p)


def _h_wave(w, p, ctx, a, b, c):
    w.add_status(p, 'dmg_up', 0.2 * p.ups['u_wave'], 15.0, p)


def _h_near(w, p, ctx, dt, a, b):
    for q in w.plist:
        if q is not p and not q.downed and not q.dead and q.online and (q.x - p.x) ** 2 + (q.y - p.y) ** 2 < 300.0 ** 2:
            w.add_status(p, 'near_dmg', 0.08 * p.ups['u_near'], 0.6, p, set=True)
            return
    w.clear_status(p, 'near_dmg')


def _h_far(w, p, ctx, dt, a, b):
    for q in w.plist:
        if q is not p and not q.downed and not q.dead and q.online and (q.x - p.x) ** 2 + (q.y - p.y) ** 2 < 600.0 ** 2:
            w.clear_status(p, 'far_dmg')
            return
    w.add_status(p, 'far_dmg', 0.15 * p.ups['u_far'], 0.6, p, set=True)


def _h_cdkill(w, p, ctx, e, a, b):
    k = 0.2 * p.ups['u_cdkill']
    if p.cd['alt'] > 0.0:
        p.cd['alt'] = max(0.0, p.cd['alt'] - k)
    if p.cd['shift'] > 0.0:
        p.cd['shift'] = max(0.0, p.cd['shift'] - k)


def _h_lethal(w, p, ctx, dmg):
    if p.prevent_cd > 0.0:
        return False
    p.prevent_cd = 90.0
    p.hp = p.max_hp * 0.3
    p.inv = 2.0
    w.fx.append(('text', p.x, p.y, 'ПОСЛЕДНИЙ ШАНС!', 0))
    w.fx.append(('pulse', p.x, p.y, 100.0, 0))
    return True


def _h_snowball(w, p, ctx, e, a, b):
    p.c['snowball_expiries'].append(w.time + 6.0)


def _tick_snowball(w, p, ctx, dt, a, b):
    expiries = p.c['snowball_expiries']
    while expiries and expiries[0] <= w.time:
        expiries.popleft()
    if not expiries:
        w.clear_status(p, 'snowball_dmg')
        return
    w.add_status(p, 'snowball_dmg', 0.02 * len(expiries), expiries[-1] - w.time, p, set=True)
    w.mark(p, 'snowball', p.x, p.y, 25.0, min(1.0, 0.32 + len(expiries) * 0.06))


def _install_snowball(w, p, lvl):
    p.c.setdefault('snowball_expiries', deque())
    hook(p, 'kill', _h_snowball)
    hook(p, 'tick', _tick_snowball)


U = dict(cls=None, weight=0.6)
up('u_hp', 'Здоровый сон', '+25 к максимальному здоровью', rar=0, kind='repeat', max=None, tags=('hp',),
   mods={'hp_flat': 25.0}, **U)
up('u_regen', 'Перекус', '+0,6 восстановления здоровья в секунду', rar=0, kind='repeat', max=None,
   tags=('hp', 'regen'), mods={'regen_flat': 0.6}, **U)
up('u_speed', 'Лёгкие кеды', '+8% скорости передвижения', rar=0, kind='repeat', max=None, tags=('speed',),
   mods={'speed_pct': 8.0}, **U)
up('u_dmg', 'Заточенная ручка', '+12% общего урона', rar=0, kind='repeat', max=None, tags=('dmg',),
   mods={'dmg_pct': 12.0}, **U)
up('u_armor', 'Свитер', '+6 брони', rar=1, kind='repeat', max=None, tags=('def',), mods={'armor_flat': 6.0}, **U)
up('u_rate', 'Крепкий кофе', '+10% частоты основных атак', rar=1, kind='repeat', max=None, tags=('rate',),
   mods={'rate_pct': 10.0}, **U)
up('u_heal', 'Витамины', '+15% получаемого лечения', rar=1, kind='repeat', max=None, tags=('heal',),
   mods={'heal_pct': 15.0}, **U)
up('u_leech', 'Вампиризм', '1,5% нанесённого урона возвращается здоровьем', rar=1, kind='repeat', max=10,
   tags=('heal', 'dmg'), mods={'lifesteal_pct': 1.5}, **U)
up('u_revive', 'Быстрая помощь', '+30% скорости спасения союзников', rar=1, kind='repeat', max=3,
   tags=('support',), mods={'revive_speed': 30.0}, fl=UF_COOP, **U)
up('u_norm', 'Разминка', '+12% урона по обычным противникам', rar=1, kind='repeat', max=None, tags=('dmg',),
   mods={'dmg_norm': 12.0}, **U)
up('u_cdr', 'Тайм-менеджмент', '+10% скорости восстановления способностей', rar=2, kind='repeat', max=None,
   tags=('cdr',), mods={'cdr_pct': 10.0}, **U)
up('u_cc', 'Стрессоустойчивость', '+12% сопротивления контролю', rar=2, kind='repeat', max=6, tags=('def',),
   mods={'cc_res_pct': 12.0}, **U)
up('u_barrier', 'Запасной буфер', '+25% прочности барьеров', rar=2, kind='repeat', max=None, tags=('def',),
   mods={'barrier_pct': 25.0}, **U)
up('u_elite', 'Курсовая работа', '+15% урона по тяжёлым противникам и преподавателям', rar=2, kind='repeat',
   max=None, tags=('dmg',), mods={'dmg_elite': 15.0}, **U)
up('u_adapt', 'Адаптивная броня', 'После получения урона +4 брони на 4 с (накапливается)', rar=2, kind='repeat',
   max=5, tags=('def',), apply=lambda w, p, lvl: hook(p, 'hurt', _h_adapt), **U)
up('u_wave', 'Бодрый старт', 'В начале каждой волны +20% урона на 15 с', rar=2, kind='repeat', max=4,
   tags=('dmg',), apply=lambda w, p, lvl: hook(p, 'wave_start', _h_wave), **U)
up('u_near', 'Командный дух', 'Рядом с союзником (до 300 px): +8% урона', rar=2, kind='repeat', max=4,
   tags=('support', 'dmg'), apply=lambda w, p, lvl: hook(p, 'tick', _h_near), fl=UF_COOP, **U)
up('u_rage', 'Адреналин', 'После получения урона +30% скорости передвижения на 2 с', rar=3, kind='unique',
   tags=('speed', 'def'), apply=lambda w, p, lvl: hook(p, 'hurt', _h_hurt_speed), **U)
up('u_lowhp', 'Последний рывок', 'При здоровье ниже 35%: +25% урона', rar=3, kind='repeat', max=4, tags=('dmg',),
   apply=lambda w, p, lvl: hook(p, 'tick', _h_lowhp), **U)
up('u_emerg', 'Аварийная регенерация', 'При здоровье ниже 30%: восстановление 2% максимума в секунду', rar=3,
   kind='repeat', max=3, tags=('hp', 'regen'), apply=lambda w, p, lvl: hook(p, 'tick', _h_emerg), **U)
up('u_far', 'Одиночка', '+15% урона в одиночной игре или если ближайший союзник дальше 600 px', rar=3, kind='repeat', max=4, tags=('dmg',),
   apply=lambda w, p, lvl: hook(p, 'tick', _h_far), **U)
up('u_cdkill', 'Поток', 'Убийства ускоряют восстановление способностей на 0,2 с', rar=3, kind='repeat', max=4,
   tags=('cdr',), apply=lambda w, p, lvl: hook(p, 'kill', _h_cdkill), **U)

# ---------------------------------------------------------------------- универсальные легендарные таланты
L = dict(cls=None, rar=4, kind='legendary', max=1, weight=0.6)
up('l_last_chance', 'Последний шанс', 'Предотвращает смертельное падение: 30% здоровья и 2 с неуязвимости. Перезарядка 90 с',
   apply=lambda w, p, lvl: hook(p, 'lethal', _h_lethal), **L)
up('l_snowball', 'Снежный ком', 'Каждое убийство даёт +2% урона на свои 6 с. Стаки независимы, их число не ограничено.',
   apply=_install_snowball, **L)
up('l_endurance', 'Абсолютная выносливость', 'Максимальное здоровье усиливает регенерацию и барьеры (по 1% за каждые 100 здоровья)',
   mods={'hp_synergy': 1.0}, **L)
up('l_double', 'Двойная эффективность', 'Каждый активный положительный эффект даёт +3% урона и частоты атак',
   mods={'buff_syn': 1.0}, **L)
up('l_devotion', 'Полная самоотдача', 'Чем ниже доля здоровья самого повреждённого живого разработчика, тем выше урон (до +60%).',
   mods={'dev_syn': 1.0}, **L)
