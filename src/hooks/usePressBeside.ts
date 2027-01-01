import { useRef, type MouseEvent, type PointerEvent } from "react";

export function usePressBeside(close: (() => void) | null) {
  const inside = useRef(false);
  return {
    onPointerDown: (event: PointerEvent) => {
      inside.current = event.target !== event.currentTarget;
    },
    onClick: (event: MouseEvent) => {
      if (!inside.current && event.target === event.currentTarget) close?.();
    },
  };
}
