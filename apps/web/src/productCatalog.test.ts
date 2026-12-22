import { describe, expect, it } from "vitest";
import type { Product, StockBalance } from "./api";
import { buildCatalogRows, filterCatalogRows, sortCatalogRows, summarizeCatalogRows } from "./productCatalog";

function product(overrides: Partial<Product> & { id: string; article: string }): Product {
  return {
    category_id: "c1",
    category_name: "Аксессуары",
    brand_id: "b1",
    brand_name: "Apple",
    name: "Товар",
    model: "Model",
    attributes: {},
    retail_price: "100.00",
    purchase_price: "50.00",
    barcodes: [],
    created_at: "2026-12-22T00:00:00Z",
    updated_at: "2026-12-22T00:00:00Z",
    row_version: 1,
    ...overrides,
  };
}

function balance(product_id: string, warehouse_id: string, on_hand_qty: number, available_qty: number, order_qty = 0): StockBalance {
  return {
    product_id,
    article: "A",
    model: "M",
    category_name: "Аксессуары",
    brand_name: "Apple",
    warehouse_id,
    warehouse_name: "Склад",
    on_hand_qty,
    available_qty,
    register_qty: 0,
    order_qty,
    retail_price: "100.00",
  };
}

const products = [
  product({ id: "1", article: "04652", name: "Чехол", model: "Case", retail_price: "1500.00" }),
  product({ id: "2", article: "03412", name: "Штатив", model: "Flow", brand_id: "b2", brand_name: "Insta360", category_id: "c2", category_name: "Стабилизаторы", retail_price: "500.00", barcodes: ["4600000000017"] }),
  product({ id: "3", article: "01827", name: "iPhone", model: "6s", retail_price: "5490.00" }),
];
const balances = [
  balance("1", "w1", 2, 1, 1),
  balance("2", "w1", 0, 0),
  balance("2", "w2", 4, 4),
];

describe("catalog filters, sorting and summary", () => {
  it("aggregates balances by product for a warehouse and all warehouses", () => {
    const main = buildCatalogRows(products, balances, "w1");
    expect(main.find((row) => row.product.id === "2")).toMatchObject({ onHand: 0, available: 0 });
    const all = buildCatalogRows(products, balances, "all");
    expect(all.find((row) => row.product.id === "2")).toMatchObject({ onHand: 4, available: 4 });
  });

  it("filters by search, category, brand and stock presence", () => {
    const rows = buildCatalogRows(products, balances, "w1");
    expect(filterCatalogRows(rows, { search: "4600000000017", categoryId: "", brandId: "", stock: "all" }).map((r) => r.product.id)).toEqual(["2"]);
    expect(filterCatalogRows(rows, { search: "", categoryId: "c1", brandId: "", stock: "all" }).map((r) => r.product.id)).toEqual(["1", "3"]);
    expect(filterCatalogRows(rows, { search: "", categoryId: "", brandId: "", stock: "in" }).map((r) => r.product.id)).toEqual(["1"]);
    expect(filterCatalogRows(rows, { search: "", categoryId: "", brandId: "b2", stock: "all" }).map((r) => r.product.id)).toEqual(["2"]);
  });

  it("sorts by article and retail price in both directions", () => {
    const rows = buildCatalogRows(products, balances, "all");
    expect(sortCatalogRows(rows, "article", "asc").map((r) => r.product.article)).toEqual(["01827", "03412", "04652"]);
    expect(sortCatalogRows(rows, "retail", "desc").map((r) => r.product.id)).toEqual(["3", "1", "2"]);
  });

  it("summarizes visible rows", () => {
    const rows = buildCatalogRows(products, balances, "all");
    expect(summarizeCatalogRows(rows)).toEqual({ positions: 3, onHand: 6, available: 5, orders: 1 });
  });
});
