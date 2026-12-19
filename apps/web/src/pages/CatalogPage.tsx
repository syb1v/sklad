import { useCallback, useEffect, useMemo, useState, type FormEvent } from "react";
import type { ColumnDef, StockFeatures } from "@tanstack/react-table";
import {
  api,
  errorText,
  formatMoney,
  type Brand,
  type Category,
  type Me,
  type Page,
  type Product,
  type ProductImage,
} from "../api";
import { DataTable, ErrorBanner, Icon, Modal, Notice } from "../components";

export function CatalogPage({ user }: { user: Me }) {
  const canWrite = user.role !== "cashier";
  const [products, setProducts] = useState<Product[]>([]);
  const [categories, setCategories] = useState<Category[]>([]);
  const [brands, setBrands] = useState<Brand[]>([]);
  const [search, setSearch] = useState("");
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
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
              <img
                className="thumb"
                src={`/api/v1/product-images/${row.original.images[0].id}`}
                alt=""
              />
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
      <Notice message={notice} />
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
            setNotice(editing === "new" ? "Товар создан" : "Товар обновлён");
            void loadProducts(search);
          }}
        />
      )}

      {meta === "categories" && (
        <MetaModal
          type="categories"
          categories={categories}
          brands={brands}
          onClose={() => setMeta(null)}
          onChanged={() => void loadProducts(search)}
        />
      )}
      {meta === "brands" && (
        <MetaModal
          type="brands"
          categories={categories}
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
  const [attributes, setAttributes] = useState(
    JSON.stringify(product?.attributes ?? {}, null, 2),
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

  async function submit(event: FormEvent) {
    event.preventDefault();
    setError(null);
    let parsedAttributes: Record<string, unknown>;
    try {
      const parsed: unknown = JSON.parse(attributes || "{}");
      if (parsed === null || typeof parsed !== "object" || Array.isArray(parsed)) {
        throw new Error("ожидается JSON-объект");
      }
      parsedAttributes = parsed as Record<string, unknown>;
    } catch (err) {
      setError(`Атрибуты: ${err instanceof Error ? err.message : "некорректный JSON"}`);
      return;
    }
    if (!categoryId) {
      setError("Сначала создайте категорию");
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
              onChange={(event) => setCategoryId(event.target.value)}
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
          <label className="field span-2">
            <span>Атрибуты категории (JSON)</span>
            <textarea
              className="textarea"
              value={attributes}
              onChange={(event) => setAttributes(event.target.value)}
              spellCheck={false}
            />
          </label>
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
                  <img src={`/api/v1/product-images/${image.id}`} alt="" />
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

function MetaModal({
  type,
  categories,
  brands,
  onClose,
  onChanged,
}: {
  type: "categories" | "brands";
  categories: Category[];
  brands: Brand[];
  onClose: () => void;
  onChanged: () => void;
}) {
  const isCategories = type === "categories";
  const [name, setName] = useState("");
  const [schema, setSchema] = useState("{}");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  async function submit(event: FormEvent) {
    event.preventDefault();
    setError(null);
    setBusy(true);
    try {
      if (isCategories) {
        let parsed: unknown;
        try {
          parsed = JSON.parse(schema || "{}");
        } catch {
          throw new Error("Схема атрибутов должна быть корректным JSON");
        }
        await api<Category>("/categories", {
          body: { name, attribute_schema: parsed },
        });
      } else {
        await api<Brand>("/brands", { body: { name } });
      }
      setName("");
      setSchema("{}");
      onChanged();
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <Modal title={isCategories ? "Категории" : "Бренды"} onClose={onClose}>
      <ErrorBanner message={error} />
      <div className="stack" style={{ marginBottom: 20 }}>
        {(isCategories ? categories : brands).map((item) => (
          <div key={item.id} className="panel" style={{ padding: "9px 11px" }}>
            <strong>{item.name}</strong>
            {isCategories && "attribute_schema" in item && (
              <div className="cell-sub mono">{JSON.stringify(item.attribute_schema)}</div>
            )}
          </div>
        ))}
        {(isCategories ? categories : brands).length === 0 && (
          <div className="muted">Пока пусто.</div>
        )}
      </div>
      <form onSubmit={submit} className="stack">
        <label className="field">
          <span>Название</span>
          <input
            className="input"
            value={name}
            onChange={(event) => setName(event.target.value)}
            required
            autoFocus
          />
        </label>
        {isCategories && (
          <label className="field">
            <span>Схема атрибутов (JSON Schema, можно оставить {"{}"})</span>
            <textarea
              className="textarea"
              value={schema}
              onChange={(event) => setSchema(event.target.value)}
              spellCheck={false}
            />
          </label>
        )}
        <button className="button button-primary" type="submit" disabled={busy}>
          {busy ? "Сохраняем…" : isCategories ? "Добавить категорию" : "Добавить бренд"}
        </button>
      </form>
    </Modal>
  );
}
