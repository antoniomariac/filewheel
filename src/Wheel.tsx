import type { ActionInfo } from "./api";

export const OUTER = 150;
export const INNER = 58;
/** Releasing further than this from the centre cancels. */
export const CANCEL_DISTANCE = OUTER + 70;

/** Which segment is under (x, y)? `null` = centre or outside (cancel). Segment 0 is at 12 o'clock. */
export function hitTest(cx: number, cy: number, x: number, y: number, count: number): number | null {
  if (count === 0) return null;
  const dx = x - cx;
  const dy = y - cy;
  const dist = Math.hypot(dx, dy);
  if (dist < INNER || dist > CANCEL_DISTANCE) return null;
  const span = 360 / count;
  const deg = (Math.atan2(dy, dx) * 180) / Math.PI; // 0° = east, clockwise positive (screen y down)
  const fromTop = (deg + 90 + span / 2 + 720) % 360;
  return Math.floor(fromTop / span) % count;
}

function polar(r: number, deg: number) {
  const rad = ((deg - 90) * Math.PI) / 180;
  return [r * Math.cos(rad), r * Math.sin(rad)] as const;
}

function segmentPath(index: number, count: number, gapDeg = 1.6) {
  if (count === 1) {
    // Full ring.
    return `M ${-OUTER} 0 A ${OUTER} ${OUTER} 0 1 1 ${OUTER} 0 A ${OUTER} ${OUTER} 0 1 1 ${-OUTER} 0 Z
            M ${-INNER} 0 A ${INNER} ${INNER} 0 1 0 ${INNER} 0 A ${INNER} ${INNER} 0 1 0 ${-INNER} 0 Z`;
  }
  const span = 360 / count;
  const a0 = index * span - span / 2 + gapDeg / 2;
  const a1 = a0 + span - gapDeg;
  const large = span - gapDeg > 180 ? 1 : 0;
  const [ox0, oy0] = polar(OUTER, a0);
  const [ox1, oy1] = polar(OUTER, a1);
  const [ix1, iy1] = polar(INNER, a1);
  const [ix0, iy0] = polar(INNER, a0);
  return `M ${ox0} ${oy0} A ${OUTER} ${OUTER} 0 ${large} 1 ${ox1} ${oy1} L ${ix1} ${iy1} A ${INNER} ${INNER} 0 ${large} 0 ${ix0} ${iy0} Z`;
}

interface Props {
  x: number;
  y: number;
  actions: ActionInfo[] | null; // null = still resolving
  hovered: number | null;
  summary: string;
  message: string | null;
  skipped: number;
}

export default function Wheel({ x, y, actions, hovered, summary, message, skipped }: Props) {
  const size = OUTER * 2 + 8;
  const hoveredAction = hovered !== null && actions ? actions[hovered] : null;

  return (
    <div
      className="wheel-in pointer-events-none absolute"
      style={{ left: x - size / 2, top: y - size / 2, width: size, height: size }}
      aria-live="polite"
    >
      <svg viewBox={`${-size / 2} ${-size / 2} ${size} ${size}`} width={size} height={size} className="drop-shadow-2xl">
        {message ? (
          <circle r={OUTER} className="fill-zinc-800/90 dark:fill-zinc-800/95" />
        ) : (
          (actions ?? []).map((a, i) => {
            const active = i === hovered;
            const span = 360 / actions!.length;
            const [lx, ly] = polar((OUTER + INNER) / 2, i * span);
            return (
              <g key={a.id}>
                <path
                  d={segmentPath(i, actions!.length)}
                  fillRule="evenodd"
                  className={
                    active
                      ? "fill-accent transition-colors duration-75"
                      : "fill-white/90 stroke-zinc-300/60 dark:fill-zinc-800/90 dark:stroke-zinc-700/60 transition-colors duration-75"
                  }
                  strokeWidth={1}
                />
                <text
                  x={lx}
                  y={ly}
                  textAnchor="middle"
                  dominantBaseline="central"
                  className={active ? "fill-white font-semibold" : "fill-zinc-800 dark:fill-zinc-100 font-medium"}
                  fontSize={actions!.length > 6 ? 13 : 15}
                >
                  {a.label}
                </text>
              </g>
            );
          })
        )}
        {actions === null && !message && (
          <circle r={(OUTER + INNER) / 2} className="fill-none stroke-zinc-400/50 animate-pulse" strokeWidth={OUTER - INNER} />
        )}
        <circle r={INNER - 6} className="fill-zinc-900/85 dark:fill-black/80" />
      </svg>

      <div
        className="absolute inset-0 flex items-center justify-center text-center"
        style={{ padding: message ? OUTER * 0.35 : 0 }}
      >
        {message ? (
          <p className="text-sm leading-snug text-zinc-100">{message}</p>
        ) : (
          <div className="w-[96px] text-[11px] leading-tight text-zinc-200">
            {hoveredAction ? (
              <span className="font-medium text-white">{hoveredAction.description}</span>
            ) : (
              <>
                <div className="font-semibold text-white">{summary}</div>
                <div className="mt-0.5 text-zinc-400">release here to cancel</div>
                {skipped > 0 && <div className="mt-0.5 text-amber-300">{skipped} skipped</div>}
              </>
            )}
          </div>
        )}
      </div>
    </div>
  );
}
