# Changelog

Все значимые изменения проекта фиксируются в этом файле.

Формат основан на [Keep a Changelog](https://keepachangelog.com/ru/1.1.0/),
версии следуют [Semantic Versioning](https://semver.org/lang/ru/).

## [Unreleased]

## [0.1.0] - 2026-12-20

### Added

- Проектная документация: архитектура, API, права, сканеры, риски, тестирование и дорожная карта.
- Проверенная схема PostgreSQL 17 (`docs/SCHEMA.sql`) с журналом движений и защитой от отрицательного остатка.
- SQL-проверки схемы и гонки остатков в `verification/`.
- Базовая структура репозитория: `README.md`, `VERSION`, `.gitignore`, `.gitattributes`, `.editorconfig`.

### Notes

- Код приложения ещё не создан; следующий этап — M1 по `docs/ROADMAP.md`.

[Unreleased]: https://github.com/syb1v/sklad/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/syb1v/sklad/releases/tag/v0.1.0
