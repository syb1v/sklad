import {
  flexRender,
  stockFeatures,
  useTable,
  type ColumnDef,
  type StockFeatures,
} from "@tanstack/react-table";
import { useEffect, useState, type ReactNode } from "react";
import { fetchImageBlob } from "./api";
import { currentTheme, onThemeChange, toggleTheme, type Theme } from "./theme";
import {
  dismissToast,
  getToastQueue,
  subscribeToasts,
  type ToastItem,
  type ToastTone,
} from "./toast";

export function Icon({ name, size = 18 }: { name: string; size?: number }) {
  const paths: Record<string, ReactNode> = {
    stock: (
      <>
        <path d="M4 7.5 12 4l8 3.5v9L12 20l-8-3.5v-9Z" />
        <path d="M4 7.5 12 11l8-3.5M12 11v9" />
      </>
    ),
    product: (
      <>
        <path d="M5 5h14v14H5z" />
        <path d="M8 9h8M8 13h5" />
      </>
    ),
    receipt: (
      <>
        <path d="M6 4h12v16l-3-2-3 2-3-2-3 2V4Z" />
        <path d="M9 9h6M9 13h6" />
      </>
    ),
    writeoff: (
      <>
        <path d="M6 4h12v16H6z" />
        <path d="M9 12h6M12 9v6" />
      </>
    ),
    sale: (
      <>
        <path d="M4 6h3l2 9h9l2-6H8" />
        <circle cx="10" cy="19" r="1" />
        <circle cx="18" cy="19" r="1" />
      </>
    ),
    journal: (
      <>
        <path d="M5 5h14v14H5z" />
        <path d="M8 9h8M8 12h8M8 15h5" />
      </>
    ),
    places: (
      <>
        <path d="M4 20V8l8-4 8 4v12" />
        <path d="M9 20v-6h6v6" />
      </>
    ),
    users: (
      <>
        <circle cx="9" cy="8" r="3" />
        <path d="M3 20c0-3 3-5 6-5s6 2 6 5" />
        <path d="M16 5.5a3 3 0 0 1 0 5.5M17 15c2.2.5 4 2 4 5" />
      </>
    ),
    plus: <path d="M12 5v14M5 12h14" />,
    close: <path d="m6 6 12 12M18 6 6 18" />,
    refresh: (
      <>
        <path d="M20 11a8 8 0 1 0-2.3 5.7" />
        <path d="M20 5v6h-6" />
      </>
    ),
    scan: (
      <>
        <path d="M4 8V5h3M17 5h3v3M20 16v3h-3M7 19H4v-3" />
        <path d="M7 12h10" />
      </>
    ),
    logout: (
      <>
        <path d="M10 5H5v14h5" />
        <path d="M14 8l4 4-4 4M18 12H9" />
      </>
    ),
    chevron: <path d="m9 6 6 6-6 6" />,
    check: <path d="m5 12 4 4L19 6" />,
    alert: (
      <>
        <path d="M12 4 3.5 19h17L12 4Z" />
        <path d="M12 9v4M12 16.5v.1" />
      </>
    ),
    info: (
      <>
        <circle cx="12" cy="12" r="8.5" />
        <path d="M12 11v5M12 7.5v.1" />
      </>
    ),
    sun: (
      <>
        <circle cx="12" cy="12" r="4" />
        <path d="M12 2.5v2M12 19.5v2M4.6 4.6l1.4 1.4M18 18l1.4 1.4M2.5 12h2M19.5 12h2M4.6 19.4 6 18M18 6l1.4-1.4" />
      </>
    ),
    moon: <path d="M20 14.5A8.5 8.5 0 0 1 9.5 4 8.5 8.5 0 1 0 20 14.5Z" />,
  };
  return (
    <svg
      className="icon"
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.7"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      {paths[name] ?? paths.product}
    </svg>
  );
}

export function ErrorBanner({ message }: { message: string | null }) {
  if (!message) return null;
  return (
    <div className="banner banner-error" role="alert">
      {message}
    </div>
  );
}

export function Modal({
  title,
  onClose,
  children,
  wide = false,
}: {
  title: string;
  onClose: () => void;
  children: ReactNode;
  wide?: boolean;
}) {
  return (
    <div className="modal-backdrop" role="presentation" onMouseDown={onClose}>
      <section
        className={`modal-panel${wide ? " modal-wide" : ""}`}
        role="dialog"
        aria-modal="true"
        aria-label={title}
        onMouseDown={(event) => event.stopPropagation()}
      >
        <header className="modal-head">
          <h2>{title}</h2>
          <button className="icon-button" type="button" onClick={onClose} aria-label="Закрыть">
            <Icon name="close" />
          </button>
        </header>
        <div className="modal-body">{children}</div>
      </section>
    </div>
  );
}

export function DataTable<T extends object>({
  columns,
  data,
  empty,
  minWidth = 760,
}: {
  columns: ColumnDef<StockFeatures, T>[];
  data: T[];
  empty: string;
  minWidth?: number;
}) {
  const table = useTable({
    features: stockFeatures,
    columns,
    data,
  });
  return (
    <div className="table-wrap">
      <table className="data-table" style={{ minWidth }}>
        <thead>
          {table.getHeaderGroups().map((headerGroup) => (
            <tr key={headerGroup.id}>
              {headerGroup.headers.map((header) => (
                <th key={header.id}>
                  {header.isPlaceholder
                    ? null
                    : flexRender(header.column.columnDef.header, header.getContext())}
                </th>
              ))}
            </tr>
          ))}
        </thead>
        <tbody>
          {table.getRowModel().rows.length === 0 ? (
            <tr>
              <td className="table-empty" colSpan={columns.length}>
                {empty}
              </td>
            </tr>
          ) : (
            table.getRowModel().rows.map((row) => (
              <tr key={row.id}>
                {row.getVisibleCells().map((cell) => (
                  <td key={cell.id}>
                    {flexRender(cell.column.columnDef.cell, cell.getContext())}
                  </td>
                ))}
              </tr>
            ))
          )}
        </tbody>
      </table>
    </div>
  );
}

export function Qty({ value }: { value: number }) {
  return <span className={`qty${value === 0 ? " qty-zero" : ""}`}>{value}</span>;
}

export function Delta({ value }: { value: number }) {
  return (
    <span className={`delta ${value > 0 ? "delta-plus" : "delta-minus"}`}>
      {value > 0 ? "+" : ""}
      {value}
    </span>
  );
}


const TOAST_ICONS: Record<ToastTone, string> = {
  success: "check",
  error: "alert",
  info: "info",
  warning: "alert",
};

const TOAST_LABELS: Record<ToastTone, string> = {
  success: "Готово",
  error: "Ошибка",
  info: "Уведомление",
  warning: "Внимание",
};

export function Toaster() {
  const [queue, setQueue] = useState<ToastItem[]>(() => [...getToastQueue()]);
  useEffect(
    () =>
      subscribeToasts(() => {
        setQueue([...getToastQueue()]);
      }),
    [],
  );
  const current = queue[0];

  useEffect(() => {
    if (!current) return;
    const timer = window.setTimeout(() => dismissToast(current.id), current.duration);
    return () => window.clearTimeout(timer);
  }, [current]);

  return (
    <div className="toaster" aria-live="polite" aria-atomic="false">
      {current && (
        <div
          key={current.id}
          className={`toast toast-${current.tone}`}
          role={current.tone === "error" ? "alert" : "status"}
        >
          <div className="toast-icon" aria-hidden="true">
            <Icon name={TOAST_ICONS[current.tone]} size={18} />
          </div>
          <div className="toast-content">
            <div className="toast-title">{TOAST_LABELS[current.tone]}</div>
            <div className="toast-message">{current.message}</div>
            {queue.length > 1 && (
              <span className="toast-more">в очереди ещё {queue.length - 1}</span>
            )}
          </div>
          <button
            type="button"
            className="toast-close"
            aria-label="Закрыть уведомление"
            title="Закрыть"
            onClick={() => dismissToast(current.id)}
          >
            <Icon name="close" size={15} />
          </button>
          <span
            className="toast-progress"
            style={{ animationDuration: `${current.duration}ms` }}
            aria-hidden="true"
          />
        </div>
      )}
    </div>
  );
}

export function ThemeToggle({ className = "" }: { className?: string }) {
  const [theme, setThemeState] = useState<Theme>(() => currentTheme());
  useEffect(() => onThemeChange(setThemeState), []);
  const label = theme === "dark" ? "Включить светлую тему" : "Включить тёмную тему";
  return (
    <button
      type="button"
      className={`icon-button theme-toggle${className ? ` ${className}` : ""}`}
      onClick={() => setThemeState(toggleTheme())}
      aria-label={label}
      title={label}
    >
      <Icon name={theme === "dark" ? "sun" : "moon"} />
    </button>
  );
}

export function AuthImage({
  imageId,
  className,
  alt = "",
}: {
  imageId: string;
  className?: string;
  alt?: string;
}) {
  const [url, setUrl] = useState<string | null>(null);
  useEffect(() => {
    let active = true;
    let objectUrl: string | null = null;
    setUrl(null);
    fetchImageBlob(imageId)
      .then((blob) => {
        if (!active) return;
        objectUrl = URL.createObjectURL(blob);
        setUrl(objectUrl);
      })
      .catch(() => undefined);
    return () => {
      active = false;
      if (objectUrl) URL.revokeObjectURL(objectUrl);
    };
  }, [imageId]);
  if (!url) return <span className={`${className ?? ""} image-placeholder`} aria-hidden="true" />;
  return <img className={className} src={url} alt={alt} />;
}
