import type { Product } from "./api";

export interface CartLine {
  product: Product;
  qty: number;
  availableQty: number;
}

export interface AddToCartResult {
  lines: CartLine[];
  added: boolean;
  message: string;
}

export interface AvailabilityRefreshResult {
  lines: CartLine[];
  adjusted: boolean;
}

function normalizeAvailable(value: number): number {
  if (!Number.isFinite(value)) return 0;
  return Math.max(0, Math.floor(value));
}

export function addProductToCart(
  lines: CartLine[],
  product: Product,
  availableQty: number,
): AddToCartResult {
  const available = normalizeAvailable(availableQty);
  if (available <= 0) {
    return {
      lines,
      added: false,
      message: `${product.article} · ${product.name}: нет в наличии на выбранном складе`,
    };
  }

  const existing = lines.find((line) => line.product.id === product.id);
  if (existing) {
    const nextQty = Math.min(existing.qty + 1, available);
    const nextLines = lines.map((line) =>
      line.product.id === product.id
        ? { ...line, product, qty: nextQty, availableQty: available }
        : line,
    );
    if (nextQty <= existing.qty) {
      return {
        lines: nextLines,
        added: false,
        message: `${product.article} · ${product.name}: доступно только ${available} шт.`,
      };
    }
    return {
      lines: nextLines,
      added: true,
      message: `${product.article} · ${product.name} — добавлен`,
    };
  }

  return {
    lines: [...lines, { product, qty: 1, availableQty: available }],
    added: true,
    message: `${product.article} · ${product.name} — добавлен`,
  };
}

export function changeCartQty(lines: CartLine[], productId: string, delta: number): CartLine[] {
  return lines
    .map((line) => {
      if (line.product.id !== productId) return line;
      const available = normalizeAvailable(line.availableQty);
      const qty = Math.max(0, Math.min(line.qty + delta, available));
      return { ...line, qty, availableQty: available };
    })
    .filter((line) => line.qty > 0);
}

export function applyCartAvailability(
  lines: CartLine[],
  availability: Map<string, number>,
): AvailabilityRefreshResult {
  let adjusted = false;
  const nextLines = lines
    .map((line) => {
      if (!availability.has(line.product.id)) return line;
      const available = normalizeAvailable(availability.get(line.product.id) ?? 0);
      const qty = Math.min(line.qty, available);
      if (qty !== line.qty) adjusted = true;
      return { ...line, qty, availableQty: available };
    })
    .filter((line) => {
      if (line.qty > 0) return true;
      adjusted = true;
      return false;
    });
  if (nextLines.length !== lines.length) adjusted = true;
  return { lines: nextLines, adjusted };
}
