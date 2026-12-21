# G01: воспроизводимая проверка альтернативных seed

`audit_teams` принимает `SESSION_AUDIT_SEED`; если значение не задано, остаётся 211. Оно применяется до начала сессии к общему RNG и отдельному потоку Разряда. Команды для владельца комнаты и сетевой протокол не получают такого параметра; обычная игра сохраняет прежний старт. При начавшемся бою смена seed отклоняется.

Тест `offline_campaign_seed_replays_opening_without_touching_live_rules` подтвердил совпадение исходной сцены с явным 211 и независимый повтор изменившегося начала на 307. Проверка полного баланса не ограничивается одним seed.

```bash
cargo build --manifest-path server-v2/Cargo.toml --release --locked --example audit_teams
for seed in 211 307 419; do
  NORMAL_ONLY=1 SESSION_AUDIT_SEED="$seed" SESSION_AUDIT_DIAGNOSTICS=1 \
    server-v2/target/release/examples/audit_teams "/tmp/Session-normal-$seed.json"
done
```
