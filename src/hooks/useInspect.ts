import { createContext, useContext } from "react";
import type { TKey } from "../i18n";
import type { SettingGroupId, SettingId } from "../settingsRegistry";

export type InspectAsk = { level?: "all"; row?: SettingId; group?: SettingGroupId; quiet?: boolean };
export const OUTLINE_HEADINGS = {
  columns: "outlineColumns",
  picture: "outlinePicture",
  pages: "outlinePages",
  outline: "outlineDocument",
  slides: "outlineSlides",
  streams: "outlineStreams",
  cues: "outlineCues",
  folders: "outlineFolders",
  families: "outlineFamilies",
  font: "outlineFont",
  model: "outlineModel",
} as const satisfies Record<string, TKey>;
export type OutlineKind = keyof typeof OUTLINE_HEADINGS;
export type RouteRow = { id: SettingId; label: string; group: string; inAdjust: boolean };

export type InspectControl = {
  open: boolean;
  host: HTMLElement | null;
  outlineHost: HTMLElement | null;
  ask: InspectAsk | null;
  toggle: () => void;
  show: (ask: InspectAsk) => void;
  close: (refocus: boolean) => void;
  publish: (rows: readonly RouteRow[]) => void;
  outline: (kind: OutlineKind | null) => void;
  types?: (onAll: ((allText: boolean) => void) | null) => void;
};

export const InspectContext = createContext<InspectControl | null>(null);

export const OutlineMarkContext = createContext<string | null>(null);

export function useOutlineMark() {
  const current = useContext(OutlineMarkContext);
  return (target: string) => ({ "data-outline-target": target, "data-outline-current": target === current ? "" : undefined });
}
