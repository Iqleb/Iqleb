import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { open as openFileDialog } from "@tauri-apps/plugin-dialog";
import { buildAgeReminder } from "./buildAge";
import { makeTranslator } from "./i18n";
import { BetaNoticeContext } from "./hooks/useBetaNotice";
import { I18nContext } from "./hooks/useI18n";
import { KeymapContext } from "./hooks/useKeymap";
import { useSettings } from "./hooks/useSettings";
import { resolveKeymap } from "./keymap";
import { useConversion, type ConversionEvent } from "./hooks/useConversion";
import { useFinderMenu } from "./hooks/useFinderMenu";
import { CommandLineContext, useCommandLine } from "./hooks/useCommandLine";
import { useTerminalLog } from "./terminalLog";
import { useHistory } from "./hooks/useHistory";
import { useNarrow } from "./hooks/useNarrow";
import { FOLDER_REFUSALS } from "./hooks/usePlannedOutput";
import type { AppError, ColumnTypeArg, DesktopInspection } from "./ipc.generated";
import { planLineSentence } from "./components/plan/planLine";
import { captureColumnSchema, type Preset, type PresetColumnSchema } from "./presets";
import { runRows, type RunRow } from "./sessions/runRows";
import { displayName } from "./names";
import { shownName } from "./shownName";
import { baseName, type Phase } from "./state";
import { COMPRESSION_EXTENSIONS, OPENED_EXTENSIONS, formatShortName, knownUnsupported, targetsFor } from "./formats";
import { GUESSED_INPUTS, allTextFor, type ColumnTypesDefault } from "./columnTypes";
import type { Message } from "./messages";
import type { PresetChooseResult, PresetSchemaWarning } from "./components/settings/PresetsPage";
import { FilePanel } from "./components/stage/FilePanel";
import { FolderPlan } from "./components/plan/FolderPlan";
import { FanoutRun } from "./components/stage/FanoutRun";
import { PastPanel } from "./components/stage/PastPanel";
import { AppShell } from "./components/AppShell";
import { ErrorNotice } from "./components/bar/ErrorNotice";
import { savingArgs } from "./saving";
import { RemovedNotice } from "./components/stage/RemovedNotice";
import { UnreadStage } from "./components/stage/UnreadStage";
import { RemoveShownContext } from "./hooks/useStageActions";

const DIALOG_EXTENSIONS = [...OPENED_EXTENSIONS, ...COMPRESSION_EXTENSIONS];

const dialogExtensions = () =>
  /Linux/.test(navigator.userAgent)
    ? [...new Set(DIALOG_EXTENSIONS.flatMap((extension) => [extension, extension.toUpperCase()]))]
    : DIALOG_EXTENSIONS;

const shownSentence = () => document.querySelector<HTMLElement>("main.app [data-sentence]")?.dataset.sentence ?? "";

const keepInView = (box: HTMLElement | null | undefined) => {
  box?.scrollIntoView({ block: "nearest" });
  const focused = document.activeElement;
  const area = focused?.closest(".app")?.getBoundingClientRect();
  if (!focused || !area) return;
  const { top, bottom } = focused.getBoundingClientRect();
  if (top >= area.bottom || bottom <= area.top) box?.querySelector("button")?.focus();
};

const revealError = (box: HTMLElement | null | undefined) => {
  keepInView(box);
  void document.fonts?.ready.then(() => keepInView(box));
};

type DialogSnapshot = {
  selectedId: string;
  phaseName: Phase["name"];
  phaseKey: string | null;
  error: AppError | null;
};

const snapshotDialog = (
  selectedId: string,
  phase: Phase,
  error: AppError | null,
): DialogSnapshot => ({
  selectedId,
  phaseName: phase.name,
  phaseKey:
    "path" in phase
      ? phase.path
      : phase.name === "plan"
        ? phase.root
        : phase.name === "past"
          ? phase.entry.id
          : null,
  error,
});

export default function App() {
  const settings = useSettings();
  const t = makeTranslator(settings.lang);
  const keymap = useMemo(() => resolveKeymap(settings.shortcuts), [settings.shortcuts]);
  const terminalLog = useTerminalLog();
  const finderMenu = useFinderMenu();
  const onRun = useRef<(event: ConversionEvent) => void>(() => {});
  const conversion = useConversion({
    t,
    target: settings.target,
    setTarget: settings.setTarget,
    codec: settings.codec,
    zstdLevel: settings.zstdLevel,
    rowGroupSize: settings.rowGroupSize,
    image: settings.image,
    pdf: settings.pdf,
    audio: settings.audio,
    columnTypesDefault: settings.columnTypesDefault,
    settingsLoaded: settings.loaded,
    propose: settings.propose,
    onRoute: settings.rememberRoute,
    routes: settings.routes,
    saving: savingArgs(settings.saving),
    onRun: (event) => onRun.current(event),
  });
  const commandLine = useCommandLine(conversion.request);
  onRun.current = (event) =>
    terminalLog.add(
      event.kind === "started"
        ? {
            kind: "started",
            at: event.at,
            text: commandLine.textFor(event.request),
            sentence: conversion.phase.name === "plan" ? planLineSentence(conversion.phase, settings.saving, conversion.planValues, t) : shownSentence(),
          }
        : event,
    );

  const phase = conversion.phase;
  const target = phase.name === "converting" ? phase.to : settings.target;
  const history = useHistory(conversion.showError);
  const [listToggled, setListToggled] = useState<boolean | null>(null);
  const [now, setNow] = useState(() => Date.now());
  const rows = useMemo(
    () => runRows(conversion.conversions, conversion.selectedId, history.entries, settings.target),
    [conversion.conversions, conversion.selectedId, history.entries, settings.target],
  );
  useEffect(() => setNow(Date.now()), [rows]);
  useEffect(() => {
    const look = () => setNow(Date.now());
    window.addEventListener("focus", look);
    document.addEventListener("visibilitychange", look);
    return () => {
      window.removeEventListener("focus", look);
      document.removeEventListener("visibilitychange", look);
    };
  }, []);
  const narrow = useNarrow();
  const listOpen =
    listToggled ??
    (settings.loaded && !narrow && (rows.length >= 2 || history.entries.length >= 1));
  const pendingColumnSchema = useRef<{
    schema: PresetColumnSchema;
    target: string;
    columnTypesDefault?: ColumnTypesDefault;
    expectedPath: string | null;
  } | null>(null);
  const inFlightDialog = useRef<DialogSnapshot | null>(null);
  const pendingToken = useRef(0);
  const [presetWarning, setPresetWarning] = useState<{
    conversionId: string;
    path: string;
    warning: PresetSchemaWarning;
  } | null>(null);
  const clearPendingSchema = useCallback(() => {
    pendingToken.current += 1;
    inFlightDialog.current = null;
    pendingColumnSchema.current = null;
  }, []);
  const { select, openPast, reset, remove, startNew, applyColumnSchema } = conversion;
  const selectRow = useCallback(
    (row: RunRow) => {
      clearPendingSchema();
      setPresetWarning(null);
      if (row.conversionId !== null) select(row.conversionId);
      else if (row.entry !== null) openPast(row.entry);
    },
    [clearPendingSchema, select, openPast],
  );
  const resetConversion = useCallback(() => {
    clearPendingSchema();
    setPresetWarning(null);
    reset();
  }, [clearPendingSchema, reset]);
  const startNewConversion = useCallback(() => {
    clearPendingSchema();
    setPresetWarning(null);
    startNew();
  }, [clearPendingSchema, startNew]);
  const { remove: forget } = history;
  const [removed, setRemoved] = useState<{ name: string } | null>(null);
  const removeShown = useCallback(() => {
    clearPendingSchema();
    setPresetWarning(null);
    const gone = remove();
    if (gone === null) return;
    if (gone.ids.length > 0) forget(gone.ids);
    setRemoved({ name: gone.name });
  }, [clearPendingSchema, remove, forget]);
  const pastId = phase.name === "past" ? phase.entry.id : null;
  useEffect(() => {
    if (pastId !== null && history.loaded && !history.loadFailed && !history.entries.some((entry) => entry.id === pastId)) resetConversion();
  }, [pastId, history.loaded, history.loadFailed, history.entries, resetConversion]);
  const waitFor = conversion.waitFor === null ? undefined : t("convertWaitFor", { name: displayName(baseName(conversion.waitFor) || conversion.waitFor) });
  const lastFile = useRef<{
    conversionId: string;
    phase: Extract<Phase, { name: "ready" | "converting" | "done" | "unread" }>;
  } | null>(null);
  if (
    phase.name === "ready" ||
    phase.name === "converting" ||
    phase.name === "done" ||
    phase.name === "unread"
  ) {
    lastFile.current = { conversionId: conversion.selectedId, phase };
  } else if (phase.name !== "inspecting" || lastFile.current?.conversionId !== conversion.selectedId) {
    lastFile.current = null;
  }
  const rereading =
    phase.name === "inspecting" &&
    lastFile.current !== null &&
    lastFile.current.conversionId === conversion.selectedId &&
    lastFile.current.phase.path === phase.path;
  const filePhase = rereading && lastFile.current ? lastFile.current.phase : phase;
  const fileOpen =
    filePhase !== null &&
    (filePhase.name === "ready" || filePhase.name === "converting" || filePhase.name === "done");

  const unreadPhase = filePhase?.name === "unread" ? filePhase : null;
  const refused = phase.name === "idle" ? conversion.error : null;
  const refusedName =
    refused?.kind === "unsupported-input" || refused?.kind === "missing-addon" ? (refused.fields.name ?? "") : "";
  const unsupported = knownUnsupported(refusedName);
  const refusal = unsupported && {
    name: refusedName,
    path: conversion.error?.fields.path,
    format: unsupported.name,
    reason: unsupported.reason,
    addon: unsupported.addon,
  };

  const presetTargets = phase.name === "ready" ? targetsFor(phase.info.format) : null;

  useEffect(() => {
    if (conversion.error) revealError(document.querySelector<HTMLElement>(".app > .error"));
  }, [conversion.error]);

  useEffect(() => {
    if (conversion.notOpened) revealError([...document.querySelectorAll<HTMLElement>(".app > .error")].at(-1));
  }, [conversion.notOpened]);

  const applySchemaToInfo = useCallback(
    (
      schema: PresetColumnSchema,
      info: DesktopInspection,
      path: string,
      chosenTarget: string,
      columnTypesDefault: ColumnTypesDefault | undefined,
    ): PresetSchemaWarning | undefined => {
      if (!GUESSED_INPUTS.includes(info.format)) {
        const warning: PresetSchemaWarning = { kind: "reader", format: info.format };
        setPresetWarning({ conversionId: conversion.selectedId, path, warning });
        return warning;
      }
      const present = new Set(info.columns.map((column) => column.name));
      const matched: ColumnTypeArg[] = [];
      const missing: string[] = [];
      for (const [name, readAs] of Object.entries(schema.columns)) {
        if (present.has(name)) matched.push({ name, readAs });
        else missing.push(name);
      }
      const effectiveDefault = columnTypesDefault ?? settings.columnTypesDefault;
      const wantAllStrings = allTextFor(effectiveDefault, chosenTarget);
      if (
        matched.length > 0 ||
        conversion.columnTypes.length > 0 ||
        conversion.dialect.allStrings !== wantAllStrings
      ) {
        applyColumnSchema(matched, wantAllStrings);
      }
      if (missing.length > 0) {
        const warning: PresetSchemaWarning = { kind: "columns", columns: missing };
        setPresetWarning({ conversionId: conversion.selectedId, path, warning });
        return warning;
      }
      setPresetWarning(null);
      return undefined;
    },
    [applyColumnSchema, conversion.columnTypes.length, conversion.dialect.allStrings, conversion.selectedId, settings.columnTypesDefault],
  );

  useEffect(() => {
    if (
      presetWarning &&
      (presetWarning.conversionId !== conversion.selectedId ||
        phase.name === "idle" ||
        phase.name === "plan" ||
        phase.name === "past" ||
        ("path" in phase && phase.path !== presetWarning.path))
    ) {
      setPresetWarning(null);
    }
    const dialog = inFlightDialog.current;
    if (dialog) {
      const current = snapshotDialog(conversion.selectedId, phase, conversion.error);
      const errorAdded = conversion.error !== null && conversion.error !== dialog.error;
      const phaseMoved =
        current.selectedId !== dialog.selectedId ||
        current.phaseName !== dialog.phaseName ||
        current.phaseKey !== dialog.phaseKey;
      if (!errorAdded && !phaseMoved) return;
      clearPendingSchema();
      return;
    }
    if (conversion.error !== null) {
      clearPendingSchema();
      return;
    }
    if (
      phase.name === "plan" ||
      phase.name === "past" ||
      phase.name === "done" ||
      phase.name === "converting" ||
      phase.name === "sheets" ||
      phase.name === "frames"
    ) {
      clearPendingSchema();
      return;
    }
    const pending = pendingColumnSchema.current;
    if (!pending) return;
    if (phase.name === "inspecting" || phase.name === "unread" || phase.name === "ready") {
      if (pending.expectedPath !== phase.path) {
        clearPendingSchema();
        return;
      }
      if (phase.name === "ready") {
        pendingColumnSchema.current = null;
        applySchemaToInfo(pending.schema, phase.info, phase.path, pending.target, pending.columnTypesDefault);
      }
    }
  }, [applySchemaToInfo, clearPendingSchema, conversion.error, conversion.selectedId, phase, presetWarning]);

  const presetNotices = useMemo<Message[]>(() => {
    if (
      !presetWarning ||
      presetWarning.conversionId !== conversion.selectedId ||
      !filePhase ||
      !("path" in filePhase) ||
      presetWarning.path !== filePhase.path
    ) {
      return [];
    }
    const { warning } = presetWarning;
    if (warning.kind === "reader") {
      return [
        {
          id: "preset-column-schema",
          title: t("noticePresetColumnSchemaReaderTitle"),
          body: t("noticePresetColumnSchemaReaderBody", { format: formatShortName(warning.format, t) }),
          tone: "loss",
        },
      ];
    }
    return [
      {
        id: "preset-column-schema",
        title: t("noticePresetColumnSchemaMissingTitle", { count: warning.columns.length }),
        body: t("noticePresetColumnSchemaMissingBody", { columns: warning.columns.join(t("listSeparator")) }),
        details: warning.columns,
        detailsAreNames: true,
        tone: "loss",
      },
    ];
  }, [conversion.selectedId, filePhase, presetWarning, t]);

  const chooseFile = async (
    keepTarget = false,
    pending: {
      schema: PresetColumnSchema;
      target: string;
      columnTypesDefault?: ColumnTypesDefault;
    } | null = null,
  ) => {
    const token = pendingToken.current + 1;
    pendingToken.current = token;
    inFlightDialog.current = snapshotDialog(conversion.selectedId, phase, conversion.error);
    pendingColumnSchema.current = pending ? { ...pending, expectedPath: null } : null;
    let selected: string[] | null;
    try {
      selected = await openFileDialog({
        multiple: true,
        filters: [{ name: t("dialogFilterName"), extensions: dialogExtensions() }],
      });
    } catch (e) {
      if (pendingToken.current === token) clearPendingSchema();
      conversion.showError(e);
      return;
    }
    if (pendingToken.current !== token) return;
    inFlightDialog.current = null;
    if (selected === null) {
      clearPendingSchema();
      return;
    }
    if (selected.length === 1) {
      setPresetWarning(null);
      if (pendingColumnSchema.current) pendingColumnSchema.current.expectedPath = selected[0];
      if (keepTarget) conversion.openPath(selected[0], undefined, true);
      else conversion.openPath(selected[0]);
    } else if (selected.length >= 2) {
      clearPendingSchema();
      setPresetWarning(null);
      conversion.openSelection(selected);
    } else {
      clearPendingSchema();
    }
  };

  const chooseFolder = async () => {
    clearPendingSchema();
    setPresetWarning(null);
    try {
      const folder = await openFileDialog({ directory: true });
      if (folder !== null) {
        const trimmed = folder.replace(/[\\/]+$/, "");
        const isBareDotRtfd = trimmed.toLowerCase() === ".rtfd" || /[\\/]\.rtfd$/i.test(trimmed);
        if (!isBareDotRtfd && trimmed.toLowerCase().endsWith(".rtfd")) {
          conversion.openPath(folder);
        } else {
          conversion.openFolder(folder, () => conversion.openPath(folder));
        }
      }
    } catch (e) {
      conversion.showError(e);
    }
  };

  const withPreset = (preset: Preset) => {
    const result = settings.choosePreset(preset.id, [preset.target]);
    if (!result.ok) return;
    setPresetWarning(null);
    void chooseFile(
      true,
      result.columnSchema
        ? {
            schema: result.columnSchema,
            target: result.target,
            columnTypesDefault: result.columnTypesDefault,
          }
        : null,
    );
  };

  const saveCurrentPreset = useCallback(
    (name: string) => {
      const schema =
        phase.name === "ready"
          ? captureColumnSchema(settings.target, phase.info.format, conversion.columnTypes)
          : undefined;
      return schema ? settings.savePreset(name, schema) : settings.savePreset(name);
    },
    [conversion.columnTypes, phase, settings],
  );

  const chooseCurrentPreset = useCallback(
    (id: string, offered: string[]): PresetChooseResult => {
      const result = settings.choosePreset(id, offered);
      if (!result.ok || phase.name !== "ready") return result;
      if (!result.columnSchema) {
        setPresetWarning(null);
        return result;
      }
      const columnSchemaWarning = applySchemaToInfo(
        result.columnSchema,
        phase.info,
        phase.path,
        result.target,
        result.columnTypesDefault,
      );
      return columnSchemaWarning ? { ...result, columnSchemaWarning } : result;
    },
    [applySchemaToInfo, phase, settings],
  );

  return (
    <I18nContext.Provider value={t}>
    <KeymapContext.Provider value={keymap}>
    <BetaNoticeContext.Provider value={{ seen: settings.betaNoticesSeen, markSeen: settings.markBetaSeen }}>
    <RemoveShownContext.Provider value={removeShown}>
    <CommandLineContext.Provider value={commandLine.line}>
    <AppShell
      phase={phase}
      dragging={conversion.dragging}
      dragPaths={conversion.dragPaths}
      target={target}
      firstLight={{ loaded: settings.loaded, seen: settings.firstLightSeen, onSeen: settings.markFirstLightSeen }}
      whatsNew={
        settings.whatsNewShown && conversion.launchedEmpty
          ? { onShown: settings.markWhatsNewShown, onDismiss: settings.dismissWhatsNew }
          : null
      }
      settings={{
        lang: settings.lang,
        setLang: settings.setLang,
        theme: settings.theme,
        setTheme: settings.setTheme,
        rememberTargets: settings.rememberTargets,
        setRememberTargets: settings.setRememberTargets,
        routes: settings.routes,
        onRouteTarget: settings.rememberRoute,
        onRouteRemove: settings.removeRoute,
        onRouteOnDrop: settings.setRouteOnDrop,
        columnTypesDefault: settings.columnTypesDefault,
        setColumnTypesDefault: settings.setColumnTypesDefault,
        saving: settings.saving,
        setSaving: settings.setSaving,
        onError: conversion.showError,
        ...finderMenu,
        presets: {
          list: settings.presets,
          dropped: settings.presetsDropped,
          newer: settings.presetsNewer,
          offered: presetTargets,
          onSave: saveCurrentPreset,
          onRename: settings.renamePreset,
          onDelete: settings.deletePreset,
          onChoose: chooseCurrentPreset,
          onOpenWith: withPreset,
        },
        shortcuts: settings.shortcuts,
        setShortcut: settings.setShortcut,
        resetShortcuts: settings.resetShortcuts,
        islandWidths: settings.islandWidths,
        setIslandWidth: settings.setIslandWidth,
        dismissBuildAge:
          settings.loaded && buildAgeReminder(now, settings.buildAgeDismissedFor) ? settings.dismissBuildAge : undefined,
      }}
      onOpen={() => void chooseFile()}
      onOpenFolder={() => void chooseFolder()}
      onNew={startNewConversion}
      runs={{
        rows,
        openId: conversion.selectedId,
        now,
        open: listOpen,
        onToggle: () => setListToggled(!listOpen),
        onSelect: selectRow,
        onClear: history.clear,
      }}
      formats={presetTargets && { offered: presetTargets, onChoose: settings.setTarget }}
      error={conversion.error}
      notOpened={conversion.notOpened}
      refusal={refusal}
      keptAside={settings.keptAside === null ? null : { path: settings.keptAside, onDismiss: settings.dismissKeptAside }}
      notSaved={settings.saveFailed && { error: settings.saveFailed, onDismiss: settings.dismissSaveFailed }}
      command={commandLine.line}
      terminal={{ lines: terminalLog.lines, open: settings.terminalOpen, setOpen: settings.setTerminalOpen }}
      starting={!(settings.loaded && history.loaded)}
    >
      {conversion.error && !fileOpen && !unreadPhase && !refusal && !(phase.name === "plan" && FOLDER_REFUSALS.includes(conversion.error.kind)) && (
        <ErrorNotice
          error={conversion.error}
          onDismiss={conversion.dismissError}
          recovery={{ choose: () => void chooseFile() }}
        />
      )}

      {conversion.notOpened && (
        <ErrorNotice
          name={shownName(conversion.notOpened.path, t)}
          error={conversion.notOpened.error}
          onDismiss={conversion.dismissNotOpened}
          recovery={{
            retry: () => {
              if (!conversion.notOpened) return;
              clearPendingSchema();
              conversion.openPath(conversion.notOpened.path, undefined, conversion.notOpened.keep);
            },
            choose: () => void chooseFile(conversion.notOpened?.keep),
          }}
        />
      )}

      {phase.name === "inspecting" && !rereading && (
        <>
          <section className="panel">
            <p className="muted" role="status">
              {t("reading", { name: shownName(phase.path, t) })}
            </p>
          </section>
          <div className="inspecting__actions">
            <button className="ghost" type="button" data-focus="reading" onClick={resetConversion}>
              {t("cancel")}
            </button>
          </div>
        </>
      )}

      {unreadPhase && (
        <UnreadStage
          phase={unreadPhase}
          rereading={rereading}
          target={settings.target}
          dialect={conversion.dialect}
          applyDialect={conversion.applyDialect}
          columnTypesDefault={settings.columnTypesDefault}
          onReset={resetConversion}
          error={conversion.error}
        />
      )}

      {fileOpen && (
        <FilePanel
          conversionId={conversion.selectedId}
          phase={filePhase}
          rereading={rereading}
          target={target}
          setTarget={settings.setTarget}
          codec={settings.codec}
          setCodec={settings.setCodec}
          zstdLevel={settings.zstdLevel}
          setZstdLevel={settings.setZstdLevel}
          rowGroupSize={settings.rowGroupSize}
          setRowGroupSize={settings.setRowGroupSize}
          image={settings.image}
          setImage={settings.setImage}
          pdf={settings.pdf}
          setPdf={settings.setPdf}
          audio={settings.audio}
          setAudio={settings.setAudio}
          textOptionsOpen={conversion.textOptionsOpen}
          dialect={conversion.dialect}
          applyDialect={conversion.applyDialect}
          columnTypesDefault={settings.columnTypesDefault}
          columnTypesTouched={conversion.columnTypesTouched}
          types={{
            hand: conversion.columnTypes,
            guessed: conversion.guessedTypes,
            onColumn: conversion.setColumnType,
            onAll: conversion.setAllTypes,
            onGuess: conversion.guessTypes,
          }}
          onConvertAsText={conversion.convertAsText}
          allSheets={conversion.allSheets}
          setAllSheets={conversion.setAllSheets}
          allFrames={conversion.allFrames}
          setAllFrames={conversion.setAllFrames}
          keepPartial={conversion.keepPartial}
          setKeepPartial={conversion.setKeepPartial}
          videoSelection={conversion.videoSelection}
          setVideoSelection={conversion.setVideoSelection}
          split={conversion.split}
          setSplit={conversion.setSplit}
          splitPlan={conversion.splitPlan}
          rowQuestion={conversion.rowQuestion}
          rowAnswers={conversion.rowAnswers}
          onSheetChange={(sheet) =>
            void conversion.loadFile(filePhase.path, sheet)
          }
          onHtmlTables={conversion.readHtmlTables}
          onConvert={() => void conversion.startConvert()}
          onAgain={conversion.convertAgain}
          onCancel={() => void conversion.cancelConversion()}
          onReset={resetConversion}
          error={conversion.error}
          onDismissError={conversion.dismissError}
          onError={conversion.showError}
          waitFor={waitFor}
          routes={settings.routes}
          savePreset={saveCurrentPreset}
          presetNotices={presetNotices}
          saving={settings.saving}
          setSaving={settings.setSaving}
        />
      )}

      {phase.name === "past" && (
        <PastPanel entry={phase.entry} now={now} onReset={resetConversion} onError={conversion.showError} onAgain={conversion.convertPastAgain} waitFor={waitFor} />
      )}

      {(phase.name === "sheets" || phase.name === "frames") && (
        <FanoutRun
          phase={phase}
          onCancel={() => void conversion.cancelQueue()}
          onReset={resetConversion}
          onError={conversion.showError}
        />
      )}

      {phase.name === "plan" && (
        <FolderPlan
          phase={phase}
          values={conversion.planValues}
          setCodec={settings.setCodec}
          setZstdLevel={settings.setZstdLevel}
          setRowGroupSize={settings.setRowGroupSize}
          setImage={settings.setImage}
          setPdf={settings.setPdf}
          setAudio={settings.setAudio}
          applyDialect={conversion.applyDialect}
          saving={settings.saving}
          setSaving={settings.setSaving}
          waitFor={waitFor}
          onKind={conversion.chooseKind}
          onFile={conversion.chooseFile}
          onFiles={conversion.chooseFiles}
          onKeep={conversion.setKeep}
          onOnePdf={conversion.setOnePdf}
          onEveryFrame={conversion.setEveryFrame}
          onOpenAlone={(path) => {
            clearPendingSchema();
            conversion.openPath(path);
          }}
          onConvert={() => void conversion.convertPlan()}
          onCancel={() => void conversion.cancelQueue()}
          onConvertRest={() => void conversion.convertRest()}
          onSaveRunIn={conversion.saveRunIn}
          onRetry={(paths) => void conversion.retryPlan(paths)}
          onChooseAnother={conversion.chooseAnother}
          onChangeAgain={conversion.changeAgain}
          onReset={resetConversion}
          onError={conversion.showError}
          error={conversion.error}
          onDismissError={conversion.dismissError}
        />
      )}

      <RemovedNotice removed={removed} />
    </AppShell>
    </CommandLineContext.Provider>
    </RemoveShownContext.Provider>
    </BetaNoticeContext.Provider>
    </KeymapContext.Provider>
    </I18nContext.Provider>
  );
}
