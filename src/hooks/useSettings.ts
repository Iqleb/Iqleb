import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type Dispatch,
  type MutableRefObject,
  type SetStateAction,
} from "react";
import { invoke } from "@tauri-apps/api/core";
import { isLang, loadMessages, MESSAGES, toAppError, type Lang } from "../i18n";
import { applyLang, rememberLang, storedLang } from "../language";
import { DEFAULT_SAVING, parseSaving, storedSaving, type Saving } from "../saving";
import {
  ALL_TARGETS,
  AUDIO_CHANNELS,
  AUDIO_SAMPLE_RATES,
  CODECS,
  FLAC_LEVELS,
  clampImageQuality,
  clampPdfMargin,
  clampRowGroupSize,
  clampZstdLevel,
  IMAGE_QUALITY_DEFAULT,
  supportsLossless,
  ROW_GROUP_SIZE_DEFAULT,
  ZSTD_DEFAULT_LEVEL,
} from "../formats";
import {
  DEFAULT_AUDIO_OPTIONS,
  isAudioQuality,
  isAuEncoding,
  DEFAULT_PDF_OPTIONS,
  isPdfOrientation,
  isPdfPageSize,
  isPdfSheetMode,
  type AudioOptions,
  type ImageOptions,
  type PdfOptions,
} from "../state";
import {
  PRESETS_VERSION,
  acceptsColumnSchema,
  applyPreset,
  captureImport,
  captureOptions,
  checkPresetName,
  mergePresets,
  normalizeColumnSchema,
  normalizePresetName,
  parsePresets,
  type Preset,
  type PresetApplication,
  type PresetColumnSchema,
} from "../presets";
import { storedColumnTypesDefault, type ColumnTypesDefault } from "../columnTypes";
import { COMMAND_LOAD_SETTINGS, COMMAND_SAVE_SETTINGS, SETTINGS_KEPT_ASIDE_FIELD, type AppError } from "../ipc.generated";
import { parseRoutes, proposeTarget, type Routes, type RowCount } from "../targets";
import { DEFAULT_ISLAND_WIDTHS, ISLANDS, storedIslandWidth, type IslandSide, type IslandWidths } from "./useIslandWidths";
import { appInfo } from "../platform";
import { whatsNew } from "../whatsNew";
import { applyTheme, isTheme, keepWindowColour, rememberTheme, setWindowTheme, storedTheme, type Theme } from "../theme";

export const DEFAULT_IMAGE_OPTIONS: ImageOptions = {
  quality: IMAGE_QUALITY_DEFAULT,
  lossless: false,
  stripMetadata: true,
};

const NO_ROUTES: Routes = {};

type Shortcuts = Record<string, string | null>;

function parseShortcuts(raw: unknown): Shortcuts {
  if (typeof raw !== "object" || raw === null) return {};
  return Object.fromEntries(
    Object.entries(raw).filter(([, chord]) => chord === null || typeof chord === "string"),
  ) as Shortcuts;
}

function useTracked<T>(
  set: Dispatch<SetStateAction<T>>,
  touched: MutableRefObject<Set<string>>,
  key: string,
) {
  return useCallback(
    (next: SetStateAction<T>) => {
      touched.current.add(key);
      set(next);
    },
    [set, touched, key],
  );
}

function useTrackedFields<T extends object>(
  set: Dispatch<SetStateAction<T>>,
  touched: MutableRefObject<Set<string>>,
  key: string,
) {
  return useCallback(
    (next: SetStateAction<T>) =>
      set((current) => {
        const value = typeof next === "function" ? next(current) : next;
        for (const field of Object.keys(value) as (keyof T & string)[]) {
          if (value[field] !== current[field]) touched.current.add(`${key}.${field}`);
        }
        return value;
      }),
    [set, touched, key],
  );
}

export function useSettings() {
  const touched = useRef(new Set<string>());
  const [lang, setLangState] = useState<Lang>(() => (MESSAGES[storedLang()] ? storedLang() : "en"));
  const wantedLang = useRef(lang);
  const notLoadedLang = useRef<Lang | null>(MESSAGES[storedLang()] ? null : storedLang());
  const setLang = useCallback((next: Lang) => {
    wantedLang.current = next;
    const show = () => {
      if (wantedLang.current !== next) return;
      touched.current.add("language");
      notLoadedLang.current = null;
      setLangState(next);
    };
    if (MESSAGES[next]) return show();
    void loadMessages(next).then(show).catch(() => {});
  }, []);
  const [theme, setThemeState] = useState<Theme>(storedTheme);
  const setTheme = useTracked(setThemeState, touched, "theme");
  const [target, setTargetState] = useState("parquet");
  const setTarget = useTracked(setTargetState, touched, "target");
  const [codec, setCodecState] = useState<string>("snappy");
  const setCodec = useTracked(setCodecState, touched, "codec");
  const [zstdLevel, setZstdLevelState] = useState(String(ZSTD_DEFAULT_LEVEL));
  const setZstdLevel = useTracked(setZstdLevelState, touched, "zstdLevel");
  const [rowGroupSize, setRowGroupSizeState] = useState(String(ROW_GROUP_SIZE_DEFAULT));
  const setRowGroupSize = useTracked(setRowGroupSizeState, touched, "rowGroupSize");
  const [image, setImageState] = useState<ImageOptions>(DEFAULT_IMAGE_OPTIONS);
  const setImage = useTrackedFields(setImageState, touched, "image");
  const [pdf, setPdfState] = useState<PdfOptions>(DEFAULT_PDF_OPTIONS);
  const setPdf = useTrackedFields(setPdfState, touched, "pdf");
  const [audio, setAudioState] = useState<AudioOptions>(DEFAULT_AUDIO_OPTIONS);
  const setAudio = useTrackedFields(setAudioState, touched, "audio");
  const [routes, setRoutes] = useState<Routes>({});
  const [legacyTarget, setLegacyTarget] = useState<string | null>(null);
  const [rememberTargets, setRememberTargetsState] = useState(true);
  const setRememberTargets = useTracked(setRememberTargetsState, touched, "rememberTargets");
  const [columnTypesDefault, setColumnTypesDefaultState] = useState<ColumnTypesDefault>("byTarget");
  const setColumnTypesDefault = useTracked(setColumnTypesDefaultState, touched, "columnTypesDefault");
  const [saving, setSavingState] = useState<Saving>(DEFAULT_SAVING);
  const setSaving = useTrackedFields(setSavingState, touched, "saving");
  const [shortcuts, setShortcuts] = useState<Shortcuts>({});
  const [betaNoticesSeen, setBetaNoticesSeenState] = useState<string[]>([]);
  const setBetaNoticesSeen = useTracked(setBetaNoticesSeenState, touched, "betaNoticesSeen");
  const [presets, setPresetsState] = useState<Preset[]>([]);
  const setPresets = useTracked(setPresetsState, touched, "presets");
  const [presetsDropped, setPresetsDropped] = useState(0);
  const [presetsNewer, setPresetsNewer] = useState(false);
  const [keptAside, setKeptAside] = useState<string | null>(null);
  const [saveFailed, setSaveFailed] = useState<AppError | null>(null);
  const [firstLightSeen, setFirstLightSeen] = useState(false);
  const [buildAgeDismissedFor, setBuildAgeDismissedFor] = useState<string | null>(null);
  const [terminalOpen, setTerminalOpenState] = useState(false);
  const [islandWidths, setIslandWidths] = useState<IslandWidths>(DEFAULT_ISLAND_WIDTHS);
  const [loaded, setLoaded] = useState(false);
  const [whatsNewShown, setWhatsNewShown] = useState(false);
  const unrecorded = useRef<string | null>(null);
  const hydrated = useRef(false);
  const unread = useRef(false);
  const started = useRef(false);
  const waiting = useRef(false);
  const [reads, setReads] = useState(0);

  const unsaved = useRef<Record<string, unknown>>({});
  const save = useCallback((change: Record<string, unknown>) => {
    const patch = { ...unsaved.current, ...change };
    unsaved.current = patch;
    const answered = (failure: AppError | null) => {
      if (unsaved.current !== patch) return;
      if (!failure) unsaved.current = {};
      setSaveFailed(failure);
    };
    void invoke(COMMAND_SAVE_SETTINGS, { patch }).then(
      () => answered(null),
      (e) => answered(toAppError(e)),
    );
  }, []);

  useEffect(() => {
    let cancelled = false;
    let answered = false;
    void (async () => {
      try {
        const s = await invoke<Record<string, unknown> | null>(COMMAND_LOAD_SETTINGS);
        if (s === null) return;
        answered = true;
        const savedLang = s.language;
        if (isLang(savedLang)) {
          if (!MESSAGES[savedLang]) await loadMessages(savedLang).catch(() => {});
          if (!touched.current.has("language")) notLoadedLang.current = MESSAGES[savedLang] ? null : savedLang;
        }
        const kept = s[SETTINGS_KEPT_ASIDE_FIELD];
        if (typeof kept === "string") setKeptAside(kept);
        if (cancelled) return;
        const news = whatsNew(s.lastSeenVersion, appInfo()?.version);
        if (news.show) {
          unrecorded.current = news.record;
          setWhatsNewShown(true);
        } else if (news.record !== null) {
          save({ lastSeenVersion: news.record });
        }
        const keeps = (key: string) => touched.current.has(key);
        const notRemoved = <T>(key: string, entries: Record<string, T>) =>
          Object.fromEntries(Object.entries(entries).filter(([name]) => !keeps(key) && !keeps(`${key}.${name}`)));
        if (typeof s.target === "string" && ALL_TARGETS.includes(s.target) && !keeps("target")) {
          setTargetState(s.target);
        }
        const pastRoutes = parseRoutes(s.routes);
        const inherited = s.routes === undefined ? s.target : s.legacyTarget;
        if (Object.keys(pastRoutes).length === 0 && typeof inherited === "string") setLegacyTarget(inherited);
        setRoutes((current) => ({ ...notRemoved("routes", pastRoutes), ...current }));
        if (typeof s.rememberTargets === "boolean" && !keeps("rememberTargets")) setRememberTargetsState(s.rememberTargets);
        setSavingState((current) =>
          parseSaving({
            saveTo: keeps("saving.saveTo") ? current.saveTo : s.saveTo,
            ifExists: keeps("saving.ifExists") ? current.ifExists : s.ifExists,
            recentFolders: [...current.recentFolders, ...parseSaving(s).recentFolders],
          }),
        );
        if (typeof s.codec === "string" && (CODECS as readonly string[]).includes(s.codec) && !keeps("codec")) {
          setCodecState(s.codec);
        }
        if (typeof s.zstdLevel === "number" && !keeps("zstdLevel")) {
          setZstdLevelState(String(clampZstdLevel(String(s.zstdLevel))));
        }
        if (typeof s.rowGroupSize === "number" && !keeps("rowGroupSize")) {
          setRowGroupSizeState(String(clampRowGroupSize(s.rowGroupSize)));
        }
        setImageState((current) => ({
          quality:
            typeof s.imageQuality === "number" && !keeps("image.quality")
              ? clampImageQuality(s.imageQuality)
              : current.quality,
          lossless:
            typeof s.imageLossless === "boolean" && !keeps("image.lossless")
              ? s.imageLossless
              : current.lossless,
          stripMetadata:
            typeof s.imageStripMetadata === "boolean" && !keeps("image.stripMetadata")
              ? s.imageStripMetadata
              : current.stripMetadata,
        }));
        setPdfState((current) => ({
          pageSize:
            isPdfPageSize(s.pdfPageSize) && !keeps("pdf.pageSize") ? s.pdfPageSize : current.pageSize,
          marginMm:
            typeof s.pdfMarginMm === "number" && !keeps("pdf.marginMm")
              ? clampPdfMargin(s.pdfMarginMm)
              : current.marginMm,
          orientation:
            isPdfOrientation(s.pdfOrientation) && !keeps("pdf.orientation")
              ? s.pdfOrientation
              : current.orientation,
          repeatHeader:
            typeof s.pdfRepeatHeader === "boolean" && !keeps("pdf.repeatHeader")
              ? s.pdfRepeatHeader
              : current.repeatHeader,
          sheets:
            isPdfSheetMode(s.pdfSheets) && !keeps("pdf.sheets") ? s.pdfSheets : current.sheets,
        }));
        const stored = <T>(value: unknown, field: keyof AudioOptions, valid: (v: unknown) => v is T, current: T | null) =>
          keeps(`audio.${field}`) ? current : valid(value) ? value : null;
        const among = (values: number[]) => (v: unknown): v is number => typeof v === "number" && values.includes(v);
        setAudioState((current) => ({
          sampleRate: stored(s.audioSampleRate, "sampleRate", among(AUDIO_SAMPLE_RATES), current.sampleRate),
          channels: stored(s.audioChannels, "channels", among(AUDIO_CHANNELS), current.channels),
          flacLevel: stored(s.audioFlacLevel, "flacLevel", among(FLAC_LEVELS), current.flacLevel),
          quality: stored(s.audioQuality, "quality", isAudioQuality, current.quality),
          auEncoding: stored(s.audioAuEncoding, "auEncoding", isAuEncoding, current.auEncoding),
        }));
        if (!keeps("columnTypesDefault")) setColumnTypesDefaultState(storedColumnTypesDefault(s));
        if (Array.isArray(s.betaNoticesSeen)) {
          const stored = s.betaNoticesSeen.filter((route): route is string => typeof route === "string");
          setBetaNoticesSeenState((current) => (keeps("betaNoticesSeen") ? [...new Set([...stored, ...current])] : stored));
        }
        const parsed = parsePresets(s);
        setPresetsState((current) =>
          keeps("presets") ? mergePresets(parsed.presets, current) : parsed.presets,
        );
        setPresetsDropped(parsed.dropped);
        setPresetsNewer(parsed.newer);
        setShortcuts((current) => ({ ...notRemoved("shortcuts", parseShortcuts(s.shortcuts)), ...current }));
        setFirstLightSeen((current) => current || s.firstLightSeen === true);
        const dismissedFor = typeof s.buildAgeDismissedFor === "string" ? s.buildAgeDismissedFor : null;
        setBuildAgeDismissedFor((current) => current ?? dismissedFor);
        setTerminalOpenState((current) => (keeps("terminalOpen") ? current : s.terminalOpen === true));
        setIslandWidths((current) => ({
          list: keeps(ISLANDS.list.field) ? current.list : storedIslandWidth("list", s[ISLANDS.list.field]),
          panel: keeps(ISLANDS.panel.field) ? current.panel : storedIslandWidth("panel", s[ISLANDS.panel.field]),
        }));
        if (isLang(s.language) && MESSAGES[s.language] && !keeps("language")) setLangState(s.language);
        if (isTheme(s.theme) && !keeps("theme")) setThemeState(s.theme);
        hydrated.current = true;
      } catch {
      } finally {
        if (!cancelled) {
          unread.current = !answered;
          setLoaded(true);
          if (!answered && reads > 0) save({});
          if (!answered && waiting.current) setReads((count) => count + 1);
          waiting.current = false;
        }
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [reads]);

  useEffect(() => {
    if (!hydrated.current) {
      if (unread.current) setReads((count) => count + 1);
      else waiting.current = started.current;
      started.current = true;
      return;
    }
    save({
      target,
      codec,
      zstdLevel: clampZstdLevel(zstdLevel),
      rowGroupSize: clampRowGroupSize(rowGroupSize),
      imageQuality: clampImageQuality(image.quality),
      imageLossless: supportsLossless(target) && image.lossless,
      imageStripMetadata: image.stripMetadata,
      pdfPageSize: pdf.pageSize,
      pdfMarginMm: clampPdfMargin(pdf.marginMm),
      pdfOrientation: pdf.orientation,
      pdfRepeatHeader: pdf.repeatHeader,
      pdfSheets: pdf.sheets,
      audioSampleRate: audio.sampleRate,
      audioChannels: audio.channels,
      audioFlacLevel: audio.flacLevel,
      audioQuality: audio.quality,
      audioAuEncoding: audio.auEncoding,
      columnTypesDefault,
      allStringsDefault: columnTypesDefault === "text",
      routes,
      ...(legacyTarget === null ? {} : { legacyTarget }),
      shortcuts,
      rememberTargets,
      ...storedSaving(saving),
      betaNoticesSeen,
      language: notLoadedLang.current ?? lang,
      theme,
      ...(presetsNewer ? {} : { presetsVersion: PRESETS_VERSION, presets }),
    });
  }, [target, codec, zstdLevel, rowGroupSize, image, pdf, audio, columnTypesDefault, routes, legacyTarget, shortcuts, rememberTargets, saving, betaNoticesSeen, lang, theme, presets, presetsNewer, save]);

  const dismissKeptAside = useCallback(() => setKeptAside(null), []);
  const dismissSaveFailed = useCallback(() => setSaveFailed(null), []);

  const remembered = rememberTargets ? routes : NO_ROUTES;
  const rememberRoute = useCallback(
    (from: string, to: string) => {
      if (!rememberTargets) return;
      setRoutes((current) => ({
        ...current,
        [from]: { to, updatedAt: Date.now(), ...(current[from]?.to === to && current[from].onDrop ? { onDrop: true } : {}) },
      }));
    },
    [rememberTargets],
  );
  const removeRoute = useCallback(
    (from: string) => {
      touched.current.add(`routes.${from}`);
      setRoutes((current) => Object.fromEntries(Object.entries(current).filter(([key]) => key !== from)));
    },
    [],
  );
  const setRouteOnDrop = useCallback(
    (from: string, onDrop: boolean) =>
      setRoutes((current) => {
        if (!current[from]) return current;
        const { to, updatedAt } = current[from];
        return { ...current, [from]: { to, updatedAt, ...(onDrop ? { onDrop } : {}) } };
      }),
    [],
  );
  const setShortcut = useCallback(
    (action: string, chord: string | null | undefined) => {
      touched.current.add(`shortcuts.${action}`);
      setShortcuts((current) => {
        const rest = Object.fromEntries(Object.entries(current).filter(([key]) => key !== action));
        return chord === undefined ? rest : { ...rest, [action]: chord };
      });
    },
    [],
  );
  const resetShortcuts = useCallback(() => {
    touched.current.add("shortcuts");
    setShortcuts({});
  }, []);
  const propose = useCallback(
    (format: string, offered: string[], rows: RowCount = null) =>
      proposeTarget(format, offered, remembered, rememberTargets ? legacyTarget : null, rows),
    [remembered, rememberTargets, legacyTarget],
  );

  const markFirstLightSeen = useCallback(() => {
    setFirstLightSeen(true);
    save({ firstLightSeen: true });
  }, [save]);

  const dismissBuildAge = useCallback(() => {
    const version = appInfo()?.version ?? null;
    setBuildAgeDismissedFor(version);
    save({ buildAgeDismissedFor: version });
  }, [save]);

  const setTerminalOpen = useCallback((open: boolean) => {
    touched.current.add("terminalOpen");
    setTerminalOpenState(open);
    save({ terminalOpen: open });
  }, [save]);

  const setIslandWidth = useCallback((side: IslandSide, width: number, keep: boolean) => {
    const { field } = ISLANDS[side];
    touched.current.add(field);
    setIslandWidths((current) => ({ ...current, [side]: width }));
    if (keep) save({ [field]: width });
  }, [save]);

  const markWhatsNewShown = useCallback(() => {
    if (unrecorded.current === null) return;
    save({ lastSeenVersion: unrecorded.current });
    unrecorded.current = null;
  }, [save]);
  const dismissWhatsNew = useCallback(() => setWhatsNewShown(false), []);

  const markBetaSeen = useCallback(
    (routes: string[]) => setBetaNoticesSeen((current) => [...new Set([...current, ...routes])]),
    [setBetaNoticesSeen],
  );

  const savePreset = useCallback(
    (name: string, columnSchema?: PresetColumnSchema): { id: string } | { problem: "empty" | "taken" | "newer" } => {
      const problem = checkPresetName(name, presets) ?? (presetsNewer ? "newer" : null);
      if (problem) return { problem };
      const id = `${Date.now().toString(36)}${Math.random().toString(36).slice(2, 8)}`;
      const options = captureOptions({ target, codec, zstdLevel, rowGroupSize, image, pdf, audio });
      const validSchema = acceptsColumnSchema(target) ? normalizeColumnSchema(columnSchema) : undefined;
      const preset = {
        id,
        name: normalizePresetName(name),
        target,
        options,
        ...captureImport(target, columnTypesDefault),
        ...(validSchema ? { columnSchema: validSchema } : {}),
      };
      setPresets([...presets, preset]);
      return { id };
    },
    [presets, presetsNewer, target, codec, zstdLevel, rowGroupSize, image, pdf, audio, columnTypesDefault, setPresets],
  );

  const renamePreset = useCallback(
    (id: string, name: string) => {
      const problem = checkPresetName(name, presets, id);
      if (problem) return problem;
      setPresets(presets.map((p) => (p.id === id ? { ...p, name: normalizePresetName(name) } : p)));
      return null;
    },
    [presets, setPresets],
  );

  const deletePreset = useCallback(
    (id: string) => setPresets(presets.filter((p) => p.id !== id)),
    [presets, setPresets],
  );

  const choosePreset = useCallback(
    (id: string, offered: string[]): PresetApplication => {
      const preset = presets.find((p) => p.id === id);
      if (!preset) return { ok: false, problem: "target-removed" };
      const result = applyPreset(preset, offered);
      if (!result.ok) return result;
      setTarget(result.target);
      if (result.columnTypesDefault !== undefined) setColumnTypesDefault(result.columnTypesDefault);
      const { options } = result;
      if (options.kind === "tabular") {
        setCodec(options.codec);
        setZstdLevel(String(options.zstdLevel));
        setRowGroupSize(String(options.rowGroupSize));
      } else if (options.kind === "image") {
        setImage(({ stripMetadata }) => ({ quality: options.quality, lossless: options.lossless, stripMetadata }));
      } else if (options.kind === "pdf") {
        setPdf({
          pageSize: options.pageSize,
          marginMm: options.marginMm,
          orientation: options.orientation,
          repeatHeader: options.repeatHeader,
          sheets: options.sheets,
        });
      } else if (options.kind === "audio") {
        setAudio({
          sampleRate: options.sampleRate,
          channels: options.channels,
          flacLevel: options.flacLevel,
          quality: options.quality,
          auEncoding: options.auEncoding,
        });
      }
      return result;
    },
    [presets, setTarget, setColumnTypesDefault, setCodec, setZstdLevel, setRowGroupSize, setImage, setPdf, setAudio],
  );

  const windowTheme = useRef<Theme>("system");
  useEffect(() => {
    applyTheme(theme);
    rememberTheme(theme);
    if (theme !== windowTheme.current) void setWindowTheme(theme);
    windowTheme.current = theme;
  }, [theme]);
  useEffect(keepWindowColour, [theme]);

  useEffect(() => {
    applyLang(lang);
    rememberLang(lang);
  }, [lang]);

  return {
    shortcuts,
    setShortcut,
    resetShortcuts,
    removeRoute,
    setRouteOnDrop,
    lang,
    setLang,
    theme,
    setTheme,
    target,
    setTarget,
    codec,
    setCodec,
    zstdLevel,
    setZstdLevel,
    rowGroupSize,
    setRowGroupSize,
    image,
    setImage,
    pdf,
    setPdf,
    audio,
    setAudio,
    columnTypesDefault,
    setColumnTypesDefault,
    routes: remembered,
    rememberRoute,
    rememberTargets,
    setRememberTargets,
    saving,
    setSaving,
    propose,
    betaNoticesSeen,
    markBetaSeen,
    presets,
    presetsDropped,
    presetsNewer,
    savePreset,
    renamePreset,
    deletePreset,
    choosePreset,
    keptAside,
    dismissKeptAside,
    saveFailed,
    dismissSaveFailed,
    firstLightSeen,
    markFirstLightSeen,
    buildAgeDismissedFor,
    dismissBuildAge,
    terminalOpen,
    setTerminalOpen,
    islandWidths,
    setIslandWidth,
    loaded,
    whatsNewShown,
    markWhatsNewShown,
    dismissWhatsNew,
  };
}
