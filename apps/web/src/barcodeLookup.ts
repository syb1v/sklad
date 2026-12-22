import { ApiError, api, type SearchProductResult } from "./api";
import { normalizeBarcode } from "./barcode";

export async function resolveBarcodeProduct(
  code: string,
  warehouseId?: string,
): Promise<SearchProductResult | null> {
  const clean = normalizeBarcode(code);
  if (!clean) return null;
  const params = new URLSearchParams();
  if (warehouseId) params.set("warehouse_id", warehouseId);
  const suffix = params.toString() ? `?${params}` : "";
  try {
    return await api<SearchProductResult>(`/barcodes/${encodeURIComponent(clean)}${suffix}`);
  } catch (error) {
    if (!(error instanceof ApiError) || error.status !== 404) throw error;
  }

  const searchParams = new URLSearchParams({ q: clean, limit: "8" });
  if (warehouseId) searchParams.set("warehouse_id", warehouseId);
  const matches = await api<SearchProductResult[]>(`/products/search?${searchParams}`);
  const needle = clean.toLocaleLowerCase("ru");
  return (
    matches.find(
      (item) =>
        item.article.toLocaleLowerCase("ru") === needle ||
        item.barcodes.some(
          (barcode) => normalizeBarcode(barcode).toLocaleLowerCase("ru") === needle,
        ),
    ) ?? null
  );
}
