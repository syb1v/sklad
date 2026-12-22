export type BarcodeFormat = "ean13" | "upc_a" | "ean8" | "gtin14" | "text";

export interface DecodedBarcode {
  raw: string;
  normalized: string;
  format: BarcodeFormat;
  validCheckDigit: boolean | null;
}

export function normalizeBarcode(raw: string): string {
  return raw.trim();
}

function hasValidGtinCheckDigit(digits: string): boolean {
  let sum = 0;
  for (let index = 0; index < digits.length - 1; index += 1) {
    const digit = digits.charCodeAt(index) - 48;
    const distanceFromCheck = digits.length - 2 - index;
    sum += digit * (distanceFromCheck % 2 === 0 ? 3 : 1);
  }
  const expected = (10 - (sum % 10)) % 10;
  return expected === digits.charCodeAt(digits.length - 1) - 48;
}

export function decodeBarcode(raw: string): DecodedBarcode {
  const normalized = normalizeBarcode(raw);
  if (!/^\d+$/.test(normalized)) {
    return { raw, normalized, format: "text", validCheckDigit: null };
  }
  const formats: Partial<Record<number, BarcodeFormat>> = {
    8: "ean8",
    12: "upc_a",
    13: "ean13",
    14: "gtin14",
  };
  const format = formats[normalized.length];
  if (!format) {
    return { raw, normalized, format: "text", validCheckDigit: null };
  }
  return {
    raw,
    normalized,
    format,
    validCheckDigit: hasValidGtinCheckDigit(normalized),
  };
}
