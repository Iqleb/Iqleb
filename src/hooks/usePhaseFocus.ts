import { useCallback, useEffect, useRef, type RefObject } from "react";

const INSPECTING_TARGETS = ['[data-focus="reading"]'];
const TARGETS = ['[data-focus="done"]', '[data-focus="progress"]', "[data-unread] .filename", '[data-focus="file"]', ".filename", '[data-focus="start"]'];
const FOCUSABLE = new Set(["BUTTON", "INPUT", "SELECT", "SUMMARY", "TEXTAREA", "A"]);
const QUIET = "data-quiet-focus";

export function focusQuietly(target: HTMLElement) {
  target.setAttribute(QUIET, "");
  target.addEventListener("blur", () => target.removeAttribute(QUIET), { once: true });
  target.focus();
}

export function usePhaseFocus(screen: string, root: RefObject<HTMLElement | null>, row?: string, held?: RefObject<{ setting?: string } | null>) {
  const previous = useRef({ screen, row });
  const byPointer = useRef(true);

  useEffect(() => {
    const pointer = () => {
      byPointer.current = true;
    };
    const keyboard = () => {
      byPointer.current = false;
      document.querySelector(`[${QUIET}]`)?.removeAttribute(QUIET);
    };
    document.addEventListener("pointerdown", pointer, true);
    document.addEventListener("keydown", keyboard, true);
    return () => {
      document.removeEventListener("pointerdown", pointer, true);
      document.removeEventListener("keydown", keyboard, true);
    };
  }, []);

  const give = useCallback((target: HTMLElement) => {
    if (!target.hasAttribute("tabindex") && !FOCUSABLE.has(target.tagName)) target.tabIndex = -1;
    if (byPointer.current) focusQuietly(target);
    else target.focus();
  }, []);

  useEffect(() => {
    const before = previous.current;
    previous.current = { screen, row: row ?? before.row };
    if (before.screen === screen && before.row === previous.current.row) return;
    if (screen === "inspecting" && byPointer.current) return;
    const active = document.activeElement;
    if (active && active !== document.body && document.contains(active)) return;
    const setting = held?.current?.setting;
    const target =
      (setting && document.querySelector<HTMLElement>(`[data-region="panel"] [data-setting="${setting}"] :is(select, input)`)) ||
      (screen === "inspecting" ? INSPECTING_TARGETS : TARGETS).map((selector) => root.current?.querySelector<HTMLElement>(selector)).find(Boolean);
    if (target) give(target);
  }, [screen, row, root, held, give]);

  return give;
}
