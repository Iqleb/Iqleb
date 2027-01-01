import { useRef, type MouseEvent } from "react";

export const GUARD_MS = 500;
export const LIGHT_OUT_MS = 240;

export function usePointerGuard() {
  const since = useRef(Date.now());
  return (run: () => void) => (event: MouseEvent) => {
    const age = Date.now() - since.current;
    if (event.detail > 0 && age < GUARD_MS) return;
    if (event.detail === 2 && age >= 2 * GUARD_MS) return;
    run();
  };
}
