import { describe, expect, it } from "vitest";
import { readStoredTheme, systemTheme, toggleTheme } from "./theme";

describe("theme helpers", () => {
  it("returns null when no theme is stored", () => {
    expect(readStoredTheme()).toBeNull();
  });

  it("falls back to light without a browser preference", () => {
    expect(systemTheme()).toBe("light");
  });

  it("toggles between light and dark", () => {
    expect(toggleTheme()).toBe("dark");
    expect(toggleTheme()).toBe("light");
  });
});
