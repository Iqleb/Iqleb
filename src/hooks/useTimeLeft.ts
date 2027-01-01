import { useEffect, useRef, useState } from "react";
import { initialEta, stepEta, timeLeft, type EtaState, type TimeLeft } from "../eta";

const TICK_MS = 1000;

type Progress = { left: TimeLeft; bar: number | null };

export function useTimeLeft(operationId: string, percent: number | null, key: string): Progress {
  const [now, setNow] = useState(() => Date.now());
  const [progress, setProgress] = useState<Progress>({ left: null, bar: percent });
  const eta = useRef<{ id: string; state: EtaState; bar: number | null } | null>(null);

  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), TICK_MS);
    return () => window.clearInterval(timer);
  }, []);

  useEffect(() => {
    const at = Date.now();
    if (eta.current?.id !== operationId) eta.current = { id: operationId, state: initialEta(at), bar: null };
    const current = eta.current;
    current.state = stepEta(current.state, at, percent, key);
    current.bar = percent === null ? null : Math.max(current.bar ?? 0, percent);
    setProgress({ left: timeLeft(current.state, percent), bar: current.bar });
  }, [now, operationId, percent, key]);

  return progress;
}
