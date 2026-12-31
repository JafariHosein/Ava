import type { CSSProperties } from "react";

export const SPECTRUM_BARS = 28;

/** A quiet but recognizable spectrum silhouette used when the meter is idle. */
const REST_SHAPE = [
  0.16, 0.26, 0.4, 0.56, 0.72, 0.9, 0.66, 0.5, 0.76, 0.96, 0.72, 0.5, 0.34, 0.62, 0.88, 0.7, 0.46,
  0.32, 0.54, 0.8, 0.64, 0.42, 0.28, 0.48, 0.68, 0.5, 0.32, 0.18,
];

interface EqualizerProps {
  levels?: number[];
  active: boolean;
  tone?: "cobalt" | "cyan" | "soft";
  className?: string;
}

export function Equalizer({ levels, active, tone = "cobalt", className = "" }: EqualizerProps) {
  return (
    <div
      className={`eq eq-${tone} ${active ? "is-live" : "is-rest"} ${className}`}
      aria-hidden="true"
      dir="ltr"
    >
      {Array.from({ length: SPECTRUM_BARS }, (_, index) => {
        const live = levels?.[index] ?? 0;
        const scale = active
          ? 0.07 + Math.max(0, Math.min(1, live)) * 0.93
          : 0.16 + (REST_SHAPE[index] ?? 0.3) * 0.34;
        const style = {
          "--eq-scale": scale.toFixed(3),
          "--eq-index": index,
        } as CSSProperties;
        return (
          <span className="eq-bar" style={style} key={index}>
            <i />
          </span>
        );
      })}
    </div>
  );
}
