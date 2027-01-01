import { invoke } from "@tauri-apps/api/core";
import { COMMAND_ANNOUNCE } from "./ipc.generated";
import { platform } from "./platform";

const SPOKEN = "[role=status], [role=alert], [aria-live=polite], [data-current-row]";
const AFTER_THE_FOCUS_MS = 150;

export const currentRow = (id?: string) => ({ [platform() === "linux" ? "data-current-row" : "aria-activedescendant"]: id });

export function speakChanges() {
  if (platform() !== "linux") return;
  const shown = new WeakMap<Node, string>();
  const next = new Map<Node, string>();
  let waiting = 0;
  const speak = () => {
    for (const [region, text] of next) if (region.isConnected) invoke(COMMAND_ANNOUNCE, { text }).catch(() => {});
    next.clear();
  };
  new MutationObserver((changes) => {
    for (const { type, target } of changes) if (type === "attributes") for (const texts of [shown, next]) texts.delete(target);
    for (const region of document.querySelectorAll<HTMLElement>(SPOKEN)) {
      if (region.closest("[hidden]")) continue;
      const row = region.dataset.currentRow;
      const source = row ? document.getElementById(row) : region;
      const text = (source?.innerText ?? "").replace(/\s+/g, " ").trim();
      if (text === (shown.get(region) ?? "")) continue;
      shown.set(region, text);
      if (!text) continue;
      next.set(region, text);
      clearTimeout(waiting);
      waiting = window.setTimeout(speak, AFTER_THE_FOCUS_MS);
    }
  }).observe(document.body, { subtree: true, childList: true, characterData: true, attributeFilter: ["data-current-row"] });
}
