# SKLAD-BORYAN

Складской учёт для магазина электроники: общий склад с поддержкой нескольких складов, продажи
через Telegram и физическую точку, несколько штрихкодов на товар, свойства по категориям и
центральная PostgreSQL как единственный источник истины.

- Репозиторий: <https://github.com/syb1v/sklad>
- Текущая версия: [`VERSION`](VERSION) — `0.1.0`
- История изменений: [`CHANGELOG.md`](CHANGELOG.md)

## Статус

Фаза 1 (проектирование) завершена и утверждена. Код приложения ещё не создан; следующий этап —
**M1** по [`docs/ROADMAP.md`](docs/ROADMAP.md). Текущее состояние и чеклист —
в [`docs/PLAN.md`](docs/PLAN.md).

## Ключевые ограничения

- Весь серверный и десктопный код — на Rust; Python и Go не используются. Фронтенд — TypeScript.
- Деньги — `NUMERIC` в PostgreSQL и `rust_decimal` в Rust, без `float`.
- Остатки меняются только записью движений в журнал; прямой правки остатка нет.
- Параллельные продажи последней единицы не дают отрицательного остатка.
- Telegram-бот вызывает сервисный слой напрямую, а не собственный HTTP API.
- Офлайн-продажи на кассе разрешены только из заранее выделенного резерва кассы; центральная БД
  остаётся источником истины.

## Документация

| Документ | Содержание |
|---|---|
| [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) | Компоненты, потоки данных, офлайн-модель, конкурентность, стек |
| [`docs/SCHEMA.sql`](docs/SCHEMA.sql) | Проверенный DDL PostgreSQL 17 |
| [`docs/API.md`](docs/API.md) | Ресурсы, ошибки, пагинация, идемпотентность, sync кассы |
| [`docs/SCANNER.md`](docs/SCANNER.md) | HID/COM/камера, дебаунс, события UI |
| [`docs/PERMISSIONS.md`](docs/PERMISSIONS.md) | Матрица роль × действие |
| [`docs/ROADMAP.md`](docs/ROADMAP.md) | Milestones и критерии готовности |
| [`docs/RISKS.md`](docs/RISKS.md) | Риски и меры |
| [`docs/TESTING.md`](docs/TESTING.md) | Unit, интеграционные и нагрузочные проверки |
| [`docs/DECISIONS.md`](docs/DECISIONS.md) | Журнал архитектурных решений |
| [`docs/OPEN_QUESTIONS.md`](docs/OPEN_QUESTIONS.md) | Открытые вопросы (сейчас нет) |
| [`docs/VERSIONING.md`](docs/VERSIONING.md) | SemVer, релизы, синхронизация версий |

## Планируемый стек

Rust, Axum, Tokio, PostgreSQL 17, sqlx, serde, tracing, utoipa, teloxide, Tauri 2, React,
TanStack Table, TypeScript. Версии проверены в реестрах на этапе планирования; сборка будет
подтверждена на первом шаге M1.

## Структура репозитория

```text
docs/          проектная документация и DDL
verification/  SQL-проверки схемы и гонки остатков (PostgreSQL 17)
VERSION        текущая версия
CHANGELOG.md   история изменений
```

Каталоги Rust-воркспейса, миграций, API, бота, web- и desktop-клиентов появятся в M1 согласно
[`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md).

## Версионирование

Используется SemVer и теги `vX.Y.Z`. Сейчас версия хранится в [`VERSION`](VERSION); после
инициализации воркспейса она будет синхронизироваться с манифестами. Порядок выпуска описан в
[`docs/VERSIONING.md`](docs/VERSIONING.md).

## Проверка схемы

DDL и поведение триггеров проверены на PostgreSQL 17.11. Для повторной проверки на чистой БД:

```bash
docker run --rm -d --name sklad-pg -e POSTGRES_PASSWORD=test -e POSTGRES_USER=test -e POSTGRES_DB=sklad_test -p 127.0.0.1:55432:5432 postgres:17-alpine
docker exec -i sklad-pg psql -v ON_ERROR_STOP=1 -U test -d sklad_test < docs/SCHEMA.sql
docker exec -i sklad-pg psql -v ON_ERROR_STOP=1 -U test -d sklad_test < verification/smoke.sql
docker rm -f sklad-pg
```

Ожидаемые результаты и race-тест описаны в [`docs/TESTING.md`](docs/TESTING.md).
