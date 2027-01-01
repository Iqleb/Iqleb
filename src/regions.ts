const FOCUSABLE =
  'button:not(:disabled):not([tabindex="-1"]), input:not(:disabled), select:not(:disabled), textarea:not(:disabled), summary, a[href], [tabindex]:not([tabindex="-1"]):not([role="separator"])';

export const reachable = (el: HTMLElement) => el.isConnected && !el.closest("[inert]") && el.checkVisibility?.({ visibilityProperty: true }) !== false;

export const firstControl = (region: Element) => [...region.querySelectorAll<HTMLElement>(FOCUSABLE)].find(reachable);

export function cycleRegion(step: 1 | -1) {
  const regions = [...document.querySelectorAll<HTMLElement>("[data-region]")].filter(reachable);
  if (regions.length === 0) return;
  const at = regions.findIndex((region) => region.contains(document.activeElement));
  const edge = step > 0 ? 0 : regions.length - 1;
  const next = regions[at < 0 ? edge : (at + step + regions.length) % regions.length];
  const target = firstControl(next) ?? next;
  if (target === next && !next.hasAttribute("tabindex")) next.tabIndex = -1;
  target.focus();
}
