import { useEffect, useMemo, useRef, useState } from "react";
import {
  Check,
  Clock,
  Copy,
  CornerDownLeft,
  FlaskConical,
  Mic,
  Search,
  Timer,
  Trash2,
  X,
} from "lucide-react";
import { api, errorMessage } from "../lib/api";
import { formatAudioDuration, formatElapsed, formatTimestamp, toFaDigits } from "../lib/format";
import type { HistoryEntry, TabId } from "../lib/types";
import { ConfirmDialog } from "../components/ConfirmDialog";

interface HistoryPageProps {
  history: HistoryEntry[];
  onRefresh: () => Promise<void>;
  onNavigate: (tab: TabId) => void;
  pushToast: (tone: "success" | "error" | "info", title: string, detail?: string) => void;
}

type SourceFilter = "all" | "dictation" | "test";

const COLLAPSE_THRESHOLD = 170;

export function HistoryPage({ history, onRefresh, onNavigate, pushToast }: HistoryPageProps) {
  const [query, setQuery] = useState("");
  const [sourceFilter, setSourceFilter] = useState<SourceFilter>("all");
  const [expanded, setExpanded] = useState<Set<string>>(new Set());
  const [busyId, setBusyId] = useState<string | null>(null);
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const [confirmClear, setConfirmClear] = useState(false);
  const [clearing, setClearing] = useState(false);
  const copiedTimer = useRef<number | null>(null);
  const mountedRef = useRef(true);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      if (copiedTimer.current !== null) window.clearTimeout(copiedTimer.current);
    };
  }, []);

  const counts = useMemo(
    () => ({
      all: history.length,
      dictation: history.filter((entry) => entry.source === "dictation").length,
      test: history.filter((entry) => entry.source === "test").length,
    }),
    [history],
  );

  const filtered = useMemo(() => {
    const needle = query.trim().toLowerCase();
    return history.filter((entry) => {
      if (sourceFilter !== "all" && entry.source !== sourceFilter) return false;
      if (!needle) return true;
      return entry.text.toLowerCase().includes(needle);
    });
  }, [history, query, sourceFilter]);

  const toggleExpanded = (id: string) => {
    setExpanded((previous) => {
      const next = new Set(previous);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const handleCopy = async (entry: HistoryEntry) => {
    try {
      await api.copyHistory(entry.id);
      if (!mountedRef.current) return;
      setCopiedId(entry.id);
      if (copiedTimer.current !== null) window.clearTimeout(copiedTimer.current);
      copiedTimer.current = window.setTimeout(() => {
        if (mountedRef.current) setCopiedId((current) => (current === entry.id ? null : current));
      }, 1800);
      pushToast("success", "کپی شد!", "حالا با Ctrl+V هر جا خواستی بچسبونش.");
    } catch (err) {
      pushToast("error", "کپی نشد", errorMessage(err));
    }
  };

  const handleRetype = async (entry: HistoryEntry) => {
    if (busyId) return;
    setBusyId(entry.id);
    try {
      await api.retypeHistory(entry.id);
      // The backend hides this window and shows a countdown overlay before typing.
    } catch (err) {
      pushToast("error", "تایپ دوباره نشد", errorMessage(err));
    } finally {
      if (mountedRef.current) setBusyId(null);
    }
  };

  const handleDelete = async (entry: HistoryEntry) => {
    if (busyId) return;
    setBusyId(entry.id);
    try {
      await api.deleteHistory(entry.id);
      await onRefresh();
      pushToast("info", "از تاریخچه پاک شد");
    } catch (err) {
      pushToast("error", "حذف نشد", errorMessage(err));
    } finally {
      if (mountedRef.current) setBusyId(null);
    }
  };

  const handleClear = async () => {
    if (clearing) return;
    setClearing(true);
    try {
      await api.clearHistory();
      await onRefresh();
      setConfirmClear(false);
      setExpanded(new Set());
      pushToast("success", "تاریخچه پاک شد");
    } catch (err) {
      pushToast("error", "پاک کردن تاریخچه نشد", errorMessage(err));
    } finally {
      if (mountedRef.current) setClearing(false);
    }
  };

  const hasActiveFilter = query.trim().length > 0 || sourceFilter !== "all";

  return (
    <div className="page">
      <header className="page-head">
        <h1>تاریخچه</h1>
        <p className="page-lead">
          متن‌هایی که دیکته کردی یا تو تست تبدیل ساختی، همین‌جا روی رایانه‌ت می‌مونن؛ می‌تونی
          بگردی، کپی بگیری، دوباره تایپ کنی یا پاکشون کنی.
        </p>
      </header>

      {history.length === 0 ? (
        <div className="panel empty-state">
          <span className="empty-icon" aria-hidden="true">
            <Mic size={20} />
          </span>
          <h2>هنوز هیچی اینجا نیست</h2>
          <p>
            میانبر دیکته رو تو هر برنامه‌ای نگه دار و حرف بزن، یا تو تست تبدیل یه نمونهٔ صوتی
            بساز. نتیجهٔ هر دوشون همین‌جا ذخیره می‌شه.
          </p>
          <div className="empty-actions">
            <button type="button" className="btn btn-primary" onClick={() => onNavigate("lab")}>
              <FlaskConical size={15} />
              برو به تست تبدیل
            </button>
            <button type="button" className="btn btn-ghost" onClick={() => onNavigate("hotkey")}>
              میانبر دیکته رو ببین
            </button>
          </div>
        </div>
      ) : (
        <>
          <div className="toolbar">
            <div className="search-box">
              <Search size={15} aria-hidden="true" />
              <input
                type="text"
                value={query}
                onChange={(event) => setQuery(event.target.value)}
                placeholder="بگرد تو متن‌ها…"
                aria-label="جست‌وجو تو تاریخچه"
                spellCheck={false}
              />
              {query ? (
                <button
                  type="button"
                  className="search-clear"
                  onClick={() => setQuery("")}
                  aria-label="پاک کردن جست‌وجو"
                >
                  <X size={14} />
                </button>
              ) : null}
            </div>

            <div className="segmented" role="tablist" aria-label="فیلتر منبع متن">
              {(
                [
                  { id: "all", label: "همه", count: counts.all },
                  { id: "dictation", label: "دیکته", count: counts.dictation },
                  { id: "test", label: "تست", count: counts.test },
                ] as { id: SourceFilter; label: string; count: number }[]
              ).map((item) => (
                <button
                  key={item.id}
                  type="button"
                  role="tab"
                  aria-selected={sourceFilter === item.id}
                  className={`segment ${sourceFilter === item.id ? "is-active" : ""}`}
                  onClick={() => setSourceFilter(item.id)}
                >
                  {item.label}
                  <span className="segment-count">{toFaDigits(item.count)}</span>
                </button>
              ))}
            </div>

            <button
              type="button"
              className="btn btn-ghost btn-sm btn-danger-text toolbar-clear"
              onClick={() => setConfirmClear(true)}
              title="پاک کردن همهٔ متن‌های تاریخچه"
            >
              <Trash2 size={14} />
              پاک کردن همه
            </button>
          </div>

          {filtered.length === 0 ? (
            <div className="panel empty-inline">
              <span>با این جست‌وجو یا فیلتر چیزی پیدا نشد.</span>
              <button
                type="button"
                className="link-btn"
                onClick={() => {
                  setQuery("");
                  setSourceFilter("all");
                }}
              >
                پاک کردن فیلترها
              </button>
            </div>
          ) : (
            <div className="panel list history-list">
              {filtered.map((entry) => {
                const isLong = entry.text.length > COLLAPSE_THRESHOLD;
                const isExpanded = expanded.has(entry.id);
                const isTest = entry.source === "test";
                const isBusy = busyId === entry.id;
                const isCopied = copiedId === entry.id;
                return (
                  <article className="history-row" key={entry.id}>
                    <div className="history-text-wrap">
                      <p className={`history-text ${isLong && !isExpanded ? "is-clamped" : ""}`}>
                        {entry.text}
                      </p>
                      {isLong ? (
                        <button
                          type="button"
                          className="link-btn text-toggle"
                          onClick={() => toggleExpanded(entry.id)}
                        >
                          {isExpanded ? "کمتر نشون بده" : "همه‌ش رو نشون بده"}
                        </button>
                      ) : null}
                    </div>

                    <div className="history-foot">
                      <div className="history-meta">
                        <span className={`badge ${isTest ? "badge-neutral" : "badge-accent"}`}>
                          {isTest ? "تست تبدیل" : "دیکته"}
                        </span>
                        <span className="meta-item" title="زمان ثبت">
                          <Clock size={12} />
                          {formatTimestamp(entry.createdAt)}
                        </span>
                        <span className="meta-item" title="مدت صدا">
                          <Mic size={12} />
                          {formatAudioDuration(entry.durationMs)}
                        </span>
                        {entry.elapsedMs !== null && entry.elapsedMs !== undefined ? (
                          <span className="meta-item" title="زمان تبدیل">
                            <Timer size={12} />
                            {formatElapsed(entry.elapsedMs)}
                          </span>
                        ) : null}
                      </div>
                      <div className="history-actions">
                        <button
                          type="button"
                          className={`btn btn-ghost btn-xs ${isCopied ? "is-success" : ""}`}
                          onClick={() => void handleCopy(entry)}
                          title="کپی تو کلیپ‌بورد"
                        >
                          {isCopied ? <Check size={13} /> : <Copy size={13} />}
                          {isCopied ? "کپی شد" : "کپی"}
                        </button>
                        <button
                          type="button"
                          className="btn btn-ghost btn-xs"
                          disabled={isBusy || busyId !== null}
                          onClick={() => void handleRetype(entry)}
                          title="پنجره بسته می‌شه و متن تو پنجرهٔ فعال تایپ می‌شه"
                        >
                          <CornerDownLeft size={13} />
                          تایپ دوباره
                        </button>
                        <button
                          type="button"
                          className="icon-btn icon-btn-sm icon-btn-danger"
                          disabled={isBusy || busyId !== null}
                          onClick={() => void handleDelete(entry)}
                          aria-label="حذف این متن از تاریخچه"
                          title="حذف"
                        >
                          <Trash2 size={14} />
                        </button>
                      </div>
                    </div>
                  </article>
                );
              })}
            </div>
          )}

          {hasActiveFilter && filtered.length > 0 ? (
            <p className="list-footnote">
              {toFaDigits(filtered.length)} مورد از {toFaDigits(history.length)} متن نشون داده
              می‌شه.
            </p>
          ) : null}
        </>
      )}

      <ConfirmDialog
        open={confirmClear}
        title="کل تاریخچه پاک بشه؟"
        description="همهٔ متن‌های ذخیره‌شده برای همیشه حذف می‌شن و راه برگشتی نیست."
        confirmLabel="آره، همه رو پاک کن"
        busy={clearing}
        onConfirm={() => void handleClear()}
        onCancel={() => setConfirmClear(false)}
      />
    </div>
  );
}
