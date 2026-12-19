# API

Базовый путь: `/api/v1`. Формат тела — JSON UTF-8. Даты — RFC 3339 UTC. Деньги — строки
`"1234.50"` (ровно 2 знака), количества — целые числа. Генерация OpenAPI через `utoipa` отложена
до M2 (см. `DECISIONS.md`); в M1 контракт зафиксирован этим документом.

Свой Telegram-бот не разрабатывается; внешний бот работает через HTTP API с API-токеном
(см. [`INTEGRATION.md`](INTEGRATION.md)). Публичного эндпоинта для покупателей без токена нет.

> **Актуально для v0.3.0:** внешний бот, API-токены, поиск, фото, заказы/резервы, оплата и
> офлайн-sync описаны в [`INTEGRATION.md`](INTEGRATION.md). Этот документ — базовый контракт
> M1; разделы про кассы, device token и `client_sale_id` являются устаревшим/будущим контуром.

В M1 реализованы вход/пользователи (без смены и сброса пароля), каталог, склады/кассы (без device
token), остатки, журнал, приход, списание, онлайн-продажа. Эндпоинты смены/сброса пароля, резерва
кассы, `/pos/*` и device token относятся к следующим этапам и в текущей сборке отсутствуют.

## 1. Аутентификация

| Способ | Кто | Передача |
|---|---|---|
| Сессия сотрудника (web) | staff | HttpOnly, Secure, SameSite=Lax cookie; для мутаций обязателен `X-CSRF-Token` |
| Сессия сотрудника (desktop) | staff | `Authorization: Bearer <token>`, токен в keychain ОС |
| Device token кассы | Tauri-касса | `Authorization: Bearer <device-token>`; доступ только к своим `/pos/*` и `/registers/{id}/stock` |
| Telegram update | покупатель | вход только в `sklad-botd`; в API не представлен |

Пароли — Argon2id. В БД хранятся только SHA-256 хеши токенов. Токен сессии выдаётся один раз;
повторно получить его нельзя.

`POST /auth/login` — тело `{ "login": "...", "password": "..." }`, `client` задаётся заголовком
`X-Client: web|desktop` (или отдельным полем). Для web выставляется cookie и возвращается
`csrf_token`; для desktop в ответе один раз возвращается `token`. Частота попыток ограничивается.
`POST /auth/logout` отзывает текущую сессию. `GET /auth/me` возвращает пользователя, роль и
эффективные права.

## 2. Ресурсы и эндпоинты

### Пользователи и сессии

| Метод и путь | Назначение |
|---|---|
| `POST /auth/login`, `POST /auth/logout`, `GET /auth/me` | Вход, выход, текущий пользователь |
| `POST /auth/password` | Смена собственного пароля |
| `GET /users`, `POST /users` | Список/создание сотрудников (admin) |
| `PATCH /users/{id}` | Роль, активность, данные (admin); нельзя отключить последнего активного admin |
| `POST /users/{id}/reset-password` | Сброс пароля администратором, одноразовый новый пароль |

### Каталог

| Метод и путь | Назначение |
|---|---|
| `GET /categories`, `POST /categories`, `PATCH /categories/{id}`, `DELETE /categories/{id}` | Категории и `attribute_schema` (JSONB) |
| `GET /brands`, `POST /brands`, `PATCH /brands/{id}`, `DELETE /brands/{id}` | Бренды |
| `GET /products`, `POST /products` | Список с фильтрами и keyset-пагинацией; создание |
| `GET /products/{id}`, `PATCH /products/{id}`, `DELETE /products/{id}` | Карточка, изменение, удаление только без ссылок из документов/остатков |
| `GET /barcodes/{barcode}` | Точный поиск товара по штрихкоду (для сканера) |
| `POST /products/{id}/barcodes`, `DELETE /products/{id}/barcodes/{barcode}` | Несколько штрихкодов на товар; штрихкод глобально уникален |

`PATCH` товара/категории/бренда принимает `If-Match` с `row_version` (оптимистическая блокировка);
несовпадение — `412 Precondition Failed` с кодом `version_conflict`. Поля закупочной цены
отсутствуют в ответах для ролей без права `purchase_price.read`.

Изменение `attribute_schema` категории проверяет все товары категории; если существующие атрибуты
не проходят новую схему, возвращается `409 category_schema_incompatible` (нужна явная миграция
значений).

### Склады, кассы, остатки

| Метод и путь | Назначение |
|---|---|
| `GET /warehouses`, `POST /warehouses`, `PATCH /warehouses/{id}` | Склады; при создании автоматически создаётся available-location. Удаление не предусмотрено, только `is_active=false` |
| `GET /registers`, `POST /registers`, `PATCH /registers/{id}` | Кассы; при создании создаётся register-location |
| `POST /registers/{id}/device-token` | Выпуск/ротация device token (admin); секрет возвращается один раз |
| `GET /stock/balances` | Остатки, агрегированные по товар × склад: `on_hand_qty`, `available_qty`, `register_qty` |
| `GET /stock/movements` | Журнал движений с фильтрами по товару, складу, датам; только чтение |
| `GET /registers/{id}/stock` | Остаток register-location кассы (staff или device token этой кассы) |

`on_hand_qty = available_qty + register_qty`. В register_qty входит остаток, зарезервированный под
офлайн-продажи всех касс склада.

### Документы движения

Все создающие эндпоинты требуют `Idempotency-Key` и выполняются одной транзакцией.

| Метод и путь | Тело (существенное) | Движение |
|---|---|---|
| `POST /receipts` | `warehouse_id`, `lines:[{product_id, qty, unit_price}]` | `available` + |
| `GET /receipts`, `GET /receipts/{id}` | — | — |
| `POST /writeoffs` | `warehouse_id`, `lines:[{product_id, qty}]` | `available` − |
| `GET /writeoffs`, `GET /writeoffs/{id}` | — | — |
| `POST /sales` | `register_id`, `lines:[{product_id, qty}]` | `available` −; цена считается сервером |
| `GET /sales`, `GET /sales/{id}` | — | — |
| `POST /registers/{id}/stock/top-up` | `lines:[{product_id, qty}]` | `available → register` |
| `POST /registers/{id}/stock/return` | `lines:[{product_id, qty}]` | `register → available`; выполнять после опустошения очереди кассы |

`PATCH` и `DELETE` для проведённых документов запрещены (`405`/`409`). Исправление — новым
документом (возврат/сторно — отдельное расширение, в текущем объёме не реализуется).

`POST /sales` создаёт продажу сотрудника онлайн (`source=pos`, `offline=false`). Цена берётся из
`products.retail_price` на момент транзакции и сохраняется в строке. Клиент не может передать цену.

### Офлайн-синхронизация кассы

`POST /pos/sync`, только device token. Тело:

```json
{
  "sales": [
    {
      "client_sale_id": "0190f1e2-...",
      "occurred_at": "2026-12-20T09:15:00Z",
      "operator_user_id": "0190...",
      "lines": [
        { "product_id": "0190...", "qty": 1, "unit_price": "150.00" }
      ]
    }
  ]
}
```

- `client_sale_id` — UUID, созданный кассой; одновременно ключ идемпотентности в рамках регистра.
- `unit_price` в офлайн-строке обязателен: это цена, фактически взятая с покупателя на кассе.
- `warehouse_id` и `register_id` в теле не принимаются: они определяются токеном кассы.
- Максимум 100 продаж в запросе; каждая обрабатывается отдельной транзакцией, чтобы один конфликт
  не блокировал остальные.

Ответ `200`:

```json
{
  "results": [
    {
      "client_sale_id": "0190f1e2-...",
      "status": "applied",
      "sale_id": "0190...",
      "error": null
    },
    {
      "client_sale_id": "0190f...",
      "status": "rejected",
      "sale_id": null,
      "error": { "code": "insufficient_stock", "detail": "..." }
    }
  ]
}
```

`status`: `applied` (создана продажа), `duplicate` (уже была проведена с тем же телом),
`rejected` (ничего не изменено; запись остаётся в локальной очереди как конфликт). Ошибки
аутентификации/отозванного токена — на уровне всего запроса (`401`/`403`), без обработки пачки.
Повторная отправка `applied`/`duplicate` безопасна.

`GET /pos/catalog` — страницы товаров с штрихкодами и розничной ценой для локального кэша
(`catalog_as_of` в ответе). Кэш не является источником истины и обновляется полной перезагрузкой
страниц при связи.

## 3. Идемпотентность

- Заголовок `Idempotency-Key` обязателен для `POST /receipts`, `/writeoffs`, `/sales`,
  `/registers/{id}/stock/top-up`, `/stock/return`. Ключ — строка 1..128 символов, рекомендуется
  UUIDv7. В офлайн-синхронизации ключом служит `client_sale_id`.
- Область уникальности: `(actor_scope, idempotency_key)`, где actor_scope — `user:<uuid>` для
  сотрудника, `telegram:<id>` для покупателя, `register:<uuid>` для синхронизации кассы.
  Ключ уникален среди всех документов движения данного субъекта: использовать один ключ для разных
  операций нельзя.
- Сервер считает SHA-256 канонического представления запроса (вид, склад/касса, строки, цены,
  occurred_at для офлайна) и хранит его в документе вместе с ключом.
- Первый запрос создаёт документ и движения в одной транзакции. Повтор с тем же ключом и тем же
  хешем возвращает сохранённый результат: `200` и `Idempotency-Replayed: true` (первый — `201`).
  Тот же ключ с другим хешем — `409 idempotency_key_reused`.
- Конкурентный повтор блокируется уникальным индексом: второй запрос ждёт завершения первого; после
  commit получает существующий документ и не создаёт второе движение. Если первый откатился, второй
  выполняется штатно.
- Ключ и документ сохраняются навсегда (в пределах срока хранения данных); очистка идемпотентных
  ключей запрещена, пока на них может прийти повтор.

## 4. Пагинация

Только keyset (offset запрещён). Ответ:

```json
{ "items": [], "next_cursor": "eyJ2IjoxLCJrIjpbLi4uXX0" }
```

`next_cursor` непрозрачен (base64url JSON с ключами сортировки), `null` — конец. `limit` по
умолчанию 50, максимум 200. Неверный курсор — `400 invalid_cursor`. Сортировки:

| Ресурс | Сортировка |
|---|---|
| Продажи, приходы, списания, движения | `(created_at DESC, id DESC)` либо `(id DESC)` для движений |
| Товары | `(lower(article), id)` |
| Остатки | `(product_id, warehouse_id)` |
| Склады/кассы/пользователи | `(id)` |

Общее число записей не возвращается (дорогой count на больших таблицах).

## 5. Ошибки

Формат `application/problem+json` (RFC 9457):

```json
{
  "type": "urn:sklad:error:insufficient-stock",
  "title": "Недостаточно остатка",
  "status": 409,
  "code": "insufficient_stock",
  "detail": "Товар ...: доступно 0, запрошено 1",
  "errors": []
}
```

Идентификатор запроса возвращается в заголовке `x-request-id` и пишется в логи.

| HTTP | code | Когда |
|---:|---|---|
| 400 | `validation_failed`, `invalid_cursor` | Некорректное тело/курсор; `errors[]` содержит поля |
| 401 | `unauthenticated` | Нет/просрочен токен или сессия |
| 403 | `forbidden`, `register_inactive` | Нет права; токен кассы отозван/касса неактивна |
| 404 | `not_found` | Ресурс не найден или скрыт правами |
| 409 | `insufficient_stock`, `idempotency_key_reused`, `conflict`, `category_schema_incompatible` | Конфликт с текущим состоянием |
| 412 | `version_conflict` | Несовпадение `If-Match`/`row_version` |
| 422 | `business_rule_violation` | Нарушение доменного правила, не покрытое 400/409 |
| 429 | `rate_limited` | Превышен лимит (логин, сканер-поиск, sync) |
| 500 | `internal_error` | Внутренняя ошибка; детали не раскрываются |

Проверки имени constraint в БД (`stock_insufficient`, `stock_movement_invalid_locations`,
`idempotency` unique и т. п.) преобразуются в эти коды в сервисе/адаптере. Deadlock и
serialization errors повторяются внутри, наружу не выходят.

## 6. Пример продажи

```http
POST /api/v1/sales
Authorization: Bearer <session>
Idempotency-Key: 0190f1e0-7b1a-7000-8000-000000000001
Content-Type: application/json

{
  "register_id": "0190f1e0-...",
  "lines": [{ "product_id": "0190f1e0-...", "qty": 2 }]
}
```

Ответ `201`:

```json
{
  "id": "0190f1e0-...",
  "kind": "sale",
  "source": "pos",
  "offline": false,
  "register_id": "0190f1e0-...",
  "warehouse_id": "0190f1e0-...",
  "occurred_at": "2026-12-20T09:20:00Z",
  "lines": [
    { "line_no": 1, "product_id": "0190f1e0-...", "qty": 2, "unit_price": "150.00", "line_total": "300.00" }
  ],
  "total": "300.00"
}
```
