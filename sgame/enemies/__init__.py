# -*- coding: utf-8 -*-
"""Противники. Модули семейств из этой папки импортируются автоматически."""
import importlib
import pkgutil

from .core import (ETYPES, ETYPE_BY_KEY, EDef, EnemyMixin, enemy, chase, ranged, charger, bomber, tank,  # noqa: F401
                   buffer, drifter, seeker, splitter_death, zone_shot, tgt_ok, tgt_dead)

LOAD_ERRORS = []
for _m in pkgutil.iter_modules(__path__):
    if _m.name == 'core':
        continue
    try:
        importlib.import_module('.' + _m.name, __name__)
    except Exception as ex:  # noqa: BLE001
        LOAD_ERRORS.append(('enemies.' + _m.name, repr(ex)))
