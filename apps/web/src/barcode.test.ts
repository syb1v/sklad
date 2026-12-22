import { describe, expect, it } from "vitest";
import { decodeBarcode, normalizeBarcode } from "./barcode";

describe("barcode decoding", () => {
  it("trims scanner input and keeps leading zeros", () => {
    expect(normalizeBarcode("  0460000000017 \n")).toBe("0460000000017");
  });

  it("validates EAN-13 and UPC-A check digits", () => {
    expect(decodeBarcode("5901234123457")).toMatchObject({
      format: "ean13",
      validCheckDigit: true,
    });
    expect(decodeBarcode("5901234123458")).toMatchObject({
      format: "ean13",
      validCheckDigit: false,
    });
    expect(decodeBarcode("036000291452")).toMatchObject({
      format: "upc_a",
      validCheckDigit: true,
    });
  });

  it("recognizes EAN-8 and GTIN-14", () => {
    expect(decodeBarcode("96385074")).toMatchObject({ format: "ean8", validCheckDigit: true });
    expect(decodeBarcode("12345678901231")).toMatchObject({ format: "gtin14" });
  });

  it("treats Code128 and arbitrary labels as text", () => {
    expect(decodeBarcode("ART-001")).toMatchObject({
      normalized: "ART-001",
      format: "text",
      validCheckDigit: null,
    });
  });
});
