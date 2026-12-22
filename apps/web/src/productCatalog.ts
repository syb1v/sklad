import type { Product, StockBalance } from "./api";

export type StockStatusFilter = "all" | "in" | "out";
export type CatalogSortKey =
  | "article"
  | "name"
  | "brand"
  | "category"
  | "retail"
  | "purchase"
  | "onHand"
  | "available"
  | "order";
export type SortDirection = "asc" | "desc";

export interface CatalogRow {
  product: Product;
  onHand: number;
  available: number;
  orderQty: number;
}

export interface CatalogFilters {
  search: string;
  categoryId: string;
  brandId: string;
  stock: StockStatusFilter;
}

function normalize(value: string): string {
  return value.trim().toLocaleLowerCase("ru");
}

function moneyCents(value: string | undefined): number {
  if (!value) return 0;
  const numeric = Number(value);
  return Number.isFinite(numeric) ? Math.round(numeric * 100) : 0;
}

export function buildCatalogRows(
  products: Product[],
  balances: StockBalance[],
  warehouseId: string,
): CatalogRow[] {
  const stockByProduct = new Map<string, { onHand: number; available: number; orderQty: number }>();
  for (const balance of balances) {
    if (warehouseId && warehouseId !== "all" && balance.warehouse_id !== warehouseId) continue;
    const current = stockByProduct.get(balance.product_id) ?? {
      onHand: 0,
      available: 0,
      orderQty: 0,
    };
    current.onHand += balance.on_hand_qty;
    current.available += balance.available_qty;
    current.orderQty += balance.order_qty;
    stockByProduct.set(balance.product_id, current);
  }
  return products.map((product) => {
    const stock = stockByProduct.get(product.id) ?? { onHand: 0, available: 0, orderQty: 0 };
    return { product, ...stock };
  });
}

export function filterCatalogRows(rows: CatalogRow[], filters: CatalogFilters): CatalogRow[] {
  const needle = normalize(filters.search);
  return rows.filter((row) => {
    const { product } = row;
    if (filters.categoryId && product.category_id !== filters.categoryId) return false;
    if (filters.brandId && product.brand_id !== filters.brandId) return false;
    if (filters.stock === "in" && row.onHand <= 0) return false;
    if (filters.stock === "out" && row.onHand > 0) return false;
    if (!needle) return true;
    const haystack = normalize(
      [
        product.article,
        product.name,
        product.model,
        product.brand_name ?? "",
        product.category_name,
        ...product.barcodes,
      ].join(" "),
    );
    return haystack.includes(needle);
  });
}

function stringValue(row: CatalogRow, key: CatalogSortKey): string {
  if (key === "article") return row.product.article;
  if (key === "name") return row.product.name || row.product.model;
  if (key === "brand") return row.product.brand_name ?? "";
  if (key === "category") return row.product.category_name;
  return "";
}

function numericValue(row: CatalogRow, key: CatalogSortKey): number {
  if (key === "retail") return moneyCents(row.product.retail_price);
  if (key === "purchase") return moneyCents(row.product.purchase_price);
  if (key === "onHand") return row.onHand;
  if (key === "available") return row.available;
  if (key === "order") return row.orderQty;
  return 0;
}

export function sortCatalogRows(
  rows: CatalogRow[],
  key: CatalogSortKey,
  direction: SortDirection,
): CatalogRow[] {
  const sign = direction === "asc" ? 1 : -1;
  const numeric = ["retail", "purchase", "onHand", "available", "order"].includes(key);
  return [...rows].sort((left, right) => {
    let difference: number;
    if (numeric) {
      difference = numericValue(left, key) - numericValue(right, key);
    } else {
      difference = stringValue(left, key).localeCompare(stringValue(right, key), "ru", {
        numeric: true,
        sensitivity: "base",
      });
    }
    if (difference === 0) {
      difference = left.product.article.localeCompare(right.product.article, "ru", {
        numeric: true,
        sensitivity: "base",
      });
    }
    return difference * sign;
  });
}

export function summarizeCatalogRows(rows: CatalogRow[]): {
  positions: number;
  onHand: number;
  available: number;
  orders: number;
} {
  return {
    positions: rows.length,
    onHand: rows.reduce((sum, row) => sum + row.onHand, 0),
    available: rows.reduce((sum, row) => sum + row.available, 0),
    orders: rows.reduce((sum, row) => sum + row.orderQty, 0),
  };
}
