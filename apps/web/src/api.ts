export type Role = "admin" | "manager" | "cashier" | "storekeeper";

export interface User {
  id: string;
  login: string;
  role: Role;
  is_active: boolean;
  created_at: string;
  row_version: number;
}

export interface AttributeField {
  key: string;
  label: string;
  type: "text" | "textarea" | "integer" | "number" | "boolean" | "choice";
  required: boolean;
  options: string[];
}

export interface Category {
  id: string;
  name: string;
  attribute_schema: Record<string, unknown>;
  attribute_fields: AttributeField[];
  created_at: string;
  updated_at: string;
  row_version: number;
}

export interface Brand {
  id: string;
  name: string;
  created_at: string;
  updated_at: string;
  row_version: number;
}

export interface Product {
  id: string;
  article: string;
  category_id: string;
  category_name: string;
  brand_id: string | null;
  brand_name: string | null;
  name: string;
  model: string;
  attributes: Record<string, unknown>;
  purchase_price?: string;
  retail_price: string;
  barcodes: string[];
  images?: ProductImage[];
  created_at: string;
  updated_at: string;
  row_version: number;
}

export interface ProductImage {
  id: string;
  product_id: string;
  position: number;
  mime: string;
  bytes: number;
  width: number;
  height: number;
  created_at: string;
}

export interface SearchProductResult extends Product {
  available_qty: number | null;
}

export interface TransferLine {
  line_no: number;
  product_id: string;
  article: string;
  name: string;
  model: string;
  qty: number;
}

export interface TransferView {
  id: string;
  from_warehouse_id: string;
  from_warehouse_name: string;
  to_warehouse_id: string;
  to_warehouse_name: string;
  comment: string | null;
  created_at: string;
  lines: TransferLine[];
  total_qty: number;
}

export interface OrderLine {
  line_no: number;
  product_id: string;
  article: string;
  name: string;
  model: string;
  qty: number;
  unit_price: string;
  line_total: string;
}

export interface Order {
  id: string;
  external_ref: string | null;
  warehouse_id: string;
  status: "reserved" | "fulfilled" | "cancelled";
  comment: string | null;
  payment_method: string | null;
  payment_note: string | null;
  created_at: string;
  updated_at: string;
  row_version: number;
  lines: OrderLine[];
  total: string;
}

export interface ApiToken {
  id: string;
  name: string;
  prefix: string;
  scopes: string[];
  created_at: string;
  expires_at: string | null;
  revoked_at: string | null;
  last_used_at: string | null;
}

export interface OfflineSyncItemResult {
  client_op_id: string;
  sequence: number;
  status: "applied" | "duplicate" | "rejected";
  document_id: string | null;
  error_code: string | null;
  error_detail: string | null;
}

export interface OutboxResult {
  results: OfflineSyncItemResult[];
}

export interface Warehouse {
  id: string;
  code: string;
  name: string;
  is_active: boolean;
  created_at: string;
  updated_at: string;
  row_version: number;
}

export interface Register {
  id: string;
  warehouse_id: string;
  name: string;
  is_active: boolean;
  location_id: string;
  created_at: string;
  updated_at: string;
  row_version: number;
}

export interface StockBalance {
  product_id: string;
  article: string;
  model: string;
  category_name: string;
  brand_name: string | null;
  warehouse_id: string;
  warehouse_name: string;
  on_hand_qty: number;
  available_qty: number;
  register_qty: number;
  order_qty: number;
  purchase_price?: string;
  retail_price: string;
}

export interface DocumentLine {
  line_no: number;
  product_id: string;
  article: string;
  model: string;
  qty: number;
  unit_price?: string;
  line_total?: string;
}

export interface StockDocument {
  id: string;
  kind: "receipt" | "sale" | "writeoff";
  warehouse_id: string;
  register_id: string | null;
  source: string;
  offline: boolean;
  order_id?: string;
  payment_method?: string;
  payment_note?: string;
  created_by_user_id?: string;
  occurred_at: string;
  created_at: string;
  lines: DocumentLine[];
  total: string;
}

export interface Movement {
  id: number;
  document_id: string;
  document_kind: string;
  source: string;
  warehouse_id: string;
  product_id: string;
  article: string;
  model: string;
  qty_delta: number;
  from_kind: string | null;
  to_kind: string | null;
  created_at: string;
}

export interface Page<T> {
  items: T[];
  next_cursor: string | null;
}

export interface Me {
  id: string;
  login: string;
  role: Role;
}

export interface LoginResponse {
  user: User;
  csrf_token: string;
  expires_at: string;
  token?: string;
}

export interface FieldError {
  field: string;
  message: string;
}

export class ApiError extends Error {
  status: number;
  code: string;
  detail: string;
  fields: FieldError[];

  constructor(status: number, code: string, detail: string, fields: FieldError[] = []) {
    super(detail);
    this.name = "ApiError";
    this.status = status;
    this.code = code;
    this.detail = detail;
    this.fields = fields;
  }
}

const CSRF_KEY = "sklad_csrf";
const DESKTOP_TOKEN_KEY = "sklad_desktop_token";
let memoryCsrf = sessionStorage.getItem(CSRF_KEY) ?? "";

export function isDesktopRuntime(): boolean {
  if (typeof window === "undefined") return false;
  const w = window as unknown as Record<string, unknown>;
  return "__TAURI_INTERNALS__" in w || "__TAURI__" in w;
}

export function apiBaseUrl(): string {
  if (!isDesktopRuntime()) return "/api/v1";
  try {
    return localStorage.getItem("sklad_api_base") || "http://127.0.0.1:18090/api/v1";
  } catch {
    return "http://127.0.0.1:18090/api/v1";
  }
}

export function apiUrl(path: string): string {
  return `${apiBaseUrl()}${path.startsWith("/") ? path : `/${path}`}`;
}

export function getCsrfToken(): string {
  return memoryCsrf;
}

export function setCsrfToken(token: string): void {
  memoryCsrf = token;
  if (token) {
    sessionStorage.setItem(CSRF_KEY, token);
  } else {
    sessionStorage.removeItem(CSRF_KEY);
  }
}

export function getDesktopToken(): string {
  try {
    return localStorage.getItem(DESKTOP_TOKEN_KEY) ?? "";
  } catch {
    return "";
  }
}

export function setDesktopToken(token: string): void {
  try {
    if (token) localStorage.setItem(DESKTOP_TOKEN_KEY, token);
    else localStorage.removeItem(DESKTOP_TOKEN_KEY);
  } catch {
    // localStorage may be unavailable
  }
}

export function newIdempotencyKey(): string {
  if (typeof crypto.randomUUID === "function") {
    return crypto.randomUUID();
  }
  const bytes = new Uint8Array(16);
  crypto.getRandomValues(bytes);
  bytes[6] = (bytes[6] & 0x0f) | 0x40;
  bytes[8] = (bytes[8] & 0x3f) | 0x80;
  const hex = Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
  return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`;
}

interface RequestOptions {
  method?: string;
  body?: unknown;
  idempotencyKey?: string;
  desktop?: boolean;
}

export async function api<T>(path: string, options: RequestOptions = {}): Promise<T> {
  const method = options.method ?? (options.body === undefined ? "GET" : "POST");
  const headers = new Headers();
  const isForm = typeof FormData !== "undefined" && options.body instanceof FormData;
  if (options.body !== undefined && !isForm) {
    headers.set("Content-Type", "application/json");
  }
  if (method !== "GET" && method !== "HEAD") {
    const csrf = getCsrfToken();
    if (csrf) headers.set("X-CSRF-Token", csrf);
  }
  if (options.idempotencyKey) headers.set("Idempotency-Key", options.idempotencyKey);
  if (options.desktop) headers.set("X-Client", "desktop");
  const desktop = isDesktopRuntime();
  const desktopToken = getDesktopToken();
  if (desktop && desktopToken) headers.set("Authorization", `Bearer ${desktopToken}`);

  let response: Response;
  try {
    response = await fetch(apiUrl(path), {
      method,
      headers,
      credentials: desktop ? "omit" : "include",
      body:
        options.body === undefined
          ? undefined
          : isForm
            ? (options.body as FormData)
            : JSON.stringify(options.body),
    });
  } catch {
    throw new ApiError(0, "network_error", "Сервер недоступен. Проверьте подключение.");
  }

  if (response.status === 204) {
    return undefined as T;
  }
  const text = await response.text();
  let payload: unknown = null;
  try {
    payload = text ? JSON.parse(text) : null;
  } catch {
    payload = null;
  }
  if (!response.ok) {
    const problem = (payload ?? {}) as {
      code?: string;
      detail?: string;
      errors?: FieldError[];
    };
    if (response.status >= 500 && !problem.code) {
      throw new ApiError(0, "network_error", "Сервер недоступен. Проверьте подключение.");
    }
    throw new ApiError(
      response.status,
      problem.code ?? "error",
      problem.detail ?? `Ошибка запроса (${response.status})`,
      problem.errors ?? [],
    );
  }
  return payload as T;
}

export async function fetchImageBlob(imageId: string): Promise<Blob> {
  const headers = new Headers();
  if (isDesktopRuntime()) {
    const token = getDesktopToken();
    if (token) headers.set("Authorization", `Bearer ${token}`);
  }
  const response = await fetch(apiUrl(`/product-images/${imageId}`), {
    headers,
    credentials: isDesktopRuntime() ? "omit" : "include",
  });
  if (!response.ok) throw new Error(`image ${response.status}`);
  return response.blob();
}

export async function fetchAllPages<T>(path: string, pageSize = 200): Promise<T[]> {
  const items: T[] = [];
  let cursor: string | null = null;
  do {
    const separator = path.includes("?") ? "&" : "?";
    const params = new URLSearchParams({ limit: String(pageSize) });
    if (cursor) params.set("cursor", cursor);
    const page = await api<Page<T>>(`${path}${separator}${params}`);
    items.push(...page.items);
    cursor = page.next_cursor;
  } while (cursor);
  return items;
}

export function errorText(error: unknown): string {
  if (error instanceof ApiError) {
    if (error.fields.length > 0) {
      return error.fields.map((field) => `${field.field}: ${field.message}`).join("; ");
    }
    return error.detail || error.message;
  }
  if (error instanceof Error) return error.message;
  return "Неизвестная ошибка";
}

export function formatMoney(value: string | undefined | null): string {
  if (value === undefined || value === null) return "—";
  if (!/^-?\d+(\.\d+)?$/.test(value)) return value;
  const negative = value.startsWith("-");
  const [wholeRaw, fractionRaw = ""] = (negative ? value.slice(1) : value).split(".");
  const whole = wholeRaw.replace(/^0+(?=\d)/, "").replace(/\B(?=(\d{3})+(?!\d))/g, "\u00a0");
  const fraction = fractionRaw.padEnd(2, "0").slice(0, 2);
  return `${negative ? "−" : ""}${whole},${fraction}`;
}

export function moneyToCents(value: string): bigint {
  if (!/^-?\d+(\.\d{0,2})?$/.test(value)) return 0n;
  const negative = value.startsWith("-");
  const [wholeRaw, fractionRaw = ""] = (negative ? value.slice(1) : value).split(".");
  const cents = BigInt(wholeRaw || "0") * 100n + BigInt(fractionRaw.padEnd(2, "0").slice(0, 2));
  return negative ? -cents : cents;
}

export function formatCents(cents: bigint): string {
  const negative = cents < 0n;
  const abs = negative ? -cents : cents;
  const whole = abs / 100n;
  const fraction = (abs % 100n).toString().padStart(2, "0");
  const grouped = whole.toString().replace(/\B(?=(\d{3})+(?!\d))/g, "\u00a0");
  return `${negative ? "−" : ""}${grouped},${fraction}`;
}

export function formatDateTime(value: string): string {
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return value;
  return new Intl.DateTimeFormat("ru-RU", {
    day: "2-digit",
    month: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
  }).format(date);
}

export function roleLabel(role: Role): string {
  switch (role) {
    case "admin":
      return "Администратор";
    case "manager":
      return "Менеджер";
    case "cashier":
      return "Кассир";
    case "storekeeper":
      return "Кладовщик";
  }
}

export function documentLabel(kind: string): string {
  switch (kind) {
    case "receipt":
      return "Приход";
    case "sale":
      return "Продажа";
    case "writeoff":
      return "Списание";
    default:
      return kind;
  }
}
