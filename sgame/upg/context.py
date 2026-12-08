# -*- coding: utf-8 -*-
"""Улучшения Контекста: обычные, компромиссные и 15 легендарных талантов."""
from ..defs import ALLY
from ..hazards import area_damage
from ..upgrades import up
from .common import hook

C = 'context'

# ---------------------------------------------------------------------- обычные
up('ctx_radius', 'Широкая аура', '+20% радиуса ауры', C, 0, 'repeat', None, tags=('aura',),
   mods={'ctx_radius': 20.0})
up('ctx_dmg', 'Тяжёлая аура', '+18% урона ауры', C, 0, 'repeat', None, tags=('aura', 'dmg'),
   mods={'ctx_dmg': 18.0})
up('ctx_rate', 'Частые импульсы', '−12% периода нанесения урона ауры', C, 0, 'repeat', None,
   tags=('aura', 'rate'), mods={'ctx_rate': 12.0})
up('ctx_expand', 'Расширение контекста', '+25% радиуса расширения ауры', C, 0, 'repeat', None,
   tags=('aura',), mods={'ctx_expand': 25.0})
up('ctx_collapse', 'Глубокий коллапс', '+30% урона при сжатии ауры', C, 0, 'repeat', None,
   tags=('aura', 'dmg'), mods={'ctx_collapse': 30.0})
up('ctx_armor', 'Укреплённый контекст', '+5 брони', C, 0, 'repeat', None, tags=('def',),
   mods={'armor_flat': 5.0})
up('ctx_regen', 'Регенеративный контекст', '+0,8 восстановления здоровья в секунду', C, 0, 'repeat', None,
   tags=('hp', 'regen'), mods={'regen_flat': 0.8})
up('ctx_speed', 'Лёгкий контекст', '+10% скорости передвижения', C, 0, 'repeat', None,
   tags=('speed',), mods={'speed_pct': 10.0})
up('ctx_cdr', 'Тайм-менеджмент контекста', '+12% скорости восстановления способностей', C, 0, 'repeat', None,
   tags=('cdr',), mods={'cdr_pct': 12.0})

up('ctx_intercept', 'Перехватчик', 'Аура уничтожает вражеские снаряды, попавшие в неё', C, 1, 'unlock', 1,
   tags=('aura', 'def'), mods={'ctx_intercept': 1.0})
up('ctx_center', 'Ядро контекста', '+35% урона ауры врагам внутри ядра (35% текущего радиуса ауры)', C, 1, 'repeat', None,
   tags=('aura', 'dmg'), mods={'ctx_center': 35.0})
up('ctx_pulse', 'Дополнительный импульс', 'Каждые 3 с — дополнительный импульс урона в радиусе 120', C, 1,
   'unlock', 3, tags=('aura', 'dmg'), mods={'ctx_pulse': 1.0})
up('ctx_trail', 'Поражающий след', 'За Контекстом остаётся след, наносящий урон', C, 1, 'unlock', 3,
   tags=('aura', 'dmg'), mods={'ctx_trail': 1.0})
up('ctx_ring', 'Внешнее кольцо', 'Каждые 4 с вокруг Контекста выходит расширяющееся кольцо урона', C, 1,
   'unlock', 3, tags=('aura', 'dmg'), mods={'ctx_ring': 1.0})
up('ctx_orbit', 'Орбитальный шар', 'Открывает орбитальные поражающие шары', C, 1, 'unlock', 1,
   tags=('orbit',), mods={'ctx_orbit': 1.0})
up('ctx_orbit_n', 'Дополнительная орбита', '+1 орбитальный шар', C, 1, 'dep', 5, req=('ctx_orbit',),
   tags=('orbit',), mods={'ctx_orbit_n': 1.0})
up('ctx_orbit_spd', 'Быстрое вращение', '+25% скорости вращения орбитальных шаров', C, 1, 'dep', 4,
   req=('ctx_orbit',), tags=('orbit',), mods={'ctx_orbit_spd': 25.0})

up('ctx_orbit_size', 'Крупные шары', '+30% радиуса и урона орбитальных шаров', C, 2, 'dep', 4,
   req=('ctx_orbit',), tags=('orbit',), mods={'ctx_orbit_size': 30.0})
up('ctx_orb_rev', 'Встречное вращение', 'Половина орбитальных шаров вращается в другую сторону', C, 2, 'unlock', 1,
   req=('ctx_orbit',), tags=('orbit',), mods={'ctx_orb_rev': 1.0})
up('ctx_orb_shot', 'Выстрелы шаров', 'Орбитальные шары стреляют по ближайшему противнику', C, 2, 'unlock', 3,
   req=('ctx_orbit',), tags=('orbit', 'proj'), mods={'ctx_orb_shot': 1.0})
up('ctx_neg', 'Отрицательная аура', 'Противники в ауре замедляются и слабеют', C, 2, 'unlock', 3,
   tags=('aura', 'debuff'), mods={'ctx_neg': 1.0})
up('ctx_pos_dmg', 'Аура усиления', '+25% урона союзникам и самому Контексту в ауре', C, 2, 'repeat', 5,
   tags=('aura', 'support', 'dmg'), mods={'ctx_pos_dmg': 25.0})
up('ctx_pos_rate', 'Аура скорострельности', '+15% скорострельности союзникам и самому Контексту в ауре', C, 2,
   'repeat', 4, tags=('aura', 'support', 'rate'), mods={'ctx_pos_rate': 15.0})
up('ctx_pos_armor', 'Аура брони', '+6 брони союзникам и самому Контексту в ауре', C, 2, 'repeat', 4,
   tags=('aura', 'support', 'def'), mods={'ctx_pos_armor': 6.0})
up('ctx_pos_cdr', 'Аура способностей', '+20% скорости восстановления способностей союзникам и самому Контексту '
   'в ауре', C, 2, 'repeat', 4, tags=('aura', 'support', 'cdr'), mods={'ctx_pos_cdr': 20.0})
up('ctx_armor_stack', 'Защитное расширение', 'Начало расширения ауры даёт +24 брони на 2 с. Восстановление 8 с.',
   C, 2, 'unlock', 1, tags=('aura', 'def', 'armor'), mods={'ctx_armor_stack': 24.0})

up('ctx_pos_regen', 'Аура восстановления', 'Союзники и сам Контекст в ауре восстанавливают 2 здоровья в секунду',
   C, 3, 'repeat', 4, tags=('aura', 'support', 'hp'), mods={'ctx_pos_regen': 2.0})
up('ctx_pos_barrier', 'Аура барьеров', 'Каждые 3 с союзники и сам Контекст в ауре получают барьер', C, 3,
   'repeat', 3, tags=('aura', 'support', 'def'), mods={'ctx_pos_barrier': 25.0})
up('ctx_orb_dmg', 'Тяжёлые шары', '+45% урона орбитальных шаров', C, 3, 'dep', 5, req=('ctx_orbit',),
   tags=('orbit', 'dmg'), mods={'ctx_orb_dmg': 45.0})
up('ctx_barrier', 'Барьерная защита', '+25% прочности барьеров', C, 3, 'repeat', None, tags=('def',),
   mods={'barrier_pct': 25.0})

# ---------------------------------------------------------------------- компромиссные
T = dict(cls=C, rar=2, kind='tradeoff', max=1, weight=0.7)
up('ctx_t_big', 'Огромная аура', '+45% радиуса ауры, −20% урона ауры', tags=('aura',),
   mods={'ctx_radius': 45.0, 'ctx_dmg': -20.0}, **T)
up('ctx_t_fast', 'Быстрые импульсы', '−35% периода нанесения урона ауры, −25% урона ауры', tags=('aura', 'rate'),
   mods={'ctx_rate': 35.0, 'ctx_dmg': -25.0}, **T)
up('ctx_t_orb', 'Рой шаров', '+3 орбитальных шара, −25% радиуса ауры', tags=('orbit', 'aura'),
   mods={'ctx_orbit': 1.0, 'ctx_orbit_n': 2.0, 'ctx_radius': -25.0}, **T)
up('ctx_t_tank', 'Броненосец', '+25 брони, −15% скорости передвижения', tags=('def', 'speed'),
   mods={'armor_flat': 25.0, 'speed_pct': -15.0}, **T)
up('ctx_t_ovf', 'Бесконечное переполнение', '+60% радиуса «Переполнения контекста», +40% его перезарядки',
   tags=('alt',), mods={'ctx_ovf_r': 60.0, 'ctx_ovf_cd': -40.0}, **T)


# ---------------------------------------------------------------------- хуки талантов
def _h_unlimited(w, p, kctx, e, info, b):
    """Неограниченный контекст: убийства временно расширяют ауру (без верхнего предела)."""
    c = p.c
    c['grow'] += 12.0
    c['grow_t'] = 3.0


def _h_epidemic(w, p, kctx, e, info, b):
    """Контекстная эпидемия: убитый противник оставляет временную копию поражающей ауры."""
    c = p.c
    n = 0
    for a in w.areas:
        if a.kind == 'ctx_epi' and a.owner is p:
            n += 1
    if n >= 10:
        return
    w.area('ctx_epi', e.x, e.y, c['r0'] * 0.7, 3.0, 0.5, ALLY, area_damage,
           power=c['dmg'] * 0.8, owner=p, src=kctx.child('epidemic'))


def _h_power(w, p, kctx, e, info, b):
    """Общая производительность: убийства внутри ауры временно усиливают союзников."""
    c = p.c
    dx = e.x - p.x
    dy = e.y - p.y
    if dx * dx + dy * dy > c['radius'] * c['radius']:
        return
    for q in c['members']:
        w.add_status(q, 'dmg_up', 0.05, 6.0, p)


def _h_shared_regen(w, p, kctx, target, real, over):
    """Общая регенерация: избыточное лечение превращается в барьер."""
    if over > 0.0 and target is not None:
        w.add_barrier(target, over * 0.5)


def _h_guard(w, p, kctx, dmg):
    """Защитный протокол: предотвращение смертельного падения с индивидуальной перезарядкой."""
    c = p.c
    if c['guard_cd'] > 0.0:
        return False
    c['guard_cd'] = 45.0
    p.hp = max(1.0, p.max_hp * 0.3)
    p.inv = 1.5
    w.fx.append(('text', p.x, p.y, 'ЗАЩИТНЫЙ ПРОТОКОЛ!', 0))
    return True


# ---------------------------------------------------------------------- легендарные таланты (15)
L = dict(cls=C, rar=4, kind='legendary', max=1)
up('context_l_unlimited', 'Неограниченный контекст',
   'Убийства временно расширяют ауру: +12 px радиуса за убийство (держится 3 с), без верхнего предела',
   mods={'ctx_l_unlimited': 1.0}, apply=lambda w, p, lvl: hook(p, 'kill', _h_unlimited), **L)
up('context_l_collapse', 'Коллапс',
   'Сжатие ауры наносит мощный дополнительный урон: 200% урона ауры в области сжатия',
   mods={'ctx_l_collapse': 1.0}, **L)
up('context_l_orbit', 'Орбитальная система',
   'Орбитальные шары усиливают друг друга: +15% урона каждому шару за каждый дополнительный шар',
   mods={'ctx_l_orbit': 1.0}, **L)
up('context_l_epidemic', 'Контекстная эпидемия',
   'Убитые противники оставляют на месте временную копию поражающей ауры (3 с, до 10 копий)',
   mods={'ctx_l_epidemic': 1.0}, apply=lambda w, p, lvl: hook(p, 'kill', _h_epidemic), **L)
up('context_l_distributed', 'Распределённый контекст',
   'Союзники в ауре получают ослабленные копии ауры: 35% урона в радиусе 45% ауры',
   mods={'ctx_l_distributed': 1.0}, **L)
up('context_l_cleanse', 'Абсолютная очистка',
   'Каждый вражеский снаряд, уничтоженный «Очисткой контекста», создаёт поражающий импульс (до 12 за применение)',
   mods={'ctx_l_cleanse': 1.0}, **L)
up('context_l_accum', 'Бесконечное накопление',
   'Чем дольше противник находится в ауре, тем больше урона он получает: +5% за секунду в ауре, без предела',
   mods={'ctx_l_accum': 1.0}, **L)
up('context_l_defense', 'Накопительная защита',
   'Нахождение в ауре наращивает броню: +4 брони в секунду (до 120); после выхода броня убывает на 12 в секунду',
   mods={'ctx_l_defense': 1.0}, **L)
up('context_l_collective', 'Коллективная мощность',
   'Каждый союзник в ауре усиливает её положительные эффекты на 25%',
   mods={'ctx_l_collective': 1.0}, **L)
up('context_l_regen', 'Общая регенерация',
   'Избыточное лечение превращается в барьер: половина избытка идёт в барьер цели, а избыток регенерации при '
   'полном здоровье — половина в барьер самого Контекста',
   apply=lambda w, p, lvl: hook(p, 'heal', _h_shared_regen), **L)
up('context_l_sync', 'Синхронизация',
   'Использование способности союзником ускоряет соответствующую способность всех участников ауры на 1,2 с',
   mods={'ctx_l_sync': 1.0}, **L)
up('context_l_guard', 'Защитный протокол',
   'Предотвращает смертельное падение: 30% здоровья и 1,5 с неуязвимости. Перезарядка 45 с',
   apply=lambda w, p, lvl: hook(p, 'lethal', _h_guard), **L)
up('context_l_power', 'Общая производительность',
   'Убийства внутри ауры временно усиливают союзников: +5% урона на 6 с за убийство',
   apply=lambda w, p, lvl: hook(p, 'kill', _h_power), **L)
up('context_l_persist', 'Сохранённый контекст',
   'Положительные эффекты ауры сохраняются после выхода из ауры ещё на 8 с',
   mods={'ctx_l_persist': 1.0}, **L)
up('context_l_compat', 'Абсолютная совместимость',
   'Активные положительные эффекты ауры усиливают друг друга: +12% за каждый дополнительный эффект',
   mods={'ctx_l_compat': 1.0}, **L)
