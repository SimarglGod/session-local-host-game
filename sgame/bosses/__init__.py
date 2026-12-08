# -*- coding: utf-8 -*-
"""Преподаватели. BOSSES[i] — преподаватель этапа i (I..IX). Модули импортируются автоматически."""
import importlib
import pkgutil

from .core import BossDef, BOSSES, boss_tick, register_boss  # noqa: F401

LOAD_ERRORS = []
for _m in pkgutil.iter_modules(__path__):
    if _m.name == 'core':
        continue
    try:
        importlib.import_module('.' + _m.name, __name__)
    except Exception as ex:  # noqa: BLE001
        LOAD_ERRORS.append(('bosses.' + _m.name, repr(ex)))
