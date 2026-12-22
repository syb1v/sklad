# SKLAD-BORYAN

Складской учёт для магазина электроники: общий склад с поддержкой нескольких складов, продажи
через физическую точку (и Telegram — следующий этап), несколько штрихкодов на товар, свойства по
категориям и центральная PostgreSQL как единственный источник истины.

- Репозиторий: <https://github.com/syb1v/sklad>
- Текущая версия: [`VERSION`](VERSION) — `0.7.3`
- История изменений: [`CHANGELOG.md`](CHANGELOG.md)

## Статус

**M1 + API-интеграция + заказы/фото/поиск + офлайн PWA + перемещения складов реализованы.**
Работают: роли, товары с названием и фото до 10, быстрый поиск, склады, приход, списание,
перемещения между складами, продажи (cash/crypto/other), заказы с резервом, журнал, API-токены
для внешнего бота, офлайн-очередь PWA. Интерфейс сгруппирован в 5 разделов: Касса, Заказы,
Каталог, Склад, Настройки.

Tauri 2 desktop-клиент добавлен (окно приложения, встроенный web UI, запуск локального API как sidecar). Tauri-офлайн-очередь хранится в SQLite (`offline.sqlite3` в app data). Следующие этапы: эксплуатационный контур, нагрузки/бэкапы, полировка. Telegram-бот
не разрабатывается — внешний бот интегрируется по [`docs/INTEGRATION.md`](docs/INTEGRATION.md).
Текущее состояние — [`docs/PLAN.md`](docs/PLAN.md).

## Ключевые ограничения

- Серверный и десктопный код — на Rust; Python и Go не используются. Фронтенд — TypeScript.
- Деньги — `NUMERIC` в PostgreSQL и `rust_decimal` в Rust, без `float`.
- Остатки меняются только записью движений в журнал; прямой правки остатка нет.
- Параллельные продажи последней единицы не дают отрицательного остатка.
- Telegram-бот вызывает сервисный слой напрямую, а не собственный HTTP API (будет в M2).
- Офлайн-продажи разрешены только из заранее выделенного резерва кассы (будет в M3).

## Быстрый локальный запуск

Требуются Docker, Rust 1.100.1 (зафиксирован в `rust-toolchain.toml`) и Node.js.

```bash
# 1. PostgreSQL 17 на 127.0.0.1:55432
docker compose -f compose.dev.yml up -d

# 2. Роль приложения (один раз)
docker exec sklad-pg psql -U sklad_owner -d sklad -c \
  "CREATE ROLE sklad_app LOGIN PASSWORD 'sklad_app'"

# 3. Миграции ролью-владельцем
DATABASE_URL='postgres://sklad_app:sklad_app@127.0.0.1:55432/sklad' \
MIGRATION_DATABASE_URL='postgres://sklad_owner:sklad_owner@127.0.0.1:55432/sklad' \
MIGRATE_ONLY=1 cargo run -p sklad-server

# 4. Минимальные права runtime-роли
docker exec -i sklad-pg psql -U sklad_owner -d sklad < verification/grants.sql

# 5. API (порт 18090)
DATABASE_URL='postgres://sklad_app:sklad_app@127.0.0.1:55432/sklad' \
MIGRATION_DATABASE_URL='postgres://sklad_owner:sklad_owner@127.0.0.1:55432/sklad' \
BOOTSTRAP_ADMIN_LOGIN=admin BOOTSTRAP_ADMIN_PASSWORD='change-me-8-chars' \
BIND_ADDR=0.0.0.0:18090 COOKIE_SECURE=false \
cargo run -p sklad-server

# 6. Web-клиент (порт 5173, проксирует /api на 18090)
npm --prefix apps/web install
npm --prefix apps/web run dev
```

Первый администратор создаётся только если таблица `users` пуста. Пароль задаётся в окружении и
в репозиторий не попадает. Для HTTPS-развёртывания включите `COOKIE_SECURE=true`.

## Сборка локального бинарника с встроенным web-интерфейсом

```bash
npm --prefix apps/web run build
cargo build --release -p sklad-server --features embed-ui
# бинарник: target/release/sklad-server
```

Флаг `embed-ui` встраивает `apps/web/dist` в бинарник: API и web отдаются с одного порта
(`BIND_ADDR`, по умолчанию `0.0.0.0:8090`). Переменные окружения можно положить в `.env` рядом
с бинарником или в текущем каталоге. Обычная сборка без флага `embed-ui` web не встраивает.

## Запуск desktop-приложения Tauri

```bash
# из папки release (рядом лежат sklad и sklad-desktop)
./sklad-desktop
```

`sklad-desktop` — окно Tauri 2. Если локальный API на 18090 не запущен, приложение само запускает
соседний бинарник `sklad` (PostgreSQL должен быть поднят: `docker start sklad-pg`). В Tauri
офлайн-снимок и очередь хранятся в `offline.sqlite3` в app data dir; в web/PWA — в IndexedDB.
Чтобы приложение появилось в меню приложений с иконкой, выполните:

```bash
scripts/install-desktop.sh
```

Для сборки:

```bash
npm --prefix apps/web run build
cargo build --release --manifest-path apps/desktop/src-tauri/Cargo.toml
cargo build --release -p sklad-server --features embed-ui
```

## Проверки

```bash
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
DATABASE_URL='postgres://sklad_owner:sklad_owner@127.0.0.1:55432/sklad' \
  cargo sqlx prepare --workspace --check

npm --prefix apps/web run test
npm --prefix apps/web run build
```

Интеграционные тесты `sklad-application` и `sklad-api` поднимают PostgreSQL 17 через
testcontainers, поэтому нужен доступный Docker. Подробности — в [`docs/TESTING.md`](docs/TESTING.md).

## Возможности M1

- **Роли:** администратор, менеджер, кассир, кладовщик. Закупочная цена скрыта от кассира и API-токенов.
- **Каталог:** артикулы, название и модель, категории с человекочитаемыми характеристиками (JSON Schema генерируется бэкендом), бренды, несколько штрихкодов, цены.
- **Фото:** до 10 изображений на товар (JPEG/PNG/WebP), локальное хранение, раздача через API.
- **Поиск:** по артикулу, названию, модели и штрихкоду; точный/префикс/`pg_trgm`.
- **Склад:** склады, приход, списание, продажи с ограничением по доступному остатку, перемещения между складами, остаток и резерв заказов.
- **Заказы:** немедленный резерв, ручная отмена, выдача, внешний номер, способ оплаты.
- **API:** API-токены со scopes, `/orders`, `/products/search`, `/product-images`, `/offline/sync`.
- **Офлайн:** PWA/Tauri-кэш всего каталога и остатков, очередь продаж, выдач и списаний, конфликты.
- **Интерфейс:** светлая и тёмная темы, очередь тостов с автозакрытием, HID-сканер.
- **Надёжность:** идемпотентность, транзакции, advisory lock по товару, отсутствие отрицательного остатка.

## Документация

| Документ | Содержание |
|---|---|
| [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) | Компоненты, потоки данных, офлайн-модель, стек |
| [`docs/SCHEMA.sql`](docs/SCHEMA.sql) | Проверенный DDL PostgreSQL 17 |
| [`docs/INTEGRATION.md`](docs/INTEGRATION.md) | Подключение внешнего Telegram-бота, заказы, фото, перемещения, офлайн-sync |
| [`docs/API.md`](docs/API.md) | Ресурсы, ошибки, пагинация, идемпотентность |
| [`docs/SCANNER.md`](docs/SCANNER.md) | HID/COM/камера, дебаунс, события UI |
| [`docs/PERMISSIONS.md`](docs/PERMISSIONS.md) | Матрица роль × действие |
| [`docs/ROADMAP.md`](docs/ROADMAP.md) | Milestones и критерии готовности |
| [`docs/RISKS.md`](docs/RISKS.md) | Риски и меры |
| [`docs/TESTING.md`](docs/TESTING.md) | Unit, интеграционные и нагрузочные проверки |
| [`docs/DECISIONS.md`](docs/DECISIONS.md) | Журнал архитектурных решений |
| [`docs/OPEN_QUESTIONS.md`](docs/OPEN_QUESTIONS.md) | Открытые вопросы (сейчас нет) |
| [`docs/VERSIONING.md`](docs/VERSIONING.md) | SemVer, релизы, синхронизация версий |

## Структура репозитория

```text
crates/sklad-domain        доменные типы, роли, деньги, инварианты
crates/sklad-postgres      SQLx-репозитории, подключение, миграции
crates/sklad-application   сценарии, права, идемпотентность
crates/sklad-api           Axum-роуты, сессии, ошибки
apps/sklad-server          серверный бинарник
apps/web                   React + TypeScript + TanStack Table
migrations/                SQLx-миграции
docs/                      проектная документация и DDL
verification/              SQL-проверки схемы, race-тест, гранты
```

## Версионирование

Используется SemVer и теги `vX.Y.Z`. Версия `0.7.3` синхронизирована в `VERSION`, `Cargo.toml`,
`apps/web/package.json`, `apps/web/package-lock.json` и `CHANGELOG.md`; тест
`apps/sklad-server/tests/version.rs` проверяет согласованность. Порядок выпуска — в
[`docs/VERSIONING.md`](docs/VERSIONING.md).
