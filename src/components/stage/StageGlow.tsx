import { useLayoutEffect, useRef } from "react";
import type { Phase } from "../../state";

const INDETERMINATE = 6;

type Glow = { state: "progress" | "done" | "stopped"; percent: number };

export function glowFor(phase: Phase): Glow | null {
  if (phase.name === "converting") return { state: "progress", percent: phase.percent ?? INDETERMINATE };
  if (phase.name === "done") return { state: "done", percent: 100 };
  if (phase.name === "ready" && phase.lastOutcome === "stopped") return { state: "stopped", percent: 0 };
  return null;
}

export function StageGlow({ phase }: { phase: Phase }) {
  const element = useRef<HTMLDivElement>(null);
  const glow = glowFor(phase);
  const still = typeof window.matchMedia === "function" && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  const percent = glow === null ? null : still ? Math.round(glow.percent / 10) * 10 : Math.round(glow.percent);

  useLayoutEffect(() => {
    if (percent !== null) element.current?.style.setProperty("--p", `${percent}%`);
  }, [percent]);

  if (glow === null) return null;
  return <div ref={element} className="glow" data-state={glow.state} aria-hidden="true" />;
}
