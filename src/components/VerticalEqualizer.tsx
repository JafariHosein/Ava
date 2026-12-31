import { useEffect, useRef, type CSSProperties } from "react";

/** Rows of the vertical voiceprint, stacked around the middle row. */
export const VEQ_ROWS = 21;

const CENTER = (VEQ_ROWS - 1) / 2;

/** Spectrum band sampled by each row: bass in the middle, treble toward the top/bottom tips. */
const BAND_BY_ROW = Array.from({ length: VEQ_ROWS }, (_, row) => {
  const depth = Math.abs(row - CENTER) / CENTER;
  return Math.round(Math.pow(depth, 1.15) * 20);
});

/** Resting spindle: wide in the middle and tapering toward the tips. */
function idleShape(depth: number): number {
  return 0.2 + (1 - depth) * 0.34;
}

export type VerticalEqualizerMode = "live" | "busy" | "rest";

interface VerticalEqualizerProps {
  levels?: number[];
  mode: VerticalEqualizerMode;
  className?: string;
}

/**
 * Dedicated meter for the tall left/right overlay. Instead of rotating the horizontal bars it
 * draws a centered voiceprint: 21 rounded horizontal bars that breathe like a spindle while
 * idle, stretch with the spectrum while listening and ripple outward while processing.
 */
export function VerticalEqualizer({ levels, mode, className = "" }: VerticalEqualizerProps) {
  const barsRef = useRef<Array<HTMLElement | null>>([]);
  const levelsRef = useRef<number[] | undefined>(levels);
  levelsRef.current = levels;

  // Live mode drives the CSS variables straight on the DOM nodes, so the 60 fps motion never
  // re-renders React. In silence the bars keep breathing with a soft idle shape.
  useEffect(() => {
    const bars = barsRef.current;
    const apply = (scales: number[]) => {
      for (let row = 0; row < VEQ_ROWS; row += 1) {
        bars[row]?.style.setProperty("--veq-scale", (scales[row] ?? 0.2).toFixed(3));
      }
    };
    const still = BAND_BY_ROW.map((_, row) => idleShape(Math.abs(row - CENTER) / CENTER));

    if (mode !== "live") {
      apply(still);
      return;
    }

    const reduce = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    if (reduce) {
      apply(still);
      return;
    }

    let raf = 0;
    const started = performance.now();
    const tick = (now: number) => {
      const t = (now - started) / 1000;
      const live = levelsRef.current;
      const next = new Array<number>(VEQ_ROWS);
      for (let row = 0; row < VEQ_ROWS; row += 1) {
        const depth = Math.abs(row - CENTER) / CENTER;
        const band = BAND_BY_ROW[row] ?? 0;
        const energy = Math.max(0, Math.min(1, live?.[band] ?? 0));
        // Slow breathing wave traveling from the center to the tips, plus a faint shimmer.
        const breathe = 1 + 0.11 * Math.sin(t * 2.1 - depth * 2.8) + 0.045 * Math.sin(t * 1.35 + row * 0.62);
        const base = idleShape(depth) * breathe;
        const react = energy * 0.56 * (1 - depth * 0.22);
        next[row] = Math.max(0.08, Math.min(1, base + react));
      }
      apply(next);
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, [mode]);

  return (
    <div className={`veq veq-mode-${mode} ${className}`} aria-hidden="true" dir="ltr">
      {BAND_BY_ROW.map((_, row) => {
        const depth = Math.abs(row - CENTER) / CENTER;
        const style = {
          "--veq-delay": `${(depth * 0.62).toFixed(3)}s`,
        } as CSSProperties;
        return (
          <span className="veq-row" style={style} key={row}>
            <i
              ref={(el) => {
                barsRef.current[row] = el;
              }}
            />
          </span>
        );
      })}
    </div>
  );
}
