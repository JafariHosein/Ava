import type { CSSProperties } from "react";
import { Monitor } from "lucide-react";
import type { OverlayPosition, OverlaySize, PreferencesPatch, Settings } from "../lib/types";

interface OverlayPageProps {
  settings: Settings;
  prefsBusy: boolean;
  onUpdatePreferences: (changes: Partial<PreferencesPatch>) => Promise<boolean>;
}

interface SizeOption {
  id: OverlaySize;
  label: string;
  hint: string;
}

interface PositionOption {
  id: OverlayPosition;
  label: string;
  hint: string;
}

const SIZES: SizeOption[] = [
  { id: "compact", label: "کوچیک", hint: "جمع‌وجوره و کمتر رو صفحه رو می‌گیره" },
  { id: "medium", label: "متوسط", hint: "اندازهٔ عادی؛ برای بیشتر صفحه‌ها مناسبه" },
  { id: "large", label: "بزرگ", hint: "خوش‌خوندن‌تره؛ به‌درد صفحه‌های بزرگ می‌خوره" },
];

const POSITIONS: PositionOption[] = [
  { id: "top", label: "بالا", hint: "وسط بالا" },
  { id: "left", label: "چپ", hint: "کنار چپ صفحه" },
  { id: "right", label: "راست", hint: "کنار راست صفحه" },
  { id: "bottom", label: "پایین", hint: "وسط پایین" },
];

const DEFAULT_SIZE: OverlaySize = "medium";
const DEFAULT_POSITION: OverlayPosition = "bottom";

function sizeLabel(size: OverlaySize): string {
  return SIZES.find((item) => item.id === size)?.label ?? "متوسط";
}

function positionLabel(position: OverlayPosition): string {
  return POSITIONS.find((item) => item.id === position)?.label ?? "پایین";
}

function PreviewOverlay({ vertical }: { vertical: boolean }) {
  const bars = vertical ? 6 : 9;
  return (
    <div className="ovp-overlay" aria-hidden="true">
      <span className="ovp-orb" />
      <span className={`ovp-bars ${vertical ? "is-vertical" : ""}`}>
        {Array.from({ length: bars }, (_, index) => (
          <i key={index} style={{ "--i": index } as CSSProperties} />
        ))}
      </span>
    </div>
  );
}

export function OverlayPage({ settings, prefsBusy, onUpdatePreferences }: OverlayPageProps) {
  const { overlaySize, overlayPosition } = settings;
  const vertical = overlayPosition === "left" || overlayPosition === "right";
  const isDefault = overlaySize === DEFAULT_SIZE && overlayPosition === DEFAULT_POSITION;

  return (
    <div className="page">
      <header className="page-head">
        <h1>پنل شناور</h1>
        <p className="page-lead">
          همون کادر کوچیکی که وقتی حرف می‌زنی میاد رو صفحه. اندازه‌ش رو خودت تعیین کن و بگو کجای
          صفحه بشینه؛ اگه بذاریش چپ یا راست، خودش عمودی می‌شه.
        </p>
      </header>

      <div className="ov-layout">
        <div className="ov-controls">
          <section className="section ov-section-first">
            <h2 className="section-title">اندازه</h2>
            <div className="panel list" role="radiogroup" aria-label="اندازهٔ پنل شناور">
              {SIZES.map((option) => {
                const selected = overlaySize === option.id;
                return (
                  <button
                    type="button"
                    role="radio"
                    aria-checked={selected}
                    key={option.id}
                    className={`list-row ov-size-row ${selected ? "is-selected" : ""}`}
                    disabled={prefsBusy}
                    onClick={() => void onUpdatePreferences({ overlaySize: option.id })}
                  >
                    <span className="radio" aria-hidden="true" />
                    <span className="list-copy">
                      <span className="list-title">{option.label}</span>
                      <span className="list-desc">{option.hint}</span>
                    </span>
                    <span className="ov-size-glyph" data-size={option.id} aria-hidden="true">
                      <i />
                      <i />
                      <i />
                      <i />
                    </span>
                  </button>
                );
              })}
            </div>
          </section>

          <section className="section">
            <h2 className="section-title">جای پنل رو صفحه</h2>
            <div className="panel ov-pos-panel">
              <div className="ov-pos-grid" role="radiogroup" aria-label="جای پنل شناور">
                {POSITIONS.map((option) => {
                  const selected = overlayPosition === option.id;
                  return (
                    <button
                      type="button"
                      role="radio"
                      aria-checked={selected}
                      key={option.id}
                      data-pos={option.id}
                      className={`ov-pos-option ${selected ? "is-selected" : ""}`}
                      disabled={prefsBusy}
                      onClick={() => void onUpdatePreferences({ overlayPosition: option.id })}
                    >
                      <span className="ov-pos-label">{option.label}</span>
                      <span className="ov-pos-hint">{option.hint}</span>
                    </button>
                  );
                })}
                <div className="ov-pos-screen" aria-hidden="true">
                  <Monitor size={18} strokeWidth={1.7} />
                  <span>صفحه</span>
                </div>
              </div>
            </div>
          </section>

          <p className="note">
            پنل شناور فقط موقع دیکته ظاهر می‌شه، کلیک‌پذیر نیست و فوکوس رو هم از برنامه‌ای که توش
            تایپ می‌کنی نمی‌گیره.
          </p>
        </div>

        <aside className="ov-preview-col" aria-label="پیش‌نمایش پنل شناور">
          <div className="ovp-frame">
            <div
              className="ovp-screen"
              data-position={overlayPosition}
              data-size={overlaySize}
            >
              <div className="ovp-page" aria-hidden="true">
                <span className="ovp-page-bar" />
                <span className="ovp-page-line" />
                <span className="ovp-page-line is-short" />
                <span className="ovp-page-line" />
              </div>
              <PreviewOverlay vertical={vertical} />
            </div>
          </div>
          <div className="ovp-caption">
            <strong>{positionLabel(overlayPosition)} صفحه</strong>
            <span>
              {vertical ? "عمودی" : "افقی"} · اندازهٔ {sizeLabel(overlaySize)}
            </span>
          </div>
          {!isDefault ? (
            <button
              type="button"
              className="link-btn ovp-reset"
              disabled={prefsBusy}
              onClick={() =>
                void onUpdatePreferences({
                  overlaySize: DEFAULT_SIZE,
                  overlayPosition: DEFAULT_POSITION,
                })
              }
            >
              برگردون به حالت عادی
            </button>
          ) : null}
        </aside>
      </div>
    </div>
  );
}
