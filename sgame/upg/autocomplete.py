# -*- coding: utf-8 -*-
"""Улучшения Автокомплита: обычные, компромиссные и 15 легендарных талантов."""
from ..classes.autocomplete import AC_CHAIN_R, AC_DERIVED_PENDING, AC_DERIVED_RATE, AC_HYPNO_DUR, AC_TARGET_R
from ..classes.base import ctx as mk_ctx
from ..defs import CF_NOKILLPROC, CF_NOSTAT, EF_DEAD
from ..upgrades import up
from ..util import TAU, atan2, cos, sin
from .common import hook

C = 'autocomplete'

BUD = f'из очереди выпускается до {AC_DERIVED_RATE:g} ракет в секунду, очередь до {AC_DERIVED_PENDING} ракет'

# ---------------------------------------------------------------------- обычные
# --- усиление самонаводящихся снарядов
up('ac_dmg', 'Точный запрос', '+20% урона ракет', C, 0, 'repeat', None, tags=('dmg',),
   mods={'ac_missile_dmg': 20.0})
up('ac_turn', 'Уточнение цели', '+20% скорости самонаведения ракет', C, 0, 'repeat', None, tags=('proj',),
   mods={'ac_turn': 20.0})
# --- заряды
up('ac_charge', 'Буфер запросов', '+1 заряд', C, 0, 'repeat', 6, tags=('charge',), mods={'charge_flat': 1.0})
up('ac_charge_regen', 'Очистка кэша', '+20% скорости восстановления зарядов', C, 0, 'repeat', None,
   tags=('charge',), mods={'charge_regen_pct': 20.0})
up('ac_rate', 'Параллельный поток', '+12% скорострельности', C, 0, 'repeat', None, tags=('rate',),
   mods={'rate_pct': 12.0})
# --- мультивыстрел и дополнительные снаряды
up('ac_multi', 'Мультивыстрел', '+1 ракета в залпе', C, 1, 'repeat', 4, tags=('multi',), mods={'proj_count': 1.0})
up('ac_extra', 'Дублирование запроса', 'Через 0,18 с после ручного залпа запускается ещё одна ракета. Она выбирает другую цель, если такая есть.',
   C, 1, 'repeat', 4, tags=('multi', 'missile'), mods={'ac_repeat': 1.0})
# --- повторное наведение
up('ac_retarget', 'Повторное наведение', '+80 px к радиусу поиска новой цели после гибели прежней', C, 1,
   'repeat', 4, tags=('proj',), mods={'ac_retarget': 80.0})
# --- «Выполнить всё»
up('ac_all_cd', 'Быстрое выполнение', '−20% перезарядки «Выполнить всё»', C, 1, 'repeat', 4, tags=('alt',),
   mods={'ac_all_cd': 20.0})
up('ac_all_extra', 'Пакетное выполнение', '+2 ракеты в «Выполнить всё»', C, 1, 'repeat', 3, tags=('alt',),
   mods={'ac_all_extra': 2.0})
up('ac_all_dmg', 'Тотальное выполнение', '+30% урона ракет в «Выполнить всё»', C, 3, 'repeat', 3, tags=('alt', 'dmg'),
   mods={'ac_all_dmg': 30.0})
# --- Skip
up('ac_skip_cd', 'Быстрый Skip', '−20% перезарядки Skip', C, 1, 'repeat', 4, tags=('shift',),
   mods={'ac_skip_cd': 20.0})
up('ac_skip_dist', 'Дальний Skip', '+35% дальности Skip', C, 3, 'repeat', 3, tags=('shift',),
   mods={'ac_skip_dist': 35.0})
# --- цепные молнии
up('ac_chain', 'Цепные молнии', 'Попадание ракеты бьёт по 3 соседним противникам в радиусе 190 px (35% урона ракеты)',
   C, 2, 'unlock', 1, tags=('chain',), mods={'ac_chain': 1.0},
   apply=lambda w, p, lvl: hook(p, 'phit', _h_chain))
up('ac_chain_dmg', 'Каскадный запрос', '+25% урона цепной молнии за уровень', C, 2, 'dep', 4, req=('ac_chain',),
   tags=('chain', 'dmg'), mods={'ac_chain_dmg': 25.0})
# --- гипноз
up('ac_hypno', 'Гипноз', 'Попадания ракет гипнотизируют противника на 3 с', C, 2, 'unlock', 1, tags=('hypno',),
   mods={'ac_hypno': 1.0}, apply=lambda w, p, lvl: hook(p, 'phit', _h_hypno))
up('ac_hypno_dur', 'Глубокий транс', '+1,5 с длительности гипноза за уровень', C, 2, 'dep', 4, req=('ac_hypno',),
   tags=('hypno',), mods={'ac_hypno_dur': 1.5})
# --- дроны
up('ac_drone', 'Дроны', 'Открывает 2 дрона, сопровождающих владельца', C, 2, 'unlock', 1, tags=('drone',),
   mods={'ac_drone': 1.0, 'ac_drones': 2.0})
up('ac_drone_dmg', 'Прошивка дрона', '+25% урона дронов', C, 2, 'dep', 4, req=('ac_drone',), tags=('drone', 'dmg'),
   mods={'ac_drone_dmg': 25.0})
up('ac_drone_hp', 'Прочный корпус дрона', '+40% здоровья дронов', C, 2, 'dep', 3, req=('ac_drone',),
   tags=('drone',), mods={'ac_drone_hp': 40.0})
up('ac_swarm', 'Массовый рой', '+1 дрон', C, 2, 'dep', 4, req=('ac_drone',), tags=('drone',),
   mods={'ac_drones': 1.0})
up('ac_elite', 'Элитные дроны', '−1 обычный дрон, +40% урона всем дронам', C, 3, 'dep', 3, req=('ac_drone',),
   tags=('drone', 'dmg'), mods={'ac_elite': 1.0})
# --- автоматические атаки
up('ac_auto', 'Автоматические атаки', 'Класс сам выпускает ракету раз в 1,6 с (90% урона, заряды не расходуются)',
   C, 2, 'unlock', 1, tags=('auto',), mods={'ac_auto': 1.0})
up('ac_auto_rate', 'Фоновый поток', '+25% частоты автоматических атак', C, 2, 'dep', 4, req=('ac_auto',),
   tags=('auto',), mods={'ac_auto_rate': 25.0})
up('ac_auto_dmg', 'Усиленный автозапуск', '+25% урона автоматических атак', C, 3, 'dep', 4, req=('ac_auto',),
   tags=('auto', 'dmg'), mods={'ac_auto_dmg': 25.0})
# --- перехват
up('ac_intercept', 'Перехват', 'Перехватывает вражеские снаряды в радиусе 120 px раз в 0,25 с', C, 2, 'unlock', 1,
   tags=('def',), mods={'ac_intercept': 1.0})
up('ac_intercept_r', 'Сеть перехвата', '+40 px к радиусу перехвата', C, 3, 'dep', 3, req=('ac_intercept',),
   tags=('def',), mods={'ac_intercept_r': 40.0})
# --- ответные атаки
up('ac_retaliate', 'Ответные атаки', 'Получение урона вызывает ответный залп из 2 ракет в сторону источника '
   '(производные ракеты, ' + BUD + ')',
   C, 3, 'unlock', 1, tags=('def', 'dmg'), mods={'ac_retaliate': 1.0},
   apply=lambda w, p, lvl: hook(p, 'hurt', _h_retaliate))

# ---------------------------------------------------------------------- компромиссные
T = dict(cls=C, rar=2, kind='tradeoff', max=1, weight=0.7)
up('ac_t_auto', 'Полная автоматизация', 'Открывает автоматические атаки и +40% к их частоте, но ручные ракеты '
   'наносят на 25% меньше урона', tags=('auto',),
   mods={'ac_auto': 1.0, 'ac_auto_rate': 40.0, 'ac_missile_dmg': -25.0}, **T)
up('ac_t_heavy', 'Тяжёлые вычисления', '+60% урона ракет, но заряды восстанавливаются на 35% медленнее',
   tags=('dmg', 'charge'), mods={'ac_missile_dmg': 60.0, 'charge_regen_pct': -35.0}, **T)
up('ac_t_parallel', 'Параллельные вычисления', '+2 дополнительные ракеты в залпе, но урон ракет на 20% меньше',
   tags=('multi', 'dmg'), mods={'ac_extra_missiles': 2.0, 'ac_missile_dmg': -20.0}, **T)
up('ac_t_elite', 'Элитные дроны', '−1 дрон, но урон всех дронов на 50% выше', req=('ac_drone',), tags=('drone',),
   mods={'ac_elite': 1.0, 'ac_drone_dmg': 50.0}, **T)
up('ac_t_swarm', 'Рой', '+2 дрона, но урон каждого дрона на 30% ниже', req=('ac_drone',), tags=('drone',),
   mods={'ac_drones': 2.0, 'ac_drone_dmg': -30.0}, **T)


# ---------------------------------------------------------------------- хуки талантов
def _h_chain(w, p, ctx, pr, e, real):
    """Цепные молнии: попадание бьёт по соседним противникам."""
    m = p.mods
    if not m['ac_chain']:
        return
    d = pr.d
    if not d or not d.get('ac'):
        return
    if d['auto'] and not m['ac_autonomous']:
        return
    dmg = pr.dmg * 0.35 * (1.0 + m['ac_chain_dmg'] / 100.0)
    out = []
    w.hash.query(e.x, e.y, AC_CHAIN_R, out)
    cx = ctx.child('chain', CF_NOSTAT)
    n = 0
    for o in out:
        if n >= 3:
            break
        if o is e or (o.fl & EF_DEAD):
            continue
        w.hurt_enemy(o, dmg, cx, o.x, o.y)
        if len(w.fx) < 400:
            w.fx.append(('link', e.x, e.y, o.x, o.y, 0))
        n += 1


def _h_hypno(w, p, ctx, pr, e, real):
    """Гипноз: попадание ракеты гипнотизирует противника."""
    m = p.mods
    if not m['ac_hypno']:
        return
    d = pr.d
    if not d or not d.get('ac'):
        return
    if d['auto'] and not m['ac_autonomous']:
        return
    dur = AC_HYPNO_DUR + m['ac_hypno_dur']
    w.add_status(e, 'hypno', 1.0, dur, p)
    p.cdef.mark_hypno(w, p, e)


def _h_respawn(w, p, ctx, e, info, b):
    """Самовоспроизводящийся алгоритм: убийство создаёт дополнительные ракеты.

    Эти ракеты — производные объекты, их количество зависит от числа убийств, поэтому они
    идут через бюджет класса (AC_DERIVED_RATE ракет в секунду). Без бюджета в плотном бою
    каскад «убийство → ракета → убийство → ракета» разгоняет число снарядов до тысяч.
    Прямые атаки игрока бюджетом не ограничены."""
    if not p.mods['ac_respawn']:
        return
    c = p.c
    base = info[1] if info else c['dmg']
    dmg = base * 0.55
    cx = ctx.child('res', CF_NOKILLPROC)
    tgt = w.nearest_enemy(e.x, e.y, 600.0)
    for i in range(2):
        a = w.rnd.uniform(0.0, TAU)
        p.cdef.derived_missile(w, p, e.x, e.y, a, dmg, tgt, cx)


def _h_haste(w, p, ctx, e, info, b):
    """Непрерывная обработка: убийства временно ускоряют автоматические атаки."""
    p.c['haste'] = 3.0


def _h_evolution(w, p, ctx, e, info, b):
    """Эволюция дронов: дрон усиливается за каждое своё убийство."""
    u = ctx.unit if ctx is not None else None
    if u is None:
        return
    for a in p.c['drones']:
        if a is u:
            a.lvl += 1
            return


def _h_solo(w, p, ctx, pr):
    """Интеллектуальная концентрация: единственная цель рядом — урон выше."""
    if p.c.get('solo', 0) == 1:
        pr.dmg *= 1.25


def _h_defnet(w, p, ctx, x, y, n):
    """Защитная сеть: перехваченные снаряды превращаются в союзные ракеты.

    Производные ракеты — через бюджет класса (AC_DERIVED_RATE в секунду)."""
    c = p.c
    tgt = w.nearest_enemy(p.x, p.y, AC_TARGET_R)
    if tgt is None:
        return
    for i in range(min(n, 6)):
        a = w.rnd.uniform(0.0, TAU)
        cx = mk_ctx(w, p, 'auto')
        p.cdef.derived_missile(w, p, p.x + cos(a) * 18.0, p.y + sin(a) * 18.0, a, c['dmg'] * 0.6, tgt, cx, True)


def _h_retaliate(w, p, ctx, dmg, a, b):
    """Ответные атаки: урон вызывает автоматический залп в сторону источника.

    Производные ракеты — через бюджет класса (AC_DERIVED_RATE в секунду)."""
    if not p.mods['ac_retaliate']:
        return
    s = ctx.src if ctx is not None else None
    if s is not None and hasattr(s, 'x'):
        ang = atan2(s.y - p.y, s.x - p.x)
    else:
        ang = p.aim
    c = p.c
    cx = mk_ctx(w, p, 'thorns')
    tgt = w.nearest_enemy(p.x, p.y, AC_TARGET_R)
    for i in range(2):
        aa = ang + (i - 0.5) * 0.3
        p.cdef.derived_missile(w, p, p.x + cos(aa) * 18.0, p.y + sin(aa) * 18.0, aa, c['dmg'] * 0.7, tgt, cx)


# ---------------------------------------------------------------------- легендарные таланты (15)
L = dict(cls=C, rar=4, kind='legendary', max=1)
up('ac_l_respawn', 'Самовоспроизводящийся алгоритм',
   'Каждое убийство создаёт 2 дополнительные ракеты с 55% урона убившего снаряда '
   '(производные ракеты, ' + BUD + ')',
   mods={'ac_respawn': 1.0}, apply=lambda w, p, lvl: hook(p, 'kill', _h_respawn), **L)
up('ac_l_collective', 'Коллективный интеллект',
   'Дроны усиливают друг друга: каждый дополнительный дрон даёт всем дронам +6% урона и +5% частоты атаки',
   mods={'ac_collective': 1.0}, req=('ac_drone',), **L)
up('ac_l_distributed', 'Распределённые вычисления',
   'Дроны сами выпускают самонаводящуюся ракету раз в 1,5 с с уроном 120% урона дрона',
   mods={'ac_distributed': 1.0}, req=('ac_drone',), **L)
up('ac_l_mass_hypno', 'Массовый перехват',
   'Атаки загипнотизированных противников с 30% вероятностью распространяют гипноз на соседних противников',
   mods={'ac_mass_hypno': 1.0}, req=('ac_hypno',), **L)
up('ac_l_autonomous', 'Автономная система',
   'Автоматические атаки применяют совместимые эффекты ручных атак: гипноз и цепные молнии',
   mods={'ac_autonomous': 1.0}, **L)
up('ac_l_permanent', 'Постоянное выполнение',
   'Избыточное восстановление зарядов создаёт автоматические выстрелы: каждый полный цикл избыточной перезарядки — '
   'один бесплатный автозапуск', mods={'ac_permanent': 1.0}, **L)
up('ac_l_predictive', 'Предиктивный алгоритм',
   'Снаряд, преследующий одну цель дольше 0,6 с, набирает до +48% урона (по 12% за каждые 0,6 с)',
   mods={'ac_predictive': 1.0}, **L)
up('ac_l_solo', 'Интеллектуальная концентрация',
   'Если в радиусе 760 px ровно один противник, ракеты наносят на 25% больше урона',
   mods={'ac_solo': 1.0}, apply=lambda w, p, lvl: hook(p, 'shot', _h_solo), **L)
up('ac_l_async', 'Асинхронное выполнение',
   'Ручной залп с 25% вероятностью создаёт бесплатный автоматический выстрел', mods={'ac_async': 1.0}, **L)
up('ac_l_evolution', 'Эволюция дронов',
   'Дрон усиливается за каждое своё убийство: +8% урона за уровень',
   mods={'ac_evolution': 1.0}, apply=lambda w, p, lvl: hook(p, 'kill', _h_evolution), req=('ac_drone',), **L)
up('ac_l_supercomp', 'Сверхвычислитель',
   'Каждый недостающий дрон повышает урон оставшихся на 18% (пока дрон восстанавливается, 3 с)',
   mods={'ac_supercomp': 1.0}, req=('ac_drone',), **L)
up('ac_l_adaptive', 'Адаптивный арсенал',
   'Дроны адаптируются к обстановке: не более 3 противников рядом — +30% урона дронов; не менее 8 — +20% частоты '
   'атаки дронов', mods={'ac_adaptive': 1.0}, req=('ac_drone',), **L)
up('ac_l_defnet', 'Защитная сеть',
   'Каждый перехваченный вражеский снаряд превращается в союзную самонаводящуюся ракету '
   '(не более 6 за перехват; производные ракеты, ' + BUD + ')',
   mods={'ac_defnet': 1.0}, apply=lambda w, p, lvl: hook(p, 'intercept', _h_defnet), req=('ac_intercept',), **L)
up('ac_l_overload', 'Нейронная перегрузка',
   'Гипнотизированные противники получают +35% урона, пока гипноз активен',
   mods={'ac_overload': 1.0}, req=('ac_hypno',), **L)
up('ac_l_continuous', 'Непрерывная обработка',
   'Убийства ускоряют автоматические атаки на 3 с (интервал уменьшается на 45%)',
   mods={'ac_continuous': 1.0}, apply=lambda w, p, lvl: hook(p, 'kill', _h_haste), req=('ac_auto',), **L)
