# -*- coding: utf-8 -*-
"""Классы игроков. Модули из этой папки импортируются автоматически."""
import importlib
import pkgutil

from .base import CLASSES, CLASS_ORDER, ClassDef, register_class  # noqa: F401

LOAD_ERRORS = []
for _m in pkgutil.iter_modules(__path__):
    if _m.name == 'base':
        continue
    try:
        importlib.import_module('.' + _m.name, __name__)
    except Exception as ex:  # noqa: BLE001
        LOAD_ERRORS.append(('classes.' + _m.name, repr(ex)))
