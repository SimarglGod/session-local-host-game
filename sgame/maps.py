# -*- coding: utf-8 -*-
"""Статические планировки по эскизам map1.png, map2.png и map3.png.

Размеры в клетках по 40 px. Синие отметки задают позиции объектов, красные — зоны появления врагов.
"""
from math import cos, sin, tau

from .config import CELL


class MapBuilder:
    def __init__(self, name, title, w, h):
        self.name = name
        self.title = title
        self.w = w
        self.h = h
        self.g = bytearray(b'\x01') * (w * h)
        self.decals = []
        self.devs = []
        self.spawns = []
        self.esp = []
        self.raids = []

    def carve(self, x, y, w, h):
        gw = self.w
        g = self.g
        for yy in range(y, y + h):
            base = yy * gw
            for xx in range(x, x + w):
                g[base + xx] = 0
        return self

    def fill(self, x, y, w, h):
        gw = self.w
        g = self.g
        for yy in range(y, y + h):
            base = yy * gw
            for xx in range(x, x + w):
                g[base + xx] = 1
        return self

    def label(self, x, y, text):
        self.decals.append((x * CELL, y * CELL, text))
        return self

    def dev(self, kind, x, y):
        self.devs.append((kind, x * CELL, y * CELL))
        return self

    def spawn(self, x, y):
        self.spawns.append((x * CELL, y * CELL))
        return self

    def espawn(self, x, y):
        self.esp.append((x * CELL, y * CELL))
        return self

    def raid(self, x, y):
        self.raids.append((x * CELL, y * CELL))
        return self

    def spawn_ring(self, x, y, radius, count, offset=0.0):
        for i in range(count):
            angle = offset + i * tau / count
            self.spawn(x + cos(angle) * radius, y + sin(angle) * radius)
        return self

    def build(self):
        gw = self.gw = self.w
        gh = self.gh = self.h
        g = self.g
        rects = []
        used = bytearray(len(g))
        for y in range(gh):
            for x in range(gw):
                c = y * gw + x
                if not g[c] or used[c]:
                    continue
                w = 1
                while x + w < gw and g[c + w] and not used[c + w]:
                    w += 1
                h = 1
                done = False
                while not done and y + h < gh:
                    base = (y + h) * gw + x
                    for k in range(w):
                        if not g[base + k] or used[base + k]:
                            done = True
                            break
                    if not done:
                        h += 1
                for yy in range(y, y + h):
                    base = yy * gw + x
                    for k in range(w):
                        used[base + k] = 1
                rects.append((x, y, w, h))
        return dict(name=self.name, title=self.title, gw=gw, gh=gh, w=gw * CELL, h=gh * CELL,
                    blocked=bytes(g), rects=rects, devs=self.devs, spawns=self.spawns,
                    esp=self.esp, raids=self.raids, decals=self.decals)


def _campus():
    b = MapBuilder('campus', 'Корпус', 92, 64)
    b.carve(2, 24, 88, 16)
    for x, w in ((2, 28), (31, 30), (62, 28)):
        b.carve(x, 2, w, 21).carve(x, 41, w, 21)
    for x in (11, 41, 71):
        b.carve(x, 23, 10, 1).carve(x, 40, 10, 1)
    b.label(16, 11, 'АУД. 101').label(46, 11, 'АКТОВЫЙ ЗАЛ').label(76, 11, 'АУД. 102')
    b.label(16, 51, 'БУФЕТ').label(46, 47, 'ЧИТАЛЬНЫЙ ЗАЛ').label(76, 51, 'ДЕКАНАТ')
    b.label(46, 32, 'КОРИДОР')
    b.dev('dev', 46, 55).spawn_ring(46, 54, 4.5, 8)
    for x, y in ((16, 12), (46, 12), (76, 12), (16, 52), (76, 52)):
        b.espawn(x, y)
    return b.build()


def _twin():
    b = MapBuilder('twin', 'Два корпуса', 112, 80)
    b.carve(2, 24, 108, 8).carve(2, 49, 108, 8)
    for i, (x, w) in enumerate(((2, 31), (34, 44), (79, 31))):
        b.carve(x, 2, w, 21).carve(x, 33, w, 15).carve(x, 58, w, 20)
        cx = x + w / 2
        b.label(cx, 12, 'АУД. %d' % (201 + i)).label(cx, 68, 'АУД. %d' % (301 + i))
    for x in (33, 78):
        b.carve(x, 9, 1, 8).carve(x, 64, 1, 8)
    for y, doors in ((23, (5, 99)), (32, (38, 66)), (48, (38, 66)), (57, (5, 99))):
        for x in doors:
            b.carve(x, y, 8, 1)
    for x in (33, 78):
        b.carve(x, 36, 1, 9)
    b.label(15, 36, 'ЗАЛ А').label(56, 38, 'ЛАБОРАТОРИЯ').label(97, 36, 'ЗАЛ Б')
    b.label(56, 28, 'КОРИДОР А').label(56, 53, 'КОРИДОР Б')
    b.dev('dev', 16, 40.5).dev('dev', 96, 40.5)
    b.spawn_ring(56, 40.5, 5, 8, tau / 16)
    for y in (13, 41, 69):
        b.espawn(56, y)
    return b.build()


def _complex():
    b = MapBuilder('complex', 'Университетский комплекс', 176, 144)
    b.carve(18, 3, 140, 138)
    b.fill(35, 27, 106, 90).fill(47, 24, 82, 96).fill(78, 20, 20, 104)
    b.carve(36, 28, 104, 88).carve(48, 25, 80, 94).carve(79, 21, 18, 102)
    b.carve(35, 66, 1, 12).carve(140, 66, 1, 12)
    for y, label in ((30, 'СЕВЕР'), (88, 'ЮГ')):
        b.carve(2, y, 15, 26).carve(159, y, 15, 26)
        b.carve(17, y + 9, 1, 8).carve(158, y + 9, 1, 8)
        b.label(9, y + 6, 'ЗАПАД · ' + label).label(167, y + 6, 'ВОСТОК · ' + label)
        b.raid(27, y + 13).raid(149, y + 13)
    b.label(88, 61, 'АТРИУМ').label(62, 14, 'СЕВЕРНАЯ ГАЛЕРЕЯ').label(62, 130, 'ЮЖНАЯ ГАЛЕРЕЯ')
    b.dev('dev', 88, 72)
    b.dev('power', 9.5, 43).dev('compute', 166.5, 43)
    b.dev('service', 9.5, 101).dev('storage', 166.5, 101)
    b.spawn_ring(88, 72, 6, 8)
    for x, y in ((43, 37), (88, 29), (133, 37), (43, 107), (88, 115), (133, 107)):
        b.espawn(x, y)
    return b.build()


_BUILDERS = {'campus': _campus, 'twin': _twin, 'complex': _complex}
MAP_ORDER = ('campus', 'twin', 'complex')
_CACHE = {}


def get_map(name):
    m = _CACHE.get(name)
    if m is None:
        m = _BUILDERS[name]()
        _CACHE[name] = m
    return m


AUX_NAMES = {'power': 'Энергетический узел', 'service': 'Станция обслуживания',
             'compute': 'Вычислительный сервер', 'storage': 'Резервное хранилище'}
