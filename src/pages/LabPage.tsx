import { useCallback, useEffect, useRef, useState } from "react";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import {
  AlertCircle,
  AlertTriangle,
  Check,
  Copy,
  FileAudio,
  Info,
  Loader,
  Mic,
  Play,
  Square,
  Timer,
  Upload,
  X,
} from "lucide-react";
import { api, errorMessage } from "../lib/api";
import {
  formatAudioDuration,
  formatElapsed,
  formatTimer,
  toFaDigits,
} from "../lib/format";
import type {
  ActiveMicrophone,
  EngineStatus,
  LabClipInfo,
  LevelFrame,
  Settings,
  TabId,
  Transcript,
} from "../lib/types";
import { Equalizer } from "../components/Equalizer";

const MAX_RECORD_MS = 180_000;

interface LabPageProps {
  settings: Settings;
  engineStatus: EngineStatus;
  onNavigate: (tab: TabId) => void;
  pushToast: (tone: "success" | "error" | "info", title: string, detail?: string) => void;
}

function engineChip(engine: EngineStatus): { label: string; tone: string } {
  switch (engine.state) {
    case "ready":
      return { label: "موتور آماده‌ست", tone: "is-ok" };
    case "error":
      return { label: "موتور در دسترس نیست", tone: "is-bad" };
    default:
      return { label: "دارم موتور رو لود می‌کنم…", tone: "is-wait" };
  }
}

export function LabPage({ settings, engineStatus, onNavigate, pushToast }: LabPageProps) {
  const [clip, setClip] = useState<LabClipInfo | null>(null);
  const [clipLoading, setClipLoading] = useState(true);

  const [recording, setRecording] = useState(false);
  const [recordStarting, setRecordStarting] = useState(false);
  const [recordStopping, setRecordStopping] = useState(false);
  const [activeMic, setActiveMic] = useState<ActiveMicrophone | null>(null);
  const [elapsedMs, setElapsedMs] = useState(0);
  const [labFrame, setLabFrame] = useState<LevelFrame | null>(null);

  const [importing, setImporting] = useState(false);
  const [transcribing, setTranscribing] = useState(false);
  const [result, setResult] = useState<Transcript | null>(null);
  const [resultError, setResultError] = useState<string | null>(null);
  const [copiedResult, setCopiedResult] = useState(false);

  const startedAtRef = useRef(0);
  const recordingRef = useRef(false);
  const stopRecordingRef = useRef<() => Promise<void>>(async () => undefined);
  const mountedRef = useRef(true);
  const copiedTimer = useRef<number | null>(null);

  recordingRef.current = recording;

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      if (copiedTimer.current !== null) window.clearTimeout(copiedTimer.current);
      if (recordingRef.current) void api.labCancelRecording().catch(() => undefined);
    };
  }, []);

  useEffect(() => {
    let disposed = false;
    const unlisteners: UnlistenFn[] = [];

    void api
      .labGetClip()
      .then((info) => {
        if (!disposed) setClip(info);
      })
      .catch(() => undefined)
      .finally(() => {
        if (!disposed) setClipLoading(false);
      });

    void listen<LevelFrame>("lab-level", (event) => {
      if (!disposed) setLabFrame(event.payload);
    }).then((unlisten) => {
      if (disposed) unlisten();
      else unlisteners.push(unlisten);
    });

    void listen("lab-cancelled", () => {
      if (disposed) return;
      setRecording(false);
      setActiveMic(null);
      setLabFrame(null);
      setElapsedMs(0);
      setRecordStarting(false);
      setRecordStopping(false);
    }).then((unlisten) => {
      if (disposed) unlisten();
      else unlisteners.push(unlisten);
    });

    return () => {
      disposed = true;
      unlisteners.forEach((unlisten) => unlisten());
    };
  }, []);

  useEffect(() => {
    if (!recording) return;
    const timer = window.setInterval(() => {
      const elapsed = performance.now() - startedAtRef.current;
      setElapsedMs(elapsed);
      if (elapsed >= MAX_RECORD_MS) {
        window.clearInterval(timer);
        void stopRecordingRef.current();
      }
    }, 50);
    return () => window.clearInterval(timer);
  }, [recording]);

  const selectedMicLabel =
    settings.microphoneName ?? (settings.microphoneId ? "میکروفون انتخاب‌شده" : "میکروفون پیش‌فرض سیستم");

  const startRecording = async () => {
    if (recording || recordStarting || transcribing || importing) return;
    setRecordStarting(true);
    setResult(null);
    setResultError(null);
    setCopiedResult(false);
    setLabFrame(null);
    try {
      const info = await api.labRecordStart(settings.microphoneId);
      if (!mountedRef.current) return;
      setActiveMic(info);
      startedAtRef.current = performance.now();
      setElapsedMs(0);
      setRecording(true);
    } catch (err) {
      pushToast("error", "ضبط تست شروع نشد", errorMessage(err));
    } finally {
      if (mountedRef.current) setRecordStarting(false);
    }
  };

  const stopRecording = useCallback(async () => {
    if (!recordingRef.current || recordStopping) return;
    setRecordStopping(true);
    try {
      const info = await api.labRecordStop();
      if (!mountedRef.current) return;
      setClip(info);
      setResult(null);
      setResultError(null);
      setRecording(false);
      setActiveMic(null);
      setLabFrame(null);
      setElapsedMs(0);
      pushToast("success", "نمونهٔ صوتی آماده شد", "حالا تبدیلش کن به متن.");
    } catch (err) {
      if (!mountedRef.current) return;
      setRecording(false);
      setActiveMic(null);
      setLabFrame(null);
      setElapsedMs(0);
      pushToast("error", "تموم کردن ضبط نشد", errorMessage(err));
    } finally {
      if (mountedRef.current) setRecordStopping(false);
    }
  }, [recordStopping, pushToast]);

  stopRecordingRef.current = stopRecording;

  const cancelRecording = async () => {
    try {
      await api.labCancelRecording();
    } catch (err) {
      pushToast("error", "لغو ضبط نشد", errorMessage(err));
    } finally {
      setRecording(false);
      setActiveMic(null);
      setLabFrame(null);
      setElapsedMs(0);
    }
  };

  const handleImport = async () => {
    if (recording || importing || transcribing) return;
    try {
      const picked = await open({
        multiple: false,
        directory: false,
        title: "یه فایل صوتی انتخاب کن",
        filters: [
          {
            name: "فایل‌های صوتی",
            extensions: ["wav", "mp3", "m4a", "aac", "ogg", "oga", "flac"],
          },
        ],
      });
      if (!picked || Array.isArray(picked)) return;
      setImporting(true);
      setResult(null);
      setResultError(null);
      setCopiedResult(false);
      try {
        const info = await api.labImportFile(picked);
        if (!mountedRef.current) return;
        setClip(info);
        pushToast("success", "فایل صوتی لود شد", "حالا می‌تونی تبدیلش کنی به متن.");
      } catch (err) {
        pushToast("error", "فایل صوتی لود نشد", errorMessage(err));
      } finally {
        if (mountedRef.current) setImporting(false);
      }
    } catch (err) {
      pushToast("error", "باز کردن پنجرهٔ انتخاب فایل نشد", errorMessage(err));
    }
  };

  const clearClip = async () => {
    if (transcribing || recording) return;
    try {
      await api.labClearClip();
      setClip(null);
      setResult(null);
      setResultError(null);
      setCopiedResult(false);
    } catch (err) {
      pushToast("error", "حذف نمونه نشد", errorMessage(err));
    }
  };

  const transcribe = async () => {
    if (!clip || transcribing || recording) return;
    if (engineStatus.state === "error") {
      setResultError(engineStatus.message ?? "موتور تبدیل گفتار لود نشده.");
      return;
    }
    setTranscribing(true);
    setResult(null);
    setResultError(null);
    setCopiedResult(false);
    try {
      const transcript = await api.labTranscribe();
      if (!mountedRef.current) return;
      setResult(transcript);
    } catch (err) {
      if (!mountedRef.current) return;
      setResultError(errorMessage(err));
    } finally {
      if (mountedRef.current) setTranscribing(false);
    }
  };

  const copyResult = async () => {
    if (!result?.text.trim()) return;
    try {
      await api.copyText(result.text.trim());
      if (!mountedRef.current) return;
      setCopiedResult(true);
      if (copiedTimer.current !== null) window.clearTimeout(copiedTimer.current);
      copiedTimer.current = window.setTimeout(() => {
        if (mountedRef.current) setCopiedResult(false);
      }, 1900);
      pushToast("success", "نتیجه کپی شد!");
    } catch (err) {
      pushToast("error", "کپی نشد", errorMessage(err));
    }
  };

  const engineInfo = engineChip(engineStatus);
  const liveLevels = labFrame?.levels;
  const resultText = result?.text.trim() ?? "";

  return (
    <div className="page">
      <header className="page-head">
        <div className="page-title-row">
          <h1>تست تبدیل</h1>
          <span className={`status-chip ${engineInfo.tone}`}>
            {engineStatus.state === "loading" ? (
              <Loader size={13} className="spin" aria-hidden="true" />
            ) : (
              <span className="status-dot" aria-hidden="true" />
            )}
            {engineInfo.label}
          </span>
        </div>
        <p className="page-lead">
          یه نمونهٔ کوتاه با میکروفون ضبط کن یا یه فایل صوتی که داری رو بارگذاری کن و نتیجهٔ تبدیل
          آفلاین TinyASR رو همین‌جا ببین.
        </p>
      </header>

      {engineStatus.state === "error" ? (
        <div className="callout callout-danger" role="alert">
          <AlertTriangle size={16} />
          <div>
            <strong>موتور تبدیل گفتار لود نشد</strong>
            <p>{engineStatus.message ?? "فایل‌های مدل TinyASR در دسترس نیستن."}</p>
          </div>
        </div>
      ) : null}

      {recording ? (
        <section className="panel record-panel">
          <div className="record-head">
            <span className="record-live">
              <span className="rec-dot" aria-hidden="true" />
              دارم ضبط می‌کنم
            </span>
            <span className="record-mic">
              <Mic size={14} />
              {activeMic?.name ?? selectedMicLabel}
            </span>
          </div>

          <div className="record-timer" dir="ltr" aria-live="off">
            {formatTimer(elapsedMs)}
          </div>

          <div className="record-eq">
            <Equalizer levels={liveLevels} active={!!labFrame} tone="cobalt" />
          </div>

          <p className="record-hint">
            واضح و نزدیک میکروفون حرف بزن؛ با تموم کردن ضبط، نمونه آمادهٔ تبدیل می‌شه.
          </p>

          <div className="record-actions">
            <button
              type="button"
              className="btn btn-primary"
              disabled={recordStopping}
              onClick={() => void stopRecording()}
            >
              {recordStopping ? (
                <Loader size={15} className="spin" />
              ) : (
                <Square size={12} fill="currentColor" />
              )}
              {recordStopping ? "دارم آماده‌ش می‌کنم…" : "پایان ضبط"}
            </button>
            <button
              type="button"
              className="btn btn-ghost"
              disabled={recordStopping}
              onClick={() => void cancelRecording()}
            >
              بی‌خیال ضبط
            </button>
            <span className="record-limit">حداکثر {toFaDigits(3)} دقیقه</span>
          </div>
        </section>
      ) : (
        <>
          <div className="grid-2">
            <section className="panel source-panel">
              <h3 className="panel-title">ضبط با میکروفون</h3>
              <p className="panel-desc">یه چند جملهٔ فارسی بگو و همون‌جا نتیجه رو ببین.</p>
              <div className="source-extra">
                <Mic size={14} />
                <span>{selectedMicLabel}</span>
                <button type="button" className="link-btn" onClick={() => onNavigate("microphone")}>
                  عوض کردن میکروفون
                </button>
              </div>
              <div className="source-action">
                <button
                  type="button"
                  className="btn btn-primary btn-block"
                  disabled={recordStarting || transcribing || importing}
                  onClick={() => void startRecording()}
                >
                  {recordStarting ? (
                    <Loader size={15} className="spin" />
                  ) : (
                    <Mic size={15} />
                  )}
                  {recordStarting ? "دارم به میکروفون وصل می‌شم…" : "شروع ضبط تست"}
                </button>
                <p className="panel-note">
                  ضبط تا ۳ دقیقه؛ نمونه فقط تا وقتی برنامه بازه تو حافظه می‌مونه.
                </p>
              </div>
            </section>

            <section className="panel source-panel">
              <h3 className="panel-title">بارگذاری فایل صوتی</h3>
              <p className="panel-desc">فایلی که داری رو انتخاب کن تا باز و تبدیل بشه.</p>
              <div className="source-extra">
                <span className="formats" dir="ltr" aria-label="قالب‌های پشتیبانی‌شده">
                  WAV · MP3 · M4A · AAC · OGG · FLAC
                </span>
              </div>
              <div className="source-action">
                <button
                  type="button"
                  className="btn btn-secondary btn-block"
                  disabled={importing || transcribing || recordStarting}
                  onClick={() => void handleImport()}
                >
                  {importing ? <Loader size={15} className="spin" /> : <Upload size={15} />}
                  {importing ? "دارم فایل صوتی رو می‌خونم…" : "انتخاب فایل صوتی"}
                </button>
                <p className="panel-note">
                  حداکثر ۵ دقیقه صدا؛ فایل رو رایانهٔ خودت می‌مونه و جایی فرستاده نمی‌شه.
                </p>
              </div>
            </section>
          </div>

          {clipLoading ? (
            <p className="loading-line">
              <Loader size={14} className="spin" />
              دارم نمونهٔ ذخیره‌شده رو چک می‌کنم…
            </p>
          ) : clip ? (
            <section className="panel clip-panel">
              <div className="clip-head">
                <FileAudio size={18} className="clip-icon" />
                <div className="clip-copy">
                  <strong>{clip.name}</strong>
                  <span className="clip-meta">
                    <span
                      className={`badge ${
                        clip.origin === "record" ? "badge-accent" : "badge-neutral"
                      }`}
                    >
                      {clip.origin === "record" ? "ضبط میکروفون" : "فایل صوتی"}
                    </span>
                    {formatAudioDuration(clip.durationMs)}
                  </span>
                </div>
                <button
                  type="button"
                  className="icon-btn icon-btn-sm icon-btn-danger"
                  onClick={() => void clearClip()}
                  disabled={transcribing}
                  aria-label="حذف نمونهٔ صوتی"
                  title="حذف نمونه"
                >
                  <X size={15} />
                </button>
              </div>

              <div className="clip-actions">
                <button
                  type="button"
                  className="btn btn-primary btn-lg"
                  disabled={transcribing || engineStatus.state === "error"}
                  onClick={() => void transcribe()}
                >
                  {transcribing ? (
                    <Loader size={15} className="spin" />
                  ) : (
                    <Play size={14} fill="currentColor" />
                  )}
                  {transcribing
                    ? "دارم تبدیل می‌کنم…"
                    : engineStatus.state === "loading"
                      ? "تبدیل به متن (منتظر موتور)"
                      : "تبدیل به متن"}
                </button>
                <span className="clip-tip">
                  <Info size={13} />
                  تبدیل همین‌جا روی رایانه‌ت و بدون اینترنت انجام می‌شه.
                </span>
              </div>
            </section>
          ) : null}
        </>
      )}

      {transcribing ? (
        <section className="panel loading-panel" aria-live="polite">
          <Loader size={18} className="spin" />
          <div>
            <strong>دارم گفتار رو تبدیل می‌کنم به متن…</strong>
            <p>
              {engineStatus.state === "loading"
                ? "مدل TinyASR اولین بار داره لود می‌شه؛ یه چند لحظه صبر کن."
                : "TinyASR داره نمونرو تحلیل می‌کنه؛ معمولاً کمتر از چند ثانیه طول می‌کشه."}
            </p>
          </div>
        </section>
      ) : null}

      {resultError && !transcribing ? (
        <div className="callout callout-danger" role="alert">
          <AlertTriangle size={16} />
          <div>
            <strong>تبدیل گفتار نشد</strong>
            <p>{resultError}</p>
          </div>
        </div>
      ) : null}

      {result && !transcribing ? (
        <section className="panel result-panel" aria-live="polite">
          <div className="result-head">
            <h3 className="panel-title">نتیجهٔ تبدیل</h3>
            <div className="result-tools">
              <span className="result-stat">
                <Timer size={12} />
                {formatElapsed(result.elapsedMs)}
              </span>
              <span className="result-stat">
                <Mic size={12} />
                {formatAudioDuration(result.durationMs)}
              </span>
              <button
                type="button"
                className={`btn btn-sm btn-secondary ${copiedResult ? "is-success" : ""}`}
                disabled={!resultText}
                onClick={() => void copyResult()}
              >
                {copiedResult ? <Check size={14} /> : <Copy size={14} />}
                {copiedResult ? "کپی شد" : "کپی متن"}
              </button>
            </div>
          </div>

          {resultText ? (
            <p className="result-text">{resultText}</p>
          ) : (
            <div className="result-empty">
              <AlertCircle size={18} />
              <div>
                <strong>از این نمونه متنی تشخیص ندادم</strong>
                <p>
                  شاید صدا خیلی آرومه، نویز داره یا حرف واضحی توش نیست. یه نمونهٔ دیگه امتحان کن.
                </p>
              </div>
            </div>
          )}
        </section>
      ) : null}

      <p className="note">
        نمونه‌های تستی تو تاریخچه با برچسب «تست تبدیل» ذخیره می‌شن؛ خود فایل صوتی جایی رو دیسک
        نوشته نمی‌شه.
      </p>
    </div>
  );
}
