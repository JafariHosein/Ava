import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { AlertTriangle, RefreshCw } from "lucide-react";
import { api, errorMessage } from "./lib/api";
import { toFaDigits } from "./lib/format";
import { useUpdater } from "./lib/useUpdater";
import type {
  EngineStatus,
  HistoryEntry,
  HotkeyStatus,
  PlatformInfo,
  PreferencesPatch,
  Settings,
  TabId,
} from "./lib/types";
import { LogoMark } from "./components/Logo";
import { Sidebar } from "./components/Sidebar";
import { TitleBar } from "./components/TitleBar";
import { Toasts, type ToastItem } from "./components/Toasts";
import { AboutPage } from "./pages/AboutPage";
import { HistoryPage } from "./pages/HistoryPage";
import { HotkeyPage } from "./pages/HotkeyPage";
import { LabPage } from "./pages/LabPage";
import { MicrophonePage } from "./pages/MicrophonePage";
import { OverlayPage } from "./pages/OverlayPage";

const TABS: TabId[] = ["hotkey", "overlay", "microphone", "history", "lab", "about"];

const PRISTINE_HOTKEY: HotkeyStatus = { registered: false, accelerator: null, error: null };
const LOADING_ENGINE: EngineStatus = {
  state: "loading",
  message: null,
  loadMs: null,
  threads: 0,
  model: "TinyASR FA (fa.tzf)",
  language: "fa",
};

function isPristineHotkey(status: HotkeyStatus): boolean {
  return !status.registered && status.accelerator === null && status.error === null;
}

function readInitialTab(): TabId {
  try {
    const saved = window.localStorage.getItem("ava.tab");
    if (saved && (TABS as string[]).includes(saved)) return saved as TabId;
  } catch {
    // localStorage can be unavailable in hardened webviews; fall back to the first tab.
  }
  return "hotkey";
}

function BootScreen({ error, onRetry }: { error: string | null; onRetry: () => void }) {
  return (
    <div className="boot-screen">
      <div className="boot-card">
        <LogoMark size={36} />
        <strong className="boot-name">آوا</strong>
        {error ? (
          <>
            <div className="callout callout-danger boot-error" role="alert">
              <AlertTriangle size={16} />
              <div>
                <strong>آوا بالا نیومد</strong>
                <p>{error}</p>
              </div>
            </div>
            <button type="button" className="btn btn-secondary" onClick={onRetry}>
              <RefreshCw size={15} />
              یه بار دیگه امتحان کن
            </button>
          </>
        ) : (
          <>
            <p className="boot-sub">یه لحظه صبر کن؛ دارم مدل‌های محلی رو لود می‌کنم…</p>
            <div className="boot-bar" aria-hidden="true">
              <span />
            </div>
          </>
        )}
      </div>
    </div>
  );
}

export default function App() {
  const [ready, setReady] = useState(false);
  const [bootError, setBootError] = useState<string | null>(null);

  const [settings, setSettings] = useState<Settings | null>(null);
  const [hotkeyStatus, setHotkeyStatus] = useState<HotkeyStatus>(PRISTINE_HOTKEY);
  const [engineStatus, setEngineStatus] = useState<EngineStatus>(LOADING_ENGINE);
  const [platform, setPlatform] = useState<PlatformInfo | null>(null);
  const [version, setVersion] = useState("");
  const [history, setHistory] = useState<HistoryEntry[]>([]);

  const [tab, setTab] = useState<TabId>(readInitialTab);
  const [prefsBusy, setPrefsBusy] = useState(false);
  const [toasts, setToasts] = useState<ToastItem[]>([]);

  const hotkeySettledRef = useRef(false);
  const engineSettledRef = useRef(false);
  const toastSeq = useRef(0);
  const toastTimers = useRef<Map<number, number>>(new Map());
  const mountedRef = useRef(true);
  const contentScrollRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    mountedRef.current = true;
    const timers = toastTimers.current;
    return () => {
      mountedRef.current = false;
      timers.forEach((timer) => window.clearTimeout(timer));
      timers.clear();
    };
  }, []);

  useEffect(() => {
    try {
      window.localStorage.setItem("ava.tab", tab);
    } catch {
      // Persisting the selected tab is a convenience only.
    }
    // Each tab is a fresh page; start it from the top instead of inheriting the previous scroll.
    contentScrollRef.current?.scrollTo({ top: 0 });
  }, [tab]);

  const dismissToast = useCallback((id: number) => {
    const timer = toastTimers.current.get(id);
    if (timer !== undefined) {
      window.clearTimeout(timer);
      toastTimers.current.delete(id);
    }
    setToasts((previous) => previous.filter((toast) => toast.id !== id));
  }, []);

  const pushToast = useCallback(
    (tone: "success" | "error" | "info", title: string, detail?: string) => {
      toastSeq.current += 1;
      const id = toastSeq.current;
      setToasts((previous) => [...previous.slice(-3), { id, tone, title, detail }]);
      const timer = window.setTimeout(
        () => {
          toastTimers.current.delete(id);
          setToasts((previous) => previous.filter((toast) => toast.id !== id));
        },
        tone === "error" ? 6500 : 4200,
      );
      toastTimers.current.set(id, timer);
    },
    [],
  );

  const applyHotkeyStatus = useCallback((status: HotkeyStatus) => {
    if (!isPristineHotkey(status)) {
      hotkeySettledRef.current = true;
      setHotkeyStatus(status);
    } else if (!hotkeySettledRef.current) {
      setHotkeyStatus(status);
    }
  }, []);

  const refreshHistory = useCallback(async () => {
    try {
      const entries = await api.listHistory();
      setHistory(entries);
    } catch (err) {
      pushToast("error", "تاریخچه خونده نشد", errorMessage(err));
    }
  }, [pushToast]);

  const hideToTray = useCallback(async () => {
    try {
      await api.hideToTray();
    } catch (err) {
      pushToast("error", "رفتن به Tray نشد", errorMessage(err));
    }
  }, [pushToast]);

  const handleUpdateAvailable = useCallback(
    (nextVersion: string, silent: boolean) => {
      if (!silent) return;
      pushToast(
        "info",
        "نسخهٔ جدید اومده!",
        `نسخهٔ ${toFaDigits(nextVersion)} آماده‌ست؛ برو تو «درباره» نصبش کن.`,
      );
    },
    [pushToast],
  );
  const updater = useUpdater({ enabled: ready, onAvailable: handleUpdateAvailable });

  // Initial load: subscribe before fetching so no event emitted during startup is missed
  // (in particular the delayed hotkey registration and the engine-ready event).
  useEffect(() => {
    let disposed = false;
    const unlisteners: UnlistenFn[] = [];
    const track = (promise: Promise<UnlistenFn>) => {
      promise
        .then((unlisten) => {
          if (disposed) unlisten();
          else unlisteners.push(unlisten);
        })
        .catch(() => undefined);
    };

    track(
      listen<EngineStatus>("engine-status", (event) => {
        engineSettledRef.current = true;
        setEngineStatus(event.payload);
      }),
    );
    track(
      listen<HotkeyStatus>("hotkey-status", (event) => {
        hotkeySettledRef.current = true;
        setHotkeyStatus(event.payload);
      }),
    );
    track(
      listen<Settings>("settings-changed", (event) => {
        setSettings(event.payload);
      }),
    );
    track(
      listen("history-changed", () => {
        void refreshHistory();
      }),
    );

    void (async () => {
      try {
        const [boot, entries] = await Promise.all([api.bootstrap(), api.listHistory()]);
        if (disposed) return;
        setSettings(boot.settings);
        applyHotkeyStatus(boot.hotkeyStatus);
        if (boot.engineStatus.state !== "loading") {
          engineSettledRef.current = true;
          setEngineStatus(boot.engineStatus);
        } else if (!engineSettledRef.current) {
          setEngineStatus(boot.engineStatus);
        }
        setPlatform(boot.platform);
        setVersion(boot.version);
        setHistory(entries);
        setReady(true);
      } catch (err) {
        if (!disposed) setBootError(errorMessage(err));
      }
    })();

    return () => {
      disposed = true;
      unlisteners.forEach((unlisten) => unlisten());
    };
  }, [applyHotkeyStatus, refreshHistory]);

  // The global shortcut is registered on a background thread shortly after startup. If its
  // event fired before the webview finished loading, poll bootstrap until both the hotkey
  // and the engine have reported a final state.
  useEffect(() => {
    if (!ready) return;
    if (hotkeySettledRef.current && engineSettledRef.current) return;

    let disposed = false;
    let attempts = 0;
    let timer: number | null = null;

    const poll = async () => {
      if (disposed) return;
      attempts += 1;
      try {
        const boot = await api.bootstrap();
        if (disposed) return;
        applyHotkeyStatus(boot.hotkeyStatus);
        if (!engineSettledRef.current) {
          if (boot.engineStatus.state !== "loading") engineSettledRef.current = true;
          setEngineStatus(boot.engineStatus);
        }
        if (hotkeySettledRef.current && engineSettledRef.current) return;
      } catch {
        // Transient failure; the next attempt will retry.
      }
      if (disposed) return;
      if (attempts < 60) {
        timer = window.setTimeout(() => {
          void poll();
        }, 450);
      }
    };

    timer = window.setTimeout(() => {
      void poll();
    }, 350);

    return () => {
      disposed = true;
      if (timer !== null) window.clearTimeout(timer);
    };
  }, [ready, applyHotkeyStatus]);

  // When the window is reopened from the tray (or regains focus), refresh state that may
  // have changed while it was hidden, such as history entries created by dictation.
  useEffect(() => {
    let disposed = false;
    let unlisten: UnlistenFn | null = null;

    getCurrentWindow()
      .onFocusChanged(({ payload: focused }) => {
        if (!focused || disposed) return;
        void (async () => {
          try {
            const [boot, entries] = await Promise.all([api.bootstrap(), api.listHistory()]);
            if (disposed) return;
            setSettings(boot.settings);
            applyHotkeyStatus(boot.hotkeyStatus);
            if (boot.engineStatus.state !== "loading" || !engineSettledRef.current) {
              setEngineStatus(boot.engineStatus);
            }
            setPlatform(boot.platform);
            setVersion(boot.version);
            setHistory(entries);
          } catch {
            // Best-effort refresh; keep the current state when it fails.
          }
        })();
      })
      .then((fn) => {
        if (disposed) fn();
        else unlisten = fn;
      })
      .catch(() => undefined);

    return () => {
      disposed = true;
      if (unlisten) unlisten();
    };
  }, [applyHotkeyStatus]);

  const updatePreferences = useCallback(
    async (changes: Partial<PreferencesPatch>): Promise<boolean> => {
      if (!settings) return false;
      const patch: PreferencesPatch = {
        hotkeyMode: changes.hotkeyMode ?? settings.hotkeyMode,
        microphoneId:
          changes.microphoneId !== undefined ? changes.microphoneId : settings.microphoneId,
        microphoneName:
          changes.microphoneName !== undefined ? changes.microphoneName : settings.microphoneName,
        typeEnabled: changes.typeEnabled ?? settings.typeEnabled,
        appendSpace: changes.appendSpace ?? settings.appendSpace,
        launchAtStartup: changes.launchAtStartup ?? settings.launchAtStartup,
        overlaySize: changes.overlaySize ?? settings.overlaySize,
        overlayPosition: changes.overlayPosition ?? settings.overlayPosition,
      };
      setPrefsBusy(true);
      try {
        const next = await api.setPreferences(patch);
        if (!mountedRef.current) return true;
        setSettings(next);
        if (changes.launchAtStartup !== undefined) {
          pushToast(
            "success",
            next.launchAtStartup ? "اجرای خودکار روشن شد" : "اجرای خودکار خاموش شد",
            next.launchAtStartup
              ? "دفعهٔ بعد که سیستم رو روشن کنی، آوا خودش تو Tray بالا میاد."
              : "دیگه خودش با روشن شدن سیستم اجرا نمی‌شه.",
          );
        } else if (changes.typeEnabled !== undefined) {
          pushToast(
            "info",
            next.typeEnabled ? "تایپ خودکار روشن شد" : "تایپ خودکار خاموش شد",
            next.typeEnabled
              ? "بعد از دیکته، متن مستقیم تو همون پنجره‌ای که توش هستی تایپ می‌شه."
              : "متن می‌ره تو کلیپ‌بورد تا خودت با Ctrl+V بچسبونیش.",
          );
        }
        return true;
      } catch (err) {
        pushToast("error", "تنظیمات ذخیره نشد", errorMessage(err));
        return false;
      } finally {
        if (mountedRef.current) setPrefsBusy(false);
      }
    },
    [settings, pushToast],
  );

  const changeHotkey = useCallback(async (accelerator: string): Promise<void> => {
    const next = await api.setHotkey(accelerator);
    setSettings(next);
  }, []);

  if (!ready || !settings || !platform) {
    return (
      <div className="app-frame">
        <TitleBar engineStatus={engineStatus} onHideToTray={() => void hideToTray()} />
        <div className="app-body">
          <BootScreen error={bootError} onRetry={() => window.location.reload()} />
        </div>
      </div>
    );
  }

  let page: ReactNode;
  switch (tab) {
    case "overlay":
      page = (
        <OverlayPage
          settings={settings}
          prefsBusy={prefsBusy}
          onUpdatePreferences={updatePreferences}
        />
      );
      break;
    case "microphone":
      page = (
        <MicrophonePage
          settings={settings}
          prefsBusy={prefsBusy}
          onUpdatePreferences={updatePreferences}
          pushToast={pushToast}
        />
      );
      break;
    case "history":
      page = (
        <HistoryPage
          history={history}
          onRefresh={refreshHistory}
          onNavigate={setTab}
          pushToast={pushToast}
        />
      );
      break;
    case "lab":
      page = (
        <LabPage
          settings={settings}
          engineStatus={engineStatus}
          onNavigate={setTab}
          pushToast={pushToast}
        />
      );
      break;
    case "about":
      page = (
        <AboutPage
          version={version}
          engineStatus={engineStatus}
          updateState={updater.state}
          onCheckUpdate={updater.check}
          onInstallUpdate={updater.install}
          pushToast={pushToast}
        />
      );
      break;
    case "hotkey":
    default:
      page = (
        <HotkeyPage
          settings={settings}
          hotkeyStatus={hotkeyStatus}
          platform={platform}
          prefsBusy={prefsBusy}
          onUpdatePreferences={updatePreferences}
          onHotkeyChange={changeHotkey}
        />
      );
      break;
  }

  const updatePending =
    updater.state.kind === "available" ||
    updater.state.kind === "downloading" ||
    updater.state.kind === "installing";

  return (
    <div className="app-frame">
      <TitleBar engineStatus={engineStatus} onHideToTray={() => void hideToTray()} />
      <div className="app-body">
        <Sidebar tab={tab} onTabChange={setTab} updateAvailable={updatePending} />
        <main className="content">
          <div className="content-scroll" ref={contentScrollRef}>
            <div className="content-inner" key={tab}>
              {page}
            </div>
          </div>
        </main>
      </div>
      <Toasts toasts={toasts} onDismiss={dismissToast} />
    </div>
  );
}
