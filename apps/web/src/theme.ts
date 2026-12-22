export type Theme = "light" | "dark";

const STORAGE_KEY = "sklad_theme";
const THEME_EVENT = "sklad-theme-changed";

let activeTheme: Theme = "light";

export function readStoredTheme(): Theme | null {
  if (typeof window === "undefined") return null;
  try {
    const value = window.localStorage.getItem(STORAGE_KEY);
    return value === "dark" || value === "light" ? value : null;
  } catch {
    return null;
  }
}

export function systemTheme(): Theme {
  if (typeof window !== "undefined" && typeof window.matchMedia === "function") {
    return window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
  }
  return "light";
}

export function currentTheme(): Theme {
  if (typeof document !== "undefined") {
    const value = document.documentElement.dataset.theme;
    if (value === "dark" || value === "light") return value;
  }
  return activeTheme;
}

export function applyTheme(theme: Theme): void {
  activeTheme = theme;
  if (typeof document !== "undefined") {
    document.documentElement.dataset.theme = theme;
    document.documentElement.style.colorScheme = theme;
    const meta = document.querySelector('meta[name="theme-color"]');
    if (meta) meta.setAttribute("content", theme === "dark" ? "#101713" : "#f1f3ed");
  }
}

export function initTheme(): Theme {
  const theme = readStoredTheme() ?? systemTheme();
  applyTheme(theme);
  return theme;
}

export function setTheme(theme: Theme): void {
  applyTheme(theme);
  if (typeof window === "undefined") return;
  try {
    window.localStorage.setItem(STORAGE_KEY, theme);
  } catch {
    // Storage can be unavailable in restricted WebViews.
  }
  window.dispatchEvent(new CustomEvent(THEME_EVENT, { detail: theme }));
}

export function toggleTheme(): Theme {
  const next: Theme = currentTheme() === "dark" ? "light" : "dark";
  setTheme(next);
  return next;
}

export function onThemeChange(listener: (theme: Theme) => void): () => void {
  if (typeof window === "undefined") return () => {};
  const handler = (event: Event) => {
    const theme = (event as CustomEvent<Theme>).detail;
    if (theme === "light" || theme === "dark") listener(theme);
  };
  window.addEventListener(THEME_EVENT, handler);
  return () => window.removeEventListener(THEME_EVENT, handler);
}
