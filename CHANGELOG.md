# Changelog

Все значимые изменения проекта фиксируются в этом файле.

Формат основан на [Keep a Changelog](https://keepachangelog.com/ru/1.1.0/),
версии следуют [Semantic Versioning](https://semver.org/lang/ru/).

## [Unreleased]

## [0.6.0] - 2026-12-22

### Added

- Tauri offline storage on SQLite (`offline.sqlite3` в app data dir): снимок каталога, очередь
  операций, счётчик sequence и device_id хранятся через Rust-команды Tauri.
- Адаптер фронтенда: в Tauri очередь/кэш идут через SQLite-команды, в web/PWA — через IndexedDB.
- Rust-тест roundtrip SQLite-хранилища.
- Команды Tauri: snapshot get/put, outbox put/list/delete, next sequence, device id.

### Changed

- Версия поднята до `0.6.0`.
- В Tauri синхронизация отправляет `device_kind=tauri` и `label=SKLAD Desktop`.

## [0.5.0] - 2026-12-21

### Added

- Tauri 2 desktop-клиент `apps/desktop`: отдельное окно приложения, встроенный React-интерфейс.
- Автозапуск локального API-бинарника `sklad` рядом с desktop-приложением (если порт 18090 свободен).
- Desktop-аутентификация: Bearer-сессия (без cookie) и загрузка фото с Authorization.
- CORS для запросов из Tauri WebView.
- Сборка release-бинарника с встроенным web UI (`--features embed-ui`).

### Changed

- Версия поднята до `0.5.0`.
- В desktop-режиме `api.ts` использует `http://127.0.0.1:18090/api/v1`, токен сессии и blob-загрузку изображений.

### Notes

- Tauri-клиент пока использует тот же web UI внутри WebView; офлайн-очередь в Tauri работает через
  существующий PWA-слой. Перенос очереди на SQLite — следующий этап.

## [0.4.0] - 2026-12-20

### Added

- Перемещения между складами: `POST/GET /api/v1/transfers`, атомарные парные документы
  `transfer_out`/`transfer_in`, идемпотентность, проверка остатка, запрет перемещения на тот же
  склад; вкладка «Перемещения» в разделе «Склад».
- Право `TransfersCreate` для admin/manager/storekeeper и scope API-токена `transfers:write`.

### Changed

- UI сгруппирован в 5 разделов: **Касса**, **Заказы**, **Каталог**, **Склад**, **Настройки**.
- Внутри «Склада» вкладки: Остатки · Приход · Списание · Перемещения · Журнал.
- Внутри «Настроек» вкладки: Склады · API · Пользователи (по правам).
- Верхняя панель больше не дублирует заголовок страницы; мобильная навигация сокращена до 5 пунктов.
- Версия поднята до `0.4.0`.

## [0.3.0] - 2026-12-20

### Added

- REST API для внешнего Telegram-бота: API-токены со scopes, Bearer-аутентификация, `docs/INTEGRATION.md`.
- Название товара (`products.name`), быстрый поиск по артикулу/названию/модели/штрихкоду (`pg_trgm` + префиксы).
- До 10 фотографий на товар: загрузка, порядок, удаление, раздача через API с ETag; `include=images`.
- Заказы и резервы: создание с немедленным резервом, отмена, выдача, `external_ref`, фиксация цены.
- Способ оплаты `cash`/`crypto`/`other` и комментарий в продажах/заказах.
- Офлайн-синхронизация: `/api/v1/offline/sync` для продаж, выдачи заказов и списаний, журнал `offline_sync_ops`, конфликты без отрицательного остатка.
- PWA-офлайн: service worker, IndexedDB-кэш каталога/остатков/заказов, офлайн-очередь, баннер очереди/конфликтов, ручная синхронизация.
- Интеграционные тесты заказов, резервов, API scopes, изображений и офлайн-синхронизации.

### Changed

- Продажа привязана к складу, а не к кассе; касса оставлена только для совместимости старых запросов.
- Версия поднята до `0.3.0`.
- PWA-сборка содержит манифест и иконку.

### Notes

- Tauri-клиент с локальной SQLite-очередью пока не реализован; офлайн сейчас работает в PWA.
- Ручных скидок и платёжных интеграций нет; оплата только фиксируется способом и комментарием.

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

[Unreleased]: https://github.com/syb1v/sklad/compare/v0.6.0...HEAD
[0.6.0]: https://github.com/syb1v/sklad/releases/tag/v0.6.0
[0.5.0]: https://github.com/syb1v/sklad/releases/tag/v0.5.0
[0.4.0]: https://github.com/syb1v/sklad/releases/tag/v0.4.0
[0.3.0]: https://github.com/syb1v/sklad/releases/tag/v0.3.0
[0.2.0]: https://github.com/syb1v/sklad/releases/tag/v0.2.0
[0.1.0]: https://github.com/syb1v/sklad/releases/tag/v0.1.0
