# -*- coding: utf-8 -*-
"""Экономика забега: общая валюта «Ресурсы», магазин пакетов, передача валюты.

Кошелёк у каждого игрока свой, но начисления общие: никто не отстаёт из-за личного числа убийств.
Повторные сетевые сообщения не дублируют операцию: у каждой транзакции есть идентификатор.
"""
from .config import PACK_COST, PACK_RARITY
from .upgrades import candidates


def valid_tx(tx):
    return type(tx) is int and 0 < tx <= 2**53 - 1


class Economy:
    def __init__(self, w):
        self.w = w
        self.reset()

    def reset(self):
        self.active = None
        self.claims = {}
        self.kill_budget = self.boss_budget = self.victory_budget = 0

    def begin_wave(self, director):
        """Fixed per-player purse, independent of party count and kill ownership.

        Claims retain their original purse across endless carry-over waves.
        Integer cumulative division retains fractional rewards without rounding drift.
        """
        from .defs import EF_BOSS, EF_ELITE
        from .enemies.core import ETYPES
        live = {e.id for e in self.w.enemies if not e.dead}
        self.claims = {eid: claim for eid, claim in self.claims.items() if eid in live}
        weight = bosses = 0
        for _, tid, _, _, fl, _ in director.sched:
            if tid < 0:
                continue
            d = ETYPES[tid]
            if d.flags & EF_BOSS:
                bosses += 1
            else:
                weight += d.cur * (2 if fl & EF_ELITE else 1)
        self.kill_budget = 40 + 8 * director.stage if weight else 0
        self.victory_budget = 60 + 12 * director.stage
        self.boss_budget = 100 + 20 * director.stage if bosses else 0
        self.active = dict(weight=weight, earned=0, paid=0, bosses=bosses,
                           bosses_dead=0, boss_paid=0, kills=self.kill_budget,
                           boss=self.boss_budget, victory=self.victory_budget, finished=False)

    def register_spawn(self, e):
        from .defs import EF_BOSS, EF_ELITE
        if self.active is not None:
            weight = e.def_.cur * (2 if e.fl & EF_ELITE else 1)
            self.claims[e.id] = (self.active, weight, bool(e.fl & EF_BOSS))

    def enemy_reward(self, e):
        claim = self.claims.pop(e.id, None)
        if claim is None:
            # Unscheduled sandbox fixtures keep their ordinary test rewards.
            if self.w.dir.wave == 0:
                from .defs import EF_ELITE
                self.give_all(int(e.def_.cur * (2 if e.fl & EF_ELITE else 1)))
            return
        purse, weight, boss = claim
        if boss:
            purse['bosses_dead'] += 1
            due = purse['boss'] * purse['bosses_dead'] // max(1, purse['bosses'])
            amount = due - purse['boss_paid']
            purse['boss_paid'] = due
        else:
            purse['earned'] = min(purse['weight'], purse['earned'] + weight)
            due = purse['kills'] * purse['earned'] // max(1, purse['weight'])
            amount = due - purse['paid']
            purse['paid'] = due
        self.give_all(amount)

    def finish_wave(self):
        if self.active is None:
            return False
        if self.active['finished']:
            return False
        self.active['finished'] = True
        self.give_all(self.active['victory'])
        return True

    def give_all(self, amount):
        """Начисляет валюту всем игрокам (включая погибших)."""
        if amount <= 0:
            return
        for p in self.w.plist:
            p.wallet += amount

    def buy(self, p, pack, tx=None):
        """Покупка пакета улучшений: 0 базовый, 1 продвинутый, 2 экспериментальный."""
        if type(pack) is not int or pack not in (0, 1, 2):
            return False
        cost = PACK_COST[pack]
        if p.wallet < cost or (tx is not None and (not valid_tx(tx) or tx <= p.last_tx)):
            return False
        dist = PACK_RARITY[pack]
        if not candidates(p, dist, shop=True):
            return False
        if tx is not None:
            p.last_tx = tx
        p.wallet -= cost
        self.w.offer_cards(p, 'shop%d' % pack, dist, shop=True, cost=cost)
        self.w.fx.append(('shop', p.id, pack))
        return True

    def transfer(self, p, to_id, amount, tx=None):
        """Передача валюты другому игроку без комиссии."""
        q = self.w.players.get(to_id) if type(to_id) is int else None
        if q is None or q is p:
            return False
        if type(amount) is not int or amount <= 0 or p.wallet < amount:
            return False
        if tx is not None and (not valid_tx(tx) or tx <= p.last_tx):
            return False
        if tx is not None:
            p.last_tx = tx
        p.wallet -= amount
        q.wallet += amount
        self.w.fx.append(('give', p.id, q.id, amount))
        return True
