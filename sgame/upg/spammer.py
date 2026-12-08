# -*- coding: utf-8 -*-
"""Улучшения Спамера: обычные, компромиссные и 15 легендарных талантов."""
from ..defs import (ALLY, CF_NOKILLPROC, CF_NOSTAT, EF_DEAD, P_BULLET, PF_ENEMY_BOUNCE, PF_EXPLODE, PF_PIERCE,
                    PF_WALL_BOUNCE)
from ..hazards import area_damage
from ..upgrades import up
from ..util import atan2, cos, sin
from .common import hook

C = 'spammer'

# ---------------------------------------------------------------------- обычные
up('sp_dmg', 'Острая заточка', '+20% урона снарядов', C, 0, 'repeat', None, tags=('dmg',),
   mods={'sp_bullet_dmg': 20.0})
up('sp_rate', 'Кофеин', '+12% скорострельности', C, 0, 'repeat', None, tags=('rate',), mods={'rate_pct': 12.0})
up('sp_mag', 'Длинный магазин', '+12 патронов в магазине', C, 0, 'repeat', None, tags=('mag',),
   mods={'mag_flat': 12.0})
up('sp_reload', 'Ловкие руки', '+20% скорости перезарядки', C, 0, 'repeat', None, tags=('mag',),
   mods={'reload_pct': 20.0})
up('sp_pspeed', 'Быстрые пули', '+15% скорости снарядов', C, 0, 'repeat', None, tags=('proj',),
   mods={'proj_speed_pct': 15.0})
up('sp_range', 'Дальнобойность', '+15% дальности стрельбы', C, 0, 'repeat', None, tags=('proj',),
   mods={'range_pct': 15.0})
up('sp_multi', 'Двойной листок', '+1 снаряд в залпе', C, 1, 'repeat', 5, tags=('multi',), mods={'proj_count': 1.0})
up('sp_pierce', 'Сверление', '+1 пробивание насквозь', C, 1, 'repeat', 5, tags=('proj', 'pierce'),
   mods={'sp_pierce': 1.0})
up('sp_size', 'Крупный калибр', '+20% размера снарядов', C, 1, 'repeat', None, tags=('proj',),
   mods={'proj_size_pct': 20.0})
up('sp_boom', 'Взрывной порошок', 'Снаряды взрываются при попадании; +25% радиуса взрыва за уровень', C, 1,
   'unlock', 5, tags=('boom',), mods={'sp_boom': 25.0})
up('sp_shard', 'Осколки', 'При попадании вылетают осколки: +2 за уровень', C, 1, 'unlock', 4,
   tags=('shard', 'boom'), mods={'sp_shard': 2.0})
up('sp_push', 'Отдача', 'Снаряды отталкивают противников; +30% силы за уровень', C, 1, 'unlock', 4,
   tags=('push',), mods={'sp_push': 30.0})
up('sp_last', 'Последний патрон', 'Последний патрон магазина наносит +80% урона за уровень', C, 1, 'repeat', 4,
   tags=('dmg', 'mag'), mods={'sp_last': 80.0})
up('sp_fan', 'Веерный огонь', '+1 снаряд в залпе, +25% разброса', C, 1, 'repeat', 3, tags=('multi',),
   mods={'proj_count': 1.0, 'sp_spread': 25.0})
up('sp_as_cd', 'Быстрый Антиспам', '−12% перезарядки Антиспама', C, 1, 'repeat', 5, tags=('alt',),
   mods={'sp_as_cd': 12.0})
up('sp_dash_cd', 'Лёгкие ноги', '−15% перезарядки рывка', C, 1, 'repeat', 5, tags=('shift',),
   mods={'sp_dash_cd': 15.0})
up('sp_bounce', 'Рикошет', 'Снаряды отскакивают между противниками: +1 отскок за уровень', C, 2, 'unlock', 4,
   tags=('bounce', 'proj'), mods={'sp_bounce': 1.0})
up('sp_wallb', 'Отскок от стен', 'Снаряды отражаются от стен: +1 отражение за уровень', C, 2, 'unlock', 4,
   tags=('bounce',), mods={'sp_wallb': 1.0})
up('sp_split', 'Разделение', 'Снаряды делятся в полёте: +2 осколка за уровень', C, 2, 'unlock', 3,
   tags=('shard',), mods={'sp_split': 2.0})
up('sp_burn', 'Зажигательные', 'Попадания поджигают: +3 урона горения за уровень', C, 2, 'unlock', 5,
   tags=('burn', 'dmg'), mods={'sp_burn': 3.0})
up('sp_shred', 'Бронебой', 'Попадания снижают броню цели на 15% за уровень', C, 2, 'repeat', 5, tags=('dmg',),
   mods={'sp_shred': 15.0})
up('sp_reload_blast', 'Выброс при перезарядке', 'Перезарядка выпускает круговой залп: +1,5 урона снаряда за уровень',
   C, 2, 'unlock', 3, tags=('mag', 'dmg'), mods={'sp_reload_blast': 1.5})
up('sp_as_dmg', 'Мощный Антиспам', '+40% урона Антиспама', C, 2, 'repeat', 5, tags=('alt',),
   mods={'sp_as_dmg': 40.0})
up('sp_as_arc', 'Широкий Антиспам', '+25% угла и +15% дальности Антиспама', C, 2, 'repeat', 4, tags=('alt',),
   mods={'sp_as_arc': 25.0, 'sp_as_range': 15.0})
up('sp_dash_dmg', 'Взрывной рывок', 'Рывок выпускает 10 осколков: +1 урона снаряда за уровень', C, 2, 'unlock', 3,
   tags=('shift', 'shard'), mods={'sp_dash_dmg': 1.0})
up('sp_ammo_kill', 'Патронташ', 'Убийства возвращают 2 патрона за уровень', C, 2, 'unlock', 4, tags=('mag',),
   mods={'sp_ammo_kill': 2.0}, apply=lambda w, p, lvl: hook(p, 'kill', _h_ammo_kill))

# ---------------------------------------------------------------------- компромиссные
T = dict(cls=C, rar=2, kind='tradeoff', max=1, weight=0.7)
up('sp_t_minigun', 'Пулемёт', '+60% скорострельности, −25% урона снарядов', tags=('rate',),
   mods={'rate_pct': 60.0, 'sp_bullet_dmg': -25.0}, **T)
up('sp_t_arty', 'Артиллерийский калибр', '+90% урона снарядов, −35% скорострельности', tags=('dmg',),
   mods={'sp_bullet_dmg': 90.0, 'rate_pct': -35.0}, **T)
up('sp_t_shotgun', 'Дробовик', '+3 снаряда в залпе, +150% разброса', tags=('multi',),
   mods={'proj_count': 3.0, 'sp_spread': 150.0}, **T)
up('sp_t_mag', 'Перегрузка магазина', '+60% магазина, −30% скорости перезарядки', tags=('mag',),
   mods={'mag_pct': 60.0, 'reload_pct': -30.0}, **T)
up('sp_t_light', 'Облегчённое вооружение', '+25% скорости бега, −15% урона снарядов', tags=('speed',),
   mods={'speed_pct': 25.0, 'sp_bullet_dmg': -15.0}, **T)


# ---------------------------------------------------------------------- хуки талантов
def _h_ammo_kill(w, p, ctx, e, a, b):
    c = p.c
    c['ammo'] = min(c['mag_max'], c['ammo'] + int(p.mods['sp_ammo_kill']))


def _h_ricochet(w, p, ctx, pr, kind, b):
    """Ускоренная передача: рикошет между противниками увеличивает скорость и урон."""
    if kind == 1:
        pr.vx *= 1.15
        pr.vy *= 1.15
        pr.dmg *= 1.15


def _h_mirror(w, p, ctx, pr, kind, b):
    """Зеркальный арсенал: отражения от стен усиливают снаряды."""
    if kind == 0:
        pr.dmg *= 1.3


def _h_infinite(w, p, ctx, pr, e, real):
    """Бесконечный магазин: попадания восстанавливают боезапас."""
    c = p.c
    if c['ammo'] < c['mag_max']:
        c['ammo'] += 1


def _h_pierce_boost(w, p, ctx, pr, e, real):
    """Пробивная мощь: каждый пробитый противник усиливает снаряд."""
    if pr.pierce > 0:
        pr.dmg *= 1.25


def _h_crossfire(w, p, ctx, pr, e, real):
    """Перекрёстный огонь: несколько попаданий одного залпа по цели дают дополнительный урон."""
    vol = pr.d.get('vol') if pr.d else None
    if vol is None:
        return
    n = vol.get(e.id, 0)
    vol[e.id] = n + 1
    if n and not (e.fl & EF_DEAD):
        w.hurt_enemy(e, pr.dmg * 0.2 * n, ctx.child('xf', CF_NOSTAT | CF_NOKILLPROC), e.x, e.y)


def _h_domino(w, p, ctx, e, info, b):
    """Эффект домино: убийство создаёт круговой залп копий убившего снаряда."""
    if not info:
        return
    kind, dmg, fl, r, pierce = info
    fl &= PF_PIERCE | PF_EXPLODE | PF_WALL_BOUNCE | PF_ENEMY_BOUNCE
    cx = ctx.child('domino', 0, e.x, e.y)      # глубина растёт — цепочка конечна
    for i in range(8):
        a = i * 0.7853981633974483
        w.fire(kind, e.x, e.y, cos(a) * 560.0, sin(a) * 560.0, dmg * 0.6, cx, r=r, life=0.6, fl=fl,
               pierce=min(1, pierce))


def _h_firestorm(w, p, ctx, x, y, r):
    """Огненный шторм: взрывы оставляют суммирующиеся горящие области."""
    power = p.c['dmg'] * 0.5
    for a in w.areas:
        if a.kind == 'fire' and a.owner is p and (a.x - x) ** 2 + (a.y - y) ** 2 < 60.0 ** 2:
            a.life = 3.0
            if power > a.power:
                a.power = power
            return
    w.area('fire', x, y, r * 0.8, 3.0, 0.5, ALLY, area_damage, power=power, owner=p,
           src=ctx.child('fire', CF_NOKILLPROC), d={'status': (('burn', 2.0, 2.0),)})


def _h_frenzy(w, p, ctx, e, a, b):
    """Боевой азарт: убийства временно увеличивают скорострельность и мобильность."""
    w.add_status(p, 'rate_up', 0.03, 4.0, p)
    w.add_status(p, 'speed_up', 0.02, 4.0, p)


def _h_retaliate(w, p, ctx, dmg, a, b):
    """Ответный огонь: получение урона вызывает автоматический залп в сторону источника."""
    s = ctx.src if ctx is not None else None
    ang = atan2(s.y - p.y, s.x - p.x) if s is not None and hasattr(s, 'x') else p.aim
    cx = ctx.child('thorns', CF_NOKILLPROC, p.x, p.y) if ctx is not None else None
    from ..classes.spammer import ctx as mk
    if cx is None:
        cx = mk(w, p, 'thorns')
    for i in range(5):
        a_ = ang + (i - 2) * 0.12
        w.fire(P_BULLET, p.x, p.y, cos(a_) * 700.0, sin(a_) * 700.0, p.c['dmg'] * 1.2, cx, life=0.7)


# ---------------------------------------------------------------------- легендарные таланты (15)
L = dict(cls=C, rar=4, kind='legendary', max=1)
up('sp_l_avalanche', 'Лавина', 'Осколки наследуют совместимые модификаторы исходных снарядов (пробивание, отскоки, взрывы, статусы)',
   mods={'sp_inherit': 1.0}, **L)
up('sp_l_ricochet', 'Ускоренная передача', 'Рикошеты между противниками увеличивают скорость и урон снаряда на 15% за каждый',
   apply=lambda w, p, lvl: hook(p, 'bounce', _h_ricochet), **L)
up('sp_l_infinite', 'Бесконечный магазин', 'Попадания восстанавливают боезапас',
   apply=lambda w, p, lvl: hook(p, 'phit', _h_infinite), **L)
up('sp_l_antispam', 'Абсолютный антиспам', 'Уничтоженные Антиспамом снаряды преобразуются в союзные',
   mods={'sp_as_convert': 1.0}, **L)
up('sp_l_domino', 'Эффект домино', 'Убийство создаёт круговой залп из 8 копий убившего снаряда',
   apply=lambda w, p, lvl: hook(p, 'kill', _h_domino), **L)
up('sp_l_barrage', 'Шквальный огонь', 'Скорострельность растёт на 6% за каждый выстрел непрерывной стрельбы',
   mods={'sp_streak': 1.0}, **L)
up('sp_l_pierce', 'Пробивная мощь', 'Каждый пробитый противник усиливает снаряд на 25%',
   apply=lambda w, p, lvl: hook(p, 'phit', _h_pierce_boost), **L)
up('sp_l_mass', 'Критическая масса', 'Размер снарядов дополнительно увеличивает урон (квадратично) и радиус взрывов',
   mods={'sp_size_dmg': 1.0, 'sp_size_boom': 1.0}, **L)
up('sp_l_crossfire', 'Перекрёстный огонь', 'Несколько попаданий одного залпа по цели дают +20% урона за каждое предыдущее',
   mods={'sp_xf': 1.0}, apply=lambda w, p, lvl: hook(p, 'phit', _h_crossfire), **L)
up('sp_l_firestorm', 'Огненный шторм', 'Взрывы оставляют суммирующиеся горящие области',
   apply=lambda w, p, lvl: hook(p, 'explode', _h_firestorm), **L)
up('sp_l_mirror', 'Зеркальный арсенал', 'Отражения от стен усиливают снаряды на 30% за каждое',
   apply=lambda w, p, lvl: hook(p, 'bounce', _h_mirror), **L)
up('sp_l_double', 'Двойная передача', '25% шанс повторить выстрел без расходования боеприпасов',
   mods={'sp_free': 25.0}, **L)
up('sp_l_frenzy', 'Боевой азарт', 'Убийства временно увеличивают скорострельность (+3%) и мобильность (+2%)',
   apply=lambda w, p, lvl: hook(p, 'kill', _h_frenzy), **L)
up('sp_l_emergency', 'Аварийный выброс', 'Опустошение магазина создаёт мощный круговой залп',
   mods={'sp_emergency': 1.0}, **L)
up('sp_l_retaliate', 'Ответный огонь', 'Получение урона вызывает автоматический залп из 5 снарядов в сторону источника',
   apply=lambda w, p, lvl: hook(p, 'hurt', _h_retaliate), **L)
