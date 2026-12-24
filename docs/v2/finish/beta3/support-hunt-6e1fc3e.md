# Бета 3 — семь диагностических партий с изменённым контроллером

Исходный игровой код тот же, что в обзоре [24 партий](survey-0dd9eec.md). Коммит 6e1fc3e52d17c5a08ab5329d085c438cffdcf2fe, [Actions 51490145186](https://github.com/SimarglGod/session-local-host-game/actions/runs/51490145186). **Это не новая таблица сопоставимых результатов**, а отдельный повтор семи тайм-аутов. Флаг SESSION_AUDIT_SUPPORT_HUNT=1 позволяет автоматическим игрокам преследовать оставшихся видимых scheduler/nfirewall даже при числе >12, когда расписание окончено; игровая логика и скорость не изменены.

| Карта/сложность/игроки | Старая волна тайм-аута | Новый результат | HP баз | Осталось |
|---|---:|---|---|---:|
| campus / Normal / 4 | 26 | Поражение, в.28 (62.3 мин) | 0.0 | 7 |
| campus / Normal / 8 | 17 | Победа (72.3 мин) | 700.0 | 0 |
| campus / Hard / 4 | 15 | Timeout, в.31 (118.5 мин) | 700.0 | 32 |
| campus / Hard / 8 | 14 | Timeout, в.29 (118.6 мин) | 700.0 | 16 |
| complex / Normal / 4 | 25 | Timeout, в.29 (118.7 мин) | 700.0 | 18 |
| complex / Hard / 4 | 15 | Timeout, в.29 (118.7 мин) | 700.0 | 49 |
| twin / Normal / 8 | 15 | Timeout, в.29 (118.6 мин) | 700.0, 700.0 | 71 |

**Все семь прошли дальше.** Campus Normal8 победил за 72,3 мин с полным HP700, Campus Normal4 проиграл на волне28; пять дошли до волн29–31, базы полные. Остатки смешанных поддержек 16–71, поэтому новые тайм-ауты не объявляем поражениями. Контроллер всё ещё ограничен заранее известным преследованием. Не ослаблять противников ради прохождения ботами: полевая проверка нужна.

Campus Normal8 длительность волн преподавателей: 190,3 / 110,4 / 54,2 / 56,3 / 40,1 / 29,7 / 17,8 / 2,2 / 10,1 с. Даже при улучшенном движении поздние преподаватели по-прежнему слишком коротки в сильных автоматических сборках. Это длительность волны, не точное время жизни тела. Живой G02 является блокером.

## Проверенные исходные данные

- [campus-hard-4](https://github.com/SimarglGod/session-local-host-game/actions/runs/51490145186/artifacts/17727389646): SHA-256 41f1246b1fd6096685cecccacfb8d86d0e4cae123e5ce67871b110b34c9c8764.
- [campus-hard-8](https://github.com/SimarglGod/session-local-host-game/actions/runs/51490145186/artifacts/17729765448): SHA-256 3f75e51d7e259ee641123d9f7af6186e5f18b981454788263ce7963ab5d717e2.
- [campus-normal-4](https://github.com/SimarglGod/session-local-host-game/actions/runs/51490145186/artifacts/17729082900): SHA-256 c9607a5638b3e5dd45c76c692e6fa0bde5e868327d5208ac136067f3b17f115a.
- [campus-normal-8](https://github.com/SimarglGod/session-local-host-game/actions/runs/51490145186/artifacts/17729930426): SHA-256 6319228dafb9df749a750039006f8117883e68810fcd450c6556495441724a61.
- [complex-hard-4](https://github.com/SimarglGod/session-local-host-game/actions/runs/51490145186/artifacts/17728757317): SHA-256 9920eff6c4c06413441c47c7002d046b4e798159bae35b45f12f6a32dcfdfba1.
- [complex-normal-4](https://github.com/SimarglGod/session-local-host-game/actions/runs/51490145186/artifacts/17729425612): SHA-256 9c62506bdb24954896a219c4aca84558687df50f13e52d72bc6a81c8ba71af88.
- [twin-normal-8](https://github.com/SimarglGod/session-local-host-game/actions/runs/51490145186/artifacts/17728598187): SHA-256 b31a8293ec081ac3cdb69b8663bd37146addd7d8671a7bee1fd90cb488ef26c3.

[Компактные данные](support-hunt-6e1fc3e.json).
