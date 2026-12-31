import { Info } from "lucide-react";
import { HotkeyRecorder } from "../components/HotkeyRecorder";
import { Switch } from "../components/Switch";
import type { PlatformInfo, PreferencesPatch, Settings } from "../lib/types";

interface HotkeyPageProps {
  settings: Settings;
  hotkeyStatus: {
    registered: boolean;
    accelerator: string | null;
    error: string | null;
  };
  platform: PlatformInfo;
  prefsBusy: boolean;
  onUpdatePreferences: (changes: Partial<PreferencesPatch>) => Promise<boolean>;
  onHotkeyChange: (accelerator: string) => Promise<void>;
}

export function HotkeyPage({
  settings,
  hotkeyStatus,
  platform,
  prefsBusy,
  onUpdatePreferences,
  onHotkeyChange,
}: HotkeyPageProps) {
  const currentAccelerator = hotkeyStatus.accelerator ?? settings.hotkey;
  const osLabel =
    platform.os === "windows" ? "ویندوز" : platform.os === "linux" ? "لینوکس" : platform.os;

  return (
    <div className="page">
      <header className="page-head">
        <h1>میانبر و تایپ</h1>
        <p className="page-lead">
          میانبر رو تو هر برنامه‌ای نگه دار، فارسی حرف بزن و ولش کن؛ آوا صدات رو همین‌جا روی
          رایانه‌ت تبدیل به متن می‌کنه.
        </p>
      </header>

      <section className="panel recorder-panel">
        <HotkeyRecorder
          accelerator={currentAccelerator}
          registered={hotkeyStatus.registered}
          error={hotkeyStatus.error}
          busy={prefsBusy}
          onChange={onHotkeyChange}
        />
      </section>
      <p className="note">
        می‌تونی به‌جای ترکیب کلیدها، فقط <kbd className="inline-key">Ctrl راست</kbd>،{" "}
        <kbd className="inline-key">Alt راست</kbd> یا <kbd className="inline-key">Shift راست</kbd>{" "}
        رو هم تنهایی ثبت کنی. پنل شناور موقع دیکته فوکوس رو نمی‌گیره؛ پس متن دقیقاً تو همون
        برنامه‌ای تایپ می‌شه که توش میانبر رو نگه داشتی.
      </p>

      <section className="section">
        <h2 className="section-title">خروجی متن</h2>
        <div className="panel">
          <div className="row">
            <div className="row-copy">
              <span className="row-title">تایپ خودکار تو برنامهٔ فعال</span>
              <span className="row-desc">
                {settings.typeEnabled
                  ? "متن مستقیم تو همون پنجره‌ای که بازه تایپ می‌شه."
                  : "خاموشه؛ متن می‌ره تو کلیپ‌بورد تا با Ctrl+V بچسبونیش."}
              </span>
            </div>
            <Switch
              checked={settings.typeEnabled}
              disabled={prefsBusy}
              label="تایپ خودکار تو برنامهٔ فعال"
              onChange={(next) => void onUpdatePreferences({ typeEnabled: next })}
            />
          </div>

          <div className={`row ${settings.typeEnabled ? "" : "is-disabled"}`}>
            <div className="row-copy">
              <span className="row-title">یه فاصله بعد از متن بذاره</span>
              <span className="row-desc">
                آخر متن یه فاصله اضافه می‌کنه تا جملهٔ بعدی بهش نچسبه.
              </span>
            </div>
            <Switch
              checked={settings.appendSpace}
              disabled={prefsBusy || !settings.typeEnabled}
              label="یه فاصله بعد از متن بذاره"
              onChange={(next) => void onUpdatePreferences({ appendSpace: next })}
            />
          </div>
        </div>
        <p className="note">
          اگه تایپ مستقیم تو برنامه‌ای نشد، متن خودش می‌ره تو کلیپ‌بورد.
        </p>
      </section>

      <section className="section">
        <h2 className="section-title">سیستم</h2>
        <div className="panel">
          <div className="row">
            <div className="row-copy">
              <span className="row-title">اجرای خودکار وقتی سیستم روشن می‌شه</span>
              <span className="row-desc">
                آوا بی‌صدا تو Tray بالا میاد و همیشه آمادهٔ دیکته‌ست.
              </span>
            </div>
            <Switch
              checked={settings.launchAtStartup}
              disabled={prefsBusy}
              label="اجرای خودکار وقتی سیستم روشن می‌شه"
              onChange={(next) => void onUpdatePreferences({ launchAtStartup: next })}
            />
          </div>
        </div>

        <dl className="facts">
          <div>
            <dt>روش تایپ</dt>
            <dd>{platform.typingMethod}</dd>
          </div>
          <div>
            <dt>سیستم‌عامل</dt>
            <dd>
              {osLabel}
              {platform.session && platform.session !== "desktop" ? ` • ${platform.session}` : ""}
            </dd>
          </div>
          <div>
            <dt>Tray</dt>
            <dd>کلیک روی آیکون آوا تو Tray پنجره رو باز می‌کنه؛ بستن پنجره هم آوا رو نمی‌بنده.</dd>
          </div>
        </dl>
      </section>

      {platform.notes.length > 0 ? (
        <div className="callout callout-warning" role="note">
          <Info size={16} />
          <div>
            <strong>نکتهٔ لینوکس</strong>
            {platform.notes.map((note) => (
              <p key={note}>{note}</p>
            ))}
          </div>
        </div>
      ) : null}
    </div>
  );
}
