import { useCallback, useEffect, useMemo, useState, type FormEvent } from "react";
import type { ColumnDef, StockFeatures } from "@tanstack/react-table";
import {
  api,
  errorText,
  formatMoney,
  type AttributeField,
  type Brand,
  type Category,
  type Me,
  type Page,
  type Product,
  type ProductImage,
} from "../api";
import { AuthImage, DataTable, ErrorBanner, Icon, Modal } from "../components";
import { toast } from "../toast";

export function CatalogPage({ user }: { user: Me }) {
  const canWrite = user.role !== "cashier";
  const [products, setProducts] = useState<Product[]>([]);
  const [categories, setCategories] = useState<Category[]>([]);
  const [brands, setBrands] = useState<Brand[]>([]);
  const [search, setSearch] = useState("");
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [editing, setEditing] = useState<Product | null | "new">(null);
  const [meta, setMeta] = useState<"categories" | "brands" | null>(null);

  const loadProducts = useCallback(async (query = "") => {
    setLoading(true);
    setError(null);
    try {
      const params = new URLSearchParams({ limit: "200", include_images: "true" });
      if (query.trim()) params.set("search", query.trim());
      const [page, cats, brandList] = await Promise.all([
        api<Page<Product>>(`/products?${params}`),
        api<Category[]>("/categories"),
        api<Brand[]>("/brands"),
      ]);
      setProducts(page.items);
      setCategories(cats);
      setBrands(brandList);
    } catch (err) {
      setError(errorText(err));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void loadProducts();
  }, [loadProducts]);

  function submitSearch(event: FormEvent) {
    event.preventDefault();
    void loadProducts(search);
  }

  const showPurchase = user.role !== "cashier";
  const columns = useMemo(() => {
    const result: ColumnDef<StockFeatures, Product>[] = [
      {
        accessorKey: "article",
        header: "Артикул",
        cell: (info) => <span className="mono">{String(info.getValue() ?? "")}</span>,
      },
      {
        id: "name",
        header: "Товар",
        cell: ({ row }) => (
          <div className="product-cell">
            {row.original.images?.[0] ? (
              <AuthImage className="thumb" imageId={row.original.images[0].id} />
            ) : (
              <span className="thumb thumb-empty">нет фото</span>
            )}
            <div>
              <div className="cell-title">{row.original.name}</div>
              <div className="cell-sub">
                {row.original.model} · {row.original.brand_name ?? "Без бренда"} ·{" "}
                {row.original.category_name}
              </div>
            </div>
          </div>
        ),
      },
      {
        id: "barcodes",
        header: "Штрихкоды",
        cell: ({ row }) =>
          row.original.barcodes.length > 0 ? (
            <div className="stack" style={{ gap: 4 }}>
              {row.original.barcodes.map((barcode) => (
                <span key={barcode} className="mono">
                  {barcode}
                </span>
              ))}
            </div>
          ) : (
            <span className="muted">нет</span>
          ),
      },
      {
        accessorKey: "retail_price",
        header: "Розница",
        cell: (info) => <span className="mono">{formatMoney(info.getValue() as string | undefined)} ₽</span>,
      },
    ];
    if (showPurchase) {
      result.splice(3, 0, {
        accessorKey: "purchase_price",
        header: "Закупка",
        cell: (info) => (
          <span className="mono muted">{formatMoney(info.getValue() as string | undefined)} ₽</span>
        ),
      });
    }
    if (canWrite) {
      result.push({
        id: "actions",
        header: "",
        cell: ({ row }) => (
          <div className="actions-cell">
            <button
              className="button button-ghost button-small"
              type="button"
              onClick={() => setEditing(row.original)}
            >
              Изменить
            </button>
          </div>
        ),
      });
    }
    return result;
  }, [canWrite, showPurchase]);

  return (
    <>
      <div className="page-head">
        <div>
          <h2>Товары</h2>
          <p>
            Карточки товаров, штрихкоды, цены и свойства по категориям. Один товар может иметь
            несколько штрихкодов.
          </p>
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

      <form className="toolbar" onSubmit={submitSearch}>
        <label className="field grow">
          <span>Поиск по артикулу или модели</span>
          <input
            className="input"
            value={search}
            onChange={(event) => setSearch(event.target.value)}
            placeholder="Например, ART-001 или iPhone"
          />
        </label>
        <button className="button button-secondary" type="submit">
          Найти
        </button>
        {search && (
          <button
            className="button button-ghost"
            type="button"
            onClick={() => {
              setSearch("");
              void loadProducts("");
            }}
          >
            Сбросить
          </button>
        )}
      </form>

      <DataTable
        columns={columns}
        data={products}
        empty={loading ? "Загрузка…" : "Товаров пока нет. Добавьте первую карточку."}
      />

      {editing !== null && (
        <ProductForm
          product={editing === "new" ? null : editing}
          categories={categories}
          brands={brands}
          onClose={() => setEditing(null)}
          onSaved={() => {
            setEditing(null);
            toast.success(editing === "new" ? "Товар создан" : "Товар обновлён");
            void loadProducts(search);
          }}
        />
      )}

      {meta === "categories" && (
        <CategoriesManager
          categories={categories}
          onClose={() => setMeta(null)}
          onChanged={() => void loadProducts(search)}
        />
      )}
      {meta === "brands" && (
        <BrandsManager
          brands={brands}
          onClose={() => setMeta(null)}
          onChanged={() => void loadProducts(search)}
        />
      )}
    </>
  );
}

function ProductForm({
  product,
  categories,
  brands,
  onClose,
  onSaved,
}: {
  product: Product | null;
  categories: Category[];
  brands: Brand[];
  onClose: () => void;
  onSaved: () => void;
}) {
  const [article, setArticle] = useState(product?.article ?? "");
  const [productName, setProductName] = useState(product?.name ?? "");
  const [model, setModel] = useState(product?.model ?? "");
  const [images, setImages] = useState<ProductImage[]>(product?.images ?? []);
  const [uploading, setUploading] = useState(false);
  const [categoryId, setCategoryId] = useState(product?.category_id ?? categories[0]?.id ?? "");
  const [brandId, setBrandId] = useState(product?.brand_id ?? "");
  const [purchasePrice, setPurchasePrice] = useState(product?.purchase_price ?? "0.00");
  const [retailPrice, setRetailPrice] = useState(product?.retail_price ?? "0.00");
  const [barcodes, setBarcodes] = useState(product?.barcodes.join("\n") ?? "");
  const fields = categories.find((category) => category.id === categoryId)?.attribute_fields ?? [];
  const [attributeValues, setAttributeValues] = useState<Record<string, string | boolean>>(() =>
    initialAttributeValues(fields, product?.attributes ?? {}),
  );
  const [extraAttributes, setExtraAttributes] = useState<Record<string, unknown>>(() =>
    extraAttributesOf(fields, product?.attributes ?? {}),
  );
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  async function uploadImage(file: File) {
    if (!product) return;
    setUploading(true);
    setError(null);
    try {
      const form = new FormData();
      form.append("file", file, file.name);
      const image = await api<ProductImage>(`/products/${product.id}/images`, {
        method: "POST",
        body: form,
      });
      setImages((current) =>
        [...current, image].sort((left, right) => left.position - right.position),
      );
    } catch (err) {
      setError(errorText(err));
    } finally {
      setUploading(false);
    }
  }

  async function removeImage(imageId: string) {
    if (!product) return;
    setError(null);
    try {
      await api<void>(`/products/${product.id}/images/${imageId}`, { method: "DELETE" });
      setImages((current) => current.filter((image) => image.id !== imageId));
    } catch (err) {
      setError(errorText(err));
    }
  }

  function changeCategory(nextCategoryId: string) {
    setCategoryId(nextCategoryId);
    const nextFields = categories.find((category) => category.id === nextCategoryId)?.attribute_fields ?? [];
    setAttributeValues((current) => {
      const next = initialAttributeValues(nextFields, {});
      for (const field of nextFields) {
        const previous = current[field.key];
        if (previous === undefined) continue;
        if (field.type === "boolean" && typeof previous === "boolean") next[field.key] = previous;
        if (field.type !== "boolean" && typeof previous === "string") next[field.key] = previous;
      }
      return next;
    });
    setExtraAttributes({});
  }

  async function submit(event: FormEvent) {
    event.preventDefault();
    setError(null);
    if (!categoryId) {
      setError("Сначала создайте категорию");
      return;
    }
    const parsedAttributes = collectAttributes(fields, attributeValues, extraAttributes);
    if (typeof parsedAttributes === "string") {
      setError(parsedAttributes);
      return;
    }
    setBusy(true);
    try {
      if (product) {
        await api<Product>(`/products/${product.id}`, {
          method: "PATCH",
          body: {
            article,
            name: productName,
            category_id: categoryId,
            brand_id: brandId || null,
            model,
            attributes: parsedAttributes,
            purchase_price: purchasePrice,
            retail_price: retailPrice,
            row_version: product.row_version,
          },
        });
      } else {
        await api<Product>("/products", {
          body: {
            article,
            name: productName,
            category_id: categoryId,
            brand_id: brandId || null,
            model,
            attributes: parsedAttributes,
            purchase_price: purchasePrice,
            retail_price: retailPrice,
            barcodes: barcodes
              .split(/[\s,;]+/)
              .map((value) => value.trim())
              .filter(Boolean),
          },
        });
      }
      onSaved();
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <Modal title={product ? "Изменить товар" : "Новый товар"} onClose={onClose} wide>
      <form onSubmit={submit}>
        <ErrorBanner message={error} />
        {categories.length === 0 && (
          <div className="banner banner-error">
            Нет ни одной категории. Закройте форму и создайте категорию в разделе «Категории».
          </div>
        )}
        <div className="form-grid">
          <label className="field">
            <span>Артикул</span>
            <input
              className="input mono"
              value={article}
              onChange={(event) => setArticle(event.target.value)}
              required
              autoFocus
            />
          </label>
          <label className="field">
            <span>Название</span>
            <input
              className="input"
              value={productName}
              onChange={(event) => setProductName(event.target.value)}
              required
            />
          </label>
          <label className="field">
            <span>Модель</span>
            <input
              className="input"
              value={model}
              onChange={(event) => setModel(event.target.value)}
              required
            />
          </label>
          <label className="field">
            <span>Категория</span>
            <select
              className="select"
              value={categoryId}
              onChange={(event) => changeCategory(event.target.value)}
              required
            >
              <option value="">Выберите категорию</option>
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
              <option value="">Без бренда</option>
              {brands.map((brand) => (
                <option key={brand.id} value={brand.id}>
                  {brand.name}
                </option>
              ))}
            </select>
          </label>
          <label className="field">
            <span>Закупочная цена, ₽</span>
            <input
              className="input mono"
              inputMode="decimal"
              value={purchasePrice}
              onChange={(event) => setPurchasePrice(event.target.value)}
              required
            />
          </label>
          <label className="field">
            <span>Розничная цена, ₽</span>
            <input
              className="input mono"
              inputMode="decimal"
              value={retailPrice}
              onChange={(event) => setRetailPrice(event.target.value)}
              required
            />
          </label>
          {fields.length === 0 ? (
            <div className="field span-2">
              <span>Характеристики категории</span>
              <div className="muted">У этой категории нет дополнительных полей.</div>
            </div>
          ) : (
            fields.map((field) => {
              const value = attributeValues[field.key] ?? (field.type === "boolean" ? false : "");
              if (field.type === "boolean") {
                return (
                  <div className="field span-2" key={field.key}>
                    <label className="switch-line">
                      <input
                        type="checkbox"
                        checked={value === true}
                        onChange={(event) =>
                          setAttributeValues((current) => ({
                            ...current,
                            [field.key]: event.target.checked,
                          }))
                        }
                      />
                      <span>
                        {field.label}
                        {field.required ? " *" : ""}
                      </span>
                    </label>
                  </div>
                );
              }
              return (
                <label className="field span-2" key={field.key}>
                  <span>
                    {field.label}
                    {field.required ? " *" : ""}
                  </span>
                  {field.type === "textarea" ? (
                    <textarea
                      className="textarea"
                      value={String(value)}
                      onChange={(event) =>
                        setAttributeValues((current) => ({
                          ...current,
                          [field.key]: event.target.value,
                        }))
                      }
                    />
                  ) : field.type === "choice" ? (
                    <select
                      className="select"
                      value={String(value)}
                      onChange={(event) =>
                        setAttributeValues((current) => ({
                          ...current,
                          [field.key]: event.target.value,
                        }))
                      }
                    >
                      <option value="">Не выбрано</option>
                      {field.options.map((option) => (
                        <option key={option} value={option}>
                          {option}
                        </option>
                      ))}
                    </select>
                  ) : (
                    <input
                      className={field.type === "text" ? "input" : "input mono"}
                      type={field.type === "integer" || field.type === "number" ? "number" : "text"}
                      step={field.type === "integer" ? "1" : field.type === "number" ? "any" : undefined}
                      value={String(value)}
                      onChange={(event) =>
                        setAttributeValues((current) => ({
                          ...current,
                          [field.key]: event.target.value,
                        }))
                      }
                    />
                  )}
                </label>
              );
            })
          )}
          <label className="field span-2">
            <span>Штрихкоды {product ? "(изменение через карточку API)" : "(по одному в строке)"}</span>
            <textarea
              className="textarea"
              value={barcodes}
              onChange={(event) => setBarcodes(event.target.value)}
              readOnly={Boolean(product)}
              spellCheck={false}
              placeholder={"4600000000017\n4600000000024"}
            />
          </label>
        </div>
        {product && (
          <div className="image-editor">
            <div className="image-editor-head">
              <div>
                <strong>Фотографии товара</strong>
                <div className="cell-sub">До 10 изображений · JPEG, PNG или WebP · до 10 МБ</div>
              </div>
              <label className="button button-secondary button-small" style={{ cursor: "pointer" }}>
                {uploading ? "Загружаем…" : "Добавить фото"}
                <input
                  type="file"
                  accept="image/jpeg,image/png,image/webp"
                  style={{ display: "none" }}
                  disabled={uploading || images.length >= 10}
                  onChange={(event) => {
                    const file = event.target.files?.[0];
                    event.target.value = "";
                    if (file) void uploadImage(file);
                  }}
                />
              </label>
            </div>
            <div className="image-grid">
              {images.map((image) => (
                <div className="image-tile" key={image.id}>
                  <AuthImage className="image-tile-img" imageId={image.id} />
                  <div className="image-tile-foot">
                    <span>#{image.position}</span>
                    <button
                      type="button"
                      className="button button-ghost button-small"
                      onClick={() => void removeImage(image.id)}
                    >
                      Удалить
                    </button>
                  </div>
                </div>
              ))}
              {images.length === 0 && <div className="muted">Фотографий пока нет.</div>}
            </div>
          </div>
        )}
        <div className="form-actions">
          <button className="button button-secondary" type="button" onClick={onClose}>
            Отмена
          </button>
          <button className="button button-primary" type="submit" disabled={busy || categories.length === 0}>
            {busy ? "Сохраняем…" : product ? "Сохранить" : "Создать товар"}
          </button>
        </div>
      </form>
    </Modal>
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

function initialAttributeValues(
  fields: AttributeField[],
  attributes: Record<string, unknown>,
): Record<string, string | boolean> {
  const values: Record<string, string | boolean> = {};
  for (const field of fields) {
    const raw = attributes[field.key];
    if (field.type === "boolean") {
      values[field.key] = raw === true;
    } else {
      values[field.key] = raw === undefined || raw === null ? "" : String(raw);
    }
  }
  return values;
}

function extraAttributesOf(
  fields: AttributeField[],
  attributes: Record<string, unknown>,
): Record<string, unknown> {
  const keys = new Set(fields.map((field) => field.key));
  return Object.fromEntries(Object.entries(attributes).filter(([key]) => !keys.has(key)));
}

function collectAttributes(
  fields: AttributeField[],
  values: Record<string, string | boolean>,
  extra: Record<string, unknown>,
): Record<string, unknown> | string {
  const result: Record<string, unknown> = { ...extra };
  for (const field of fields) {
    const raw = values[field.key];
    if (field.type === "boolean") {
      result[field.key] = raw === true;
      continue;
    }
    const text = String(raw ?? "").trim();
    if (!text) {
      if (field.required) return `Заполните поле «${field.label}»`;
      continue;
    }
    if (field.type === "integer" || field.type === "number") {
      const number = Number(text.replace(",", "."));
      if (!Number.isFinite(number) || (field.type === "integer" && !Number.isInteger(number))) {
        return `Поле «${field.label}» должно быть ${field.type === "integer" ? "целым числом" : "числом"}`;
      }
      result[field.key] = number;
    } else {
      result[field.key] = text;
    }
  }
  return result;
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
