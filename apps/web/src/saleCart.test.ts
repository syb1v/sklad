import { describe, expect, it } from "vitest";
import type { Product } from "./api";
import { addProductToCart, applyCartAvailability, changeCartQty, type CartLine } from "./saleCart";

const product: Product = {
  id: "p-1",
  article: "03154",
  category_id: "c-1",
  category_name: "Стабилизаторы",
  brand_id: null,
  brand_name: null,
  name: "Stone Gray",
  model: "Flow Pro",
  attributes: {},
  retail_price: "100.00",
  barcodes: ["4600000000017"],
  created_at: "2026-12-22T00:00:00Z",
  updated_at: "2026-12-22T00:00:00Z",
  row_version: 1,
};

describe("sale cart stock consistency", () => {
  it("does not add a product with zero available stock", () => {
    const result = addProductToCart([], product, 0);
    expect(result.added).toBe(false);
    expect(result.lines).toEqual([]);
    expect(result.message).toContain("нет в наличии");
  });

  it("limits repeated additions to the available quantity", () => {
    const first = addProductToCart([], product, 1);
    expect(first.added).toBe(true);
    expect(first.lines[0].qty).toBe(1);
    const second = addProductToCart(first.lines, product, 1);
    expect(second.added).toBe(false);
    expect(second.lines[0].qty).toBe(1);
    expect(second.message).toContain("доступно только 1 шт.");
  });

  it("clamps plus and removes lines on minus", () => {
    const lines: CartLine[] = [{ product, qty: 2, availableQty: 3 }];
    expect(changeCartQty(lines, product.id, 1)[0].qty).toBe(3);
    expect(changeCartQty(lines, product.id, 5)[0].qty).toBe(3);
    expect(changeCartQty([{ product, qty: 1, availableQty: 1 }], product.id, -1)).toEqual([]);
  });

  it("reduces and removes lines after availability refresh", () => {
    const lines: CartLine[] = [
      { product, qty: 3, availableQty: 3 },
      { product: { ...product, id: "p-2", article: "04552" }, qty: 2, availableQty: 5 },
    ];
    const reduced = applyCartAvailability(lines, new Map([["p-1", 1], ["p-2", 2]]));
    expect(reduced.adjusted).toBe(true);
    expect(reduced.lines.map((line) => line.qty)).toEqual([1, 2]);

    const removed = applyCartAvailability(lines, new Map([["p-1", 0]]));
    expect(removed.adjusted).toBe(true);
    expect(removed.lines.map((line) => line.product.id)).toEqual(["p-2"]);
  });
});
