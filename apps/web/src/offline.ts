import { invoke } from "@tauri-apps/api/core";
import {
  ApiError,
  api,
  isDesktopRuntime,
  newIdempotencyKey,
  type Order,
  type OutboxResult,
  type Page,
  type Product,
  type SearchProductResult,
  type StockBalance,
  type StockDocument,
  type Warehouse,
} from "./api";

const DB_NAME = "sklad-offline";
const DB_VERSION = 1;
const EVENT_NAME = "sklad-offline-changed";

export interface OfflineSnapshot {
  products: Product[];
  warehouses: Warehouse[];
  balances: StockBalance[];
  reservedOrders: Order[];
  savedAt: string;
}

export type OfflineKind = "sale" | "order_fulfill" | "writeoff";

export interface OutboxOp {
  id: string;
  sequence: number;
  kind: OfflineKind;
  occurred_at: string;
  payload: Record<string, unknown>;
  status: "pending" | "rejected";
  error_code?: string;
  error_detail?: string;
}

let dbPromise: Promise<IDBDatabase> | null = null;

function openDb(): Promise<IDBDatabase> {
  if (!("indexedDB" in globalThis)) {
    return Promise.reject(new Error("IndexedDB недоступен"));
  }
  if (!dbPromise) {
    dbPromise = new Promise((resolve, reject) => {
      const request = indexedDB.open(DB_NAME, DB_VERSION);
      request.onupgradeneeded = () => {
        const db = request.result;
        if (!db.objectStoreNames.contains("kv")) db.createObjectStore("kv");
        if (!db.objectStoreNames.contains("outbox")) {
          db.createObjectStore("outbox", { keyPath: "id" });
        }
      };
      request.onsuccess = () => resolve(request.result);
      request.onerror = () => reject(request.error ?? new Error("IndexedDB"));
    });
  }
  return dbPromise;
}

function requestResult<T>(request: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error ?? new Error("IndexedDB request"));
  });
}

function txDone(tx: IDBTransaction): Promise<void> {
  return new Promise((resolve, reject) => {
    tx.oncomplete = () => resolve();
    tx.onerror = () => reject(tx.error ?? new Error("IndexedDB transaction"));
    tx.onabort = () => reject(tx.error ?? new Error("IndexedDB aborted"));
  });
}

export function notifyOfflineChanged(): void {
  if (typeof window !== "undefined") {
    window.dispatchEvent(new Event(EVENT_NAME));
  }
}

export function onOfflineChanged(listener: () => void): () => void {
  if (typeof window === "undefined") return () => {};
  const wrapped = () => listener();
  window.addEventListener(EVENT_NAME, wrapped);
  return () => window.removeEventListener(EVENT_NAME, wrapped);
}

async function putKv(key: string, value: unknown): Promise<void> {
  const db = await openDb();
  const tx = db.transaction("kv", "readwrite");
  tx.objectStore("kv").put(value, key);
  await txDone(tx);
}

async function getKv<T>(key: string): Promise<T | undefined> {
  const db = await openDb();
  const tx = db.transaction("kv", "readonly");
  return requestResult(tx.objectStore("kv").get(key)) as Promise<T | undefined>;
}

async function fetchAllPages<T>(path: string): Promise<T[]> {
  const items: T[] = [];
  let cursor: string | null = null;
  do {
    const separator = path.includes("?") ? "&" : "?";
    const params = new URLSearchParams({ limit: "200" });
    if (cursor) params.set("cursor", cursor);
    const page = await api<Page<T>>(`${path}${separator}${params}`);
    items.push(...page.items);
    cursor = page.next_cursor;
  } while (cursor);
  return items;
}

export async function cacheOfflineSnapshot(): Promise<OfflineSnapshot | null> {
  try {
    const [products, warehouses, balances, reservedOrders] = await Promise.all([
      fetchAllPages<Product>("/products?include_images=true"),
      api<Warehouse[]>("/warehouses"),
      fetchAllPages<StockBalance>("/stock/balances"),
      fetchAllPages<Order>("/orders?status=reserved"),
    ]);
    const snapshot: OfflineSnapshot = {
      products,
      warehouses,
      balances,
      reservedOrders,
      savedAt: new Date().toISOString(),
    };
    if (isDesktopRuntime()) {
      await invoke("offline_snapshot_put", { snapshot });
    } else {
      await putKv("snapshot", snapshot);
    }
    return snapshot;
  } catch {
    return null;
  }
}

export async function getOfflineSnapshot(): Promise<OfflineSnapshot | null> {
  try {
    if (isDesktopRuntime()) {
      return await invoke<OfflineSnapshot | null>("offline_snapshot_get");
    }
    return (await getKv<OfflineSnapshot>("snapshot")) ?? null;
  } catch {
    return null;
  }
}

export function isNetworkError(error: unknown): boolean {
  return error instanceof ApiError && error.status === 0;
}

function normalize(value: string): string {
  return value.trim().toLowerCase();
}

export async function offlineSearch(
  query: string,
  warehouseId: string | undefined,
  limit = 8,
): Promise<SearchProductResult[]> {
  const snapshot = await getOfflineSnapshot();
  if (!snapshot) return [];
  const needle = normalize(query);
  if (!needle) return [];
  const ranked = snapshot.products
    .map((product) => {
      const article = normalize(product.article);
      const name = normalize(product.name);
      const model = normalize(product.model);
      const barcode = product.barcodes.some((code) => normalize(code) === needle);
      let rank = 99;
      if (article === needle) rank = 0;
      else if (barcode) rank = 1;
      else if (name === needle) rank = 2;
      else if (article.startsWith(needle)) rank = 3;
      else if (name.startsWith(needle)) rank = 4;
      else if (name.includes(needle) || model.includes(needle)) rank = 5;
      return { product, rank };
    })
    .filter((item) => item.rank < 99)
    .sort((left, right) => left.rank - right.rank || left.product.name.localeCompare(right.product.name))
    .slice(0, limit);
  return ranked.map(({ product }) => {
    let available: number | null = null;
    if (warehouseId) {
      available =
        snapshot.balances.find(
          (row) => row.product_id === product.id && row.warehouse_id === warehouseId,
        )?.available_qty ?? 0;
    }
    return { ...product, available_qty: available };
  });
}

export async function offlineBarcodeLookup(
  code: string,
  warehouseId: string,
): Promise<SearchProductResult | null> {
  const snapshot = await getOfflineSnapshot();
  if (!snapshot) return null;
  const needle = normalize(code);
  if (!needle) return null;
  const product = snapshot.products.find((item) =>
    item.barcodes.some((barcode) => normalize(barcode) === needle),
  );
  if (!product) return null;
  const available_qty =
    snapshot.balances.find(
      (row) => row.product_id === product.id && row.warehouse_id === warehouseId,
    )?.available_qty ?? 0;
  return { ...product, available_qty };
}

export async function getCachedCatalog(): Promise<{
  products: Product[];
  warehouses: Warehouse[];
  reservedOrders: Order[];
}> {
  const snapshot = await getOfflineSnapshot();
  return {
    products: snapshot?.products ?? [],
    warehouses: (snapshot?.warehouses ?? []).filter((warehouse) => warehouse.is_active),
    reservedOrders: snapshot?.reservedOrders ?? [],
  };
}

async function nextSequence(): Promise<number> {
  if (isDesktopRuntime()) {
    return invoke<number>("offline_next_sequence");
  }
  const key = "sklad_offline_sequence";
  const current = Number.parseInt(localStorage.getItem(key) ?? "0", 10) || 0;
  const next = current + 1;
  localStorage.setItem(key, String(next));
  return next;
}

async function deviceId(): Promise<string> {
  if (isDesktopRuntime()) {
    return invoke<string>("offline_device_id");
  }
  const key = "sklad_offline_device";
  let value = localStorage.getItem(key);
  if (!value) {
    value = newIdempotencyKey();
    localStorage.setItem(key, value);
  }
  return value;
}

export async function enqueueOffline(
  kind: OfflineKind,
  payload: Record<string, unknown>,
): Promise<OutboxOp> {
  const op: OutboxOp = {
    id: newIdempotencyKey(),
    sequence: await nextSequence(),
    kind,
    occurred_at: new Date().toISOString(),
    payload,
    status: "pending",
  };
  if (isDesktopRuntime()) {
    await invoke("offline_outbox_put", { op });
  } else {
    const db = await openDb();
    const tx = db.transaction("outbox", "readwrite");
    tx.objectStore("outbox").put(op);
    await txDone(tx);
  }
  notifyOfflineChanged();
  return op;
}

export async function listOutbox(): Promise<OutboxOp[]> {
  try {
    let all: OutboxOp[];
    if (isDesktopRuntime()) {
      all = await invoke<OutboxOp[]>("offline_outbox_list");
    } else {
      const db = await openDb();
      const tx = db.transaction("outbox", "readonly");
      all = (await requestResult(tx.objectStore("outbox").getAll())) as OutboxOp[];
    }
    return all.sort((left, right) => left.sequence - right.sequence);
  } catch {
    return [];
  }
}

export async function discardOfflineOp(id: string): Promise<void> {
  if (isDesktopRuntime()) {
    await invoke("offline_outbox_delete", { id });
  } else {
    const db = await openDb();
    const tx = db.transaction("outbox", "readwrite");
    tx.objectStore("outbox").delete(id);
    await txDone(tx);
  }
  notifyOfflineChanged();
}

export async function syncOfflineOutbox(): Promise<{
  applied: number;
  rejected: number;
  pending: number;
}> {
  if (typeof navigator !== "undefined" && !navigator.onLine) {
    return { applied: 0, rejected: 0, pending: (await listOutbox()).length };
  }
  const ops = (await listOutbox()).filter((op) => op.status === "pending");
  if (ops.length === 0) {
    return { applied: 0, rejected: 0, pending: 0 };
  }
  let applied = 0;
  let rejected = 0;
  let remaining = 0;
  for (let offset = 0; offset < ops.length; offset += 100) {
    const batch = ops.slice(offset, offset + 100);
    try {
      const response = await api<OutboxResult>("/offline/sync", {
        body: {
          device_id: await deviceId(),
          device_kind: isDesktopRuntime() ? "tauri" : "pwa",
          label: isDesktopRuntime() ? "SKLAD Desktop" : "SKLAD PWA",
          ops: batch.map((op) => ({
            client_op_id: op.id,
            sequence: op.sequence,
            kind: op.kind,
            occurred_at: op.occurred_at,
            payload: op.payload,
          })),
        },
      });
      const byId = new Map(response.results.map((result) => [result.client_op_id, result]));
      const desktop = isDesktopRuntime();
      const db = desktop ? null : await openDb();
      const tx = db ? db.transaction("outbox", "readwrite") : null;
      const store = tx ? tx.objectStore("outbox") : null;
      for (const op of batch) {
        const result = byId.get(op.id);
        if (!result) {
          remaining += 1;
          continue;
        }
        if (result.status === "applied" || result.status === "duplicate") {
          if (desktop) await invoke("offline_outbox_delete", { id: op.id });
          else store?.delete(op.id);
          applied += 1;
        } else {
          const rejectedOp: OutboxOp = {
            ...op,
            status: "rejected",
            error_code: result.error_code ?? "rejected",
            error_detail: result.error_detail ?? "Не удалось отправить операцию",
          };
          if (desktop) await invoke("offline_outbox_put", { op: rejectedOp });
          else store?.put(rejectedOp);
          rejected += 1;
        }
      }
      if (tx) await txDone(tx);
    } catch {
      remaining += batch.length;
    }
  }
  notifyOfflineChanged();
  return { applied, rejected, pending: remaining };
}

export async function offlinePendingCount(): Promise<{
  pending: number;
  rejected: number;
}> {
  const ops = await listOutbox();
  return {
    pending: ops.filter((op) => op.status === "pending").length,
    rejected: ops.filter((op) => op.status === "rejected").length,
  };
}

export function clearOfflineUser(): void {
  localStorage.removeItem("sklad_offline_user");
}

export function saveOfflineUser(user: unknown): void {
  localStorage.setItem("sklad_offline_user", JSON.stringify(user));
}

export function readOfflineUser<T>(): T | null {
  try {
    const raw = localStorage.getItem("sklad_offline_user");
    return raw ? (JSON.parse(raw) as T) : null;
  } catch {
    return null;
  }
}

export { deviceId };

export type { StockDocument };
