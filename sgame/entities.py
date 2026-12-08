# -*- coding: utf-8 -*-
"""Игровые сущности. Все классы используют __slots__: в бою их тысячи."""
from .config import P_R


class EntityBase:
    """Общие пространственные поля; без __dict__ и лишних затрат памяти."""
    __slots__ = ('id', 'x', 'y', 'r')


class LivingEntity(EntityBase):
    __slots__ = ('hp', 'max_hp', 'dead', 'st')


class MovingEntity(EntityBase):
    __slots__ = ('vx', 'vy')


class Player(LivingEntity):
    __slots__ = (
        'cid', 'name', 'cls', 'cdef', 'bot', 'online', 'off_t',
        'vx', 'vy', 'aim', 'ax', 'ay', 'spd',
        'barrier', 'inv', 'last_hurt', 'grid_buffs',
        's', 'mods', 'ups', 'up_list', 'hooks', 'dirty',
        'c', 'cd', 'cdmax', 'fx',
        'downed', 'bleed', 'rev', 'reviver', 'prevent_cd',
        'wallet', 'cards', 'card_src', 'pend', 'ready', 'last_tx', 'card_set', 'rev_tick',
        'kills', 'dmg', 'dmg_taken', 'heal', 'downs', 'unit_dmg', 'projects',
        'inp', 'seq', 'dash_t', 'dash_vx', 'dash_vy', 'kvx', 'kvy', 'move_mul',
        'hist', 'msgs', 'tags', 'builds', 'attack_until',
    )

    def __init__(self, pid, cid, name, cls, cdef, bot=False):
        self.id = pid
        self.cid = cid
        self.name = name
        self.cls = cls
        self.cdef = cdef
        self.bot = bot
        self.online = True
        self.off_t = 0.0
        self.x = self.y = 0.0
        self.vx = self.vy = 0.0
        self.r = P_R
        self.aim = 0.0
        self.ax = self.ay = 0.0
        self.spd = 0.0
        self.hp = self.max_hp = 100.0
        self.barrier = 0.0
        self.inv = 0.0
        self.last_hurt = -99.0
        self.st = {}
        self.grid_buffs = {}
        self.s = {}
        self.mods = {}
        self.ups = {}
        self.up_list = []
        self.hooks = {}
        self.dirty = True
        self.c = {}
        self.cd = {'alt': 0.0, 'shift': 0.0, 'q': 0.0}
        self.cdmax = {'alt': 1.0, 'shift': 1.0, 'q': 1.0}
        self.fx = 0
        self.downed = False
        self.dead = False
        self.bleed = 0.0
        self.rev = 0.0
        self.reviver = None
        self.prevent_cd = 0.0
        self.wallet = 0
        self.cards = None
        self.card_src = ''
        self.pend = None
        self.ready = False
        self.last_tx = 0
        self.card_set = 0
        self.rev_tick = -1
        self.kills = 0
        self.dmg = 0.0
        self.dmg_taken = 0.0
        self.heal = 0.0
        self.downs = 0
        self.unit_dmg = 0.0
        self.projects = 0
        self.inp = {'mx': 0.0, 'my': 0.0, 'aim': 0.0, 'ax': 0.0, 'ay': 0.0, 'fire': False, 'alt': False,
                    'shift': False, 'q': False, 'reload': False, 'use': False,
                    'fire_press': False, 'alt_press': False, 'dismantle': False, 'seq': -1}
        self.seq = 0
        self.dash_t = 0.0
        self.dash_vx = self.dash_vy = 0.0
        self.kvx = self.kvy = 0.0
        self.move_mul = 1.0
        self.hist = None
        self.msgs = []
        self.tags = {}
        self.builds = {}
        self.attack_until = 0.0


class Enemy(LivingEntity):
    __slots__ = (
        'type', 'def_', 'beh', 'vx', 'vy', 'spd', 'dmg', 'dmg0', 'armor',
        'fl', 't', 't2', 'cd', 'tgt', 'tgt_t', 'los', 'ang', 'a', 'b', 'c', 'd',
        'flash', 'tele', 'cell', 'age', 'owner', 'src', 'ctx', 'kbx', 'kby', 'shield', 'name', 'fam', 'attack_until',
    )

    def __init__(self):
        self.st = None
        self.d = None
        self.tgt = None
        self.src = None
        self.owner = None
        self.shield = 0.0
        self.kbx = self.kby = 0.0
        self.flash = 0.0
        self.tele = 0.0
        self.los = False
        self.ang = 0.0
        self.a = self.b = self.c = 0.0
        self.t = self.t2 = 0.0
        self.cd = 0.0
        self.age = 0.0
        self.attack_until = 0.0


class Agent(LivingEntity):
    """Автономная боевая единица Оркестратора (или временный помощник другого класса)."""
    __slots__ = (
        'owner', 'kind', 'vx', 'vy', 'dmg', 'rate', 'rng', 'cd',
        'tgt', 'mode', 'follow', 'life', 'lvl', 'ang', 'd', 't', 'flash', 'name', 'spd', 'super', 'los',
    )

    def __init__(self):
        self.st = None
        self.d = None
        self.tgt = None
        self.follow = None
        self.life = 0.0
        self.lvl = 0
        self.t = 0.0
        self.flash = 0.0
        self.dead = False
        self.super = False
        self.mode = 0


class Struct(LivingEntity):
    """Сооружение Деплойера."""
    __slots__ = (
        'owner', 'kind', 'cd', 'cd2', 'tgt', 'lvl', 'wear', 'ang',
        'd', 't', 'flash', 'temp', 'net', 'dmg', 'rate', 'rng',
    )

    def __init__(self):
        self.st = None
        self.d = None
        self.tgt = None
        self.lvl = 0
        self.wear = 0.0
        self.t = 0.0
        self.flash = 0.0
        self.dead = False
        self.temp = 0.0
        self.net = -1


class Dev(LivingEntity):
    """Защищаемый объект: синий разработчик или вспомогательный узел."""
    __slots__ = ('kind', 'base_hp', 'shield', 'shield_max', 'cd', 'd',
                 'flash', 'name', 'field', 'field_big', 'hit_t')

    def __init__(self):
        self.st = None
        self.d = None
        self.cd = 0.0
        self.flash = 0.0
        self.hit_t = 0.0
        self.field = None
        self.field_big = None


class Proj(MovingEntity):
    """Снаряд. Лёгкий объект с фиксированным набором полей."""
    __slots__ = (
        'kind', 'team', 'dmg', 'life', 'owner', 'fl', 'pierce', 'hit',
        'tgt', 'turn', 'acc', 'ctx', 'd', 'age', 'born', 'sr', 'sr_id', 'src', 'snap', 'nosnap',
    )

    def __init__(self):
        self.hit = None
        self.tgt = None
        self.ctx = None
        self.d = None
        self.owner = None
        self.src = None
        self.sr = 0.0
        self.sr_id = 0
        self.acc = 0.0
        self.turn = 0.0
        self.pierce = 0
        self.snap = False
        self.nosnap = False


class Ctx:
    """Происхождение атаки: кто, чем, на какой глубине цепной реакции."""
    __slots__ = ('src', 'origin', 'depth', 'chain', 'fl', 'x', 'y', 'proj', 'uid', 'unit')

    def __init__(self, src, origin, depth=0, chain=0, fl=0, x=0.0, y=0.0, proj=None, uid=0, unit=None):
        self.src = src
        self.origin = origin
        self.depth = depth
        self.chain = chain
        self.fl = fl
        self.x = x
        self.y = y
        self.proj = proj
        self.uid = uid
        self.unit = unit

    def child(self, origin, fl=0, x=0.0, y=0.0, proj=None):
        """Производный контекст (взрыв, осколок, эхо): глубина +1, та же цепочка."""
        return Ctx(self.src, origin, self.depth + 1, self.chain, self.fl | fl, x, y, proj, self.uid, self.unit)


def make_ctx(src, origin, fl=0, x=0.0, y=0.0):
    return Ctx(src, origin, 0, 0, fl, x, y)
