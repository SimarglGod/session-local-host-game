# E10 — заключительные 34 карты Патчера

[Точный Windows-прогон edfdad7](https://github.com/SimarglGod/session-local-host-game/actions/runs/51000547687/job/157452375326): 515 основных Rust-тестов, 2+6 вспомогательных, paired и браузерные проверки прошли; ни одного падения. Linux с изолированными клиентами также зелёный. Индивидуальные подтверждения ниже; массовые сочетания и очный баланс остаются отдельными этапами.

| ID | Фактическое действие | Тест |
|---|---|---|
| patcher.wave.076 | Длительность 6+ранг с, дополнительные реальные шприцы за обычный расход, сопротивление фактическому урону и истечение; ранги 0/1/3/5. | `patcher_wave_experiment_duration_volley_and_resistance_use_real_hits_and_ammo` |
| patcher.wave.079 | Длительность 6+ранг с, дополнительные реальные шприцы за обычный расход, сопротивление фактическому урону и истечение; ранги 0/1/3/5. | `patcher_wave_experiment_duration_volley_and_resistance_use_real_hits_and_ammo` |
| patcher.wave.081 | Длительность 6+ранг с, дополнительные реальные шприцы за обычный расход, сопротивление фактическому урону и истечение; ранги 0/1/3/5. | `patcher_wave_experiment_duration_volley_and_resistance_use_real_hits_and_ammo` |
| patcher.wave.086 | Реальная активация ПКМ, три положительные мутации себе и одна каждому живому союзнику; павшие исключены. | `patcher_wave_activation_mutates_self_and_only_living_team_members` |
| patcher.wave.087 | Реальная активация ПКМ, три положительные мутации себе и одна каждому живому союзнику; павшие исключены. | `patcher_wave_activation_mutates_self_and_only_living_team_members` |
| patcher.wave.088 | Фактическая история положения и HP; глубина и доля восстановленного HP изменяются по рангу. | `patcher_wave_rewind_depth_and_recovered_fraction_follow_actual_history` |
| patcher.wave.089 | Фактическая история положения и HP; глубина и доля восстановленного HP изменяются по рангу. | `patcher_wave_rewind_depth_and_recovered_fraction_follow_actual_history` |
| patcher.wave.090 | Реальный Shift снимает шесть отрицательных статусов, возвращает действующие исторические препараты и фактические боеприпасы. | `patcher_wave_rewind_cleans_and_restores_actual_historical_drugs_and_magazine` |
| patcher.wave.091 | Реальный Shift снимает шесть отрицательных статусов, возвращает действующие исторические препараты и фактические боеприпасы. | `patcher_wave_rewind_cleans_and_restores_actual_historical_drugs_and_magazine` |
| patcher.wave.093 | Реальный Shift снимает шесть отрицательных статусов, возвращает действующие исторические препараты и фактические боеприпасы. | `patcher_wave_rewind_cleans_and_restores_actual_historical_drugs_and_magazine` |
| patcher.wave.094 | После Shift реальные изученные положительные препараты, сыворотка с собственным КД; облако всех изученных препаратов в точке ухода независимо от W046. | `patcher_wave_rewind_reinjection_and_remnant_give_real_drugs_at_correct_positions` |
| patcher.wave.095 | После Shift реальные изученные положительные препараты, сыворотка с собственным КД; облако всех изученных препаратов в точке ухода независимо от W046. | `patcher_wave_rewind_reinjection_and_remnant_give_real_drugs_at_correct_positions` |
| patcher.wave.096 | Изменены фактические попадания шприцев, лечение, сила отрицательных препаратов и размер магазина согласно выбранной карте. | `patcher_wave_damage_healing_and_magazine_tradeoffs_change_actual_needle_hits` |
| patcher.wave.097 | Изменены фактические попадания шприцев, лечение, сила отрицательных препаратов и размер магазина согласно выбранной карте. | `patcher_wave_damage_healing_and_magazine_tradeoffs_change_actual_needle_hits` |
| patcher.wave.101 | Изменены фактические попадания шприцев, лечение, сила отрицательных препаратов и размер магазина согласно выбранной карте. | `patcher_wave_damage_healing_and_magazine_tradeoffs_change_actual_needle_hits` |
| patcher.wave.102 | Изменены фактические попадания шприцев, лечение, сила отрицательных препаратов и размер магазина согласно выбранной карте. | `patcher_wave_damage_healing_and_magazine_tradeoffs_change_actual_needle_hits` |
| patcher.wave.098 | Проверены фактическая частота выстрелов, сила препарата и срок положительных препаратов. | `patcher_wave_cadence_and_formula_tradeoffs_change_real_rates_strength_and_expiry` |
| patcher.wave.099 | Проверены фактическая частота выстрелов, сила препарата и срок положительных препаратов. | `patcher_wave_cadence_and_formula_tradeoffs_change_real_rates_strength_and_expiry` |
| patcher.wave.100 | Проверены фактическая частота выстрелов, сила препарата и срок положительных препаратов. | `patcher_wave_cadence_and_formula_tradeoffs_change_real_rates_strength_and_expiry` |
| patcher.wave.103 | Обычный шприц наносит реальный урон союзнику, экспериментальный безопасен; признак hostile передаётся для красного предупреждения. | `patcher_wave_friendly_fire_is_a_real_hostile_round_but_experiment_is_safe` |
| patcher.wave.106 | Фактическая сокращённая длительность и ускоренное восстановление ПКМ. | `patcher_wave_short_experiment_uses_actual_reduced_duration_and_cooldown` |
| patcher.wave.104 | Фактические тики заражения, расстояние передачи, урон инфекции и прямых попаданий согласно выбранной карте. | `patcher_wave_viral_tradeoffs_change_actual_transmission_distance_time_and_hit_power` |
| patcher.wave.105 | Фактические тики заражения, расстояние передачи, урон инфекции и прямых попаданий согласно выбранной карте. | `patcher_wave_viral_tradeoffs_change_actual_transmission_distance_time_and_hit_power` |
| patcher.wave.107 | Фактические тики заражения, расстояние передачи, урон инфекции и прямых попаданий согласно выбранной карте. | `patcher_wave_viral_tradeoffs_change_actual_transmission_distance_time_and_hit_power` |
| patcher.boss.001 | Изученные препараты усиливают друг друга в реальной положительной, отрицательной и вирусной инъекции; мутации исключены. | `patcher_legend_universal_preparations_strengthen_actual_ally_enemy_and_virus_hits` |
| patcher.boss.002 | Полная передача временных положительных эффектов ближайшим союзникам, без повторных мутаций; самовакцинация +30%. | `patcher_legend_collective_vaccination_shares_real_drugs_not_mutations_and_boosts_fifth_hit` |
| patcher.boss.004 | Реальное лечение растёт с долей потерянного HP до ×3, включая сыворотку и очищение. | `patcher_legend_adaptive_medicine_multiplies_actual_missing_hp_healing` |
| patcher.boss.005 | Реальный смертельный удар автоматически откатывается только при готовом Shift и жизнеспособной истории. | `patcher_legend_emergency_version_uses_real_lethal_hit_and_only_valid_history` |
| patcher.boss.006 | 25% на каждую фактическую отрицательную мутацию, включая пронзающие попадания и вирус; без рекурсии. | `patcher_legend_self_improvement_rolls_for_each_actual_negative_mutation + patcher_legend_self_improvement_counts_real_mutagenic_virus_events_without_recursion` |
| patcher.boss.007 | Фактические реакции щита и регенерации ×3; несколько реагентов дают +60% прямого урона. | `patcher_legend_catalyst_scales_actual_reaction_shield_regen_and_direct_damage` |
| patcher.boss.008 | Реальные независимые экспериментальные попадания продлевают по 0,1 с; 10 попаданий =64 тика, пронзание не дублирует. | `patcher_legend_experiment_extension_counts_actual_independent_hits_not_pierced_targets` |
| patcher.boss.009 | Реальные повторные временные положительные препараты по +10%, предел +100%, сброс по окончании; отрицательные не накапливаются. | `patcher_legend_accumulated_vaccination_stacks_only_positive_temporary_drugs_to_cap` |
| patcher.boss.010 | Фактический полный исторический откат HP, магазина и препаратов, бесплатное обновление ПКМ без его заряда. | `patcher_legend_perfect_version_restores_real_history_and_freely_activates_experiment` |
| patcher.boss.011 | Фактический урон каждого штамма растёт на 0,5% от каждого уникального носителя. | `patcher_legend_dominant_strain_grows_from_each_actual_distinct_carrier` |
