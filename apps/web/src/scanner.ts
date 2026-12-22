export interface ScannerOptions {
  maxGapMs: number;
  maxAvgMs: number;
  minLength: number;
  endAfterMs: number;
  resetMs: number;
  debounceMs: number;
  maxLength: number;
}

export const defaultScannerOptions: ScannerOptions = {
  maxGapMs: 50,
  maxAvgMs: 35,
  minLength: 4,
  endAfterMs: 60,
  resetMs: 5000,
  debounceMs: 500,
  maxLength: 64,
};

export interface KeyInput {
  code: string;
  shiftKey: boolean;
  timestamp: number;
}

export type ScanEvent =
  | { type: "detected"; code: string; source: "hid" | "manual"; timestamp: number }
  | { type: "ignored"; code: string; reason: "duplicate" | "too_long" };

export interface FeedResult {
  handled: boolean;
  events: ScanEvent[];
}

const UNSHIFTED: Record<string, string> = {
  Minus: "-",
  Equal: "=",
  BracketLeft: "[",
  BracketRight: "]",
  Backslash: "\\",
  Semicolon: ";",
  Quote: "'",
  Backquote: "`",
  Comma: ",",
  Period: ".",
  Slash: "/",
};

const SHIFTED: Record<string, string> = {
  Minus: "_",
  Equal: "+",
  BracketLeft: "{",
  BracketRight: "}",
  Backslash: "|",
  Semicolon: ":",
  Quote: '"',
  Backquote: "~",
  Comma: "<",
  Period: ">",
  Slash: "?",
};

export function printableFromCode(code: string, shiftKey: boolean): string | null {
  if (code.startsWith("Key") && code.length === 4) {
    const letter = code.slice(3);
    return shiftKey ? letter : letter.toLowerCase();
  }
  if (code.startsWith("Digit") && code.length === 6) {
    return code.slice(5);
  }
  if (code.startsWith("Numpad") && code.length === 7) {
    const digit = code.slice(6);
    return /^\d$/.test(digit) ? digit : null;
  }
  if (code === "Space") return " ";
  if (shiftKey && SHIFTED[code]) return SHIFTED[code];
  return UNSHIFTED[code] ?? null;
}

export class HidScanner {
  private options: ScannerOptions;
  private buffer = "";
  private firstTs = 0;
  private lastTs = 0;
  private gaps: number[] = [];
  private lastEmittedCode = "";
  private lastEmittedAt = 0;

  constructor(options: Partial<ScannerOptions> = {}) {
    this.options = { ...defaultScannerOptions, ...options };
  }

  get bufferText(): string {
    return this.buffer;
  }

  reset(): void {
    this.buffer = "";
    this.firstTs = 0;
    this.lastTs = 0;
    this.gaps = [];
  }

  feed(input: KeyInput): FeedResult {
    if (input.code === "Backspace") {
      if (!this.buffer) return { handled: false, events: [] };
      this.buffer = this.buffer.slice(0, -1);
      this.gaps = this.gaps.slice(0, Math.max(0, this.gaps.length - 1));
      if (!this.buffer) {
        this.reset();
      } else {
        this.lastTs = input.timestamp;
      }
      return { handled: true, events: [] };
    }
    if (input.code === "Escape") {
      if (!this.buffer) return { handled: false, events: [] };
      this.reset();
      return { handled: true, events: [] };
    }
    if (input.code === "Enter" || input.code === "NumpadEnter" || input.code === "Tab") {
      if (!this.buffer) return { handled: false, events: [] };
      const events = this.finish(input.timestamp, true);
      return { handled: true, events };
    }

    const char = printableFromCode(input.code, input.shiftKey);
    if (char === null) {
      return { handled: false, events: [] };
    }

    if (!this.buffer || input.timestamp - this.lastTs > this.options.resetMs) {
      this.reset();
      this.firstTs = input.timestamp;
    } else {
      this.gaps.push(input.timestamp - this.lastTs);
    }
    this.buffer += char;
    this.lastTs = input.timestamp;

    if (this.buffer.length > this.options.maxLength) {
      const code = this.buffer;
      this.reset();
      return {
        handled: true,
        events: [{ type: "ignored", code, reason: "too_long" }],
      };
    }
    return { handled: true, events: [] };
  }

  tick(now: number): ScanEvent[] {
    if (!this.buffer) return [];
    if (now - this.lastTs > this.options.resetMs) {
      this.reset();
      return [];
    }
    if (now - this.lastTs < this.options.endAfterMs) return [];
    if (!this.isFastSequence()) return [];
    return this.finish(now, false);
  }

  private isFastSequence(): boolean {
    if (this.buffer.length < this.options.minLength) return false;
    if (this.gaps.length === 0) return false;
    const maxGap = Math.max(...this.gaps);
    const avg = this.gaps.reduce((sum, value) => sum + value, 0) / this.gaps.length;
    return maxGap <= this.options.maxGapMs && avg <= this.options.maxAvgMs;
  }

  private finish(now: number, forced: boolean): ScanEvent[] {
    const code = this.buffer;
    const fast = this.isFastSequence();
    const source: "hid" | "manual" = fast ? "hid" : "manual";
    if (!forced && !fast) return [];
    this.reset();

    if (code === this.lastEmittedCode && now - this.lastEmittedAt < this.options.debounceMs) {
      return [{ type: "ignored", code, reason: "duplicate" }];
    }
    this.lastEmittedCode = code;
    this.lastEmittedAt = now;
    return [{ type: "detected", code, source, timestamp: now }];
  }
}
