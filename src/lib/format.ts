const FA_DIGITS = ["۰", "۱", "۲", "۳", "۴", "۵", "۶", "۷", "۸", "۹"];

export function toFaDigits(value: string | number): string {
  return String(value).replace(/[0-9]/g, (digit) => FA_DIGITS[Number(digit)]);
}

export function fromFaDigits(value: string): string {
  return value.replace(/[۰-۹]/g, (digit) => String(FA_DIGITS.indexOf(digit)));
}

/** Seconds with one decimal, Persian digits and Persian decimal separator. */
export function formatSeconds(ms: number, digits = 1): string {
  const seconds = Math.max(0, ms) / 1000;
  return toFaDigits(seconds.toFixed(digits)).replace(".", "٫");
}

export function formatAudioDuration(ms: number): string {
  if (ms < 1000) return `${toFaDigits(Math.round(ms))} میلی‌ثانیه`;
  const seconds = ms / 1000;
  if (seconds < 60) return `${formatSeconds(ms, seconds < 10 ? 1 : 0)} ثانیه`;
  const totalSeconds = Math.round(seconds);
  const minutes = Math.floor(totalSeconds / 60);
  const rest = totalSeconds % 60;
  return `${toFaDigits(minutes)}:${toFaDigits(String(rest).padStart(2, "0"))} دقیقه`;
}

export function formatElapsed(ms: number | null | undefined): string {
  if (ms === null || ms === undefined) return "—";
  if (ms < 1000) return `${toFaDigits(Math.max(1, Math.round(ms)))} میلی‌ثانیه`;
  return `${formatSeconds(ms, 2)} ثانیه`;
}

/** Recording timer: mm:ss.t */
export function formatTimer(ms: number): string {
  const total = Math.max(0, ms);
  const minutes = Math.floor(total / 60000);
  const seconds = Math.floor((total % 60000) / 1000);
  const tenths = Math.floor((total % 1000) / 100);
  return `${toFaDigits(String(minutes).padStart(2, "0"))}:${toFaDigits(
    String(seconds).padStart(2, "0"),
  )}٫${toFaDigits(tenths)}`;
}

export function formatDb(db: number): string {
  if (!Number.isFinite(db) || db <= -89) return "−∞";
  return toFaDigits(db.toFixed(0)).replace("-", "−");
}

export function formatSampleRate(rate: number | null | undefined): string {
  if (!rate) return "—";
  if (rate % 1000 === 0) return `${toFaDigits(rate / 1000)} کیلوهرتز`;
  return `${toFaDigits((rate / 1000).toFixed(1))} کیلوهرتز`;
}

function faTimeFormatter(options: Intl.DateTimeFormatOptions): Intl.DateTimeFormat {
  try {
    return new Intl.DateTimeFormat("fa-IR-u-ca-persian", options);
  } catch {
    return new Intl.DateTimeFormat("fa-IR", options);
  }
}

function sameDay(a: Date, b: Date): boolean {
  return (
    a.getFullYear() === b.getFullYear() &&
    a.getMonth() === b.getMonth() &&
    a.getDate() === b.getDate()
  );
}

export function formatTimestamp(timestamp: number): string {
  const date = new Date(timestamp);
  if (Number.isNaN(date.getTime())) return "—";
  const now = new Date();
  const time = faTimeFormatter({ hour: "2-digit", minute: "2-digit" }).format(date);
  if (sameDay(date, now)) return `امروز، ${time}`;
  const yesterday = new Date(now);
  yesterday.setDate(now.getDate() - 1);
  if (sameDay(date, yesterday)) return `دیروز، ${time}`;
  const sameYear = date.getFullYear() === now.getFullYear();
  const day = faTimeFormatter(
    sameYear
      ? { month: "long", day: "numeric" }
      : { year: "numeric", month: "long", day: "numeric" },
  ).format(date);
  return `${day}، ${time}`;
}
