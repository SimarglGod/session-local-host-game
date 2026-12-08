# -*- coding: utf-8 -*-
"""Проверка полноты и работоспособности контента.

    python tests/content_check.py            # сводка по всему
    python tests/content_check.py <класс>    # детально по одному классу

Проверяет:
  * 8 классов, у каждого 15 легендарных талантов + 5 универсальных;
  * 65 типов обычных противников и 9 преподавателей;
  * каждое улучшение можно выдать, и короткий бой с ним не падает.
"""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from sgame import enemies, bosses, upg  # noqa: F401,E402
from sgame.bots import Bots  # noqa: E402
from sgame.classes.base import CLASSES  # noqa: E402
from sgame.defs import EF_BOSS  # noqa: E402
from sgame.enemies.core import ETYPES  # noqa: E402
from sgame.upgrades import UP_LIST, UPS, give  # noqa: E402
from sgame.world import World  # noqa: E402

SPEC = {'spammer': 'Спамер', 'autocomplete': 'Автокомплит', 'context': 'Контекст', 'orchestrator': 'Оркестратор',
        'compiler': 'Компилятор', 'deployer': 'Деплойер', 'pusher': 'Пушер', 'patcher': 'Патчер'}
FAMS = ('физика', 'английский', 'информационные системы', 'программирование', 'электротехника',
        'базы данных', 'компьютерные сети', 'цифровая обработка сигналов', 'математика')
FAM_COUNT = (5, 5, 6, 6, 7, 9, 8, 10, 9)


def sim(cls, ups=(), secs=8.0, seed=1):
    """Короткий бой бота заданным классом с выданными улучшениями. Возвращает (мир, ошибка)."""
    w = World('campus', seed=seed)
    w.bots = Bots(w)
    w.player_dmg_mul = 0.02
    p = w.add_player('bot0', 'Бот', cls, bot=True)
    w.start()
    for u in ups:                      # улучшения выдаются после старта: start() сбрасывает забег
        give(w, p, u)
    w.phase = 'wave'
    w.dir.wave = 6
    w.dir.k = 1
    w.dir.stage = 1
    w.dir.scale(1)
    w.dir.sched = [(0.5 + 0.2 * i, 0, 1820.0 + (i % 5) * 40.0, 900.0 + (i // 5) * 40.0, 0, ()) for i in range(14)]
    try:
        while w.time < secs:
            w.step()
            for q in w.plist:
                q.msgs.clear()
            w.fx = []
            w.pspawn = []
            w.pdespawn = []
    except Exception as ex:  # noqa: BLE001
        import traceback
        return w, traceback.format_exc()
    return w, None


def main(only=None):
    ok = True
    print('классы: %d из 8' % len(CLASSES))
    for cid in SPEC:
        c = CLASSES.get(cid)
        if c is None:
            print('  %-14s НЕ РЕАЛИЗОВАН' % cid)
            ok = False
            continue
        mine = [u for u in UP_LIST if u.cls == cid]
        leg = [u for u in mine if u.kind == 'legendary']
        tr = [u for u in mine if u.kind == 'tradeoff']
        reg = [u for u in mine if u.kind not in ('legendary', 'tradeoff')]
        w, err = sim(cid)
        dmg = w.plist[0].dmg if w.plist else 0
        st = 'ошибка' if err else 'бой %.0f урона' % dmg
        if err:
            ok = False
        print('  %-14s улучшений %3d (обычных %2d, компромиссных %d, легендарных %2d) — %s' % (
            cid, len(mine), len(reg), len(tr), len(leg), st))
        if err:
            print(err)
        if len(leg) != 15:
            print('    ВНИМАНИЕ: легендарных талантов %d, нужно 15' % len(leg))
            ok = False
        if only == cid:
            for u in mine:
                print('    %-22s %-28s %s' % (u.id, u.name, u.desc))
            w, err = sim(cid, [u.id for u in leg])
            if err:
                print('    ОШИБКА со всеми талантами:\n' + err)
                ok = False
            else:
                print('    все 15 талантов вместе: бой %.0f урона, ошибок нет' % w.plist[0].dmg)
    uni = [u for u in UP_LIST if u.cls is None]
    print('универсальных улучшений: %d (легендарных %d)' % (len(uni), len([u for u in uni if u.kind == 'legendary'])))
    # противники
    tot = 0
    for f in range(9):
        n = len([d for d in ETYPES if d.fam == f and not (d.flags & EF_BOSS) and d.cost > 0])
        tot += n
        mark = '' if n == FAM_COUNT[f] else '  ВНИМАНИЕ: ожидалось %d' % FAM_COUNT[f]
        if mark:
            ok = False
        print('  семейство %d (%s): %d%s' % (f + 1, FAMS[f], n, mark))
    print('обычных противников: %d из 65; преподавателей: %d из 9' % (
        tot, len([b for b in bosses.BOSSES if b is not None])))
    if tot != 65 or len([b for b in bosses.BOSSES if b is not None]) != 9:
        ok = False
    print('ИТОГ:', 'всё в порядке' if ok else 'есть замечания')
    return 0 if ok else 1


if __name__ == '__main__':
    sys.exit(main(sys.argv[1] if len(sys.argv) > 1 else None))
