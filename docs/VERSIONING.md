# Версионирование и релизы

## Схема

Проект использует Semantic Versioning: `MAJOR.MINOR.PATCH`.

- `PATCH` — исправления без изменения публичного контракта.
- `MINOR` — обратно совместимые возможности.
- `MAJOR` — несовместимые изменения.
- До версии `1.0.0` допустимы изменения контракта в `MINOR`; они явно отмечаются в `CHANGELOG.md`.

Текущая версия хранится в файле [`VERSION`](../VERSION). Тег релиза — `vX.Y.Z`, например `v0.3.0`.

## Источники версии

Версия должна совпадать в:

- `VERSION`;
- `Cargo.toml` (`[workspace.package].version`);
- версиях crates, использующих `version.workspace = true`;
- `apps/web/package.json` и `apps/web/package-lock.json`;
- верхней записи `CHANGELOG.md` для текущего релиза.

Согласованность проверяет тест `apps/sklad-server/tests/version.rs` в `cargo test --workspace`.
Web-интерфейс получает версию из `package.json` через Vite `define` (`__APP_VERSION__`), поэтому
отдельная строка версии в JSX не поддерживается вручную.

## Выпуск

1. Обновить `VERSION`, `Cargo.toml`, `apps/web/package.json` (`npm install --package-lock-only`
   обновит lock-файл) и `CHANGELOG.md`.
2. Прогнать гейты качества из `docs/TESTING.md`.
3. Закоммитить: `chore(release): vX.Y.Z`.
4. Поставить аннотированный тег: `git tag -a vX.Y.Z -m "vX.Y.Z"`.
5. Отправить `main` и тег: `git push origin main --follow-tags`.

CI/CD и автоматический деплой в текущем объёме не настроены; они появятся вместе с
эксплуатационным контуром.
