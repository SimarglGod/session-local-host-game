# -*- coding: utf-8 -*-
"""Export an ID-by-ID comparison of the specification and the live upgrade registry."""
import argparse
import csv
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))

from sgame.upgrades import UP_LIST, UPS, UF_COOP, eligible, give
from sgame.world import World


DECISIONS = {
    'ac_chain': ('FIX', 'Цепь работает от собственных ракет, а поражённые соседи связаны световой дугой.',
                 'spec_regression: test_autocomplete_projectile_hooks_accept_generic_projectile_data'),
    'ac_hypno': ('FIX', 'Гипноз применяется от собственных ракет. Снаряды иных механик не активируют талант.',
                 'spec_regression: test_autocomplete_projectile_hooks_accept_generic_projectile_data'),
    'pusher_l_standing': ('REDESIGN', 'Неподвижные поля по клеткам 64 px. Каждое пересечение добавляет 25% урона на 1,4 с.',
                          'spec_regression: test_standing_waves_stay_in_place_and_stack_locally'),
    'or_up_assign': ('REDESIGN', 'Третий режим Q меняет приказ только новому агенту. Цель выбирается курсором.',
                     'spec_regression: test_o02_escort_keeps_existing_orders'),
    'ctx_center': ('FIX', 'Граница ядра = 0,35R, множитель внутри = 1 + 0,35 × уровень.',
                   'spec_regression: test_context_core_damage_and_render_radius_match'),
    'ctx_armor_stack': ('REDESIGN', '+24 брони на 2 с при расширении, интервал 8 с.', ''),
    'ac_extra': ('REDESIGN', 'Одна ракета на уровень через 0,18 с после основного залпа.',
                 'spec_regression: test_delayed_duplicate_has_its_own_launch'),
    'u_far': ('FIX', '+15% урона за уровень при отсутствии живого союзника в радиусе 600.',
              ''),
    'u_near': ('GATE', 'Появляется только при наличии союзника в составе.',
               'spec_regression: test_coop_cards_and_structure_upgrades_are_gated'),
    'u_revive': ('GATE', 'Появляется только при наличии союзника в составе.',
                 'spec_regression: test_coop_cards_and_structure_upgrades_are_gated'),
    'dp_up_shutdown': ('REDESIGN', '<35%: отключение и урон ×0,5, +12% максимума HP/с, выход при 70%.',
                       'spec_regression: test_emergency_repair_has_hysteresis_and_reduces_damage'),
    'dp_up_drones': ('FIX', 'Временная станция на 20 с, интервал 12 с, до двух.',
                    ''),
    'dp_t_node': ('GATE', 'После dp_u_node. Усиление узла = базовое × (1 + 0,25 × уровень).',
                  'spec_regression: test_coop_cards_and_structure_upgrades_are_gated'),
    **{uid: ('GATE', 'Добавлено условие выдачи, исходный коэффициент сохранён.', '')
       for uid in ('dp_up_lvl_cap', 'dp_t_arty', 'dp_t_laser', 'dp_t_service', 'dp_t_shield',
                   'dp_t_wall', 'dp_t_heavy', 'dp_t_bulwark')},
}


def spec_rows(path):
    rows = {}
    appendix = path.read_text(encoding='utf-8-sig').split('## Приложение A', 1)[-1]
    for line in appendix.splitlines():
        if not re.match(r'^\| `[\w]+\x60 :\d+ \|', line):
            continue
        columns = [cell.strip() for cell in re.split(r'(?<!\\)\|', line)[1:-1]]
        uid = columns[0].split('`')[1]
        if len(columns) != 7 or uid in rows:
            raise ValueError(f'Некорректная запись спецификации: {uid}')
        visual, _, test = columns[5].partition(' / ')
        rows[uid] = (columns[1], columns[2], columns[3], columns[4], visual, test, columns[6])
    return rows


def prerequisites(u):
    if callable(u.req):
        requirement = 'Локальный уровень постройки ≥ текущий предел − 1' if u.id == 'dp_up_lvl_cap' else u.req.__qualname__
    else:
        requirement = ', '.join(u.req or ())
    if u.fl & UF_COOP:
        return ', '.join(filter(None, (requirement, 'союзник в составе')))
    return requirement


def registration(w, p, u):
    before = dict(p.mods)
    if give(w, p, u.id) != 1:
        return 'FAIL'
    if any(abs(p.mods[key] - before.get(key, 0) - coef) > 1e-8 for key, coef in (u.mods or {}).items()):
        return 'FAIL'
    return 'PASS'


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('spec', type=Path)
    parser.add_argument('output', type=Path)
    args = parser.parse_args()
    old = spec_rows(args.spec)
    if len(old) != 423:
        raise ValueError(f'В приложении ожидается 423 записи, распознано {len(old)}')
    columns = ('group', 'old_id', 'current_id', 'class', 'old_name', 'current_name', 'rarity',
               'old_description', 'current_rule', 'numeric_mods', 'hook_installer', 'level_limit',
               'old_prerequisites', 'current_prerequisites', 'eligible_without_prerequisites',
               'specified_visual', 'specified_gameplay_test', 'decision', 'decision_note',
               'spec_candidate', 'registration_test', 'targeted_test', 'gameplay_acceptance', 'migration')
    w = World('campus', seed=211)
    with args.output.open('w', newline='', encoding='utf-8-sig') as file:
        writer = csv.DictWriter(file, columns, delimiter=';')
        writer.writeheader()
        for uid in dict.fromkeys([*old, *(u.id for u in UP_LIST)]):
            name, rarity, desc, req, visual, check, candidate = old.get(uid, ('',) * 7)
            u = UPS.get(uid)
            cls = (u.cls if u else None) or 'common'
            p = w.add_player(uid, uid, u.cls or 'spammer') if u else None
            base_eligible = eligible(p, u) if u else False
            reg = registration(w, p, u) if u else 'NOT_RUN'
            if p is not None:
                w.remove_player(p)
            decision, note, test = DECISIONS.get(uid, ('REVIEW', 'Нужна содержательная проверка.', ''))
            writer.writerow(dict(
                group='legendary' if (u and u.rar == 4) or rarity.startswith('Л ·') else 'cards',
                old_id=uid if uid in old else '', current_id=uid if u else '', **{'class': cls},
                old_name=name, current_name=u.name if u else '', rarity=u.rar if u else rarity,
                old_description=desc, current_rule=u.desc if u else '',
                numeric_mods=json.dumps(u.mods or {}, ensure_ascii=False) if u else '',
                hook_installer=u.apply.__qualname__ if u and u.apply else '',
                level_limit=('∞' if u.max is None else u.max) if u else '',
                old_prerequisites=req, current_prerequisites=prerequisites(u) if u else '',
                eligible_without_prerequisites=base_eligible,
                specified_visual=visual, specified_gameplay_test=check, decision=decision, decision_note=note,
                spec_candidate=candidate, registration_test=reg, targeted_test=test,
                gameplay_acceptance='PARTIAL' if test else 'NOT_RUN', migration='ID сохранён' if u and uid in old else 'REVIEW',
            ))
    print(f'Спецификация: {len(old)}, в сборке: {len(UP_LIST)}, легендарных: {sum(u.rar == 4 for u in UP_LIST)}')


if __name__ == '__main__':
    main()
