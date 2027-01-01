import { COLUMN_TYPES_DEFAULTS, COLUMN_TYPE_KEYS, type ColumnTypesDefault } from "../../columnTypes";
import { formatShortName } from "../../formats";
import type { RouteRow } from "../../hooks/useInspect";
import { LANGS, type Lang, type TKey, type Translator } from "../../i18n";
import { displayName, isolatedName } from "../../names";
import { runStatusText, whenText, type RunRow } from "../../sessions/runRows";
import { THEMES, type Theme } from "../../theme";
import { THEME_KEYS } from "../settings/AppearancePage";
import type { SettingsControl } from "../settings/SettingsPanel";

type PaletteGroup = "files" | "formats" | "commands" | "options";

export const PALETTE_GROUPS: readonly (readonly [PaletteGroup, TKey])[] = [
  ["files", "paletteFiles"],
  ["formats", "paletteFormats"],
  ["commands", "paletteCommands"],
  ["options", "paletteOptions"],
];

export type PaletteValue = { value: string; label: string };

export type PaletteItem = { id: string; group: PaletteGroup; label: string; hint?: string; icon: string } & (
  | { run: () => void }
  | { value: string; values: PaletteValue[]; onValue: (value: string) => void }
);

export type PaletteSource = {
  rows: RunRow[];
  now: number;
  onSelect: (row: RunRow) => void;
  formats: { offered: string[]; current?: string; onChoose: (target: string) => void } | null;
  busy: boolean;
  idle: boolean;
  onOpen: () => void;
  onOpenFolder: () => void;
  onNew: () => void;
  list: { open: boolean; onToggle: () => void; onClear: () => void } | null;
  onSettings: (page: "root" | "files" | "appearance" | "presets" | "keyboard" | "about") => void;
  onHelp: (tab: "start" | "formats") => void;
  onAdjust: (() => void) | null;
  convert?: { label: string; run: () => void } | null;
  onAllTypes?: ((allText: boolean) => void) | null;
  routeRows?: readonly RouteRow[];
  onSetting?: (row: RouteRow) => void;
  inspect: { open: boolean; toggle: () => void } | null;
  command?: (() => void) | null;
  terminal?: { open: boolean; toggle: () => void } | null;
  settings: SettingsControl;
};

const fold = (text: string) => text.toLocaleLowerCase();

export function matchItems<T extends { label: string; hint?: string }>(items: readonly T[], query: string): T[] {
  const words = fold(query).split(/\s+/).filter(Boolean);
  return items.filter((item) => {
    const text = fold(`${item.label} ${item.hint ?? ""}`);
    return words.every((word) => text.includes(word));
  });
}

export function paletteItems(t: Translator, source: PaletteSource): PaletteItem[] {
  const { settings, list } = source;
  const command = (id: string, label: string, icon: string, run: () => void): PaletteItem => ({
    id: `command-${id}`,
    group: "commands",
    label,
    icon,
    run,
  });
  const option = (
    id: string,
    label: string,
    value: string,
    values: PaletteValue[],
    onValue: (value: string) => void,
  ): PaletteItem => ({
    id: `option-${id}`,
    group: "options",
    label,
    hint: values.find((entry) => entry.value === value)?.label,
    icon: "adjustments-horizontal",
    value,
    values,
    onValue,
  });
  const onOff = [
    { value: "on", label: t("settingOn") },
    { value: "off", label: t("settingOff") },
  ];
  return [
    ...source.rows
      .filter((row) => !row.selected)
      .map(
        (row): PaletteItem => ({
          id: `file-${row.id}`,
          group: "files",
          label: displayName(row.name),
          hint: [
            row.folder && isolatedName(row.folder, true),
            whenText(row.at, source.now, t),
            (row.status !== "done" || row.partly) && runStatusText(row, t),
          ]
            .filter(Boolean)
            .join(" · "),
          icon: "file",
          run: () => source.onSelect(row),
        }),
      ),
    ...(source.formats?.offered ?? [])
      .filter((target) => target !== source.formats?.current)
      .map(
        (target): PaletteItem => ({
          id: `format-${target}`,
          group: "formats",
          label: t("paletteConvertTo", { target: formatShortName(target, t) }),
          icon: "arrow-right",
          run: () => source.formats?.onChoose(target),
        }),
      ),
    ...(source.busy
      ? []
      : [
          command("open", t("startOpenFiles"), "file-import", source.onOpen),
          command("open-folder", t("startOpenFolder"), "folder-open", source.onOpenFolder),
        ]),
    ...(source.idle ? [] : [command("new", t("newConversion"), "plus", source.onNew)]),
    ...(source.convert ? [command("convert-plan", source.convert.label, "file-upload", source.convert.run)] : []),
    ...(source.onAdjust ? [command("adjust", t("paletteAdjust"), "adjustments-horizontal", source.onAdjust)] : []),
    ...(source.command
      ? [{ ...command("copy-command", t("copyAsCommand"), "copy", source.command), hint: t("commandHintConversion") }]
      : []),
    ...(source.terminal
      ? [
          {
            ...command("terminal", t(source.terminal.open ? "terminalHide" : "terminalShow"), "terminal-2", source.terminal.toggle),
            hint: t("commandHintPanel"),
          },
        ]
      : []),
    ...(source.inspect
      ? [command("inspect", t(source.inspect.open ? "inspectClose" : "inspect"), "search", source.inspect.toggle)]
      : []),
    ...(list
      ? [
          command(
            "conversions",
            t(list.open ? "paletteHideConversions" : "paletteShowConversions"),
            "layout-sidebar",
            list.onToggle,
          ),
        ]
      : []),
    ...(source.onAllTypes
      ? ([
          ["types-text", "typesEveryText", "text", true],
          ["types-detect", "typesDetectColumns", "refresh", false],
        ] as const).map(
          ([id, label, icon, allText]): PaletteItem => ({
            ...command(id, t(label), icon, () => source.onAllTypes?.(allText)),
            hint: t("settingColumnTypes"),
          }),
        )
      : []),
    command("settings", t("settings"), "settings", () => source.onSettings("root")),
    command("file-types", t("settingsFileTypes"), "settings", () => source.onSettings("files")),
    command("appearance", t("settingsAppearance"), "settings", () => source.onSettings("appearance")),
    command("presets", t("startPresets"), "settings", () => source.onSettings("presets")),
    command("keyboard", t("settingsKeyboard"), "keyboard", () => source.onSettings("keyboard")),
    command("help", t("help"), "help", () => source.onHelp("start")),
    command("formats", t("startFormats"), "help", () => source.onHelp("formats")),
    command("about", t("aboutTitle"), "info", () => source.onSettings("about")),
    ...(list ? [command("clear-conversions", t("clearConversions"), "history", list.onClear)] : []),
    ...(source.routeRows ?? []).map(
      (row): PaletteItem => ({
        id: `setting-${row.id}`,
        group: "options",
        label: row.label,
        hint: t("paletteSetting", { group: row.group }),
        icon: "adjustments-horizontal",
        run: () => source.onSetting?.(row),
      }),
    ),
    option(
      "theme",
      t("theme"),
      settings.theme,
      THEMES.map((value) => ({ value, label: t(THEME_KEYS[value]) })),
      (value) => settings.setTheme(value as Theme),
    ),
    option(
      "language",
      t("language"),
      settings.lang,
      LANGS.map(({ code, label }) => ({ value: code, label })),
      (value) => settings.setLang(value as Lang),
    ),
    option("remember", t("settingsRemember"), settings.rememberTargets ? "on" : "off", onOff, (value) =>
      settings.setRememberTargets(value === "on"),
    ),
    ...(settings.finderMenu
      ? [
          option("finder-menu", t("finderMenu"), settings.finderMenu.enabled ? "on" : "off", onOff, (value) => {
            settings.setFinderMenu(value === "on").catch(settings.onError);
          }),
        ]
      : []),
    option(
      "column-types",
      t("columnTypesSetting"),
      settings.columnTypesDefault,
      COLUMN_TYPES_DEFAULTS.map((value) => ({ value, label: t(COLUMN_TYPE_KEYS[value]) })),
      (value) => settings.setColumnTypesDefault(value as ColumnTypesDefault),
    ),
    option(
      "if-exists",
      t("ifExists"),
      settings.saving.ifExists,
      [
        { value: "number", label: t("ifExistsNumber") },
        { value: "replace", label: t("ifExistsReplace") },
      ],
      (value) => settings.setSaving({ ...settings.saving, ifExists: value === "replace" ? "replace" : "number" }),
    ),
  ];
}
