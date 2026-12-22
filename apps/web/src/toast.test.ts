import { afterEach, describe, expect, it } from "vitest";
import {
  clearToasts,
  dismissToast,
  getToastQueue,
  showToast,
  subscribeToasts,
  toast,
} from "./toast";

afterEach(() => {
  clearToasts();
});

describe("toast queue", () => {
  it("shows toasts in order and advances after manual close", () => {
    const first = toast.success("Товар создан");
    const second = toast.info("Токен скопирован");
    expect(getToastQueue().map((item) => item.id)).toEqual([first, second]);
    expect(getToastQueue()[0].message).toBe("Товар создан");
    dismissToast(first);
    expect(getToastQueue().map((item) => item.id)).toEqual([second]);
  });

  it("does not duplicate identical visible toasts", () => {
    const first = toast.error("Нет сети");
    const second = toast.error("Нет сети");
    expect(second).toBe(first);
    expect(getToastQueue()).toHaveLength(1);
  });

  it("uses longer duration for errors and notifies subscribers", () => {
    let calls = 0;
    const unsubscribe = subscribeToasts(() => {
      calls += 1;
    });
    const id = showToast("error", "Ошибка");
    expect(getToastQueue()[0].duration).toBeGreaterThanOrEqual(6000);
    expect(calls).toBe(1);
    dismissToast(id);
    expect(calls).toBe(2);
    unsubscribe();
  });
});
