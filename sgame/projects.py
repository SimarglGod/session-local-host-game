# -*- coding: utf-8 -*-
"""Синий разработчик, проекты и вспомогательные объекты карты.

Прогресс проектов зависит только от уничтожения противников (призванные копии прогресса не дают).
Завершение проекта: каждому игроку — улучшение повышенной редкости, команде — небольшая
накопительная прибавка брони, разработчику — лечение (избыток лечения увеличивает максимум).
"""
from .config import PROJECT_RARITY
from .entities import Dev
from .maps import AUX_NAMES

DEV_R = 70.0
AUX_R = 46.0
DEV_HP = 3000.0          # базовое здоровье разработчика на одного игрока
AUX_HP = 1400.0
PROJECT_BASE = 55.0      # прогресс, нужный для первого проекта
PROJECT_GROWTH = 1.22
PROJECT_HEAL = 0.2       # доля стартовой прочности разработчика за проект
TEAM_ARMOR = 2.0         # прибавка брони команде за проект


class Projects:
    def __init__(self, w):
        self.w = w
        self.reset()

    def reset(self):
        self.idx = 0
        self.prog = 0.0
        self.need = PROJECT_BASE
        self.done = 0

    def speed(self):
        """Множитель скорости выполнения проектов (Резервное хранилище)."""
        for d in self.w.devs:
            if d.kind == 'storage' and not d.dead:
                return 1.35
        return 1.0

    def add(self, amount):
        if amount <= 0.0:
            return
        self.prog += amount * self.speed()
        while self.prog >= self.need:
            self.complete()

    def complete(self):
        w = self.w
        self.prog -= self.need
        self.idx += 1
        self.done += 1
        self.need = PROJECT_BASE * PROJECT_GROWTH ** self.idx
        for p in w.plist:
            p.projects += 1
            w.offer_cards(p, 'project', PROJECT_RARITY)
            p.mods['armor_flat'] += TEAM_ARMOR
            p.dirty = True
        for d in w.devs:
            if d.dead or d.kind != 'dev':
                continue
            heal = d.base_hp * PROJECT_HEAL
            if d.hp + heal <= d.max_hp:
                d.hp += heal
            else:
                over = d.hp + heal - d.max_hp
                d.max_hp += over
                d.hp = d.max_hp
                if d.shield_max > 0.0:
                    d.shield_max = d.max_hp * 0.15
        w.fx.append(('project', self.idx))
        w.announce('Проект сдан! Команда получает улучшение')

    def aux_tick(self, dt):
        """Эффекты вспомогательных объектов (только пока они живы)."""
        w = self.w
        for d in w.devs:
            if d.dead or d.kind == 'dev':
                continue
            d.cd -= dt
            if d.kind == 'power':
                if d.shield_max <= 0.0:
                    d.shield_max = 0.15
                if d.cd <= 0.0:
                    d.cd = 2.0
                    main = w.devs[0]
                    if not main.dead:
                        cap = main.max_hp * d.shield_max
                        main.shield = min(cap, main.shield + cap * 0.04)
            elif d.kind == 'service':
                if d.cd <= 0.0:
                    d.cd = 1.0
                    for p in w.plist:
                        if p.downed or p.dead or not p.online:
                            continue
                        if (p.x - d.x) ** 2 + (p.y - d.y) ** 2 < 320.0 ** 2:
                            w.heal_player(p, p.max_hp * 0.03, None)
                            w.add_status(p, 'cdr_up', 0.25, 1.5, None)

    def luck(self):
        """Вычислительный сервер повышает шанс хороших улучшений."""
        for d in self.w.devs:
            if d.kind == 'compute' and not d.dead:
                return 1.6
        return 1.0


def make_devs(w, n_players):
    """Создаёт защищаемые объекты карты."""
    w.devs = []
    k = 0.55 + 0.45 * n_players
    for i, (kind, x, y) in enumerate(w.map['devs']):
        d = Dev()
        d.id = i + 1
        d.kind = kind
        d.x = x
        d.y = y
        d.r = DEV_R if kind == 'dev' else AUX_R
        d.base_hp = d.max_hp = d.hp = (DEV_HP if kind == 'dev' else AUX_HP) * k
        d.shield = 0.0
        d.shield_max = 0.0
        d.dead = False
        d.name = 'Синий разработчик' if kind == 'dev' else AUX_NAMES.get(kind, kind)
        w.devs.append(d)
    nav = w.nav
    cells = [nav.cell_at(d.x, d.y) for d in w.devs if d.kind == 'dev']
    w.f_devs = nav.field(cells, 0)
    w.f_devs_big = nav.field(cells, 1)
    for d in w.devs:
        c = nav.cell_at(d.x, d.y)
        d.field = nav.field([c], 0)
        d.field_big = nav.field([c], 1)
