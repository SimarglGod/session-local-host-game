# -*- coding: utf-8 -*-
"""Контент улучшений. Модули из этой папки импортируются автоматически."""
import importlib
import pkgutil

LOAD_ERRORS = []
for _m in pkgutil.iter_modules(__path__):
    try:
        importlib.import_module('.' + _m.name, __name__)
    except Exception as ex:  # noqa: BLE001
        LOAD_ERRORS.append(('upg.' + _m.name, repr(ex)))
