# Changelog

Все значимые изменения проекта фиксируются в этом файле.

Формат основан на [Keep a Changelog](https://keepachangelog.com/ru/1.1.0/),
версии следуют [Semantic Versioning](https://semver.org/lang/ru/).

## [Unreleased]

## [0.2.0] - 2026-12-20

### Added

- Rust-воркспейс: `sklad-domain`, `sklad-postgres`, `sklad-application`, `sklad-api`, `sklad-server`.
- SQLx-миграция схемы PostgreSQL 17 и запуск миграций отдельной ролью-владельцем.
- Аутентификация сотрудников: Argon2id, серверные сессии, HttpOnly cookie, CSRF, роли
  `admin/manager/cashier/storekeeper`.
- Каталог: категории с JSONB-схемой атрибутов, бренды, товары, несколько штрихкодов, цены.
- Склад: склады, кассы, приход, списание, онлайн-продажа, остатки и журнал движений.
- Идемпотентность складских документов по `Idempotency-Key`, keyset-пагинация, Problem Details.
- Web-клиент (React, TypeScript, TanStack Table): вход, остатки, товары, приход, списание,
  касса со сканером, журнал, склады/кассы, пользователи.
- HID-сканер: декодирование по `event.code`, классификация по скорости, дебаунс, ручной ввод.
- `compose.dev.yml`, `.env.example`, `verification/grants.sql`.
- Unit-тесты домена, интеграционные тесты на testcontainers (включая гонку 20 продаж на 5 единиц),
  API-тест и тесты сканера (Vitest).

### Changed

- Версия поднята до `0.2.0`; UI получает версию из `package.json`.
- OpenAPI/`utoipa` отложены до стабилизации контракта (M2): в M1 контракт описан в `docs/API.md`.

### Notes

- Офлайн-касса, Telegram-бот, COM-сканер и камера остаются в M2–M4 по `docs/ROADMAP.md`.
- Локальный тестовый сервер запускается с `BOOTSTRAP_ADMIN_*`; пароли в репозиторий не входят.

[Unreleased]: https://github.com/syb1v/sklad/compare/v0.2.0...HEAD
[0.2.0]: https://github.com/syb1v/sklad/releases/tag/v0.2.0
[0.1.0]: https://github.com/syb1v/sklad/releases/tag/v0.1.0
