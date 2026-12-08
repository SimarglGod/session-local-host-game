# -*- coding: utf-8 -*-
"""Общие определения: флаги, статусы, виды снарядов, события отрисовки."""

# ---------------------------------------------------------------- команды
ALLY = 0
ENEMY = 1

# ---------------------------------------------------------------- флаги противников
EF_ELITE = 1
EF_BOSS = 2
EF_SUMMONED = 4        # призван/скопирован: не даёт прогресса проектов и валюты
EF_GHOST = 8           # проходит сквозь стены
EF_SHIELD = 16         # имеет щит (поглощает урон до hp)
EF_NOCONTACT = 32      # не наносит урон касанием
EF_FLY = 64            # не расталкивается и не выталкивается
EF_NOKNOCK = 128       # нельзя отталкивать
EF_SPLIT = 256         # при гибели делится
EF_DEAD = 512          # помечен мёртвым (до очистки)

# ---------------------------------------------------------------- флаги снарядов
PF_GHOST = 1           # проходит сквозь стены
PF_PIERCE = 2          # пробивает противников
PF_WALL_BOUNCE = 4     # отражается от стен
PF_ENEMY_BOUNCE = 8    # рикошет между противниками
PF_HOMING = 16         # самонаведение
PF_SPLIT = 32          # при попадании делится на осколки
PF_EXPLODE = 64        # взрывается при попадании
PF_NOCOLLIDE = 128     # не сталкивается с противниками
PF_INTERCEPT = 256     # уничтожает вражеские снаряды на пути
PF_ORBIT = 512         # вращается вокруг владельца (не удаляется по времени)
PF_PUSH = 1024         # отталкивает при попадании
PF_NOCONTACT = 2048    # не наносит урон касанием (для вражеских)
PF_WAVE = 4096         # «волна» Пушера: поражает всех в полосе
PF_ACCEL = 8192        # ускоряется со временем
PF_NOHITFX = 16384     # без эффекта попадания
PF_HYPNO = 32768      # вражеский снаряд загипнотизированного противника: бьёт по противникам
PF_CUSTOM = 65536     # снаряд имеет собственный обработчик d['tick'] (для быстрого пути)

# ---------------------------------------------------------------- флаги контекста атаки
CF_NOPROC = 1          # не запускать эффекты попадания/убийства повторно
CF_SPLASH = 2          # урон от взрыва/области
CF_DOT = 4             # периодический урон
CF_NOSTAT = 8          # не записывать в статистику урона
CF_NOLIFESTEAL = 16
CF_NOKILLPROC = 32     # смерть от этого урона не запускает цепочку

# ---------------------------------------------------------------- статусы
# имя: (тип, макс. накоплений, предел суммарной мощности)
# тип: cc — контроль, dot — периодический урон, debuff, buff
STATUS = {
    'slow': ('cc', 6, 0.85),
    'stun': ('cc', 1, None),
    'root': ('cc', 1, None),
    'hypno': ('cc', 1, None),
    'suppress': ('cc', 1, None),
    'paral': ('cc', 4, None),
    'burn': ('dot', 999, None),
    'poison': ('dot', 999, None),
    'vuln': ('debuff', 8, 4.0),
    'weak': ('debuff', 4, 0.8),
    'armor_down': ('debuff', 8, None),
    'mark': ('debuff', 1, None),
    'amp': ('debuff', 999, None),
    'shred': ('debuff', 1, 1.0),
    'corr': ('debuff', 999, None),
    'res': ('debuff', 999, None),       # резонанс Пушера
    'dmg_up': ('buff', 999, None),
    'aura_dmg': ('buff', 1, None),        # обновляемый бонус урона (ауры, низкое здоровье)
    'near_dmg': ('buff', 1, None),
    'far_dmg': ('buff', 1, None),
    'lowhp_dmg': ('buff', 1, None),
    'snowball_dmg': ('buff', 999, None),
    'resist': ('buff', 1, 0.9),            # снижение получаемого урона (у противников)
    'rate_up': ('buff', 999, None),
    'speed_up': ('buff', 999, None),
    'armor_up': ('buff', 999, None),
    'cdr_up': ('buff', 999, None),
    'regen_up': ('buff', 999, None),
    'heal_up': ('buff', 999, None),
    'invuln': ('buff', 1, None),
    'patcher_experiment': ('buff', 1, None),
    'thorns': ('buff', 999, None),
    'dmg_down': ('debuff', 4, 0.9),
}
CC_STATUSES = ('slow', 'stun', 'root', 'hypno', 'suppress', 'paral')

# ---------------------------------------------------------------- виды снарядов
PKINDS = []
PK = {}


def pk(name, r, shape='circle', color='#ffffff', **extra):
    """Регистрирует вид снаряда (визуальный образец). Возвращает его индекс."""
    if name in PK:
        return PK[name]
    idx = len(PKINDS)
    d = dict(name=name, r=r, shape=shape, color=color)
    d.update(extra)
    PKINDS.append(d)
    PK[name] = idx
    return idx


# союзные
P_BULLET = pk('bullet', 5, 'capsule', '#ffd0d0')
P_HEAVY = pk('heavy', 9, 'circle', '#ffb070')
P_SHARD = pk('shard', 4, 'tri', '#ffe0a0')
P_MISSILE = pk('missile', 7, 'rocket', '#9be7ff')
P_SPARK = pk('spark', 4, 'diamond', '#bfe9ff')
P_SYRINGE = pk('syringe', 6, 'capsule', '#7ff5aa')
P_ORB = pk('orb', 10, 'glow', '#c084fc')
P_ECHO = pk('echo', 6, 'ring', '#7dffe0')
P_REFLECT = pk('reflect', 7, 'ring', '#a0fff0')
P_AUTO = pk('auto', 5, 'diamond', '#9fd0ff')
P_DART = pk('dart', 5, 'tri', '#ffe07a')
P_BOLT = pk('bolt', 6, 'bolt', '#ffd24a')
# вражеские
E_SHOT = pk('eshot', 7, 'circle', '#ff5c7a')
E_BIG = pk('ebig', 12, 'circle', '#ff3d6e')
E_SMALL = pk('esmall', 5, 'circle', '#ff8a9c')
E_LETTER = pk('eletter', 8, 'glyph', '#ffd166', ch='A')
E_SUGAR = pk('esugar', 6, 'square', '#fff3d6')
E_HONEY = pk('ehoney', 10, 'drop', '#ffb300')
E_DOUGH = pk('edough', 9, 'blob', '#e8c9a0')
E_PLASMA = pk('eplasma', 8, 'glow', '#b388ff')
E_CORN = pk('ecorn', 8, 'stick', '#ffd24a')
E_BOLT_E = pk('ebolt', 7, 'bolt', '#7df9ff')
E_PACKET = pk('epacket', 7, 'square', '#5ad1ff')
E_MATH = pk('emath', 8, 'glyph', '#ffffff', ch='∫')
E_STAR = pk('estar', 8, 'star', '#ffe066')
E_DARK = pk('edark', 10, 'glow', '#7b2cff')
E_ORB_E = pk('eorb', 14, 'glow', '#ff7b00')

# ---------------------------------------------------------------- события для клиента (fx)
# Имена событий; формат записи — в net.py и в клиенте.
FX = ('hit', 'kill', 'boom', 'shot', 'hurt', 'down', 'revive', 'cast', 'heal', 'spawn', 'despawn',
      'wave', 'boss', 'announce', 'shake', 'flash', 'proj', 'link', 'text', 'stage', 'project',
      'unit_die', 'dev_hit', 'status', 'pickup', 'chat', 'ready', 'warn')
