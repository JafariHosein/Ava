import { useCallback, useEffect, useMemo, useState } from "react";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { AlertTriangle, Mic, Play, RefreshCw, Square } from "lucide-react";
import { api, errorMessage } from "../lib/api";
import { formatDb, toFaDigits } from "../lib/format";
import type {
  ActiveMicrophone,
  LevelFrame,
  MicrophoneInfo,
  PreferencesPatch,
  Settings,
} from "../lib/types";
import { Equalizer } from "../components/Equalizer";

interface MicrophonePageProps {
  settings: Settings;
  prefsBusy: boolean;
  onUpdatePreferences: (changes: Partial<PreferencesPatch>) => Promise<boolean>;
  pushToast: (tone: "success" | "error" | "info", title: string, detail?: string) => void;
}

function dbToPercent(db: number): number {
  if (!Number.isFinite(db)) return 0;
  return Math.max(0, Math.min(100, ((db + 60) / 60) * 100));
}

/** Only the one plain hint worth showing under a device name; raw audio specs stay hidden. */
function micMeta(mic: MicrophoneInfo): string {
  return mic.isDefault ? "پیش‌فرض سیستم" : "";
}

export function MicrophonePage({
  settings,
  prefsBusy,
  onUpdatePreferences,
  pushToast,
}: MicrophonePageProps) {
  const [microphones, setMicrophones] = useState<MicrophoneInfo[]>([]);
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);

  const [testing, setTesting] = useState(false);
  const [testBusy, setTestBusy] = useState(false);
  const [activeMic, setActiveMic] = useState<ActiveMicrophone | null>(null);
  const [frame, setFrame] = useState<LevelFrame | null>(null);
  const [peakPct, setPeakPct] = useState(0);
  const [testError, setTestError] = useState<string | null>(null);

  const loadMicrophones = useCallback(async () => {
    setLoading(true);
    setLoadError(null);
    try {
      const list = await api.listMicrophones();
      setMicrophones(list);
    } catch (err) {
      setLoadError(errorMessage(err));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void loadMicrophones();
  }, [loadMicrophones]);

  useEffect(() => {
    let disposed = false;
    const unlisteners: UnlistenFn[] = [];

    void listen<LevelFrame>("mic-monitor-level", (event) => {
      if (disposed) return;
      const next = event.payload;
      setFrame(next);
      const pct = dbToPercent(next.db);
      setPeakPct((previous) => (pct >= previous ? pct : Math.max(0, previous - 0.8)));
    }).then((unlisten) => {
      if (disposed) unlisten();
      else unlisteners.push(unlisten);
    });

    void listen("mic-test-stopped", () => {
      if (disposed) return;
      setTesting(false);
      setActiveMic(null);
      setFrame(null);
      setPeakPct(0);
    }).then((unlisten) => {
      if (disposed) unlisten();
      else unlisteners.push(unlisten);
    });

    return () => {
      disposed = true;
      unlisteners.forEach((unlisten) => unlisten());
      void api.stopMicTest().catch(() => undefined);
    };
  }, []);

  const selectedMic = useMemo(
    () => microphones.find((mic) => mic.id === settings.microphoneId) ?? null,
    [microphones, settings.microphoneId],
  );
  const missingSelected =
    settings.microphoneId !== null && !loading && !loadError && !selectedMic;
  const effectiveDefault = settings.microphoneId === null || missingSelected;
  const selectedLabel = effectiveDefault
    ? "میکروفون پیش‌فرض سیستم"
    : selectedMic?.name ?? settings.microphoneName ?? "میکروفون انتخاب‌شده";

  const stopTest = useCallback(async () => {
    setTestBusy(true);
    try {
      await api.stopMicTest();
    } catch {
      // Stopping an already stopped monitor is harmless.
    } finally {
      setTesting(false);
      setActiveMic(null);
      setFrame(null);
      setPeakPct(0);
      setTestBusy(false);
    }
  }, []);

  const startTest = async () => {
    if (testBusy) return;
    setTestBusy(true);
    setTestError(null);
    setFrame(null);
    setPeakPct(0);
    try {
      const info = await api.startMicTest(settings.microphoneId);
      setActiveMic(info);
      setTesting(true);
    } catch (err) {
      setTestError(errorMessage(err));
      setTesting(false);
      setActiveMic(null);
    } finally {
      setTestBusy(false);
    }
  };

  const selectMicrophone = async (id: string | null, name: string | null) => {
    if (prefsBusy) return;
    if (testing) await stopTest();
    const ok = await onUpdatePreferences({ microphoneId: id, microphoneName: name });
    if (ok) {
      pushToast(
        "success",
        id ? "میکروفون عوض شد" : "میکروفون پیش‌فرض انتخاب شد",
        id
          ? `از این به بعد با «${name ?? "میکروفون"}» ضبط می‌شه.`
          : "از ورودی پیش‌فرض سیستم استفاده می‌شه.",
      );
    }
  };

  const livePct = testing && frame ? dbToPercent(frame.db) : 0;
  const isLoud = livePct > 94;
  const statusText = testing
    ? frame
      ? isLoud
        ? "صدا خیلی بلنده؛ یه‌کم از میکروفون فاصله بگیر."
        : "دارم صدای میکروفون رو می‌شنوم…"
      : "دارم به میکروفون وصل می‌شم…"
    : "تست خاموشه";

  return (
    <div className="page">
      <header className="page-head">
        <h1>میکروفون</h1>
        <p className="page-lead">
          میکروفونی که آوا باهاش ضبط می‌کنه رو انتخاب کن و با تست زنده مطمئن شو صدات واضح و
          بی‌نویز می‌رسه.
        </p>
      </header>

      {missingSelected ? (
        <div className="callout callout-warning" role="note">
          <AlertTriangle size={16} />
          <div>
            <strong>میکروفون قبلی دیگه در دسترس نیست</strong>
            <p>
              «{settings.microphoneName ?? "میکروفون انتخاب‌شده"}» به سیستم وصل نیست؛ آوا خودش
              می‌ره سراغ میکروفون پیش‌فرض. می‌تونی یه دستگاه دیگه انتخاب کنی یا همین پیش‌فرض رو
              نگه داری.
            </p>
          </div>
        </div>
      ) : null}

      <section className="section">
        <div className="section-head">
          <h2 className="section-title">ورودی صدا</h2>
          <div className="section-tools">
            <span className="section-count">
              {loading ? "دارم می‌گردم…" : `${toFaDigits(microphones.length)} میکروفون`}
            </span>
            <button
              type="button"
              className="icon-btn icon-btn-sm"
              onClick={() => void loadMicrophones()}
              disabled={loading}
              aria-label="تازه‌سازی فهرست میکروفون‌ها"
              title="فهرست رو تازه کن"
            >
              <RefreshCw size={15} className={loading ? "spin" : ""} />
            </button>
          </div>
        </div>

        {loadError ? (
          <div className="callout callout-danger" role="alert">
            <AlertTriangle size={16} />
            <div>
              <strong>فهرست میکروفون‌ها خونده نشد</strong>
              <p>{loadError}</p>
            </div>
          </div>
        ) : null}

        <div className="panel list" role="radiogroup" aria-label="انتخاب میکروفون">
          <button
            type="button"
            role="radio"
            aria-checked={effectiveDefault}
            className={`list-row ${effectiveDefault ? "is-selected" : ""}`}
            disabled={prefsBusy || (loading && microphones.length === 0)}
            onClick={() => void selectMicrophone(null, null)}
          >
            <span className="radio" aria-hidden="true" />
            <span className="list-copy">
              <span className="list-title">میکروفون پیش‌فرض سیستم</span>
              <span className="list-desc">
                همون میکروفونی که ویندوز یا لینوکس خودش انتخاب کرده.
              </span>
            </span>
          </button>

          {loading && microphones.length === 0
            ? [0, 1, 2].map((item) => (
                <div className="list-row is-skeleton" key={item} aria-hidden="true">
                  <span className="skeleton skeleton-dot" />
                  <div className="list-copy">
                    <span className="skeleton skeleton-line skeleton-line-lg" />
                    <span className="skeleton skeleton-line skeleton-line-sm" />
                  </div>
                </div>
              ))
            : null}

          {!loading && !loadError && microphones.length === 0 ? (
            <div className="list-empty">
              <Mic size={18} />
              <span>هیچ میکروفونی پیدا نشد؛ ببین درست وصله و دوباره تازه‌سازی کن.</span>
            </div>
          ) : null}

          {microphones.map((mic) => {
            const selected = settings.microphoneId === mic.id;
            const meta = micMeta(mic);
            return (
              <button
                type="button"
                role="radio"
                aria-checked={selected}
                key={mic.id}
                className={`list-row ${selected ? "is-selected" : ""} ${
                  !mic.isAvailable ? "is-unavailable" : ""
                }`}
                disabled={prefsBusy || !mic.isAvailable}
                onClick={() => void selectMicrophone(mic.id, mic.name)}
              >
                <span className="radio" aria-hidden="true" />
                <span className="list-copy">
                  <span className="list-title">
                    {mic.name}
                    {!mic.isAvailable ? (
                      <span className="badge badge-danger">در دسترس نیست</span>
                    ) : null}
                  </span>
                  {meta ? <span className="list-desc">{meta}</span> : null}
                </span>
              </button>
            );
          })}
        </div>
      </section>

      <section className="section">
        <h2 className="section-title">تست زنده</h2>
        <div className="panel test-panel">
          <div className="test-device">
            <strong>{activeMic?.name ?? selectedLabel}</strong>
            <small>
              {testing
                ? "تست زنده روشنه؛ یه چند کلمه حرف بزن تا سطح صدا رو ببینی."
                : "برای شروع، دکمهٔ تست رو بزن و یه چند کلمه حرف بزن."}
            </small>
          </div>

          <div className={`meter ${testing ? "is-live" : ""}`}>
            <div className="meter-eq">
              <Equalizer levels={frame?.levels} active={testing && !!frame} tone="cobalt" />
            </div>
            <div className="meter-row">
              <div className="vu-track" dir="ltr">
                <div className="vu-fill" style={{ width: `${livePct}%` }} />
                <div className="vu-peak" style={{ left: `${peakPct}%` }} />
              </div>
              <div className={`vu-db ${isLoud ? "is-loud" : ""}`}>
                <span>{testing && frame ? formatDb(frame.db) : "−∞"}</span>
                <small>dB</small>
              </div>
            </div>
          </div>

          <div className="test-status">
            <span className={`live-dot ${testing ? "is-on" : ""}`} aria-hidden="true" />
            <span>{statusText}</span>
          </div>

          {testError ? (
            <div className="callout callout-danger" role="alert">
              <AlertTriangle size={16} />
              <div>
                <strong>تست شروع نشد</strong>
                <p>{testError}</p>
              </div>
            </div>
          ) : null}

          {testing ? (
            <button
              type="button"
              className="btn btn-secondary btn-block"
              disabled={testBusy}
              onClick={() => void stopTest()}
            >
              <Square size={13} fill="currentColor" />
              پایان تست
            </button>
          ) : (
            <button
              type="button"
              className="btn btn-primary btn-block"
              disabled={testBusy}
              onClick={() => void startTest()}
            >
              <Play size={14} fill="currentColor" />
              {testBusy ? "دارم شروع می‌کنم…" : "شروع تست میکروفون"}
            </button>
          )}
        </div>

        <p className="note">
          اگه سطح صدا تقریباً صفره، تو تنظیمات حریم خصوصی سیستم‌عامل دسترسی میکروفون رو چک کن یا یه
          ورودی دیگه انتخاب کن.
        </p>
      </section>
    </div>
  );
}
