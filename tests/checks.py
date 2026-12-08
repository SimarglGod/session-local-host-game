# -*- coding: utf-8 -*-
"""Автоматические проверки функциональных требований (раздел 28 спецификации).

    python tests/checks.py

Каждая проверка работает с настоящим миром без сети и печатает «ОК» или «НЕТ: причина».
"""
import os
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from sgame import enemies, bosses, net  # noqa: F401,E402
from sgame.classes.base import CLASSES  # noqa: E402
from sgame.defs import EF_BOSS, PF_ENEMY_BOUNCE, PF_GHOST, PF_HOMING, PF_WALL_BOUNCE, P_BULLET  # noqa: E402
from sgame.director import BOSS_HP  # noqa: E402
from sgame.entities import make_ctx  # noqa: E402
from sgame.enemies.core import ETYPE_BY_KEY, ETYPES  # noqa: E402
from sgame.maps import MAP_ORDER  # noqa: E402
from sgame.nav import INF  # noqa: E402
from sgame.upgrades import UPS, UP_LIST, eligible, give, roll  # noqa: E402
from sgame.world import World  # noqa: E402

RES = []


def check(name, ok, detail=''):
    RES.append((name, bool(ok), detail))
    print(('ОК   ' if ok else 'НЕТ  ') + name + ((' — ' + str(detail)) if detail else ''), flush=True)


def world(cls='spammer', n=1, map_name='campus', mode='session'):
    w = World(map_name, seed=5)
    w.cfg['mode'] = mode
    ps = [w.add_player('p%d' % i, 'И%d' % i, cls if i == 0 else 'spammer') for i in range(n)]
    w.start()
    w.phase = 'wave'
    w.dir.sched = []
    return w, ps


def kill(w, e, p):
    w.hurt_enemy(e, e.hp + 1.0, make_ctx(p, 'primary'), e.x, e.y)


def t_same_class():
    w, (a, b) = world(n=2)
    w.phase = 'lobby'
    ok = w.set_class(b, a.cls) is False and w.free_class(a.cls, b) is False
    check('Два игрока не могут выбрать одинаковый класс', ok)


def t_transactions():
    w, (a, b) = world(n=2)
    a.wallet = 300
    ok1 = w.eco.buy(a, 0, tx=1) and a.wallet == 200
    ok2 = w.eco.buy(a, 0, tx=1) is False and a.wallet == 200
    check('Повторное сообщение не дублирует покупку', ok1 and ok2, 'кошелёк %d' % a.wallet)
    w.phase = 'break'
    a.wallet = 50
    ok3 = w.eco.buy(a, 2, tx=2) is False and a.wallet == 50
    check('Покупка не создаёт отрицательный баланс', ok3, 'кошелёк %d' % a.wallet)
    a.wallet = 100
    ok4 = w.eco.transfer(a, b.id, 40, tx=3) and a.wallet == 60 and b.wallet == 40
    ok5 = w.eco.transfer(a, b.id, 10, tx=4) and not w.eco.transfer(a, b.id, 40, tx=3)
    ok6 = w.eco.transfer(a, b.id, 1000, tx=5) is False and a.wallet == b.wallet == 50
    check('Передача валюты корректна и не повторяется', ok4 and ok5 and ok6, 'a=%d b=%d' % (a.wallet, b.wallet))
    a.wallet = 300
    check('Покупка и перевод используют одну последовательность транзакций',
          not w.eco.buy(a, 0, tx=4) and w.eco.buy(a, 0, tx=5) and a.wallet == 200)


def t_shop_exhaustion():
    w, (p,) = world()
    dist = ((4, 1.0),)
    legendary = next(u for u in UP_LIST if u.rar == 4 and u.cls is None and eligible(p, u))
    p.ups.update({u.id: u.max for u in UP_LIST if u.rar == 4 and u.max is not None})
    p.ups.pop(legendary.id)
    cards = roll(w, p, 3, dist, shop=True)
    p.wallet = 600
    w.offer_cards(p, 'shop2', dist, shop=True)
    p.wallet -= 600
    w.offer_cards(p, 'shop2', dist, shop=True, cost=600)
    w.pick(p, legendary.id, p.card_set)
    check('Пакет ограничен своими редкостями и возвращает деньги при исчерпании',
          cards == [legendary] and p.wallet == 600 and p.cards is None)


def t_map_routes():
    for name in MAP_ORDER:
        w = World(name, seed=5)
        m, nav = w.map, w.nav
        x, y = m['spawns'][0]
        floor = nav.static_field(x, y)
        points = m['spawns'] + m['esp'] + [(x, y) for _, x, y in m['devs']]
        wide = nav.static_field(x, y, 2)
        ok = all(floor.dist[i] < INF for i, blocked in enumerate(nav.blocked) if not blocked)
        ok = ok and all(wide.dist[nav.cell_at(x, y)] < INF for x, y in points)
        check('Карта «%s»: к аудиториям и объектам ведут широкие проходы' % m['title'], ok)


def t_derived_missiles():
    from sgame.classes.autocomplete import AC_DERIVED_CAP
    w, (p,) = world('autocomplete')
    cx = make_ctx(p, 'auto')
    for _ in range(int(AC_DERIVED_CAP) + 10):
        p.cdef.derived_missile(w, p, p.x, p.y, 0.0, 10.0, None, cx)
    first = len(w.pb)
    for _ in range(30):
        p.cdef.tick(w, p, w.dt)
    check('Избыточные производные ракеты выпускаются из очереди',
          first == AC_DERIVED_CAP and len(w.pb) == first + 10 and not p.c['derived'])


def t_hostile_projectile_snapshot():
    w = World('campus', seed=5)
    for i in range(700):
        flags = PF_HOMING if i % 2 else PF_WALL_BOUNCE
        w.efire(0, 1000 + i / 8, 700.0, -180.0, 0.0, 10.0, fl=flags)
    for i in range(600):
        w.fire(P_BULLET, 1100.0, 700.0, 180.0, 0.0, 10.0, make_ctx(None, 'primary'), fl=PF_HOMING)
    net.build_snapshot(w)
    w.eb[-1].x = 1240.25
    w.eb[-1].vx = 85.0
    blob = net.build_snapshot(w)
    # В этом мире все блоки до снарядов пусты.
    offset = net.S_HEADER.size + 2 * net.S_B.size + 9 * net.S_H2.size
    count = net.S_H2.unpack_from(blob, offset)[0]
    start = offset + net.S_H2.size
    records = struct.iter_unpack(net.S_CPX.format, blob[start:start + count * net.S_CPX.size])
    hostile = {record[0]: record for record in records if record[-2] == 1}
    last = hostile.get(w.eb[-1].id)
    check('Снимок обновляет все 700 сложных вражеских снарядов при 600 союзных',
          len(hostile) == 700 and last is not None and last[1] / 8 == 1240.25 and last[3] / 8 == 85.0)


def t_dead_rewards():
    w, (a, b) = world(n=2)
    b.dead = True
    wa, wb = a.wallet, b.wallet
    e = w.spawn_enemy(ETYPE_BY_KEY['reptiloid'].id, 600, 600)
    kill(w, e, a)
    check('Погибшие игроки получают общие награды', a.wallet > wa and b.wallet > wb, 'a +%d, b +%d' % (a.wallet - wa, b.wallet - wb))


def t_upgrades():
    w, (p,) = world()
    for _ in range(3):
        give(w, p, 'u_dmg')
    check('Повторяемые улучшения накапливаются', p.ups['u_dmg'] == 3 and abs(p.mods['dmg_pct'] - 36.0) < 1e-6, 'dmg_pct=%s' % p.mods['dmg_pct'])
    leg = [u for u in UP_LIST if u.kind == 'legendary' and u.cls == 'spammer'][0]
    give(w, p, leg.id)
    seen = any(leg.id in [x.id for x in roll(w, p, 3, ((4, 1.0),))] for _ in range(300))
    check('Уникальные улучшения повторно не выпадают', not seen, leg.id)
    dep = [u for u in UP_LIST if u.cls == 'autocomplete' and u.req and not callable(u.req)]
    w2, (q,) = world('autocomplete')
    before = [u for u in dep if not eligible(q, u)]
    for u in dep:
        for r in u.req:
            if r in UPS:
                give(w2, q, r)
    after = [u for u in dep if eligible(q, u)]
    check('Зависимые улучшения не появляются до открытия механики', len(before) == len(dep) and len(after) == len(dep),
          'закрыто до %d из %d, открыто после %d' % (len(before), len(dep), len(after)))
    # умное распределение: одинаковый тег повышает частоту
    w3, (r,) = world()
    tag = 'proj'
    cnt0 = sum(1 for _ in range(400) for u in roll(w3, r, 3) if tag in u.tags)
    for u in UP_LIST:
        if u.cls == 'spammer' and tag in u.tags and u.kind != 'legendary':
            give(w3, r, u.id)
    cnt1 = sum(1 for _ in range(400) for u in roll(w3, r, 3) if tag in u.tags)
    check('Развитие направления повышает вероятность похожих улучшений', cnt1 > cnt0, 'было %d, стало %d' % (cnt0, cnt1))
    give(w3, r, 'sp_t_minigun')
    ok = give(w3, r, 'sp_t_arty') == 1 and r.mods['rate_pct'] > 0 and r.mods['sp_bullet_dmg'] > 0
    check('Противоположные совместимые улучшения могут сосуществовать', ok)


def t_objects():
    w, (p,) = world()
    w.hurt_dev(w.devs[0], 1e9, None)
    check('Уничтожение критического объекта вызывает поражение', w.phase == 'defeat' and w.defeat_reason == 'dev')
    w, (p,) = world(map_name='complex')
    aux = [d for d in w.devs if d.kind != 'dev'][0]
    w.hurt_dev(aux, 1e9, None)
    ph = w.phase
    w.end_wave()
    still = aux.dead
    check('Потеря вспомогательного объекта не вызывает поражения и он не восстанавливается', ph != 'defeat' and still)


def t_boss():
    w, (p,) = world()
    tid = [d.id for d in ETYPES if (d.flags & EF_BOSS) and d.fam == 0][0]
    b = w.spawn_enemy(tid, 900, 600, None, 0, hp_mul=BOSS_HP)
    bosses.BOSSES[0].start(w, b, ())
    for _ in range(30):
        w.step()
    kill(w, b, p)
    check('Преподаватель может погибнуть до активации всех атак', b.dead and w.phase != 'defeat')


def t_no_hidden_scaling():
    res = []
    for build in (0, 40):
        w, (p,) = world()
        for _ in range(build):
            give(w, p, 'u_dmg')
        w.dir.stage, w.dir.k, w.dir.cycle = 3, 1, 0
        w.dir.scale(1)
        res.append((round(w.hp_mul, 6), round(w.dmg_mul, 6), round(w.dir.count_mul, 6)))
    check('Сильные билды не вызывают скрытого усиления врагов', res[0] == res[1], res)


def t_friendly_fire():
    w, (a, b) = world(n=2)
    b.x, b.y = a.x + 120, a.y
    hp0 = b.hp
    for _ in range(10):
        w.fire(P_BULLET, a.x, a.y, 700.0, 0.0, 50.0, make_ctx(a, 'primary'), life=1.0)
    for _ in range(15):
        w.step()
    check('Дружественный огонь по умолчанию отсутствует', b.hp == hp0, 'hp %s' % b.hp)
    side = [u for u in UP_LIST if u.name == 'Побочные эффекты']
    if side and 'patcher' in CLASSES:
        w2, (c, d) = world('patcher', 2)
        give(w2, c, side[0].id)
        d.x, d.y = c.x + 110, c.y
        hp1 = d.hp
        c.inp['fire'] = True
        c.inp['aim'] = 0.0
        c.inp['ax'], c.inp['ay'] = d.x, d.y
        for _ in range(40):
            w2.step()
        check('«Побочные эффекты» Патчера позволяют наносить урон союзникам', d.hp < hp1, 'hp %s → %s' % (hp1, round(d.hp, 1)))
    else:
        check('«Побочные эффекты» Патчера позволяют наносить урон союзникам', False, 'улучшение или класс не найдены')


def t_homing():
    w, (p,) = world()
    e1 = w.spawn_enemy(ETYPE_BY_KEY['reptiloid'].id, p.x + 500, p.y, None, 0, hp_mul=100)
    e2 = w.spawn_enemy(ETYPE_BY_KEY['reptiloid'].id, p.x + 220, p.y + 60, None, 0, hp_mul=100)
    e1.spd = e2.spd = 0.0
    pr = w.fire(P_BULLET, p.x, p.y, 300.0, 0.0, 1.0, make_ctx(p, 'primary'), life=3.0, fl=PF_HOMING | PF_GHOST, tgt=e1, turn=6.0)
    w.step()
    kill(w, e1, p)
    w.step()
    check('Самонаводящийся снаряд меняет погибшую цель', pr.tgt is e2, 'цель %s' % (pr.tgt.def_.name if pr.tgt else None))


def t_no_stuck():
    w, (p,) = world()
    for i in range(300):
        w.spawn_enemy(ETYPE_BY_KEY['reptiloid'].id, 200 + (i * 37) % 3200, 200 + (i * 91) % 2100)
    for _ in range(200):
        w.step()
    bad = [e for e in w.enemies if not w.nav.is_free(e.x, e.y, 2.0) and not (e.fl & 8)]
    check('Противники не застревают в стенах', not bad, 'застряло %d' % len(bad))


def t_bot_targets_ghost():
    from sgame.bots import Bots
    w, (p,) = world('patcher')
    e = w.spawn_enemy(ETYPE_BY_KEY['spacejunk'].id, p.x + 120.0, p.y)
    target = Bots(w)._intent(p, 200.0)[0]
    check('Бот выбирает «Космохлам» и может завершить волну', target is e)


def t_chain_safety():
    w, (p,) = world()
    for _ in range(40):
        give(w, p, 'sp_bounce')
        give(w, p, 'sp_wallb')
    for i in range(400):
        e = w.spawn_enemy(ETYPE_BY_KEY['reptiloid'].id, p.x + 100 + (i % 20) * 20, p.y + (i // 20) * 20, None, 0, hp_mul=50)
    for _ in range(120):
        for k in range(6):
            w.fire(P_BULLET, p.x, p.y, 500.0 + k * 40, 60.0 - k * 20, 5.0, make_ctx(p, 'primary'), life=1.5,
                   fl=PF_ENEMY_BOUNCE | PF_WALL_BOUNCE, pierce=3)
        w.step()
    check('Рикошеты и отражения не создают бесконечных циклов', len(w.pb) < 5000 and w.time > 3.9, 'снарядов %d' % len(w.pb))


def t_resonance_safety():
    """Пушер с полным набором резонансных талантов в плотной толпе: цепочки детонаций конечны."""
    w, (p,) = world('pusher')
    given = 0
    for uid in ('pu_res_thr', 'pu_res_thr', 'pu_res_gain', 'pu_spread', 'pu_spread', 'pu_spread', 'pu_death',
                'pu_repeat', 'pu_repeat', 'pu_repeat', 'pu_res_save', 'pu_echo', 'pu_wave2', 'pu_interf',
                'pusher_l_chain', 'pusher_l_circuit', 'pusher_l_absolute', 'pusher_l_super', 'pusher_l_collective'):
        given += 1 if give(w, p, uid) else 0
    for i in range(300):
        w.spawn_enemy(ETYPE_BY_KEY['reptiloid'].id, p.x + 120 + (i % 20) * 22, p.y - 220 + (i // 20) * 22, None, 0, hp_mul=40)
    p.inp['fire'] = True
    p.inp['aim'] = 0.0
    p.inp['ax'], p.inp['ay'] = p.x + 400, p.y
    t0 = w.time
    peak = 0
    for _ in range(240):
        w.step()
        p.msgs.clear()
        w.fx = []
        w.pspawn = []
        w.pdespawn = []
        if len(w.fronts) + len(w.zones) + len(w.areas) > peak:
            peak = len(w.fronts) + len(w.zones) + len(w.areas)
    step_ms = w.prof.get('max', 0.0) * 1000.0
    ok = w.time - t0 > 7.9 and peak < 3000 and step_ms < 1000.0 and p.dmg > 0.0
    check('Резонанс не создаёт бесконечных цепочек', ok,
          'улучшений %d, урон %.0f, волн/зон не больше %d, худший шаг %.1f мс' % (given, p.dmg, peak, step_ms))


def t_agents_not_stuck():
    from sgame.units import (AS_ASSAULT, AS_BOMB, AS_FOLLOW, AS_GUARD, AS_HEAVY, AS_MEDIC, AS_ROAM, AS_SNIPER)
    w, (p,) = world('orchestrator')
    kinds = (AS_ASSAULT, AS_HEAVY, AS_SNIPER, AS_MEDIC, AS_GUARD, AS_BOMB)
    n = 0
    for i in range(240):
        pos = w.nav.nearest_free(200 + (i * 37) % 3200, 200 + (i * 91) % 2100, 12.0)
        if pos is None:
            continue
        w.spawn_agent(p, kinds[i % len(kinds)] | (AS_ROAM if i % 2 else AS_FOLLOW), pos[0], pos[1], follow=p)
        n += 1
    for i in range(300):
        p.inp['mx'] = 1.0 if (i // 60) % 2 == 0 else -1.0      # игрок ходит, агенты следуют за ним
        p.inp['my'] = 0.3
        w.step()
        p.msgs.clear()
        w.fx = []
        w.pspawn = []
        w.pdespawn = []
    bad = [a for a in w.agents if not a.dead and not w.nav.is_free(a.x, a.y, 2.0)]
    check('Агенты не застревают в стенах', not bad, 'агентов %d, застряло %d' % (n, len(bad)))


def t_matrix_recycle():
    """Гибель матрицы: элементы освобождают ссылку, даже если объект матрицы вернулся в пул."""
    w, (p,) = world()
    m = w.spawn_enemy(ETYPE_BY_KEY['matrix'].id, p.x + 400, p.y, None, 0, hp_mul=100)
    for _ in range(5):
        w.step()
    els = [e for e in w.enemies if e.type == ETYPE_BY_KEY['matrixelem'].id]
    kill(w, m, p)                      # матрица гибнет (у неё щит: урона должно хватить с большим запасом)
    w.hurt_enemy(m, m.max_hp * 1000.0 + 1e6, make_ctx(p, 'primary'), m.x, m.y)
    # заполняем пул новыми противниками, чтобы объект матрицы был переиспользован
    for i in range(400):
        w.spawn_enemy(ETYPE_BY_KEY['reptiloid'].id, p.x + 200 + (i % 20) * 30, p.y - 300 + (i // 20) * 30, None, 0,
                      hp_mul=50)
    for _ in range(150):
        w.step()
        p.msgs.clear()
        w.fx = []
        w.pspawn = []
        w.pdespawn = []
    left = [e for e in w.enemies if e.type == ETYPE_BY_KEY['matrixelem'].id and not (e.fl & 512)]
    check('Элементы матрицы освобождаются после её гибели', len(els) >= 1 and not left,
          'элементов было %d, осталось %d' % (len(els), len(left)))


def t_pool_unique():
    """Пул объектов: ни один противник не встречается дважды среди живых, в пуле и в «склепе»."""
    w, (p,) = world()
    w.player_dmg_mul = 0.0
    bad = 0
    for i in range(600):
        if i % 3 == 0:
            for k in range(4):
                w.spawn_enemy(ETYPE_BY_KEY['reptiloid'].id, p.x + 150 + k * 30, p.y + (i % 7) * 20, None, 0)
        if i % 5 == 0:
            for e in list(w.enemies)[:6]:
                w.hurt_enemy(e, e.hp + 1.0, make_ctx(p, 'primary'), e.x, e.y)
        w.step()
        p.msgs.clear()
        w.fx = []
        w.pspawn = []
        w.pdespawn = []
        ids = [id(e) for e in w.enemies] + [id(e) for e in w._epool] + [id(x) for _, x in w._grave]
        if len(set(ids)) != len(ids):
            bad += 1
    check('Пул противников не выдаёт один объект дважды', bad == 0, 'нарушений %d' % bad)


def t_cleanup():
    w, (p,) = world()
    e = w.spawn_enemy(ETYPE_BY_KEY['ufo'].id, p.x + 300, p.y)
    for _ in range(60):
        w.step()
    w.end_wave()
    left = len(w.zones) + len(w.areas) + len(w.eb) + len(w.fronts) + len(w.beams)
    check('Временные объекты корректно удаляются', left == 0, 'осталось %d' % left)


def t_endless():
    w, (p,) = world(mode='endless')
    w.bots = None
    from sgame.bots import Bots
    w.bots = Bots(w)
    p.bot = True
    w.player_dmg_mul = 0.02
    w.phase = 'countdown'
    w.phase_t = 0.1
    # волна идёт около 115 секунд, поэтому для четырёх волн нужно окно в 600 секунд
    for _ in range(30 * 600):
        w.step()
        p.msgs.clear()
        w.fx = []
        w.pspawn = []
        w.pdespawn = []
        if w.phase in ('victory', 'defeat'):
            break
    check('Бесконечный режим продолжает выдавать улучшения', len(p.ups) >= 4 and w.dir.wave >= 4 and w.phase != 'victory',
          'волна %d, улучшений %d' % (w.dir.wave, len(p.ups)))


def t_endless_schedule():
    w, (p,) = world(mode='endless')
    d = w.dir
    d.start_wave()
    check('Первая бесконечная волна включает все девять семейств',
          len({ETYPES[entry[1]].fam for entry in d.sched}) == 9)
    d.wave = 35
    d.start_wave()
    bosses = [entry for entry in d.sched if ETYPES[entry[1]].flags & EF_BOSS]
    check('Девятый цикл выставляет девять преподавателей одновременно',
          len(bosses) == 9 and len({entry[0] for entry in bosses}) == 1)
    d.wave = 39
    d.start_wave()
    bosses = [entry for entry in d.sched if ETYPES[entry[1]].flags & EF_BOSS]
    boss = d._spawn(bosses[0])
    d.si = len(d.sched)
    d.t = d.reinforce_at
    d.step()
    check('Поздний цикл повторяет преподавателей и запускает следующую волну при живом боссе',
          len(bosses) == 10 and len({entry[1] for entry in bosses}) == 9
          and d.wave == 41 and boss in w.enemies and not boss.dead)


def t_fixed_step():
    w, (p,) = world()
    t0 = w.time
    for _ in range(300):
        w.step()
    check('Скорость игрового процесса не зависит от FPS клиента', abs((w.time - t0) - 10.0) < 1e-6, 'за 300 тиков %.3f с' % (w.time - t0))


def main():
    for f in (t_same_class, t_transactions, t_shop_exhaustion, t_map_routes, t_derived_missiles,
              t_hostile_projectile_snapshot, t_bot_targets_ghost,
              t_dead_rewards, t_upgrades, t_objects, t_boss, t_no_hidden_scaling,
              t_friendly_fire, t_homing, t_no_stuck, t_agents_not_stuck, t_chain_safety, t_resonance_safety,
              t_matrix_recycle, t_pool_unique, t_cleanup, t_endless, t_endless_schedule, t_fixed_step):
        try:
            f()
        except Exception as ex:  # noqa: BLE001
            import traceback
            check(f.__name__, False, traceback.format_exc().strip().splitlines()[-1])
    ok = sum(1 for _, o, _ in RES if o)
    print('ИТОГ: %d из %d проверок пройдено' % (ok, len(RES)))
    return 0 if ok == len(RES) else 1


if __name__ == '__main__':
    sys.exit(main())
