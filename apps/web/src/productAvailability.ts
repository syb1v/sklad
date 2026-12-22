import { api, type SearchProductResult } from "./api";

export async function fetchProductAvailability(
  productId: string,
  warehouseId: string,
): Promise<number | null> {
  try {
    const params = new URLSearchParams({ warehouse_id: warehouseId });
    const product = await api<SearchProductResult>(`/products/${productId}?${params}`);
    return product.available_qty ?? 0;
  } catch {
    return null;
  }
}
