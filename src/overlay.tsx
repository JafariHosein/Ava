import { StrictMode, useCallback, useEffect, useRef, useState, type CSSProperties } from "react";
import { createRoot } from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import {
  AlertTriangle,
  Check,
  Copy,
  CornerDownLeft,
  Loader,
  Mic,
  MicOff,
  Timer,
} from "lucide-react";
import { Equalizer, SPECTRUM_BARS } from "./components/Equalizer";
import { VerticalEqualizer } from "./components/VerticalEqualizer";
import { toFaDigits } from "./lib/format";
import type { LevelFrame, OverlayPayload } from "./lib/types";
import "./styles/tokens.css";
import "./styles/overlay.css";

const IDLE: OverlayPayload = { state: "idle", title: "", detail: null };
const ZERO_LEVELS = () => new Array<number>(SPECTRUM_BARS).fill(0);

// The backend sizes the window to these design sizes multiplied by the preset and the monitor
// scale, so the stylesheet can lay out a fixed-size stage and scale it to fill the viewport.
const HORIZONTAL_BASE = { width: 500, height: 116 };
const VERTICAL_BASE = { width: 184, height: 400 };

interface Viewport {
  vertical: boolean;
  scale: number;
}

function readViewport(): Viewport {
  const width = window.innerWidth || HORIZONTAL_BASE.width;
  const height = window.innerHeight || HORIZONTAL_BASE.height;
  const vertical = width < height;
  const base = vertical ? VERTICAL_BASE : HORIZONTAL_BASE;
  const scale = Math.min(width / base.width, height / base.height);
  return { vertical, scale: Number.isFinite(scale) && scale > 0 ? scale : 1 };
}

function formatClock(ms: number): string {
  const totalSeconds = Math.floor(Math.max(0, ms) / 1000);
  const minutes = Math.floor(totalSeconds / 60);
  const seconds = totalSeconds % 60;
  return `${toFaDigits(String(minutes).padStart(2, "0"))}:${toFaDigits(String(seconds).padStart(2, "0"))}`;
}

function countdownDigit(payload: OverlayPayload): string | null {
  if (payload.state !== "countdown") return null;
  const source = `${payload.detail ?? ""} ${payload.title}`;
  const match = source.match(/[۰-۹0-9]/);
  return match ? toFaDigits(match[0]) : null;
}

function StateIcon({ state }: { state: string }) {
  switch (state) {
    case "processing":
    case "retyping":
      return <Loader size={20} className="spin" />;
    case "done":
      return <Check size={22} strokeWidth={2.6} />;
    case "copied":
      return <Copy size={19} />;
    case "empty":
      return <MicOff size={20} />;
    case "short":
      return <Timer size={20} />;
    case "error":
      return <AlertTriangle size={20} />;
    case "countdown":
      return <CornerDownLeft size={20} />;
    case "listening":
    default:
      return <Mic size={20} />;
  }
}

function Overlay() {
  const [payload, setPayload] = useState<OverlayPayload>(IDLE);
  const [displayLevels, setDisplayLevels] = useState<number[]>(ZERO_LEVELS);
  const [elapsedMs, setElapsedMs] = useState(0);
  const [viewport, setViewport] = useState<Viewport>(readViewport);
  const levelsRef = useRef<number[]>(ZERO_LEVELS());

  const syncViewport = useCallback(() => {
    const next = readViewport();
    setViewport((previous) =>
      previous.vertical === next.vertical && Math.abs(previous.scale - next.scale) < 0.002
        ? previous
        : next,
    );
  }, []);

  // The window is resized while hidden when the layout changes; keep the stage in sync both on
  // resize events and whenever a new state is about to be shown.
  useEffect(() => {
    window.addEventListener("resize", syncViewport);
    return () => window.removeEventListener("resize", syncViewport);
  }, [syncViewport]);

  // Subscribe first, then reconcile with a snapshot in case the state was published while
  // this hidden webview was still initializing.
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
      listen<OverlayPayload>("overlay-state", (event) => {
        syncViewport();
        setPayload(event.payload);
      }),
    );
    track(
      listen<LevelFrame>("overlay-levels", (event) => {
        levelsRef.current = event.payload.levels;
      }),
    );

    void invoke<OverlayPayload>("overlay_snapshot")
      .then((snapshot) => {
        if (disposed) return;
        setPayload((current) => (current === IDLE ? snapshot : current));
      })
      .catch(() => undefined);

    return () => {
      disposed = true;
      unlisteners.forEach((unlisten) => unlisten());
    };
  }, [syncViewport]);

  const isListening = payload.state === "listening";
  const isBusy = payload.state === "processing" || payload.state === "retyping";

  // While listening, ease the 28 analyzed bands toward their targets with a fast attack and a
  // slower release so the equalizer feels fluid despite 30 fps backend frames.
  useEffect(() => {
    if (!isListening) {
      levelsRef.current = ZERO_LEVELS();
      setDisplayLevels(ZERO_LEVELS());
      return;
    }
    let raf = 0;
    const tick = () => {
      setDisplayLevels((previous) => {
        const target = levelsRef.current;
        let changed = false;
        const next = new Array<number>(SPECTRUM_BARS);
        for (let index = 0; index < SPECTRUM_BARS; index += 1) {
          const current = previous[index] ?? 0;
          const wanted = Math.max(0, Math.min(1, target[index] ?? 0));
          const factor = wanted > current ? 0.6 : 0.13;
          const value = current + (wanted - current) * factor;
          next[index] = value < 0.002 ? 0 : value;
          if (Math.abs(next[index] - current) > 0.0005) changed = true;
        }
        return changed ? next : previous;
      });
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, [isListening]);

  useEffect(() => {
    if (!isListening) {
      setElapsedMs(0);
      return;
    }
    const started = performance.now();
    setElapsedMs(0);
    const timer = window.setInterval(() => {
      setElapsedMs(performance.now() - started);
    }, 100);
    return () => window.clearInterval(timer);
  }, [isListening]);

  const viewportStyle = { "--ov-scale": viewport.scale } as CSSProperties;
  const stageClass = `ov-stage ${viewport.vertical ? "ov-vertical" : "ov-horizontal"}`;

  if (payload.state === "idle") {
    return (
      <div className="ov-viewport" style={viewportStyle} aria-hidden="true">
        <div className={stageClass} />
      </div>
    );
  }

  const digit = countdownDigit(payload);

  return (
    <div className="ov-viewport" style={viewportStyle}>
      <div className={stageClass}>
        <div className="ov-card" data-state={payload.state} role="status" aria-live="polite">
          <div className="ov-ambient" aria-hidden="true" />

          <div className="ov-orb" aria-hidden="true">
            <span className="ov-orb-halo" />
            <span className="ov-orb-ring" />
            <span className="ov-orb-ring ov-orb-ring-2" />
            <span className="ov-orb-core">
              <StateIcon state={payload.state} />
            </span>
          </div>

          <div className="ov-copy" key={`${payload.state}|${payload.title}`}>
            <div className="ov-title-row">
              <h1 className="ov-title">{payload.title}</h1>
              {isListening ? (
                <span className="ov-timer" dir="ltr">
                  {formatClock(elapsedMs)}
                </span>
              ) : null}
              {isBusy ? <span className="ov-live-tag">زنده</span> : null}
            </div>
            {payload.detail ? <p className="ov-detail">{payload.detail}</p> : null}
          </div>

          <div className="ov-visual">
            {isListening ? (
              viewport.vertical ? (
                <VerticalEqualizer levels={displayLevels} mode="live" className="ov-veq" />
              ) : (
                <Equalizer levels={displayLevels} active tone="cobalt" className="ov-eq" />
              )
            ) : isBusy ? (
              viewport.vertical ? (
                <VerticalEqualizer mode="busy" className="ov-veq" />
              ) : (
                <Equalizer active={false} tone="cobalt" className="ov-eq is-scanning" />
              )
            ) : payload.state === "countdown" && digit ? (
              <span className="ov-count" key={digit}>
                {digit}
              </span>
            ) : viewport.vertical ? (
              <VerticalEqualizer mode="rest" className="ov-veq" />
            ) : (
              <Equalizer active={false} tone="soft" className="ov-eq ov-eq-static" />
            )}
          </div>

          <div className="ov-beam" aria-hidden="true" />
        </div>
      </div>
    </div>
  );
}

const overlayContainer = document.getElementById("overlay-root");
if (overlayContainer) {
  createRoot(overlayContainer).render(
    <StrictMode>
      <Overlay />
    </StrictMode>,
  );
}
