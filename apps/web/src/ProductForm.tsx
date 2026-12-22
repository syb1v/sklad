import { useState, type FormEvent } from "react";
import {
  api,
  errorText,
  type AttributeField,
  type Brand,
  type Category,
  type Product,
  type ProductImage,
} from "./api";
import { AuthImage, ErrorBanner, Icon, Modal } from "./components";

export function ProductForm({
  product,
  categories,
  brands,
  initialBarcode = "",
  onClose,
  onSaved,
}: {
  product: Product | null;
  categories: Category[];
  brands: Brand[];
  initialBarcode?: string;
  onClose: () => void;
  onSaved: (product: Product) => void;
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
  const [barcodes, setBarcodes] = useState(product?.barcodes.join("\n") ?? initialBarcode);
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
      let saved: Product;
      if (product) {
        saved = await api<Product>(`/products/${product.id}`, {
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
        saved = await api<Product>("/products", {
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
      onSaved(saved);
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
            <span>Штрихкоды {product ? "(не редактируются при изменении)" : "(по одному в строке)"}</span>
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
