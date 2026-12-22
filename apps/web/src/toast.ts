export type ToastTone = "success" | "error" | "info" | "warning";

export interface ToastItem {
  id: number;
  tone: ToastTone;
  message: string;
  duration: number;
}

export interface ToastOptions {
  duration?: number;
}

type Listener = () => void;

let queue: ToastItem[] = [];
let nextId = 1;
const listeners = new Set<Listener>();

function emit(): void {
  for (const listener of listeners) listener();
}

function durationFor(tone: ToastTone): number {
  if (tone === "error") return 7000;
  if (tone === "warning") return 5500;
  return 4200;
}

export function subscribeToasts(listener: Listener): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function getToastQueue(): ToastItem[] {
  return queue;
}

export function showToast(tone: ToastTone, message: string, options: ToastOptions = {}): number {
  const text = message.trim();
  if (!text) return 0;
  const duplicate = queue.find((item) => item.tone === tone && item.message === text);
  if (duplicate) return duplicate.id;
  const id = nextId++;
  const duration = options.duration ?? durationFor(tone);
  queue = [...queue, { id, tone, message: text, duration }];
  emit();
  return id;
}

export function dismissToast(id: number): void {
  const next = queue.filter((item) => item.id !== id);
  if (next.length === queue.length) return;
  queue = next;
  emit();
}

export function clearToasts(): void {
  if (queue.length === 0) return;
  queue = [];
  emit();
}

export const toast = {
  success: (message: string, options?: ToastOptions) => showToast("success", message, options),
  error: (message: string, options?: ToastOptions) => showToast("error", message, options),
  info: (message: string, options?: ToastOptions) => showToast("info", message, options),
  warning: (message: string, options?: ToastOptions) => showToast("warning", message, options),
};
