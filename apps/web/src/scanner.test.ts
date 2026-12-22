import { describe, expect, it } from "vitest";
import { HidScanner } from "./scanner";

function feedFast(scanner: HidScanner, code: string, start: number, shift = false) {
  const symbols: Array<[string, boolean]> = [];
  for (const ch of code) {
    if (/[0-9]/.test(ch)) {
      symbols.push([`Digit${ch}`, false]);
    } else if (/[a-z]/.test(ch)) {
      symbols.push([`Key${ch.toUpperCase()}`, false]);
    } else if (/[A-Z]/.test(ch)) {
      symbols.push([`Key${ch}`, true]);
    } else {
      throw new Error(`unsupported test character: ${ch}`);
    }
  }
  let events: ReturnType<HidScanner["feed"]>["events"] = [];
  symbols.forEach(([keyCode, keyShift], index) => {
    const result = scanner.feed({
      code: keyCode,
      shiftKey: shift || keyShift,
      timestamp: start + index * 12,
    });
    events = events.concat(result.events);
  });
  return { events, at: start + symbols.length * 12 };
}

describe("HidScanner", () => {
  it("detects fast scanner input with Enter", () => {
    const scanner = new HidScanner();
    const { events } = feedFast(scanner, "4600000000017", 1000);
    expect(events).toHaveLength(0);
    const end = scanner.feed({ code: "Enter", shiftKey: false, timestamp: 1120 });
    expect(end.handled).toBe(true);
    expect(end.events).toEqual([
      { type: "detected", code: "4600000000017", source: "hid", timestamp: 1120 },
    ]);
  });

  it("decodes physical key codes independently of Russian layout", () => {
    const scanner = new HidScanner();
    const result = scanner.feed({ code: "KeyA", shiftKey: false, timestamp: 10 });
    expect(result.handled).toBe(true);
    expect(scanner.bufferText).toBe("a");
    const upper = scanner.feed({ code: "KeyB", shiftKey: true, timestamp: 20 });
    expect(upper.handled).toBe(true);
    expect(scanner.bufferText).toBe("aB");
  });

  it("finishes scanner input without Enter by timeout", () => {
    const scanner = new HidScanner();
    feedFast(scanner, "12345", 1000);
    expect(scanner.tick(1050)).toEqual([]);
    expect(scanner.tick(1120)).toEqual([
      { type: "detected", code: "12345", source: "hid", timestamp: 1120 },
    ]);
  });

  it("treats slow typing with Enter as manual and does not auto-finish it", () => {
    const scanner = new HidScanner();
    let timestamp = 1000;
    for (const ch of "1234") {
      scanner.feed({ code: `Digit${ch}`, shiftKey: false, timestamp });
      timestamp += 180;
    }
    expect(scanner.tick(timestamp + 100)).toEqual([]);
    const result = scanner.feed({ code: "Enter", shiftKey: false, timestamp });
    expect(result.events).toHaveLength(1);
    expect(result.events[0]).toMatchObject({ type: "detected", source: "manual", code: "1234" });
  });

  it("debounces the same barcode inside the window", () => {
    const scanner = new HidScanner();
    feedFast(scanner, "4600000000017", 1000);
    const first = scanner.feed({ code: "Enter", shiftKey: false, timestamp: 1120 });
    expect(first.events[0]).toMatchObject({ type: "detected" });
    feedFast(scanner, "4600000000017", 1200);
    const second = scanner.feed({ code: "Enter", shiftKey: false, timestamp: 1320 });
    expect(second.events).toEqual([
      { type: "ignored", code: "4600000000017", reason: "duplicate" },
    ]);
  });

  it("rejects overly long sequences", () => {
    const scanner = new HidScanner({ maxLength: 10 });
    let result = { events: [] as ReturnType<HidScanner["feed"]>["events"] };
    for (let i = 0; i < 11; i += 1) {
      result = scanner.feed({ code: "Digit1", shiftKey: false, timestamp: 100 + i * 10 });
    }
    expect(result.events).toEqual([{ type: "ignored", code: "11111111111", reason: "too_long" }]);
  });
});


describe("HidScanner editing", () => {
  it("deletes the last character with Backspace and keeps typing", () => {
    const scanner = new HidScanner();
    for (const [index, digit] of [..."1234"].entries()) {
      scanner.feed({ code: `Digit${digit}`, shiftKey: false, timestamp: 100 + index * 20 });
    }
    expect(scanner.bufferText).toBe("1234");
    const backspace = scanner.feed({ code: "Backspace", shiftKey: false, timestamp: 200 });
    expect(backspace.handled).toBe(true);
    expect(scanner.bufferText).toBe("123");
    scanner.feed({ code: "Digit9", shiftKey: false, timestamp: 260 });
    expect(scanner.bufferText).toBe("1239");
  });

  it("clears the buffer with Escape", () => {
    const scanner = new HidScanner();
    scanner.feed({ code: "KeyA", shiftKey: false, timestamp: 10 });
    scanner.feed({ code: "KeyB", shiftKey: false, timestamp: 30 });
    const escape = scanner.feed({ code: "Escape", shiftKey: false, timestamp: 40 });
    expect(escape.handled).toBe(true);
    expect(scanner.bufferText).toBe("");
  });
});
