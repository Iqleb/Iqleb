import type { SettingsControl } from "../components/settings/SettingsPanel";
import { DEFAULT_ISLAND_WIDTHS } from "../hooks/useIslandWidths";
import { DEFAULT_SAVING } from "../saving";

export function settingsControl(overrides: Partial<SettingsControl> = {}): SettingsControl {
  return {
    lang: "en",
    setLang: () => {},
    theme: "system",
    setTheme: () => {},
    rememberTargets: true,
    setRememberTargets: () => {},
    routes: {},
    onRouteTarget: () => {},
    onRouteRemove: () => {},
    onRouteOnDrop: () => {},
    columnTypesDefault: "byTarget",
    setColumnTypesDefault: () => {},
    saving: DEFAULT_SAVING,
    setSaving: () => {},
    onError: () => {},
    finderMenu: null,
    setFinderMenu: () => Promise.resolve(),
    presets: {
      list: [],
      dropped: 0,
      newer: false,
      offered: null,
      onSave: () => ({ id: "new" }),
      onRename: () => null,
      onDelete: () => {},
      onChoose: () => ({ ok: false, problem: "target-removed" }),
      onOpenWith: () => {},
    },
    shortcuts: {},
    setShortcut: () => {},
    resetShortcuts: () => {},
    islandWidths: DEFAULT_ISLAND_WIDTHS,
    setIslandWidth: () => {},
    ...overrides,
  };
}
