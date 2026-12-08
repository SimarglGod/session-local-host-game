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
from sgame.enemies.core import ETYPE_BY_KEY
from sgame.entities import make_ctx
from sgame.defs import E_SHOT


DECISIONS = {
    'u_hp': ('FIX', 'Фактический максимум +25, полученный урон сохраняется.',
             'spec_regression: test_health_cards_change_real_health_and_barrier_synergy'),
    'u_barrier': ('KEEP', 'Прочность начисляемого барьера ×1,25 за первый уровень.',
                  'spec_regression: test_health_cards_change_real_health_and_barrier_synergy'),
    'l_endurance': ('FIX', 'Каждые 100 максимального HP дают 1% к регенерации и барьерам.',
                    'spec_regression: test_health_cards_change_real_health_and_barrier_synergy'),
    'l_devotion': ('FIX', 'До +60% урона по наименьшей доле HP живого критического объекта.',
                   'spec_regression: test_devotion_uses_most_damaged_critical_developer'),
    'l_snowball': ('FIX', 'Каждое убийство даёт собственные 6 секунд +2% урона, есть контур усиления.',
                   'spec_regression: test_snowball_stacks_expire_individually'),
    'l_double': ('KEEP', 'Каждый различимый положительный статус даёт по +3% урона и частоты, есть контур усиления.',
                 'spec_regression: test_double_efficiency_counts_distinct_buffs_and_they_expire'),
    'l_last_chance': ('FIX', '30% HP и 2 секунды защиты после смертельного удара, откат 90 секунд и вспышка.',
                      'spec_regression: test_last_chance_prevents_one_lethal_hit_and_has_reuse_time'),
    'ac_t_elite': ('MERGE', 'Дубликат компромисса количества и силы дронов.', ''),
    'ac_elite': ('REDESIGN', 'Один компромисс. −1 дрон, минимум 1. Остальным +75% урона и +50% HP.', ''),
    'pt_t_toxic': ('MERGE', 'Дубликат обмена командного лечения на прямой урон.', ''),
    'pt_t_solo': ('KEEP', 'Оставлен один обмен лечения союзников на прямой урон.', ''),
    'ac_l_respawn': ('FIX', 'Две ракеты на убийство, убийство копией не повторяет эффект.', ''),
    'ac_l_defnet': ('FIX', 'Число ракет равно числу перехваченных снарядов при наличии цели.', ''),
    'pusher_l_echo': ('REDESIGN', 'Различимые затухающие фронты с убывающим шансом продолжения.',
                      'spec_regression: test_echo_can_continue_past_two_generations'),
    'pusher_l_circuit': ('REDESIGN', 'Шанс каждой детонации 35% с затуханием по глубине, отдельный фронт.',
                         'spec_regression: test_circuit_detonations_do_not_share_a_slot_budget'),
    'cp_store': ('FIX', 'Обычная карта сохраняет фиксированную долю мощности при отпускании луча.',
                 'spec_regression: test_compiler_retains_fixed_energy_and_legendary_decay_only_above_it'),
    'compiler_l_saved': ('FIX', 'Легендарный эффект постепенно теряет только мощность сверх сохранённой доли.',
                         'spec_regression: test_compiler_retains_fixed_energy_and_legendary_decay_only_above_it'),
    'or_up_focus': ('GATE', 'Командная карточка исключена из одиночных предложений.',
                    'spec_regression: test_coop_cards_and_structure_upgrades_are_gated'),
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
    'deployer_l_hot': ('FIX', 'На свободной точке возвращается исходный тип и уровень. Строящаяся копия видна до восстановления.',
                       'featured_contracts: test_hot_reserve_retains_the_original_level_and_obeys_occupancy'),
    'compiler_l_mirror': ('FIX', 'Каждое отражение умножает мощность на 1,05, направление и граница определяются стеной.',
                          'featured_contracts: test_mirror_gains_power_at_the_wall_and_extends_the_same_geometry'),
    'compiler_l_infinite': ('KEEP', 'Удержание луча повышает фактическую мощность и свечение выше базового потолка.',
                             'featured_contracts: test_infinite_compilation_burns_past_the_normal_cap_and_resets'),
    'pusher_l_super': ('KEEP', 'Избыток резонанса усиливает взрыв, сохраняя радиус. При фактическом срабатывании виден золотой импульс.',
                         'featured_contracts: test_pusher_excess_resonance_and_gravity_are_separate_contributions'),
    'pusher_l_gravity': ('KEEP', 'При детонации притяжение воздействует на соседей. Схождение дуг отделено от взрыва.',
                           'featured_contracts: test_pusher_excess_resonance_and_gravity_are_separate_contributions'),
    **{uid: ('GATE', 'Добавлено условие выдачи, исходный коэффициент сохранён.', '')
       for uid in ('dp_up_lvl_cap', 'dp_t_arty', 'dp_t_laser', 'dp_t_service', 'dp_t_shield',
                   'dp_t_wall', 'dp_t_heavy', 'dp_t_bulwark')},
}
PATCHER_CONTRACTS = {
    'overheal': ('FIX', 'Учитывается только избыток прямого лечения других игроков шприцем. Видна оболочка барьера.'),
    'collective': ('KEEP', 'В пределах 260 px соседи получают 75% силы первой дозы с тем же сроком. Передача видна от союзника.'),
    'synergy': ('REDESIGN', 'Повторное лечение использует разнообразие ещё действующих препаратов этого медика. Отдельная вспышка смеси.'),
    'adaptive': ('KEEP', 'При HP ниже 40% лечение ×2 и препараты ×1,5. Укол отмечает импульс ЭКГ.'),
    'second': ('KEEP', 'Активный собственный препарат предотвращает один смертельный удар. Спасение отмечает крупный крест.'),
    'perfect': ('FIX', 'Постоянный бонус за вид изученного препарата. Повторные уровни не повторяют награду.'),
    'evo': ('FIX', 'Усиление своих препаратов ×1,6 сходит за пять секунд. Видны движущиеся бирюзовые штрихи.'),
    'expkill': ('FIX', 'Убийства продлевают все эффекты сборки вместе с её таймером. Бонус за одну сборку до 6 с.'),
    'abs': ('KEEP', 'Усиление зависит от числа разных собственных препаратов. Действующие препараты видны цветными точками.'),
    'roll': ('FIX', 'Возвращает положительные эффекты исторического снимка с их сроком. Перезарядки и кошелёк сохраняются.'),
    'pandemic': ('REDESIGN', 'Шанс наследовать действующие эффекты погибшей цели 65% для каждого соседа. Распространение видно.'),
    'mutation': ('FIX', 'Шанс усилить наследуемый эффект 30%. Отдельный фиолетовый штамм. Выдача после открытия распространения.'),
    'toxic': ('FIX', 'Стопки живут вместе с ядом, новый яд начинает одну стопку. Повторные уколы наращивают эффект.'),
    'reaction': ('KEEP', 'Три разных эффекта одного медика дают дополнительный взрыв и перезарядку на этой цели.'),
    'rot': ('REDESIGN', 'Раз в 0,5 с начисляет 0,5% max HP за каждый действующий дебафф. Ступени урона отмечены дугами.'),
}
DECISIONS.update({f'patcher_l_{name}': (decision, detail, f'patcher_contracts: test_patcher_l_{name}')
                  for name, (decision, detail) in PATCHER_CONTRACTS.items()})
COMPILER_TALENTS = {
    'decompose': ('KEEP', '1% максимального HP за попадание; след распада виден при фокусировке.'),
    'crit_temp': ('FIX', 'Горячий луч вызывает усиленный взрыв с отдельной вспышкой.'),
    'penetrate': ('FIX', 'Снижение брони до 40 и нарастание дуг продолжаются при тепловых взрывах.'),
    'recursive': ('FIX', 'Следующее поколение стартует от новой цели и отличается свечением.'),
    'cascade': ('FIX', 'Убийство лучом создаёт три луча, стены ограничивают радиус поражения.'),
    'supercond': ('FIX', 'Урон за время пересечения, дуги в точке пересечения, сильная уязвимость союзника сохраняется.'),
    'thermal': ('FIX', 'Тепловые слои действуют по две секунды независимо и меняют свечение зоны.'),
    'nolimit': ('KEEP', 'ЛКМ не замедляет движение, ПКМ сохраняет свой штраф.'),
    'kinetic': ('FIX', 'Фактическое движение усиливает и перекрашивает луч.'),
    'feedback': ('FIX', 'Перехваченные снаряды добавляют энергию и дают сходящийся голубой импульс.'),
    'continuous': ('KEEP', 'Успешная способность сокращает другой кулдаун. Активный эффект виден у игрока.'),
    'optimize': ('KEEP', 'Ускоренная подготовка усиливает луч и меняет индикатор на сопле.'),
}
DECISIONS.update({f'compiler_l_{name}': (decision, detail, f'compiler_contracts: test_compiler_l_{name}')
                  for name, (decision, detail) in COMPILER_TALENTS.items()})
COMPILER_CARDS = {
    'refract': ('FIX', 'Уровни добавляют ветви и мощность. Исходная цель не поражается повторно.', 'refract'),
    'reflect': ('FIX', 'Лучи отражаются только от стены, которой достиг луч.', 'reflect'),
    'pierce': ('FIX', 'Следующая цель поражается только после улучшения. Точка остановки видима.', 'pierce'),
    'pierce_all': ('FIX', 'Луч поражает всех врагов на пути до стены или максимальной дальности.', 'pierce'),
    'width': ('KEEP', 'Растут видимая ширина луча и радиус попадания.', 'width'),
    'range': ('KEEP', 'Выросшая длина луча позволяет поразить цель за прежним краем.', 'width'),
    'dmg': ('KEEP', 'Фактический урон вырос на 25% за уровень.', 'dmg'),
    'burn': ('KEEP', 'Самостоятельный тик урона помимо урона луча. От цели поднимаются угли.', 'burn'),
    'vuln': ('KEEP', 'Повторное попадание наносит 110% исходного урона. На цели сходятся розовые дуги.', 'burn'),
    'shred': ('KEEP', 'Попадания уменьшают броню и откалывают светлые частицы.', 'shred'),
    'heat_r': ('GATE', 'После открытия тепловой зоны увеличивается видимый радиус и поражается цель за прежним краем.', 'heat_radius'),
}
DECISIONS.update({f'cp_{name}': (decision, detail, f'compiler_contracts: test_cp_{test}')
                  for name, (decision, detail, test) in COMPILER_CARDS.items()})
DECISIONS.update({
    'pusher_l_freq': ('FIX', 'Бонус от реально попавшей волны, включая слабое эхо. Дуги растут при повторных ударах.',
                      'featured_contracts: test_pusher_frequency_scales_a_weak_echo_by_its_actual_damage'),
    'pusher_l_chain': ('FIX', 'Резонанс распространяется на соседей. Направление передачи видно по волне.',
                       'featured_contracts: test_pusher_chain_spreads_to_neighbors_and_collective_counts_only_live_marks'),
    'pusher_l_collective': ('FIX', 'Детонирующий враг не считается соседом. Усиленный взрыв даёт сходящиеся дуги.',
                            'featured_contracts: test_pusher_chain_spreads_to_neighbors_and_collective_counts_only_live_marks'),
    'deployer_l_overdrive': ('FIX', 'Нагрев и износ стартуют с выстрела. При потере цели нагрев видимо сходит.',
                             'featured_contracts: test_deployer_overdrive_heats_on_fire_then_cools_without_a_target'),
    'deployer_l_mega': ('FIX', 'Скорострельность влияет и на лазер. Смена частоты проверена по выпущенным лучам.',
                        'featured_contracts: test_deployer_laser_respects_cover_and_megastructure_rate'),
    'deployer_l_grid': ('FIX', 'Передача исходной силы и срока в одной сети. Копии не размножаются, после разрыва исчезают.',
                        'featured_contracts: test_deployer_grid_copies_live_values_without_looping_or_replacing_own_statuses'),
})
MIGRATIONS = {'ac_t_elite': 'ac_elite', 'pt_t_toxic': 'pt_t_solo'}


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


def battle(w, p, teammate, upgrade, grant):
    """One fixed fight through normal input, damage and status processing."""
    w.rnd.seed(211)
    w.start()
    w.phase = 'wave'
    w.player_dmg_mul = 0.6
    x, y = p.x, p.y
    teammate.x, teammate.y = x + 70.0, y + 34.0
    teammate.hp *= 0.45
    p.hp *= 0.7

    def unlock(u):
        if callable(u.req):
            return
        for uid in u.req or ():
            if uid not in p.ups:
                unlock(UPS[uid])
                give(w, p, uid)

    unlock(upgrade)
    if upgrade.id == 'dp_up_lvl_cap':
        structure = w.spawn_struct(p, 0, p.x + 150.0, p.y)
        structure.lvl = p.c['lvl_cap'] - 1
        w.step()
    if callable(upgrade.req) and not upgrade.req(p):
        return None
    if grant:
        p.cards = [upgrade.id]
        if not w.pick(p, upgrade.id, p.card_set):
            raise ValueError(f'Карточка {upgrade.id} отклонена при выборе')
    # Two durable targets and a stream of weak targets test different hit and kill paths.
    for tid, dx, dy, hp in (('reptiloid', 82, 0, 5), ('spacejunk', 185, 74, 12), ('ufo', 270, -85, 6)):
        w.spawn_enemy(ETYPE_BY_KEY[tid].id, x + dx, y + dy, hp_mul=hp)
    peak = dict(projectiles=0, agents=0, structures=0, fronts=0, beams=0, areas=0)
    marks, statuses = set(), set()
    for t in range(240):
        target_x, target_y = (teammate.x, teammate.y) if t % 80 >= 62 else (x + 140, y)
        w.set_input(p, dict(t='in', seq=p.seq + 1, ax=target_x, ay=target_y, a=0, f=True,
                            fp=(t % 18 == 0), alt=(t % 90 < 4), sh=(t in (6, 125)),
                            q=(t == 100), rl=(t == 156), mx=(-1 if 110 <= t < 123 else 0), my=0))
        if t % 28 == 0:
            w.spawn_enemy(ETYPE_BY_KEY['reptiloid'].id, p.x + 115.0, p.y + (t % 3) * 12.0)
            w.efire(E_SHOT, p.x + 90.0, p.y, -240.0, 0.0, 10.0)
        if t == 70:
            w.hurt_dev(w.devs[0], w.devs[0].max_hp * 0.4)
        if t in (40, 145):
            w.hurt_player(p, 26.0)
        if t == 155:
            w.add_status(p, 'dmg_up', 0.2, 1.0, p)
        if t == 202 and w.enemies:
            w.hurt_enemy(w.enemies[0], 10000, make_ctx(p, 'primary'))
        w.step()
        for key, values in zip(peak, (w.pb, w.agents, w.structs, w.fronts, w.beams, w.areas)):
            peak[key] = max(peak[key], len(values))
        marks.update(mark[1] for mark in w.marks if mark[0] == p.id)
        statuses.update(key for e in w.enemies for key in (e.st or ()))
        w.fx.clear()
        w.pspawn.clear()
        w.pdespawn.clear()
        p.msgs.clear()
        teammate.msgs.clear()
    stats = {key: round(p.s[key], 4) for key in ('max_hp', 'regen', 'armor', 'speed', 'rate', 'dmg', 'barrier')}
    return dict(damage=round(p.dmg, 2), unit_damage=round(p.unit_dmg, 2), healing=round(p.heal, 2),
                kills=p.kills, received=round(p.dmg_taken, 2), hp=round(p.hp, 2),
                teammate_hp=round(teammate.hp, 2), barrier=round(p.barrier, 2),
                stats=stats, marks=sorted(marks), enemy_statuses=sorted(statuses), **peak)


def combat_probe(w, p, ally, upgrade):
    base = battle(w, p, ally, upgrade, False)
    if base is None:
        return 'REQUIRES_FIXTURE', ''
    changed = battle(w, p, ally, upgrade, True)
    diff = {key: [base[key], changed[key]] for key in base if base[key] != changed[key]}
    return ('DIFFERENCE' if diff else 'NO_DIFFERENCE', json.dumps(diff, ensure_ascii=False))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('spec', type=Path)
    parser.add_argument('output', type=Path)
    parser.add_argument('--combat', action='store_true', help='compare paired fights with and without each card')
    args = parser.parse_args()
    old = spec_rows(args.spec)
    if len(old) != 423:
        raise ValueError(f'В приложении ожидается 423 записи, распознано {len(old)}')
    columns = ('group', 'old_id', 'current_id', 'class', 'old_name', 'current_name', 'rarity',
               'old_description', 'current_rule', 'numeric_mods', 'hook_installer', 'level_limit',
               'old_prerequisites', 'current_prerequisites', 'eligible_without_prerequisites',
               'specified_visual', 'specified_gameplay_test', 'decision', 'decision_note',
               'spec_candidate', 'registration_test', 'combat_probe', 'observed_outcomes',
               'targeted_test', 'gameplay_acceptance', 'migration')
    w = World('campus', seed=211)
    fixtures = {}
    counts = {}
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
            probe, outcomes = 'NOT_RUN', ''
            if args.combat and u is not None:
                player_class = u.cls or 'spammer'
                if player_class not in fixtures:
                    arena = World('complex', seed=211)
                    arena.cfg['mode'] = 'sandbox'
                    lead = arena.add_player('lead', 'QA', player_class)
                    ally = arena.add_player('ally', 'QA2', 'context' if player_class == 'spammer' else 'spammer')
                    fixtures[player_class] = arena, lead, ally
                try:
                    probe, outcomes = combat_probe(*fixtures[player_class], u)
                except Exception as error:
                    probe, outcomes = 'ERROR', f'{type(error).__name__}: {error}'
                counts[probe] = counts.get(probe, 0) + 1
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
                spec_candidate=candidate, registration_test=reg, combat_probe=probe, observed_outcomes=outcomes,
                targeted_test=test, gameplay_acceptance='PARTIAL' if test else 'NOT_RUN',
                migration=MIGRATIONS.get(uid, 'ID сохранён' if u and uid in old else 'REVIEW'),
            ))
    print(f'Спецификация: {len(old)}, в сборке: {len(UP_LIST)}, легендарных: {sum(u.rar == 4 for u in UP_LIST)}')
    print(counts)


if __name__ == '__main__':
    main()
