# Материалы проверки

- [Исходные замеры клиента](browser-measurements.csv) относятся к WebGL2 и протоколу 6.
- [Контрольные суммы портретов](boss-assets.sha256) совпадают с девятью SVG из второго архива ассетов.
- [Матрица приёмки](../docs/SPEC_TRACE.md) связывает проверки с требованиями.

## Воспроизведение в графическом клиенте

Сценарии запускают Python-сервер на `127.0.0.1`, входят через обычное лобби и используют реальный ввод, игровые снимки и WebGL2. Нужны Python 3.12 и Node.js 24. Chromium и Playwright нужны только для проверки.

```sh
npm ci --prefix tests --ignore-scripts
node tests/node_modules/playwright/cli.js install chromium --only-shell
node tests/browser.cjs --controls --video
node tests/browser.cjs --visuals --video
node tests/browser.cjs --enemies --video
node tests/browser.cjs --talents --video
node tests/browser.cjs --phases --video
node tests/browser.cjs --bosses --all-attacks
```

Кадры PNG, видео WebM и `report.json` сохраняются в `tests/_browser/`. `SESSION_QA_OUTPUT` позволяет указать отдельный каталог. `--class=context` оставляет один класс в `--visuals`, `--stage=1` оставляет одного преподавателя. `--video` вместе с `--all-attacks` записывает отдельный ролик каждого из девяти преподавателей. На Linux для установки Chromium на пустую машину добавьте `--with-deps`.

GitHub Actions сохраняет файлы каждой браузерной группы в свой артефакт `gameplay-evidence-*`. При ручном запуске workflow параметр `full_boss_review` включает все атаки. [Прогоны GitHub Actions](https://github.com/SimarglGod/session-local-host-game/actions/workflows/regression.yml)

`ON_SCREEN` означает, что клиент получил атаку и в пределах кадра наблюдал её снаряд, область, луч, фронт или призванного противника. Это первый шаг проверки отдельной атаки. Для её приёмки нужны сравнение с §8 и сценарии из §9.2, включая уклонение, смерть источника и перекрытие угроз.

`--talents` сравнивает базовые и развитые варианты Патчера, Деплойера, Компилятора и Пушера. `--phases` сохраняет кадры и изменения HP на предупреждении, попадании, уклонении и отмене «Свободного падения». Результаты ускоренных постановок механики и волн проверяются отдельно командами `python tests/patcher_contracts.py` и `python tests/featured_contracts.py`.

## Ревизия карточек

```sh
python -X utf8 tests/upgrade_audit.py /path/to/SESSION_FINAL_SPEC.md docs/UPGRADE_REVIEW.csv --combat
python -X utf8 tests/boss_attack_audit.py docs/BOSS_ATTACKS.csv --browser-report tests/_browser/report.json
python -X utf8 tests/opening_balance.py patcher context deployer spammer autocomplete orchestrator compiler pusher --seed 23 --waves 6 --seconds 950
```

Парная проверка сравнивает два боя с одинаковым seed и предусловиями. В одном выбирается карточка. `DIFFERENCE` означает наблюдаемую разницу в боевых данных или итоговых характеристиках. `NO_DIFFERENCE` означает, что постановка не показала разницы. Обе записи требуют сверки с индивидуальным контрактом. Результаты специализированных сценариев и итоговая приёмка находятся в отдельных колонках CSV.
