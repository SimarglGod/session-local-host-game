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
