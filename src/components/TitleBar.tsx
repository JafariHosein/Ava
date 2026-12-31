import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { ChevronsDown, Copy, Minus, Square, X } from "lucide-react";
import type { EngineStatus } from "../lib/types";
import { LogoMark } from "./Logo";

const TRAY_TIP = "برو تو Tray؛ آوا همون‌جا بیدار می‌مونه و با آیکونش تو Tray یا با میانبر برش می‌گردونی.";

function engineLabel(status: EngineStatus): string {
  switch (status.state) {
    case "ready":
      return "موتور آماده‌ست؛ می‌تونی دیکته کنی";
    case "loading":
      return "دارم موتور رو لود می‌کنم…";
    case "error":
      return status.message ? `موتور لود نشد: ${status.message}` : "موتور لود نشد";
    default:
      return status.state;
  }
}

function engineTone(status: EngineStatus): string {
  if (status.state === "ready") return "is-ok";
  if (status.state === "error") return "is-bad";
  return "is-wait";
}

interface TitleBarProps {
  engineStatus: EngineStatus;
  onHideToTray: () => void;
}

/**
 * Frameless-window chrome drawn inside the webview. The bar is LTR so the window buttons sit
 * in the familiar top-right corner (brand on the left). The whole bar drags the window
 * (`deep` lets decorative children drag while real buttons still click) and a double click
 * toggles maximize through Tauri's built-in drag script.
 */
export function TitleBar({ engineStatus, onHideToTray }: TitleBarProps) {
  const [maximized, setMaximized] = useState(false);
  const tone = engineTone(engineStatus);
  const label = engineLabel(engineStatus);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | null = null;
    const win = getCurrentWindow();

    const sync = () => {
      win
        .isMaximized()
        .then((value) => {
          if (!disposed) setMaximized(value);
        })
        .catch(() => undefined);
    };

    sync();
    win
      .onResized(sync)
      .then((fn) => {
        if (disposed) fn();
        else unlisten = fn;
      })
      .catch(() => undefined);

    return () => {
      disposed = true;
      if (unlisten) unlisten();
    };
  }, []);

  const minimize = () => {
    void getCurrentWindow()
      .minimize()
      .catch(() => undefined);
  };

  const toggleMaximize = () => {
    void getCurrentWindow()
      .toggleMaximize()
      .catch(() => undefined);
  };

  const close = () => {
    // The backend intercepts close and hides to the tray instead of exiting.
    void getCurrentWindow()
      .close()
      .catch(() => undefined);
  };

  return (
    <header className="titlebar" data-tauri-drag-region="deep">
      <div className="titlebar-brand">
        <LogoMark size={18} className="titlebar-mark" />
        <span className="titlebar-name">آوا</span>
        <span className="titlebar-caption">با صدا تایپ کن</span>
      </div>

      <div className="titlebar-tools">
        <div
          className={`titlebar-engine ${tone}`}
          role="status"
          aria-label={label}
          data-tip={label}
        >
          <span className={`status-dot ${tone}`} aria-hidden="true" />
          <span>Engine</span>
        </div>

        <button
          type="button"
          className="titlebar-tray"
          onClick={onHideToTray}
          aria-label="رفتن به Tray"
          data-tip={TRAY_TIP}
        >
          <ChevronsDown size={14} strokeWidth={2.1} />
          <span>Tray</span>
        </button>

        <span className="titlebar-divider" aria-hidden="true" />

        <div className="titlebar-controls">
          <button
            type="button"
            className="win-btn"
            onClick={minimize}
            aria-label="کوچیک کردن پنجره"
            title="کوچیک کردن"
          >
            <Minus size={15} strokeWidth={1.9} />
          </button>
          <button
            type="button"
            className="win-btn"
            onClick={toggleMaximize}
            aria-label={maximized ? "برگردوندن اندازهٔ پنجره" : "بزرگ کردن پنجره"}
            title={maximized ? "برگردوندن اندازه" : "بزرگ کردن"}
          >
            {maximized ? <Copy size={13} strokeWidth={1.8} /> : <Square size={11.5} strokeWidth={2} />}
          </button>
          <button
            type="button"
            className="win-btn win-btn-close"
            onClick={close}
            aria-label="بستن پنجره؛ آوا می‌ره تو Tray"
            title="بستن؛ آوا می‌ره تو Tray"
          >
            <X size={16} strokeWidth={1.9} />
          </button>
        </div>
      </div>
    </header>
  );
}
