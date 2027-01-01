import type { KeyboardEvent } from "react";

const ITEMS = '[role="radio"], [role="tab"]';

export function useRovingArrows<T extends string>(values: readonly T[], value: T, onChange: (value: T) => void) {
  return (e: KeyboardEvent<HTMLElement>) => {
    if (e.ctrlKey || e.metaKey || e.altKey || e.shiftKey) return;
    const forward = getComputedStyle(e.currentTarget).direction === "rtl" ? "ArrowLeft" : "ArrowRight";
    const step = e.key === forward ? 1 : e.key === "ArrowLeft" || e.key === "ArrowRight" ? -1 : 0;
    const last = values.length - 1;
    const items = [...e.currentTarget.querySelectorAll<HTMLElement>(ITEMS)];
    const focused = items.indexOf(document.activeElement as HTMLElement);
    const at = focused < 0 ? values.indexOf(value) : focused;
    const next = e.key === "Home" ? 0 : e.key === "End" ? last : step === 0 ? -1 : (at + step + values.length) % values.length;
    if (next < 0) return;
    e.preventDefault();
    onChange(values[next]);
    items[next]?.focus();
  };
}
