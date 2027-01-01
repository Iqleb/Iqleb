import { createContext, useContext, useEffect, useRef } from "react";
import {
  KEYMAP,
  actionsFor,
  ariaKeys,
  firesInTextField,
  inTextField,
  keptByControl,
  isBrowserChord,
  type ActionId,
  type Keymap,
} from "../keymap";
import { reachable } from "../regions";

const OVERLAYS = 'dialog[open], [role="menu"], [role="listbox"], [data-dismissable]:not([data-panel])';
const LAYERS = `${OVERLAYS}, [data-dismissable]`;
const shows = (layers: string) => [...document.querySelectorAll<HTMLElement>(layers)].some(reachable);

export const KeymapContext = createContext<Keymap>(KEYMAP);

export function useBinding(action: ActionId) {
  const chord = useContext(KeymapContext)[action];
  return { "data-action": action, "aria-keyshortcuts": chord === null ? undefined : ariaKeys(chord) };
}

export function sharedBinding(...bindings: ReturnType<typeof useBinding>[]) {
  const chords = bindings.flatMap((binding) => binding["aria-keyshortcuts"] ?? []);
  return { "aria-keyshortcuts": chords.length > 0 ? chords.join(" ") : undefined };
}

export function useKeymap(keymap: Keymap, handlers: Partial<Record<ActionId, () => void>>) {
  const latest = useRef({ keymap, handlers });
  latest.current = { keymap, handlers };

  useEffect(() => {
    let layered = false;
    let overlaid = false;
    const onCapture = () => {
      layered = shows(LAYERS);
      overlaid = shows(OVERLAYS);
    };
    const run = (action: ActionId, e: KeyboardEvent) => {
      const chord = latest.current.keymap[action];
      if (action === "closePanel" ? overlaid : inTextField(e.target) && !firesInTextField(chord)) return false;
      if (keptByControl(e.target, chord) || (action === "cancel" && layered)) return false;
      const handler = latest.current.handlers[action];
      const control = document.querySelector<HTMLElement>(
        `[data-action="${action}"]:not(:disabled):not([aria-disabled="true"])`,
      );
      if (!handler && !control) return false;
      if (!e.repeat) (handler ?? (() => control!.click()))();
      return true;
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.isComposing || e.defaultPrevented) return;
      const actions = document.querySelector("dialog[open]") ? [] : actionsFor(e, latest.current.keymap);
      if (actions.some((action) => run(action, e)) || isBrowserChord(e)) e.preventDefault();
    };
    const onContextMenu = (e: MouseEvent) => {
      if (!inTextField(e.target)) e.preventDefault();
    };
    const onWheel = (e: WheelEvent) => {
      if (e.ctrlKey || e.metaKey) e.preventDefault();
    };
    window.addEventListener("keydown", onCapture, true);
    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("contextmenu", onContextMenu);
    window.addEventListener("wheel", onWheel, { passive: false });
    return () => {
      window.removeEventListener("keydown", onCapture, true);
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("contextmenu", onContextMenu);
      window.removeEventListener("wheel", onWheel);
    };
  }, []);
}
