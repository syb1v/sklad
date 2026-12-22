import { useEffect, useRef } from "react";
import { Icon } from "./components";
import { useHidScanner } from "./useHidScanner";

export function BarcodeScanBar({
  onDetected,
  placeholder = "Отсканируйте или введите штрихкод",
  disabled = false,
}: {
  onDetected: (code: string) => void;
  placeholder?: string;
  disabled?: boolean;
}) {
  const inputRef = useRef<HTMLInputElement>(null);
  const { buffer, reset } = useHidScanner(!disabled, (code) => {
    onDetected(code);
    window.setTimeout(() => inputRef.current?.focus(), 0);
  });

  useEffect(() => {
    if (!disabled) inputRef.current?.focus();
  }, [disabled]);

  return (
    <div
      className="scan-box scan-box-compact"
      onClick={() => inputRef.current?.focus()}
      aria-disabled={disabled}
    >
      <Icon name="scan" size={22} />
      <input
        ref={inputRef}
        className="scan-input"
        data-scan-capture="true"
        value={buffer}
        readOnly
        disabled={disabled}
        placeholder={placeholder}
        aria-label="Поле сканера штрихкода"
      />
      {buffer && !disabled && (
        <button
          type="button"
          className="icon-button"
          aria-label="Очистить поле сканера"
          title="Очистить (Esc)"
          onClick={(event) => {
            event.stopPropagation();
            reset();
            inputRef.current?.focus();
          }}
        >
          <Icon name="close" />
        </button>
      )}
    </div>
  );
}
