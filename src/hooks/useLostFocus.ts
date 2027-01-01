import { useEffect, useRef, type FocusEvent, type RefObject } from "react";
import { flushSync } from "react-dom";
import { firstControl, reachable } from "../regions";

const CURRENT_ROW = '[data-run][tabindex="0"]';
const SEARCH = '[data-action="search"]';
const LIST_CONTROLS = '[data-region="runlist"], [data-action="toggleConversions"]';
const PANEL_CONTROLS = '[data-region="panel"], [data-region="outline"]';
const PANEL_BUTTONS = ['.topbar [data-action="settings"]', '.topbar [data-action="help"]', "main.app button.filehead__inspect"];

const openPanelButton = () => PANEL_BUTTONS.filter((selector) => document.querySelector(`${selector}[aria-pressed="true"]`));

const homeOf = (control: HTMLElement) => {
  if (control.closest(PANEL_CONTROLS)) return [...openPanelButton(), '[data-focus="file"]', '[data-focus="start"]'];
  if (control.closest(LIST_CONTROLS)) return [CURRENT_ROW, '[data-action="toggleConversions"]', SEARCH];
  if (control.matches(SEARCH)) return [SEARCH];
  if (control.matches(".planline")) return ['[data-focus="file"]'];
  const last = control.matches(".topbar__new") ? [".topbar__logo"] : ['[data-focus="file"]', '[data-focus="done"]', '[data-focus="progress"]'];
  return control.closest("[data-region]") && ['[data-focus="start"]', ...last];
};

const nearest = (selectors: string[]) =>
  selectors.map((selector) => [...document.querySelectorAll<HTMLElement>(selector)].filter(reachable).at(-1)).find(Boolean);

export type HeldFocus = { control: HTMLElement; home: string[]; setting?: string };

export function useLostFocus(give: (target: HTMLElement) => void, cover: Element | null, held: RefObject<HeldFocus | null>) {
  const handing = useRef(false);
  useEffect(() => {
    const lost = held.current;
    if (!lost || handing.current || reachable(lost.control)) return;
    if (document.activeElement !== document.body && document.activeElement !== lost.control) return;
    const next = nearest(lost.home) ?? (cover && firstControl(cover));
    if (next) give(next);
  });
  return {
    keeper: {
      onFocus: ({ target }: FocusEvent<HTMLElement>) => {
        const home = homeOf(target);
        const setting = target.closest<HTMLElement>('[data-region="panel"] [data-setting]')?.dataset.setting;
        held.current = home && { control: target, home, setting };
      },
      onBlur: ({ target }: FocusEvent<HTMLElement>) => {
        if (reachable(target) && document.activeElement !== target) held.current = null;
      },
    },
    handOff: (close: () => void, target: () => HTMLElement | null) => {
      handing.current = true;
      flushSync(close);
      handing.current = false;
      const control = target();
      const next = control && (reachable(control) ? control : nearest([...(homeOf(control) ?? []), CURRENT_ROW]));
      if (next) give(next);
    },
  };
}
