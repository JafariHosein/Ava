import { useEffect, useRef, useState } from "react";
import { AlertTriangle, CheckCircle, Loader, RotateCcw } from "lucide-react";
import { api, errorMessage } from "../lib/api";
import type { HotkeyMode } from "../lib/types";
import {
  DEFAULT_HOTKEY,
  buildAccelerator,
  hotkeyKeycaps,
  isModifierCode,
  isStandaloneCode,
  keyTokenFromCode,
  modLabel,
  modifiersFromEvent,
  standaloneLabel,
  type Modifier,
} from "../lib/hotkey";

const RECORDING_MOD_ORDER: Modifier[] = ["control", "alt", "shift", "super"];
const START_HINT =
  "کلیدها رو با هم نگه دار؛ یا فقط Ctrl راست، Alt راست یا Shift راست رو بزن. واسه انصراف Escape.";

interface HotkeyRecorderProps {
  accelerator: string;
  registered: boolean;
  error: string | null;
  mode: HotkeyMode;
  busy?: boolean;
  onChange: (accelerator: string) => Promise<void>;
}

export function HotkeyRecorder({
  accelerator,
  registered,
  error,
  mode,
  busy = false,
  onChange,
}: HotkeyRecorderProps) {
  const [recording, setRecording] = useState(false);
  const [capturing, setCapturing] = useState(false);
  const [pressedMods, setPressedMods] = useState<Modifier[]>([]);
  const [hint, setHint] = useState<string | null>(null);
  const [localError, setLocalError] = useState<string | null>(null);
  const [success, setSuccess] = useState<string | null>(null);

  const onChangeRef = useRef(onChange);
  const mountedRef = useRef(true);
  const successTimer = useRef<number | null>(null);

  useEffect(() => {
    onChangeRef.current = onChange;
  }, [onChange]);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      if (successTimer.current !== null) window.clearTimeout(successTimer.current);
      void api.setHotkeyCapture(false).catch(() => undefined);
    };
  }, []);

  useEffect(() => {
    if (!recording) return;

    void api.setHotkeyCapture(true).catch(() => undefined);
    setPressedMods([]);
    setHint(START_HINT);
    setLocalError(null);
    setSuccess(null);

    // Modifier codes currently held (left or right) and whether a regular key was pressed
    // during this hold. A lone right-side modifier is committed on release only when the
    // whole hold consisted of modifiers alone.
    const held = new Set<string>();
    let chordUsed = false;
    let finished = false;

    const commit = async (candidate: string) => {
      if (finished) return;
      finished = true;
      setRecording(false);
      setCapturing(true);
      setHint(null);
      setLocalError(null);
      try {
        await onChangeRef.current(candidate);
        if (!mountedRef.current) return;
        setSuccess(`میانبر «${hotkeyKeycaps(candidate).join(" + ")}» ثبت شد و کار می‌کنه.`);
        if (successTimer.current !== null) window.clearTimeout(successTimer.current);
        successTimer.current = window.setTimeout(() => {
          if (mountedRef.current) setSuccess(null);
        }, 4200);
      } catch (err) {
        if (!mountedRef.current) return;
        setLocalError(errorMessage(err));
      } finally {
        if (mountedRef.current) setCapturing(false);
      }
    };

    const handleKeyDown = (event: KeyboardEvent) => {
      event.preventDefault();
      event.stopPropagation();
      if (event.repeat) return;
      if (event.code === "Escape") {
        setRecording(false);
        return;
      }

      if (isModifierCode(event.code)) {
        if (held.size === 0) chordUsed = false;
        held.add(event.code);
        setPressedMods(modifiersFromEvent(event));
        setHint(
          standaloneLabel(event.code)
            ? "همین کلید رو تنها ول کن تا تک‌کلیدی ثبت بشه، یا یه کلید اصلی هم بزن تا ترکیب بشه."
            : "یه کلید اصلی هم بزن؛ برای تک‌کلیدی فقط Ctrl راست، Alt راست یا Shift راست قبوله.",
        );
        return;
      }

      chordUsed = true;
      const mods = modifiersFromEvent(event);
      setPressedMods(mods);

      const token = keyTokenFromCode(event.code);
      if (!token) {
        setHint("این کلید برای میانبر کار نمی‌کنه؛ یه کلید دیگه امتحان کن.");
        return;
      }
      if (mods.length === 0) {
        setHint(
          "حداقل یکی از Ctrl، Alt، Shift یا Super رو نگه دار، یا فقط Ctrl راست، Alt راست یا Shift راست رو بزن.",
        );
        return;
      }

      void commit(buildAccelerator(mods, token));
    };

    const handleKeyUp = (event: KeyboardEvent) => {
      event.preventDefault();
      event.stopPropagation();
      const wasHeld = held.delete(event.code);
      setPressedMods(modifiersFromEvent(event));
      if (!wasHeld || chordUsed || held.size > 0) return;

      if (isStandaloneCode(event.code)) {
        void commit(event.code);
      } else if (isModifierCode(event.code)) {
        setHint(
          "کلیدهای سمت چپ تنها ثبت نمی‌شن؛ Ctrl راست، Alt راست یا Shift راست رو امتحان کن.",
        );
      }
    };

    const handleWindowBlur = () => {
      setRecording(false);
    };

    window.addEventListener("keydown", handleKeyDown, true);
    window.addEventListener("keyup", handleKeyUp, true);
    window.addEventListener("blur", handleWindowBlur);
    return () => {
      window.removeEventListener("keydown", handleKeyDown, true);
      window.removeEventListener("keyup", handleKeyUp, true);
      window.removeEventListener("blur", handleWindowBlur);
      void api.setHotkeyCapture(false).catch(() => undefined);
    };
  }, [recording]);

  const keys = hotkeyKeycaps(accelerator);
  const displayError = localError ?? error;

  return (
    <div className={`recorder ${recording ? "is-recording" : ""}`}>
      <div className="recorder-bar">
        <span className="recorder-caption">میانبر دیکته</span>
        <span className={`recorder-state ${registered ? "is-ok" : "is-bad"}`}>
          <span className="status-dot" aria-hidden="true" />
          {registered ? "فعال" : "غیرفعال"}
        </span>
      </div>

      <div className="recorder-main">
        <div className="recorder-display" aria-live="polite">
          {recording ? (
            <>
              <div className="keycaps keycaps-lg" dir="ltr">
                {RECORDING_MOD_ORDER.map((mod) => {
                  const lit = pressedMods.includes(mod);
                  return (
                    <span className="key-group" key={mod}>
                      <kbd className={`keycap keycap-mod ${lit ? "is-lit" : ""}`}>
                        {modLabel(mod)}
                      </kbd>
                    </span>
                  );
                })}
                <span className="key-group">
                  <span className="key-plus">+</span>
                  <kbd className="keycap keycap-ghost">…</kbd>
                </span>
              </div>
              <p className="recorder-hint">
                <span className="rec-dot" aria-hidden="true" />
                {hint}
              </p>
            </>
          ) : (
            <>
              <div className="keycaps keycaps-lg" dir="ltr">
                {keys.length > 0 ? (
                  keys.map((key, index) => (
                    <span className="key-group" key={`${key}-${index}`}>
                      {index > 0 ? <span className="key-plus">+</span> : null}
                      <kbd className="keycap" dir={isStandaloneCode(accelerator) ? "rtl" : undefined}>
                        {key}
                      </kbd>
                    </span>
                  ))
                ) : (
                  <kbd className="keycap keycap-ghost">—</kbd>
                )}
              </div>
              <p className="recorder-hint">
                {capturing
                  ? "دارم ثبتش می‌کنم…"
                  : mode === "toggle"
                    ? "کلیدها رو با هم بزن؛ بعد از ثبت، هر بار زدن میانبر ضبط رو شروع یا تموم می‌کنه."
                    : "کلیدها رو با هم نگه دار، حرف بزن و ول کن."}
              </p>
            </>
          )}
        </div>

        <div className="recorder-actions">
          {recording ? (
            <button type="button" className="btn btn-secondary" onClick={() => setRecording(false)}>
              انصراف
              <span className="btn-kbd">Esc</span>
            </button>
          ) : (
            <>
              <button
                type="button"
                className="btn btn-primary"
                disabled={capturing || busy}
                onClick={() => setRecording(true)}
              >
                {capturing ? <Loader size={15} className="spin" /> : null}
                {capturing ? "دارم ثبت می‌کنم…" : "تغییر میانبر"}
              </button>
              {accelerator !== DEFAULT_HOTKEY ? (
                <button
                  type="button"
                  className="btn btn-ghost"
                  disabled={capturing || busy}
                  onClick={() => void onChange(DEFAULT_HOTKEY).catch(() => undefined)}
                  title="برگردوندن به Ctrl + Alt + Space"
                >
                  <RotateCcw size={14} />
                  پیش‌فرض
                </button>
              ) : null}
            </>
          )}
        </div>
      </div>

      {displayError ? (
        <div className="callout callout-danger" role="alert">
          <AlertTriangle size={16} />
          <div>
            <strong>میانبر ثبت نشد</strong>
            <p>{displayError}</p>
          </div>
        </div>
      ) : null}

      {success ? (
        <div className="callout callout-success" role="status">
          <CheckCircle size={16} />
          <p>{success}</p>
        </div>
      ) : null}
    </div>
  );
}
