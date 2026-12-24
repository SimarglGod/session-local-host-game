# Бета 3 — повторный обзор баланса

Коммит 0dd9eeca926d2bbf86fb4606689af062bddd36cb, [Actions 51488137224](https://github.com/SimarglGod/session-local-host-game/actions/runs/51488137224). Те же правила и seed211, Normal/Hard × 3 карты × 1/2/4/8 игроков, до 7200 с. Автоматические контроллеры, не люди. Все шесть исходных ZIP проверены по SHA-256.

| Карта | Сложность | 1 | 2 | 4 | 8 |
|---|---|---|---|---|---|
| campus | Normal | Поражение, в.6 (11.4 мин) | Поражение, в.7 (17.1 мин) | Timeout, в.26 (118.7 мин) | Timeout, в.17 (119.2 мин) |
| campus | Hard | Поражение, в.4 (7.0 мин) | Поражение, в.2 (4.1 мин) | Timeout, в.15 (119.3 мин) | Timeout, в.14 (119.3 мин) |
| twin | Normal | Поражение, в.4 (9.5 мин) | Поражение, в.6 (17.3 мин) | Поражение, в.7 (19.5 мин) | Timeout, в.15 (119.3 мин) |
| twin | Hard | Поражение, в.4 (6.5 мин) | Поражение, в.2 (4.6 мин) | Поражение, в.4 (12.3 мин) | Поражение, в.4 (8.9 мин) |
| complex | Normal | Поражение, в.6 (11.5 мин) | Поражение, в.7 (16.7 мин) | Timeout, в.25 (118.9 мин) | Победа (67.1 мин) |
| complex | Hard | Поражение, в.24 (64.2 мин) | Поражение, в.3 (7.0 мин) | Timeout, в.15 (119.3 мин) | Победа (79.1 мин) |

**Итог: 2 победы, 15 поражений, 7 тайм-аутов.** Complex Normal8 67,1 мин, Hard8 79,1 мин, обе базы 700/700. Сравнение Бета 2: 2 победы, 20 поражений, 2 тайм-аута. Изменения не доказывают универсальный баланс.

## Семь тайм-аутов: почему

| Карта / сложность / группа | Волна | Остаток | HP критической базы / баз |
|---|---:|---|---|
| campus / Normal / 4 | 26 | nfirewall ×9, scheduler ×5 | 336.13 |
| campus / Normal / 8 | 17 | scheduler ×13 | 668.79 |
| campus / Hard / 4 | 15 | scheduler ×13 | 162.73 |
| campus / Hard / 8 | 14 | scheduler ×19 | 700.0 |
| complex / Normal / 4 | 25 | nfirewall ×10, scheduler ×5 | 700.0 |
| complex / Hard / 4 | 15 | scheduler ×15 | 700.0 |
| twin / Normal / 8 | 15 | scheduler ×15 | 409.21, 500.0 |

Все семь: только стационарные Планировщики (scheduler) и Сетевые стены (nfirewall), 13–19 живых целей, игроки живы. Автоматическая стратегия прежнего аудита ждёт у базы и преследует после окончания расписания лишь если осталось ≤12. Поэтому эти семь тайм-аутов не являются поражениями либо подтверждением невозможности победить. Проводится отдельный диагностический прогон семи случаев с флагом SESSION_AUDIT_SUPPORT_HUNT=1: не меняет игру, позволяет искать такие оставшиеся цели через реальные двери. Исходная таблица сохранена.

## Время волн преподавателей у победителей

| Complex 8 | I | II | III | IV | V | VI | VII | VIII | IX |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Normal | 139.6 с | 58.5 с | 52.1 с | 46.6 с | 24.3 с | 38.3 с | 18.9 с | 11.2 с | 6.5 с |
| Hard | 198.6 с | 182.2 с | 33.0 с | 45.9 с | 17.9 с | 28.5 с | 17.2 с | 7.2 с | 6.5 с |

Время всей волны, включая дочерних мобов, не только время жизни босса. I/II требуют 59–199 с; VIII/IX сильный автоматический состав заканчивает за 6–12 с. Не увеличивать HP по текущему DPS; живой G02 остаётся обязательным для калибровки.

## Исходные данные

- [campus-hard](https://github.com/SimarglGod/session-local-host-game/actions/runs/51488137224/artifacts/17727728469): SHA-256 c3b2960e0d163b3186dd0948594f2eaf0f63ab1da774d223ec199d29d1969217.
- [campus-normal](https://github.com/SimarglGod/session-local-host-game/actions/runs/51488137224/artifacts/17728545952): SHA-256 3ac337abd48aa02ad578b1a947be444b7b6cad5e3583d09c6b0afcf1c49e9984.
- [complex-hard](https://github.com/SimarglGod/session-local-host-game/actions/runs/51488137224/artifacts/17728082629): SHA-256 d5f64fcd20f23558822c8c9be3b9cb3d87d786b2eab4bf7f8a37528221923141.
- [complex-normal](https://github.com/SimarglGod/session-local-host-game/actions/runs/51488137224/artifacts/17728057524): SHA-256 3a13234fc498014e9eacb4d733b14401c20696c70435ea05870d3d32bbf8305a.
- [twin-hard](https://github.com/SimarglGod/session-local-host-game/actions/runs/51488137224/artifacts/17727822873): SHA-256 ac8c9cc54efb5f35ffb758e53bebb3ff94f8fd41c19a37c43a008175374a8c90.
- [twin-normal](https://github.com/SimarglGod/session-local-host-game/actions/runs/51488137224/artifacts/17727844560): SHA-256 8a0047263897455c207fd59cb041eae0cbed6759025eceb908680a20b1714a1f.

[Компактные данные 24 сценариев](survey-0dd9eec.json).
