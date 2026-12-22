import { useCallback, useEffect, useMemo, useState, type FormEvent } from "react";
import type { ColumnDef, StockFeatures } from "@tanstack/react-table";
import {
  api,
  errorText,
  fetchAllPages,
  formatMoney,
  type AttributeField,
  type Brand,
  type Category,
  type Me,
  type Product,
  type StockBalance,
  type Warehouse,
} from "../api";
import { AuthImage, DataTable, ErrorBanner, Icon, Modal, Qty } from "../components";
import { ProductForm } from "../ProductForm";
import {
  buildCatalogRows,
  filterCatalogRows,
  sortCatalogRows,
  summarizeCatalogRows,
  type CatalogRow,
  type CatalogSortKey,
  type SortDirection,
  type StockStatusFilter,
} from "../productCatalog";
import { toast } from "../toast";

const PAGE_SIZE = 100;

export function CatalogPage({ user }: { user: Me }) {
  const canWrite = user.role !== "cashier";
  const [products, setProducts] = useState<Product[]>([]);
  const [balances, setBalances] = useState<StockBalance[]>([]);
  const [warehouses, setWarehouses] = useState<Warehouse[]>([]);
  const [categories, setCategories] = useState<Category[]>([]);
  const [brands, setBrands] = useState<Brand[]>([]);
  const [search, setSearch] = useState("");
  const [categoryId, setCategoryId] = useState("");
  const [brandId, setBrandId] = useState("");
  const [warehouseId, setWarehouseId] = useState("");
  const [stockFilter, setStockFilter] = useState<StockStatusFilter>("all");
  const [sort, setSort] = useState<{ key: CatalogSortKey; dir: SortDirection }>({
    key: "article",
    dir: "asc",
  });
  const [page, setPage] = useState(0);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [editing, setEditing] = useState<Product | null | "new">(null);
  const [meta, setMeta] = useState<"categories" | "brands" | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const [productList, balanceList, cats, brandList, warehouseList] = await Promise.all([
        fetchAllPages<Product>("/products?include_images=true"),
        fetchAllPages<StockBalance>("/stock/balances"),
        api<Category[]>("/categories"),
        api<Brand[]>("/brands"),
        api<Warehouse[]>("/warehouses"),
      ]);
      setProducts(productList);
      setBalances(balanceList);
      setCategories(cats);
      setBrands(brandList);
      setWarehouses(warehouseList);
      setWarehouseId((current) => {
        if (current) return current;
        const active = warehouseList.find((warehouse) => warehouse.is_active);
        return active?.id ?? "all";
      });
    } catch (err) {
      setError(errorText(err));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  useEffect(() => {
    setPage(0);
  }, [search, categoryId, brandId, warehouseId, stockFilter, sort]);

  const rows = useMemo(
    () => buildCatalogRows(products, balances, warehouseId),
    [products, balances, warehouseId],
  );
  const filteredRows = useMemo(
    () =>
      filterCatalogRows(rows, {
        search,
        categoryId,
        brandId,
        stock: stockFilter,
      }),
    [rows, search, categoryId, brandId, stockFilter],
  );
  const sortedRows = useMemo(
    () => sortCatalogRows(filteredRows, sort.key, sort.dir),
    [filteredRows, sort],
  );
  const summary = useMemo(() => summarizeCatalogRows(filteredRows), [filteredRows]);
  const totalPages = Math.max(1, Math.ceil(sortedRows.length / PAGE_SIZE));
  const currentPage = Math.min(page, totalPages - 1);
  const visibleRows = useMemo(
    () => sortedRows.slice(currentPage * PAGE_SIZE, (currentPage + 1) * PAGE_SIZE),
    [sortedRows, currentPage],
  );

  function toggleSort(key: CatalogSortKey) {
    setSort((current) =>
      current.key === key
        ? { key, dir: current.dir === "asc" ? "desc" : "asc" }
        : {
            key,
            dir: ["retail", "purchase", "onHand", "available", "order"].includes(key)
              ? "desc"
              : "asc",
          },
    );
  }

  function resetFilters() {
    setSearch("");
    setCategoryId("");
    setBrandId("");
    setStockFilter("all");
  }

  const showPurchase = user.role !== "cashier";
  const columns = useMemo<ColumnDef<StockFeatures, CatalogRow>[]>(() => {
    const sortHeader = (label: string, key: CatalogSortKey) => (
      <button
        type="button"
        className={`sort-button${sort.key === key ? " active" : ""}`}
        onClick={() => toggleSort(key)}
        aria-label={`Сортировать по «${label}»`}
      >
        {label}
        <span className="sort-arrow" aria-hidden="true">
          {sort.key === key ? (sort.dir === "asc" ? "↑" : "↓") : "↕"}
        </span>
      </button>
    );
    const result: ColumnDef<StockFeatures, CatalogRow>[] = [
      {
        id: "article",
        header: () => sortHeader("Артикул", "article"),
        cell: ({ row }) => <span className="mono">{row.original.product.article}</span>,
      },
      {
        id: "name",
        header: () => sortHeader("Товар", "name"),
        cell: ({ row }) => {
          const { product } = row.original;
          return (
            <div className="product-cell">
              {product.images?.[0] ? (
                <AuthImage className="thumb" imageId={product.images[0].id} />
              ) : (
                <span className="thumb thumb-empty">нет фото</span>
              )}
              <div>
                <div className="cell-title">{product.name}</div>
                <div className="cell-sub">{product.model}</div>
                {product.barcodes.length > 0 && (
                  <div className="cell-sub mono">{product.barcodes.join(" · ")}</div>
                )}
              </div>
            </div>
          );
        },
      },
      {
        id: "brand",
        header: () => sortHeader("Бренд", "brand"),
        cell: ({ row }) => row.original.product.brand_name ?? <span className="muted">—</span>,
      },
      {
        id: "category",
        header: () => sortHeader("Категория", "category"),
        cell: ({ row }) => row.original.product.category_name,
      },
    ];
    if (showPurchase) {
      result.push({
        id: "purchase",
        header: () => sortHeader("Закупка", "purchase"),
        cell: ({ row }) => (
          <span className="mono muted">
            {formatMoney(row.original.product.purchase_price)} ₽
          </span>
        ),
      });
    }
    result.push(
      {
        id: "retail",
        header: () => sortHeader("Розница", "retail"),
        cell: ({ row }) => (
          <span className="mono">{formatMoney(row.original.product.retail_price)} ₽</span>
        ),
      },
      {
        id: "onHand",
        header: () => sortHeader("Наличие", "onHand"),
        cell: ({ row }) => <Qty value={row.original.onHand} />,
      },
      {
        id: "available",
        header: () => sortHeader("Доступно", "available"),
        cell: ({ row }) => <Qty value={row.original.available} />,
      },
      {
        id: "order",
        header: () => sortHeader("Резерв", "order"),
        cell: ({ row }) => <Qty value={row.original.orderQty} />,
      },
    );
    if (canWrite) {
      result.push({
        id: "actions",
        header: "",
        cell: ({ row }) => (
          <div className="actions-cell">
            <button
              className="button button-ghost button-small"
              type="button"
              onClick={() => setEditing(row.original.product)}
            >
              Изменить
            </button>
          </div>
        ),
      });
    }
    return result;
  }, [canWrite, showPurchase, sort]);

  const hasFilters = Boolean(search || categoryId || brandId || stockFilter !== "all");
  const startIndex = sortedRows.length === 0 ? 0 : currentPage * PAGE_SIZE + 1;
  const endIndex = Math.min((currentPage + 1) * PAGE_SIZE, sortedRows.length);

  return (
    <>
      <div className="page-head">
        <div>
          <h2>Товары и остатки</h2>
          <p>Каталог, цены и остатки по складам.</p>
        </div>
        {canWrite && (
          <div className="page-actions">
            <button className="button button-secondary" type="button" onClick={() => setMeta("categories")}>
              Категории
            </button>
            <button className="button button-secondary" type="button" onClick={() => setMeta("brands")}>
              Бренды
            </button>
            <button className="button button-primary" type="button" onClick={() => setEditing("new")}>
              <Icon name="plus" />
              Добавить товар
            </button>
          </div>
        )}
      </div>

      <ErrorBanner message={error} />
      {loading && <div className="loading-line" />}

      <div className="summary-strip">
        <div className="summary-item">
          <span className="label">Позиций в выборке</span>
          <strong className="value">{summary.positions}</strong>
          <span className="hint">товаров</span>
        </div>
        <div className="summary-item">
          <span className="label">Всего на складе</span>
          <strong className="value">{summary.onHand}</strong>
          <span className="hint">единиц</span>
        </div>
        <div className="summary-item">
          <span className="label">Доступно к продаже</span>
          <strong className="value">{summary.available}</strong>
          <span className="hint">единиц</span>
        </div>
        <div className="summary-item">
          <span className="label">Резерв заказов</span>
          <strong className="value">{summary.orders}</strong>
          <span className="hint">единиц</span>
        </div>
      </div>

      <div className="toolbar catalog-toolbar">
        <label className="field grow">
          <span>Поиск</span>
          <input
            className="input"
            value={search}
            onChange={(event) => setSearch(event.target.value)}
            placeholder="Артикул, название, модель или штрихкод"
          />
        </label>
        <label className="field">
          <span>Категория</span>
          <select
            className="select"
            value={categoryId}
            onChange={(event) => setCategoryId(event.target.value)}
          >
            <option value="">Все категории</option>
            {categories.map((category) => (
              <option key={category.id} value={category.id}>
                {category.name}
              </option>
            ))}
          </select>
        </label>
        <label className="field">
          <span>Бренд</span>
          <select
            className="select"
            value={brandId}
            onChange={(event) => setBrandId(event.target.value)}
          >
            <option value="">Все бренды</option>
            {brands.map((brand) => (
              <option key={brand.id} value={brand.id}>
                {brand.name}
              </option>
            ))}
          </select>
        </label>
        <label className="field">
          <span>Склад</span>
          <select
            className="select"
            value={warehouseId}
            onChange={(event) => setWarehouseId(event.target.value)}
          >
            <option value="all">Все склады</option>
            {warehouses.map((warehouse) => (
              <option key={warehouse.id} value={warehouse.id}>
                {warehouse.name} {warehouse.is_active ? "" : "(отключён)"}
              </option>
            ))}
          </select>
        </label>
        <label className="field">
          <span>Наличие</span>
          <select
            className="select"
            value={stockFilter}
            onChange={(event) => setStockFilter(event.target.value as StockStatusFilter)}
          >
            <option value="all">Все товары</option>
            <option value="in">Есть остаток</option>
            <option value="out">Нет остатка</option>
          </select>
        </label>
        {hasFilters && (
          <button className="button button-ghost" type="button" onClick={resetFilters}>
            Сбросить
          </button>
        )}
        <button className="button button-secondary" type="button" onClick={() => void load()}>
          <Icon name="refresh" />
          Обновить
        </button>
      </div>

      <DataTable
        columns={columns}
        data={visibleRows}
        empty={loading ? "Загрузка…" : "Товаров нет или фильтры ничего не нашли."}
        minWidth={1100}
      />

      {sortedRows.length > PAGE_SIZE && (
        <div className="pagination">
          <span className="muted">
            Показано {startIndex}–{endIndex} из {sortedRows.length}
          </span>
          <div className="pagination-actions">
            <button
              className="button button-secondary button-small"
              type="button"
              disabled={currentPage === 0}
              onClick={() => setPage((value) => Math.max(0, value - 1))}
            >
              Назад
            </button>
            <span className="mono">
              {currentPage + 1} / {totalPages}
            </span>
            <button
              className="button button-secondary button-small"
              type="button"
              disabled={currentPage >= totalPages - 1}
              onClick={() => setPage((value) => Math.min(totalPages - 1, value + 1))}
            >
              Вперёд
            </button>
          </div>
        </div>
      )}

      {editing !== null && (
        <ProductForm
          product={editing === "new" ? null : editing}
          categories={categories}
          brands={brands}
          onClose={() => setEditing(null)}
          onSaved={() => {
            setEditing(null);
            toast.success(editing === "new" ? "Товар создан" : "Товар обновлён");
            void load();
          }}
        />
      )}

      {meta === "categories" && (
        <CategoriesManager
          categories={categories}
          onClose={() => setMeta(null)}
          onChanged={() => void load()}
        />
      )}
      {meta === "brands" && (
        <BrandsManager
          brands={brands}
          onClose={() => setMeta(null)}
          onChanged={() => void load()}
        />
      )}
    </>
  );
}

function CategoriesManager({
  categories,
  onClose,
  onChanged,
}: {
  categories: Category[];
  onClose: () => void;
  onChanged: () => void;
}) {
  const [editing, setEditing] = useState<Category | "new" | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  async function remove(category: Category) {
    if (!window.confirm(`Удалить категорию «${category.name}»?`)) return;
    setError(null);
    setBusy(true);
    try {
      await api<void>(`/categories/${category.id}`, { method: "DELETE" });
      toast.success(`Категория «${category.name}» удалена`);
      onChanged();
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusy(false);
    }
  }

  if (editing) {
    return (
      <CategoryForm
        category={editing === "new" ? null : editing}
        onClose={() => setEditing(null)}
        onSaved={() => {
          setEditing(null);
          toast.success("Категория сохранена");
          onChanged();
        }}
      />
    );
  }

  return (
    <Modal title="Категории" onClose={onClose} wide>
      <ErrorBanner message={error} />
      <div className="manager-head">
        <div>
          <strong>Категории товаров</strong>
          <div className="cell-sub">Характеристики задаются обычными полями: название, тип, обязательность.</div>
        </div>
        <button className="button button-primary button-small" type="button" onClick={() => setEditing("new")}>
          Добавить категорию
        </button>
      </div>
      <div className="manager-list">
        {categories.map((category) => (
          <div className="manager-item" key={category.id}>
            <div>
              <strong>{category.name}</strong>
              <div className="tag-list" style={{ marginTop: 6 }}>
                {category.attribute_fields.length === 0 ? (
                  <span className="muted">Без дополнительных характеристик</span>
                ) : (
                  category.attribute_fields.map((field) => (
                    <span className="badge badge-neutral" key={field.key}>
                      {fieldSummary(field)}
                    </span>
                  ))
                )}
              </div>
            </div>
            <div className="manager-actions">
              <button
                className="button button-secondary button-small"
                type="button"
                onClick={() => setEditing(category)}
              >
                Изменить
              </button>
              <button
                className="button button-ghost button-small"
                type="button"
                disabled={busy}
                onClick={() => void remove(category)}
              >
                Удалить
              </button>
            </div>
          </div>
        ))}
        {categories.length === 0 && <div className="muted">Категорий пока нет.</div>}
      </div>
    </Modal>
  );
}

interface FieldDraft {
  key: string;
  label: string;
  type: AttributeField["type"];
  required: boolean;
  optionsText: string;
}

function CategoryForm({
  category,
  onClose,
  onSaved,
}: {
  category: Category | null;
  onClose: () => void;
  onSaved: () => void;
}) {
  const [name, setName] = useState(category?.name ?? "");
  const [fields, setFields] = useState<FieldDraft[]>(
    (category?.attribute_fields ?? []).map((field) => ({
      key: field.key,
      label: field.label,
      type: field.type,
      required: field.required,
      optionsText: field.options.join(", "),
    })),
  );
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  function updateField(index: number, patch: Partial<FieldDraft>) {
    setFields((current) => current.map((field, i) => (i === index ? { ...field, ...patch } : field)));
  }

  async function submit(event: FormEvent) {
    event.preventDefault();
    setError(null);
    const used = new Set(fields.filter((field) => field.key).map((field) => field.key));
    const prepared = fields
      .filter((field) => field.label.trim())
      .map((field) => ({
        key: field.key || attributeKey(field.label, used),
        label: field.label.trim(),
        type: field.type,
        required: field.required,
        options:
          field.type === "choice"
            ? field.optionsText.split(/[,;\n]+/).map((option) => option.trim()).filter(Boolean)
            : [],
      }));
    if (prepared.some((field) => field.type === "choice" && field.options.length === 0)) {
      setError("Для поля с выбором добавьте хотя бы один вариант");
      return;
    }
    setBusy(true);
    try {
      const body = { name, attribute_fields: prepared };
      if (category) {
        await api<Category>(`/categories/${category.id}`, { method: "PATCH", body });
      } else {
        await api<Category>("/categories", { body });
      }
      onSaved();
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <Modal title={category ? "Изменить категорию" : "Новая категория"} onClose={onClose} wide>
      <form onSubmit={submit} className="stack">
        <ErrorBanner message={error} />
        <label className="field">
          <span>Название категории</span>
          <input
            className="input"
            value={name}
            onChange={(event) => setName(event.target.value)}
            placeholder="Например, Смартфоны"
            required
            autoFocus
          />
        </label>
        <div className="field">
          <span>Характеристики категории</span>
          <div className="field-builder">
            {fields.map((field, index) => (
              <div className="field-builder-row" key={`${field.key}-${index}`}>
                <label className="field">
                  <span>Название поля</span>
                  <input
                    className="input"
                    value={field.label}
                    onChange={(event) => updateField(index, { label: event.target.value })}
                    placeholder="Цвет"
                    required
                  />
                </label>
                <label className="field">
                  <span>Тип</span>
                  <select
                    className="select"
                    value={field.type}
                    onChange={(event) =>
                      updateField(index, { type: event.target.value as AttributeField["type"] })
                    }
                  >
                    <option value="text">Текст</option>
                    <option value="textarea">Многострочный текст</option>
                    <option value="integer">Целое число</option>
                    <option value="number">Число</option>
                    <option value="boolean">Да / нет</option>
                    <option value="choice">Выбор из списка</option>
                  </select>
                </label>
                {field.type === "choice" && (
                  <label className="field">
                    <span>Варианты через запятую</span>
                    <input
                      className="input"
                      value={field.optionsText}
                      onChange={(event) => updateField(index, { optionsText: event.target.value })}
                      placeholder="Новый, Б/У"
                      required
                    />
                  </label>
                )}
                <label className="switch-line field-builder-check">
                  <input
                    type="checkbox"
                    checked={field.required}
                    onChange={(event) => updateField(index, { required: event.target.checked })}
                  />
                  <span>Обязательное</span>
                </label>
                <button
                  className="button button-ghost button-small"
                  type="button"
                  onClick={() => setFields((current) => current.filter((_, i) => i !== index))}
                >
                  Удалить поле
                </button>
              </div>
            ))}
            <button
              className="button button-secondary button-small"
              type="button"
              onClick={() =>
                setFields((current) => [
                  ...current,
                  { key: "", label: "", type: "text", required: false, optionsText: "" },
                ])
              }
            >
              <Icon name="plus" />
              Добавить характеристику
            </button>
          </div>
        </div>
        <div className="form-actions">
          <button className="button button-secondary" type="button" onClick={onClose}>
            Назад
          </button>
          <button className="button button-primary" type="submit" disabled={busy || !name.trim()}>
            {busy ? "Сохраняем…" : "Сохранить категорию"}
          </button>
        </div>
      </form>
    </Modal>
  );
}

function BrandsManager({
  brands,
  onClose,
  onChanged,
}: {
  brands: Brand[];
  onClose: () => void;
  onChanged: () => void;
}) {
  const [name, setName] = useState("");
  const [editingId, setEditingId] = useState<string | null>(null);
  const [editingName, setEditingName] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  async function add(event: FormEvent) {
    event.preventDefault();
    setError(null);
    setBusy(true);
    try {
      await api<Brand>("/brands", { body: { name } });
      setName("");
      toast.success(`Бренд «${name.trim()}» добавлен`);
      onChanged();
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusy(false);
    }
  }

  async function saveRename(brand: Brand) {
    setError(null);
    setBusy(true);
    try {
      await api<Brand>(`/brands/${brand.id}`, { method: "PATCH", body: { name: editingName } });
      setEditingId(null);
      toast.success("Бренд переименован");
      onChanged();
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusy(false);
    }
  }

  async function remove(brand: Brand) {
    if (!window.confirm(`Удалить бренд «${brand.name}»?`)) return;
    setError(null);
    setBusy(true);
    try {
      await api<void>(`/brands/${brand.id}`, { method: "DELETE" });
      toast.success(`Бренд «${brand.name}» удалён`);
      onChanged();
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <Modal title="Бренды" onClose={onClose}>
      <ErrorBanner message={error} />
      <div className="manager-head">
        <div>
          <strong>Список брендов</strong>
          <div className="cell-sub">Бренд — производитель товара. Его можно переименовать или удалить, если он не используется.</div>
        </div>
      </div>
      <div className="manager-list">
        {brands.map((brand) => (
          <div className="manager-item" key={brand.id}>
            {editingId === brand.id ? (
              <div className="manager-rename">
                <input
                  className="input"
                  value={editingName}
                  onChange={(event) => setEditingName(event.target.value)}
                  autoFocus
                />
                <button className="button button-primary button-small" type="button" onClick={() => void saveRename(brand)} disabled={busy || !editingName.trim()}>
                  Сохранить
                </button>
                <button className="button button-ghost button-small" type="button" onClick={() => setEditingId(null)}>
                  Отмена
                </button>
              </div>
            ) : (
              <>
                <strong>{brand.name}</strong>
                <div className="manager-actions">
                  <button
                    className="button button-secondary button-small"
                    type="button"
                    onClick={() => {
                      setEditingId(brand.id);
                      setEditingName(brand.name);
                    }}
                  >
                    Переименовать
                  </button>
                  <button className="button button-ghost button-small" type="button" disabled={busy} onClick={() => void remove(brand)}>
                    Удалить
                  </button>
                </div>
              </>
            )}
          </div>
        ))}
        {brands.length === 0 && <div className="muted">Брендов пока нет.</div>}
      </div>
      <form className="manager-add" onSubmit={add}>
        <strong>Добавить бренд</strong>
        <div className="manager-rename">
          <input
            className="input"
            value={name}
            onChange={(event) => setName(event.target.value)}
            placeholder="Например, Samsung"
            required
          />
          <button className="button button-primary" type="submit" disabled={busy || !name.trim()}>
            Добавить
          </button>
        </div>
      </form>
    </Modal>
  );
}

const FIELD_TYPE_LABELS: Record<string, string> = {
  text: "текст",
  textarea: "многострочный текст",
  integer: "целое число",
  number: "число",
  boolean: "да/нет",
  choice: "выбор",
};

function fieldSummary(field: AttributeField): string {
  const type = FIELD_TYPE_LABELS[field.type] ?? field.type;
  const options = field.type === "choice" ? `: ${field.options.join(" / ")}` : "";
  return `${field.label} · ${type}${options}${field.required ? " · обязательно" : ""}`;
}

const TRANSLIT: Record<string, string> = {
  а: "a", б: "b", в: "v", г: "g", д: "d", е: "e", ё: "e", ж: "zh", з: "z", и: "i",
  й: "y", к: "k", л: "l", м: "m", н: "n", о: "o", п: "p", р: "r", с: "s", т: "t",
  у: "u", ф: "f", х: "h", ц: "ts", ч: "ch", ш: "sh", щ: "sch", ъ: "", ы: "y", ь: "",
  э: "e", ю: "yu", я: "ya",
};

function attributeKey(label: string, used: Set<string>): string {
  const base =
    Array.from(label.trim().toLowerCase())
      .map((char) => TRANSLIT[char] ?? char)
      .join("")
      .replace(/[^a-z0-9]+/g, "_")
      .replace(/^_+|_+$/g, "") || "field";
  const prefixed = /^[a-z]/.test(base) ? base : `f_${base}`;
  let key = prefixed;
  let index = 2;
  while (used.has(key)) {
    key = `${prefixed}_${index}`;
    index += 1;
  }
  used.add(key);
  return key;
}
