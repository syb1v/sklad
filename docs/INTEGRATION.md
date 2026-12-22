# Интеграция внешнего бота с API SKLAD

Документ для подключения собственного Telegram-бота или другого клиента. Свой бот в этом
репозитории не разрабатывается; внешний клиент работает по HTTP API.

Локальный базовый URL: `http://127.0.0.1:18090/api/v1` (через web-клиент: `/api/v1`).
Транспорт — JSON UTF-8, деньги — строки с двумя знаками (`"700.00"`), даты — RFC 3339 UTC.

## 1. Аутентификация и API-токены

Сотрудники входят по cookie/сессии. Для бота администратор создаёт API-токен в разделе
**API** веб-интерфейса или запросом:

```http
POST /api/v1/api-tokens
Cookie: sklad_session=...
X-CSRF-Token: ...
Content-Type: application/json

{"name":"Telegram-бот заказов","scopes":["catalog:read","orders:read","orders:write"]}
```

Ответ `201` содержит токен **один раз**:

```json
{
  "token": "sklad_01a290a19375_<64 hex>",
  "api_token": {
    "id": "…",
    "name": "Telegram-бот заказов",
    "prefix": "01a290a19375",
    "scopes": ["catalog:read", "orders:read", "orders:write"]
  }
}
```

В БД хранится только SHA-256 токена. Передавайте его в каждом запросе:

```http
Authorization: Bearer sklad_01a290a19375_...
```

Доступные scopes:

| Scope | Что разрешает |
|---|---|
| `catalog:read` | каталог, поиск, фото, склады и остатки на чтение |
| `stock:read` | остатки и склады на чтение |
| `orders:read` | чтение заказов |
| `orders:write` | создание, отмена и выдача заказов |
| `sales:write` | прямые продажи |
| `transfers:write` | перемещения между складами |
| `offline:sync` | синхронизация офлайн-очереди |

Токен привязан к создавшему его сотруднику: если сотрудник отключён или токен отозван,
доступ прекращается. Закупочные цены через API-токен не отдаются.

## 2. Поиск товаров

```http
GET /api/v1/products/search?q=iphone&warehouse_id=<uuid>&limit=8
Authorization: Bearer sklad_...
```

Поиск идёт по артикулу, названию, модели и штрихкоду. Приоритет: точный артикул/штрихкод,
затем префикс, затем похожесть (`pg_trgm`). `available_qty` возвращается, если передан
`warehouse_id`.

```json
[
  {
    "id": "…",
    "article": "ART-001",
    "name": "Смартфон Alpha",
    "model": "Alpha 128",
    "category_name": "Электроника",
    "brand_name": null,
    "attributes": {},
    "retail_price": "700.00",
    "barcodes": ["4600000000099"],
    "available_qty": 4
  }
]
```

`GET /api/v1/products?search=...&include_images=true` — обычный список с keyset-пагинацией.
При `include_images=true` у товаров появляется `images` (метаданные, не бинарные данные).

`GET /api/v1/barcodes/{barcode}?warehouse_id=<uuid>` и
`GET /api/v1/products/{id}?warehouse_id=<uuid>` возвращают товар вместе с `available_qty`
по указанному складу (с учётом резервов под заказы). Без `warehouse_id` поле не возвращается.

## 2a. Категории и характеристики

`GET /api/v1/categories` возвращает и человекочитаемые поля, и JSON Schema:

```json
{
  "name": "Смартфоны",
  "attribute_fields": [
    {"key":"color","label":"Цвет","type":"text","required":true,"options":[]},
    {"key":"storage_gb","label":"Память, ГБ","type":"integer","required":true,"options":[]},
    {"key":"condition","label":"Состояние","type":"choice","required":false,"options":["Новый","Б/У"]}
  ],
  "attribute_schema": {"type":"object","properties":{"color":{"type":"string"}}}
}
```

`POST/PATCH /api/v1/categories` принимает `attribute_fields`; бэкенд сам собирает
`attribute_schema` и валидирует им `products.attributes`. Поддерживаемые типы: `text`, `textarea`,
`integer`, `number`, `boolean`, `choice`. Старый формат с одной `attribute_schema` по-прежнему
принимается для совместимости. `attributes` товара в API остаётся JSON-объектом.

## 3. Фотографии товара

До 10 фото на товар. Форматы JPEG, PNG, WebP; до 10 МБ; размеры до 12000×12000.

- `POST /api/v1/products/{id}/images` — `multipart/form-data`, поле `file`, необязательное `position` (1..10). Ответ `201` — метаданные изображения.
- `GET /api/v1/products/{id}/images` — список по порядку `position`.
- `PATCH /api/v1/products/{id}/images/order` — `{"image_ids":["…","…"]}` (все изображения товара).
- `DELETE /api/v1/products/{id}/images/{image_id}` — `204`.
- `GET /api/v1/product-images/{image_id}` — бинарный файл с `Content-Type`, `ETag`,
  `Cache-Control: private, max-age=3600`. Требует `Authorization` (сессия или API-токен).

```bash
curl -X POST "$BASE/products/$PRODUCT_ID/images" \
  -H "Authorization: Bearer $TOKEN" \
  -F "file=@photo.jpg;type=image/jpeg"
```

Чтобы отправить фото в Telegram, бот скачивает изображение по `GET /api/v1/product-images/{id}`
с токеном и загружает байты в Telegram Bot API. Публичных ссылок без авторизации нет.

## 4. Заказы и резервы

Создание заказа сразу резервирует товар под заказ (отдельная локация резерва в журнале).
Если хотя бы одной единицы не хватает, возвращается `409 insufficient_stock`, заказ не
создаётся. Резерв не истекает автоматически: он снимается выдачей или отменой заказа.

```http
POST /api/v1/orders
Authorization: Bearer sklad_...
Idempotency-Key: <uuid>
Content-Type: application/json

{
  "warehouse_id": "<uuid>",
  "external_ref": "TG-1001",
  "comment": "Встреча в пятницу",
  "lines": [{"product_id":"<uuid>","qty":1}]
}
```

Ответ `201` (повтор с тем же ключом и телом — `200` и `Idempotency-Replayed: true`):

```json
{
  "id": "…",
  "external_ref": "TG-1001",
  "warehouse_id": "…",
  "status": "reserved",
  "comment": "Встреча в пятницу",
  "payment_method": null,
  "payment_note": null,
  "total": "700.00",
  "created_at": "2026-12-20T00:00:00Z",
  "updated_at": "2026-12-20T00:00:00Z",
  "row_version": 1,
  "lines": [
    {"line_no":1,"product_id":"…","article":"ART-001","name":"Смартфон Alpha","model":"Alpha 128","qty":1,"unit_price":"700.00","line_total":"700.00"}
  ]
}
```

Цена фиксируется в строках заказа при резерве и не меняется при изменении цен товара.

Другие операции:

- `GET /api/v1/orders?status=reserved&cursor=...&limit=50` — список.
- `GET /api/v1/orders/{id}` — карточка.
- `POST /api/v1/orders/{id}/cancel` — отмена, резерв возвращается в доступный остаток.
- `POST /api/v1/orders/{id}/fulfill` — выдача и создание продажи:

```http
POST /api/v1/orders/{id}/fulfill
Authorization: Bearer sklad_...
Content-Type: application/json

{"payment_method":"crypto","payment_note":"USDT"}
```

`payment_method`: `cash`, `crypto` или `other`. Комментарий необязателен. Повторная выдача
идемпотентна и возвращает уже выданный заказ. Отменить выданный заказ нельзя (`409`).

## 5. Прямая продажа

Если бот продаёт товар без предварительного заказа:

```http
POST /api/v1/sales
Authorization: Bearer sklad_...
Idempotency-Key: <uuid>

{
  "warehouse_id":"<uuid>",
  "payment_method":"crypto",
  "payment_note":"USDT",
  "lines":[{"product_id":"<uuid>","qty":1}]
}
```

Цена берётся из карточки товара на сервере. Для старых клиентов поддерживается
`register_id` вместо `warehouse_id`; новым клиентам нужен только `warehouse_id`.
Продажа без остатка возвращает `409 insufficient_stock`, остаток не меняется.

## 6. Перемещения между складами

`POST /api/v1/transfers` — атомарное перемещение доступного остатка (право `TransfersCreate` или
scope `transfers:write`), требует `Idempotency-Key`:

```json
{
  "from_warehouse_id": "<uuid>",
  "to_warehouse_id": "<uuid>",
  "comment": "Переезд",
  "lines": [{"product_id":"<uuid>","qty":2}]
}
```

Создаются два связанных документа `transfer_out`/`transfer_in` в одной транзакции. Если на
источнике не хватает доступного остатка — `409 insufficient_stock`, не меняется ничего. Общий
остаток по компании сохраняется. Склады должны быть разными и активными. Ответ — карточка
перемещения (`from_warehouse_name`, `to_warehouse_name`, `lines`, `total_qty`); повтор с тем же
ключом возвращает её же. `GET /api/v1/transfers`, `GET /api/v1/transfers/{id}` — список/карточка.

## 7. Идемпотентность

`Idempotency-Key` обязателен для `POST /orders`, `POST /sales`, `POST /transfers`, `POST /receipts`,
`POST /writeoffs`. Ключ уникален в рамках субъекта (API-токен или сотрудник). Повтор с тем же
телом возвращает сохранённый результат (`idempotency-replayed: true`); тот же ключ с другим
телом — `409 idempotency_key_reused`. Для заказов также действует уникальность
`(api_token_id, external_ref)`.

## 8. Ошибки и пагинация

Ошибки — `application/problem+json`:

```json
{
  "type":"urn:sklad:error:insufficient-stock",
  "title":"Недостаточно остатка",
  "status":409,
  "code":"insufficient_stock",
  "detail":"…",
  "errors":[]
}
```

Идентификатор запроса — заголовок `x-request-id`. Списочные эндпоинты используют keyset-курсор:
`{"items":[...],"next_cursor":"…"|null}`; `limit` до 200.

## 9. Офлайн-синхронизация

Web-приложение (PWA) умеет работать при недоступном API: кэширует каталог, склады, остатки и
зарезервированные заказы в IndexedDB, а операции складывает в локальную очередь. Внешний бот
может использовать тот же протокол.

`POST /api/v1/offline/sync` (сессия сотрудника или API-токен со scope `offline:sync`):

```json
{
  "device_id": "<uuid>",
  "device_kind": "pwa",
  "label": "SKLAD PWA",
  "ops": [
    {
      "client_op_id": "<uuid>",
      "sequence": 1,
      "kind": "sale",
      "occurred_at": "2026-12-20T00:00:00Z",
      "payload": {
        "warehouse_id": "<uuid>",
        "payment_method": "cash",
        "lines": [{"product_id":"<uuid>","qty":1}]
      }
    }
  ]
}
```

Поддерживаемые `kind`:

- `sale` — продажа из доступного остатка (без предварительного резерва);
- `order_fulfill` — выдача зарезервированного заказа: `{order_id, payment_method, payment_note}`;
- `writeoff` — списание: `{warehouse_id, lines}`.

Сервер обрабатывает операции по порядку `sequence`, каждая идемпотентна по
`(device_id, client_op_id)`. Ответ `200`:

```json
{
  "results": [
    {
      "client_op_id": "<uuid>",
      "sequence": 1,
      "status": "applied",
      "document_id": "<uuid>",
      "error_code": null,
      "error_detail": null
    }
  ]
}
```

`status`: `applied`, `duplicate` при повторе, `rejected` при конфликте (например,
`insufficient_stock` или `order_cancelled`). Отклонённая операция не меняет остаток,
сохраняется в `offline_sync_ops` и остаётся в очереди клиента как конфликт. Офлайн-продажа без
резерва может быть отклонена; выдача заранее зарезервированного заказа защищена резервом.

PWA после очереди показывает баннер с количеством ожидающих/отклонённых операций, кнопкой
синхронизации и списком конфликтов. Tauri 2 desktop-клиент уже есть; перенос офлайн-очереди на SQLite внутри Tauri — следующий этап.
