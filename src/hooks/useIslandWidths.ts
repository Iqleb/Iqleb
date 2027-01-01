import { useEffect, useState } from "react";
import { LIST_WIDTH, PANEL_WIDTH } from "../ipc.generated";

export const ISLANDS = { list: LIST_WIDTH, panel: PANEL_WIDTH } as const;

export type IslandSide = keyof typeof ISLANDS;
export type IslandWidths = Record<IslandSide, number>;
type ShownIsland = { width: number; max: number };

export const DEFAULT_ISLAND_WIDTHS: IslandWidths = { list: LIST_WIDTH.default, panel: PANEL_WIDTH.default };
const HANDLES_FROM = 900;
const LIST_BESIDE_PANEL_FROM = 1280;

const STAGE_MIN = 480;
const FRAME_PADDING = 16;
const GAP = 8;

export function storedIslandWidth(side: IslandSide, raw: unknown): number {
  const { min, max, default: fallback } = ISLANDS[side];
  return typeof raw === "number" && raw >= min && raw <= max ? Math.round(raw) : fallback;
}

export function widestIsland(side: IslandSide, frame: number, other: number | null): number {
  const { min, max } = ISLANDS[side];
  const room = frame - FRAME_PADDING - STAGE_MIN - (other === null ? 0 : other + GAP) - GAP;
  return Math.max(min, Math.min(max, room));
}

const listHidden = (open: Record<IslandSide, boolean>, frame: number) => open.panel && frame < LIST_BESIDE_PANEL_FROM;

export function shownIslands(
  saved: IslandWidths,
  open: Record<IslandSide, boolean>,
  frame: number,
): Record<IslandSide, ShownIsland | null> {
  if (frame < HANDLES_FROM) return { list: null, panel: null };
  const listOpen = open.list && !listHidden(open, frame);
  const listMax = widestIsland("list", frame, open.panel ? saved.panel : null);
  const list = Math.min(saved.list, listMax);
  const panelMax = widestIsland("panel", frame, listOpen ? list : null);
  return {
    list: listOpen ? { width: list, max: listMax } : null,
    panel: open.panel ? { width: Math.min(saved.panel, panelMax), max: panelMax } : null,
  };
}

export function useIslandWidths(saved: IslandWidths, open: Record<IslandSide, boolean>) {
  const [frame, setFrame] = useState(() => window.innerWidth);
  useEffect(() => {
    const update = () => setFrame(window.innerWidth);
    window.addEventListener("resize", update);
    return () => window.removeEventListener("resize", update);
  }, []);
  return { ...shownIslands(saved, open, frame), listHidden: listHidden(open, frame) };
}
