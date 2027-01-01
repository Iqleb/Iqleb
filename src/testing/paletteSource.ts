import { vi } from "vitest";
import type { PaletteSource } from "../components/palette/items";
import { settingsControl } from "./settingsControl";

export const paletteSource = (over: Partial<PaletteSource> = {}): PaletteSource => ({
  rows: [],
  now: 0,
  onSelect: vi.fn(),
  formats: null,
  busy: false,
  idle: true,
  onOpen: vi.fn(),
  onOpenFolder: vi.fn(),
  onNew: vi.fn(),
  list: null,
  onSettings: vi.fn(),
  onHelp: vi.fn(),
  onAdjust: null,
  inspect: null,
  settings: settingsControl(),
  ...over,
});
