import { fireEvent, screen, within } from "@testing-library/react";
import { useState, type ReactElement } from "react";
import { makeTranslator, type Lang } from "../i18n";
import type { DesktopInspection } from "../ipc.generated";
import { DEFAULT_SAVING } from "../saving";
import type { SettingValues } from "../settingsRegistry";
import type { Phase } from "../state";
import { InspectShell } from "./inspectShell";
import { defaults, inspection } from "./inspection";
import { filePanel } from "./stagePanels";

export const inspector = (lang: Lang = "en") =>
  screen.queryByRole("complementary", { name: makeTranslator(lang)("inspector") });

export const settingRows = () =>
  Array.from(document.querySelectorAll<HTMLElement>(".inspect__settings [data-setting]"));

export function chooseLevel(level: "everyday" | "all", lang: Lang = "en") {
  const t = makeTranslator(lang);
  fireEvent.click(within(inspector(lang)!).getByRole("radio", { name: t(level === "all" ? "inspectAll" : "inspectEveryday") }));
}

export function openAllSettings(lang: Lang = "en") {
  const t = makeTranslator(lang);
  const button = screen.getByRole("button", { name: t("inspect") });
  if (button.getAttribute("aria-pressed") !== "true") fireEvent.click(button);
  fireEvent.click(within(inspector(lang)!).getByRole("tab", { name: t("settings") }));
  chooseLevel("all", lang);
}

export function inShell(panel: ReactElement<{ phase: Phase }>, lang: Lang = "en") {
  return (
    <InspectShell phase={panel.props.phase} lang={lang}>
      {panel}
    </InspectShell>
  );
}

type Ready = Extract<Phase, { name: "ready" }>;
type PanelProps = Parameters<typeof filePanel>[2];

export function LivePanel({
  phase,
  target = "parquet",
  start = {},
  over = {},
  lang = "en",
}: {
  phase: Ready;
  target?: string;
  start?: Partial<SettingValues>;
  over?: PanelProps;
  lang?: Lang;
}) {
  const [values, setValues] = useState(() => defaults(start));
  const [sheet, setSheet] = useState(phase.sheet);
  const [allSheets, setAllSheets] = useState(false);
  const [saving, setSaving] = useState(DEFAULT_SAVING);
  const set = (next: Partial<SettingValues>) => setValues((now) => ({ ...now, ...next }));
  const shown = { ...phase, sheet };
  return (
    <InspectShell phase={shown} lang={lang}>
      {filePanel(shown, {}, {
        target,
        codec: values.codec,
        setCodec: (codec) => set({ codec }),
        zstdLevel: values.zstdLevel,
        setZstdLevel: (zstdLevel) => set({ zstdLevel }),
        rowGroupSize: values.rowGroupSize,
        setRowGroupSize: (rowGroupSize) => set({ rowGroupSize }),
        image: values.image,
        setImage: (image) => set({ image }),
        pdf: values.pdf,
        setPdf: (pdf) => set({ pdf }),
        audio: values.audio,
        setAudio: (audio) => set({ audio }),
        dialect: values.dialect,
        applyDialect: (dialect) => set({ dialect }),
        videoSelection: values.video,
        setVideoSelection: (video) => set({ video }),
        allFrames: values.parts,
        setAllFrames: (parts) => set({ parts }),
        keepPartial: values.keepPartial,
        setKeepPartial: (keepPartial) => set({ keepPartial }),
        split: values.split,
        setSplit: (split) => set({ split }),
        allSheets,
        setAllSheets,
        onSheetChange: setSheet,
        saving,
        setSaving,
        ...over,
      })}
    </InspectShell>
  );
}

export const ready = (info: Partial<DesktopInspection>, path = `C:/data/orders.${info.format ?? "csv"}`): Ready => ({
  name: "ready",
  path,
  info: inspection(info),
  sheet: null,
});
