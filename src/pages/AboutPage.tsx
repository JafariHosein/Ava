import {
  AlertTriangle,
  Bug,
  CheckCircle2,
  Download,
  ExternalLink,
  Github,
  Loader,
  RefreshCw,
} from "lucide-react";
import { api, errorMessage } from "../lib/api";
import { toFaDigits } from "../lib/format";
import type { EngineStatus } from "../lib/types";
import type { UpdateState } from "../lib/useUpdater";
import { LogoMark } from "../components/Logo";

const REPO_URL = "https://github.com/JafariHosein/Ava";
const ISSUES_URL = `${REPO_URL}/issues`;

interface AboutPageProps {
  version: string;
  engineStatus: EngineStatus;
  updateState: UpdateState;
  onCheckUpdate: () => void;
  onInstallUpdate: () => void;
  pushToast: (tone: "success" | "error" | "info", title: string, detail?: string) => void;
}

function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return toFaDigits(0);
  if (bytes < 1024 * 1024) {
    return `${toFaDigits(Math.max(1, Math.round(bytes / 1024)))} کیلوبایت`;
  }
  return `${toFaDigits((bytes / (1024 * 1024)).toFixed(1))} مگابایت`;
}

function UpdateBody({
  state,
  version,
  onCheck,
  onInstall,
}: {
  state: UpdateState;
  version: string;
  onCheck: () => void;
  onInstall: () => void;
}) {
  const current = toFaDigits(version || "1.0.0");

  switch (state.kind) {
    case "checking":
      return (
        <div className="update-body">
          <span className="update-icon is-wait" aria-hidden="true">
            <Loader size={19} className="spin" />
          </span>
          <div className="update-copy">
            <strong>دارم چک می‌کنم…</strong>
            <p>یه لحظه صبر کن؛ دارم می‌بینم نسخهٔ جدیدتری هست یا نه.</p>
          </div>
        </div>
      );

    case "none":
      return (
        <div className="update-body">
          <span className="update-icon is-ok" aria-hidden="true">
            <CheckCircle2 size={20} />
          </span>
          <div className="update-copy">
            <strong>همه‌چی آپدیتـه</strong>
            <p>نسخهٔ {current} آخرین نسخه‌ایه که منتشر شده.</p>
          </div>
          <button type="button" className="btn btn-ghost update-action" onClick={onCheck}>
            <RefreshCw size={14} />
            دوباره چک کن
          </button>
        </div>
      );

    case "available":
      return (
        <div className="update-body is-stacked">
          <div className="update-row">
            <span className="update-icon is-new" aria-hidden="true">
              <Download size={19} />
            </span>
            <div className="update-copy">
              <strong>نسخهٔ {toFaDigits(state.version)} آماده‌ست!</strong>
              <p>
                {state.notes
                  ? state.notes
                  : "یه نسخهٔ جدیدتر اومده؛ بزن نصبش کنه و خودش برنامه رو دوباره باز می‌کنه."}
              </p>
            </div>
            <button type="button" className="btn btn-primary update-action" onClick={onInstall}>
              <Download size={15} />
              دانلود و نصب
            </button>
          </div>
        </div>
      );

    case "downloading": {
      const percent =
        state.total && state.total > 0
          ? Math.max(0, Math.min(100, Math.round((state.downloaded / state.total) * 100)))
          : null;
      return (
        <div className="update-body is-stacked">
          <div className="update-row">
            <span className="update-icon is-new" aria-hidden="true">
              <Loader size={19} className="spin" />
            </span>
            <div className="update-copy">
              <strong>دارم نسخهٔ {toFaDigits(state.version)} رو می‌گیرم…</strong>
              <p>
                {percent !== null ? `${toFaDigits(percent)}٪ · ` : ""}
                {formatBytes(state.downloaded)}
                {state.total ? ` از ${formatBytes(state.total)}` : ""}
              </p>
            </div>
          </div>
          <div
            className={`update-meter ${percent === null ? "is-indeterminate" : ""}`}
            role="progressbar"
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={percent ?? undefined}
          >
            <span style={percent !== null ? { width: `${percent}%` } : undefined} />
          </div>
        </div>
      );
    }

    case "installing":
      return (
        <div className="update-body">
          <span className="update-icon is-wait" aria-hidden="true">
            <Loader size={19} className="spin" />
          </span>
          <div className="update-copy">
            <strong>دارم نصبش می‌کنم…</strong>
            <p>برنامه یه لحظه بسته می‌شه و با نسخهٔ {toFaDigits(state.version)} دوباره باز می‌شه.</p>
          </div>
        </div>
      );

    case "error":
      return (
        <div className="update-body">
          <span className="update-icon is-bad" aria-hidden="true">
            <AlertTriangle size={19} />
          </span>
          <div className="update-copy">
            <strong>چک کردن آپدیت نشد</strong>
            <p>{state.message}</p>
          </div>
          <button type="button" className="btn btn-secondary update-action" onClick={onCheck}>
            <RefreshCw size={14} />
            دوباره امتحان کن
          </button>
        </div>
      );

    case "idle":
    default:
      return (
        <div className="update-body">
          <span className="update-icon" aria-hidden="true">
            <RefreshCw size={19} />
          </span>
          <div className="update-copy">
            <strong>دنبال نسخهٔ جدید بگرد</strong>
            <p>آوا از گیت‌هاب چک می‌کنه نسخهٔ جدیدتری هست یا نه و اگه بود خودش نصبش می‌کنه.</p>
          </div>
          <button type="button" className="btn btn-secondary update-action" onClick={onCheck}>
            <RefreshCw size={14} />
            چک کردن آپدیت
          </button>
        </div>
      );
  }
}

export function AboutPage({
  version,
  engineStatus,
  updateState,
  onCheckUpdate,
  onInstallUpdate,
  pushToast,
}: AboutPageProps) {
  const openLink = async (url: string) => {
    try {
      await api.openExternal(url);
    } catch (err) {
      pushToast("error", "باز کردن لینک نشد", errorMessage(err));
    }
  };

  return (
    <div className="page about-page">
      <header className="page-head">
        <h1>درباره</h1>
      </header>

      <section className="panel about-hero">
        <LogoMark size={54} className="about-logo" />
        <div className="about-hero-copy">
          <div className="about-hero-line">
            <strong>آوا</strong>
            <span className="about-version">نسخهٔ {toFaDigits(version || "1.0.0")}</span>
          </div>
          <p>
            دیکتهٔ فارسیِ آفلاین برای ویندوز و لینوکس؛ هر جا باشی میانبر رو نگه می‌داری، حرف می‌زنی و
            متن رو همین‌جا روی رایانه‌ت تایپ می‌کنه.
          </p>
        </div>
      </section>

      {engineStatus.state === "error" ? (
        <div className="callout callout-danger about-engine-error" role="alert">
          <AlertTriangle size={16} />
          <div>
            <strong>موتور لود نشد</strong>
            <p>{engineStatus.message ?? "فایل‌های مدل در دسترس نیستن."}</p>
          </div>
        </div>
      ) : null}

      <section className="section">
        <h2 className="section-title">آپدیت</h2>
        <div className="panel update-panel" aria-live="polite">
          <UpdateBody
            state={updateState}
            version={version}
            onCheck={onCheckUpdate}
            onInstall={onInstallUpdate}
          />
        </div>
      </section>

      <section className="section">
        <h2 className="section-title">لینک‌ها</h2>
        <div className="panel about-links">
          <button type="button" className="about-link" onClick={() => void openLink(REPO_URL)}>
            <Github size={17} strokeWidth={1.8} />
            <span className="about-link-copy">
              <strong>مخزن آوا تو گیت‌هاب</strong>
              <span dir="ltr">github.com/JafariHosein/Ava</span>
            </span>
            <ExternalLink size={14} className="about-link-arrow" />
          </button>
          <button
            type="button"
            className="about-link"
            onClick={() => void openLink(ISSUES_URL)}
          >
            <Bug size={17} strokeWidth={1.8} />
            <span className="about-link-copy">
              <strong>گزارش مشکل یا پیشنهاد</strong>
              <span>اگه چیزی درست کار نکرد یا ایده‌ای داری، بهم بگو.</span>
            </span>
            <ExternalLink size={14} className="about-link-arrow" />
          </button>
        </div>
      </section>

      <p className="about-foot">
        ساخته‌شده با TinyASR، Silero VAD و فونت Arad · مجوز MIT
      </p>
    </div>
  );
}
