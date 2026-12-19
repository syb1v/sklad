import { useEffect, useRef, useState } from "react";
import { HidScanner, type ScanEvent } from "./scanner";

export function useHidScanner(
  enabled: boolean,
  onDetected: (code: string, source: "hid" | "manual") => void,
): { buffer: string; reset: () => void } {
  const scannerRef = useRef(new HidScanner());
  const callbackRef = useRef(onDetected);
  const [buffer, setBuffer] = useState("");

  useEffect(() => {
    callbackRef.current = onDetected;
  }, [onDetected]);

  useEffect(() => {
    if (!enabled) {
      scannerRef.current.reset();
      setBuffer("");
      return;
    }

    const scanner = scannerRef.current;
    const dispatch = (events: ScanEvent[]) => {
      for (const event of events) {
        if (event.type === "detected") {
          callbackRef.current(event.code, event.source);
        } else if (event.type === "ignored" && event.reason === "too_long") {
          // The scanner buffer has already been reset; UI can show validation on lookup.
        }
      }
      setBuffer(scanner.bufferText);
    };

    const onKeyDown = (event: KeyboardEvent) => {
      if (event.repeat) return;
      const target = event.target as HTMLElement | null;
      const isScanField = target?.dataset?.scanCapture === "true";
      const editable = target?.closest("input, textarea, select, [contenteditable='true']");
      const isEditable = !isScanField && Boolean(editable);
      if (isEditable) return;
      const result = scanner.feed({
        code: event.code,
        shiftKey: event.shiftKey,
        timestamp: performance.now(),
      });
      if (!result.handled) return;
      event.preventDefault();
      dispatch(result.events);
    };

    const timer = window.setInterval(() => {
      dispatch(scanner.tick(performance.now()));
    }, 20);

    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      window.removeEventListener("keydown", onKeyDown, true);
      window.clearInterval(timer);
    };
  }, [enabled]);

  return {
    buffer,
    reset: () => {
      scannerRef.current.reset();
      setBuffer("");
    },
  };
}
