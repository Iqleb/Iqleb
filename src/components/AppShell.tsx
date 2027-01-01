import { useContext, useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { invoke } from "@tauri-apps/api/core";
import { flushSync } from "react-dom";
import { fileSaid, phaseSaid, runSaid } from "../announcements";
import { coverStage } from "../coverStage";
import { askDragKind, dragHeading } from "../dragOver";
import { AnnounceContext, useLiveText } from "../hooks/useAnnounce";
import { useT } from "../hooks/useI18n";
import { InspectContext, OUTLINE_HEADINGS, type InspectAsk, type InspectControl, type OutlineKind, type RouteRow } from "../hooks/useInspect";
import { useIslandWidths, type IslandSide } from "../hooks/useIslandWidths";
import { KeymapContext, useKeymap } from "../hooks/useKeymap";
import { useLostFocus, type HeldFocus } from "../hooks/useLostFocus";
import { usePhaseFocus } from "../hooks/usePhaseFocus";
import { usePressBeside } from "../hooks/usePressBeside";
import { copyCommand, type CommandLine } from "../hooks/useCommandLine";
import type { LogLine } from "../terminalLog";
import { RemoveShownContext } from "../hooks/useStageActions";
import { useMaximized, useWindowTitle } from "../hooks/useWindowState";
import { platform } from "../platform";
import { cycleRegion } from "../regions";
import { isBusy, phaseScreen, type Phase } from "../state";
import { refusedFile, statusTitle, statusWord, windowTitle } from "../status";
import { COMMAND_PATH_KINDS, type AppError, type PathKind } from "../ipc.generated";
import { displayName } from "../names";
import { shownName } from "../shownName";
import { phasePath, type Conversion } from "../sessions/conversions";
import { runStatusText, type RunRow } from "../sessions/runRows";
import { formatShortName } from "../formats";
import { Palette } from "./palette/Palette";
import { paletteItems } from "./palette/items";
import { EndPanel, PanelHandle } from "./panel/EndPanel";
import { HelpPanel, type HelpTab } from "./panel/HelpPanel";
import { SettingsPanel, type SettingsControl, type SettingsPage } from "./settings/SettingsPanel";
import { FirstLight } from "./stage/FirstLight";
import { StageGlow } from "./stage/StageGlow";
import { RefusalBlock, type Refusal } from "./stage/RefusalBlock";
import { StartScreen } from "./stage/StartScreen";
import { WhatsNew, type WhatsNewControl } from "./stage/WhatsNew";
import { RunList } from "./shell/RunList";
import { StatusLine, type KeptAside, type NotSaved } from "./shell/StatusLine";
import { Terminal } from "./shell/Terminal";
import { TopBar } from "./shell/TopBar";
import { WidthHandle } from "./shell/WidthHandle";

type Panel = SettingsPage | "help";

const inspectButton = () => document.querySelector<HTMLElement>("main.app button.filehead__inspect");

export type Runs = {
  rows: RunRow[];
  openId: string;
  now: number;
  open: boolean;
  onToggle: () => void;
  onSelect: (row: RunRow) => void;
  onClear: () => Promise<boolean | null>;
};

export type TerminalControl = {
  lines: readonly LogLine[];
  open: boolean;
  setOpen: (open: boolean) => void;
};

const instantMotion = () =>
  typeof window.matchMedia !== "function" || window.matchMedia("(prefers-reduced-motion: reduce)").matches;

export function AppShell({
  phase,
  dragging,
  dragPaths = [],
  target,
  firstLight,
  settings,
  onOpen,
  onOpenFolder,
  onNew,
  runs,
  starting = false,
  formats = null,
  error,
  notOpened = null,
  refusal,
  keptAside,
  notSaved,
  whatsNew = null,
  terminal,
  command = null,
  children,
}: {
  phase: Phase;
  dragging: boolean;
  dragPaths?: string[];
  target?: string;
  firstLight?: { loaded: boolean; seen: boolean; onSeen: () => void };
  settings: SettingsControl;
  onOpen: () => void;
  onOpenFolder: () => void;
  onNew: () => void;
  runs?: Runs;
  starting?: boolean;
  formats?: { offered: string[]; onChoose: (target: string) => void } | null;
  error?: AppError | null;
  notOpened?: Conversion["notOpened"];
  refusal?: Refusal | null;
  keptAside?: KeptAside | null;
  notSaved?: NotSaved | null;
  whatsNew?: WhatsNewControl | null;
  terminal?: TerminalControl;
  command?: CommandLine;
  children: ReactNode;
}) {
  const t = useT();
  const keymap = useContext(KeymapContext);
  const workspace = useRef<HTMLElement>(null);
  const opener = useRef<HTMLElement | null>(null);
  const [announcement, setAnnouncement] = useLiveText();
  const [openedFile, setOpenedFile] = useLiveText();
  const terminalButton = useRef<HTMLButtonElement>(null);
  const terminalOpen = terminal?.open ?? false;
  const [terminalShown, setTerminalShown] = useState(terminalOpen);
  useEffect(() => {
    if (terminalOpen) setTerminalShown(true);
    else if (instantMotion()) setTerminalShown(false);
  }, [terminalOpen]);
  const hideTerminal = () => {
    terminal?.setOpen(false);
    terminalButton.current?.focus();
  };
  const toggleTerminal = () =>
    terminal?.open && document.activeElement?.closest('[data-region="terminal"]') ? hideTerminal() : terminal?.setOpen(!terminal.open);
  const [panel, setPanel] = useState<Panel | null>(null);
  const [helpTab, setHelpTab] = useState<HelpTab>("start");
  const [palette, setPalette] = useState(false);
  const [inspecting, setInspecting] = useState(false);
  const [inspectHost, setInspectHost] = useState<HTMLElement | null>(null);
  const [inspectAsk, setInspectAsk] = useState<InspectAsk | null>(null);
  const [outlineHost, setOutlineHost] = useState<HTMLElement | null>(null);
  const [outlineKind, setOutlineKind] = useState<OutlineKind | null>(null);
  const routeRows = useRef<readonly RouteRow[]>([]);
  const allTypes = useRef<((allText: boolean) => void) | null>(null);
  const removeShown = useContext(RemoveShownContext);
  const maximized = useMaximized();
  const busy = isBusy(phase);
  const idle = phase.name === "idle";
  const refusedName = idle ? refusedFile(error) : null;
  const dropping = dragging && !busy;
  const [folderDrag, setFolderDrag] = useState<string[] | null>(null);
  const askKind = useMemo(
    () =>
      askDragKind(
        (paths) => invoke<(PathKind | null)[]>(COMMAND_PATH_KINDS, { paths }),
        (paths, kind) => setFolderDrag(kind === "folder" ? paths : null),
      ),
    [],
  );
  useEffect(() => askKind(dragPaths), [askKind, dragPaths]);
  const dragKind = folderDrag !== null && folderDrag === dragPaths ? "folder" : null;
  const heading = dragging ? (busy ? t("dropVeilBusy") : dragHeading(dragPaths, t, dragKind)) : "";
  const heldFocus = useRef<HeldFocus | null>(null);
  const giveFocus = usePhaseFocus(phaseScreen(phase), workspace, runs?.rows.find((row) => row.selected)?.id, heldFocus);
  const [cover, setCover] = useState<Element | null>(null);
  const { keeper, handOff } = useLostFocus(giveFocus, cover, heldFocus);
  useWindowTitle(windowTitle(phase));

  const rows = runs?.rows;
  const statuses = useRef(new Map<string, string>());
  useEffect(() => {
    const before = statuses.current;
    statuses.current = new Map(rows?.map((row) => [row.id, row.status]));
    const ended = rows?.find(
      (row) => !row.selected && before.get(row.id) === "converting" && row.status !== "converting",
    );
    if (ended) setAnnouncement(`${displayName(ended.name)} · ${runStatusText(ended, t)}`);
  }, [rows, t]);
  const shown = rows?.find((row) => row.selected)?.id ?? phasePath(phase);
  const seen = useRef({ phase, shown });
  const stepped = useRef<string | null>(null);
  const reading = useRef<string | null>(null);
  const shownBefore = useRef(shown);
  useEffect(() => {
    if (listCovers && shown !== shownBefore.current && shown !== stepped.current) list?.onToggle();
    shownBefore.current = shown;
  });
  useEffect(() => {
    const read = reading.current;
    reading.current = phase.name === "inspecting" ? phase.path : null;
    if (phase.name === "inspecting") return;
    const before = seen.current;
    seen.current = { phase, shown };
    if (before.phase === phase) return;
    const row = rows?.find(({ id, selected }) => selected && id === stepped.current);
    stepped.current = null;
    const said = row ? runSaid(row, t) : phaseSaid(before.phase, phase, before.shown === shown, t);
    const file = fileSaid(read, before.phase, phase, t);
    if (said !== null) setAnnouncement(said);
    if (file !== null) setOpenedFile(said === null ? file : "");
  }, [phase, rows, shown, t]);

  const controls = useMemo(() => {
    const close = (refocus: boolean) => {
      if (refocus) handOff(() => setInspecting(false), inspectButton);
      else setInspecting(false);
    };
    const show = (ask: InspectAsk | null) => {
      setPanel(null);
      setInspectAsk(ask);
      setInspecting(true);
    };
    const publish = (rows: readonly RouteRow[]) => {
      routeRows.current = rows;
    };
    const types = (onAll: ((allText: boolean) => void) | null) => {
      allTypes.current = onAll;
    };
    return { close, show, publish, types, outline: setOutlineKind };
  }, []);
  const inspect = useMemo<InspectControl>(
    () => ({
      ...controls,
      open: inspecting,
      host: inspectHost,
      outlineHost,
      ask: inspectAsk,
      toggle: () => (inspecting ? controls.close(true) : controls.show(null)),
    }),
    [controls, inspecting, inspectHost, outlineHost, inspectAsk],
  );

  const selectRun = (row: RunRow) => {
    setPanel(null);
    setInspecting(false);
    runs?.onSelect(row);
  };
  const list = runs && runs.rows.length > 0 ? runs : null;
  const listShown = !!list?.open && !inspecting;
  const panelShown = panel !== null || inspecting;
  const outlineShown = inspecting && outlineKind !== null;
  const islands = useIslandWidths(settings.islandWidths, { list: listShown || outlineShown, panel: panelShown });
  const listDrawn = listShown && !islands.listHidden;
  const islandsHost = useRef<HTMLDivElement>(null);
  const listCovers = listShown && cover?.getAttribute("data-region") === "runlist";
  useLayoutEffect(() => coverStage(islandsHost.current!, setCover), [listShown, panelShown]);
  const onStage =
    <A extends unknown[]>(run: (...args: A) => void) =>
    (...args: A) => {
      if (listCovers) flushSync(() => list?.onToggle());
      run(...args);
    };
  const closeList = () => handOff(() => list?.onToggle(), () => document.querySelector('[data-action="toggleConversions"]'));
  const chooseRun = (row: RunRow) => {
    selectRun(row);
    if (listCovers) list?.onToggle();
  };
  const seenBox = useRef(notOpened);
  useEffect(() => {
    if (!notOpened || notOpened === seenBox.current || !cover) {
      seenBox.current = notOpened;
    } else if (listCovers) {
      list?.onToggle();
    } else {
      setInspecting(false);
      setPanel(null);
    }
  });
  const toggleList = () => {
    setInspecting(false);
    if (islands.listHidden) setPanel(null);
    if (listDrawn || !list?.open) list?.onToggle();
  };
  const clearList = () => {
    const cleared = runs?.rows.some((row) => row.entry === null) ? "pastConversionsCleared" : "conversionsCleared";
    void runs?.onClear().then((done) => done !== null && setAnnouncement(t(done ? cleared : "conversionsNotCleared")));
  };
  const stepRun = (step: 1 | -1) => {
    if (!runs || runs.rows.length === 0) return;
    const at = runs.rows.findIndex((row) => row.selected);
    const next = runs.rows[at < 0 ? (step > 0 ? 0 : runs.rows.length - 1) : at + step];
    if (!next) return;
    stepped.current = next.id;
    selectRun(next);
  };
  useKeymap(keymap, {
    open: busy ? undefined : onOpen,
    openFolder: busy ? undefined : onOpenFolder,
    previousConversion: () => stepRun(-1),
    nextConversion: () => stepRun(1),
    nextRegion: () => cycleRegion(1),
    previousRegion: () => cycleRegion(-1),
    closePanel: listCovers ? closeList : undefined,
  });

  const openPanel = (next: Panel, from: HTMLElement | null = null) => {
    opener.current = from;
    setInspecting(false);
    setPanel(next);
  };
  const closePanel = () => {
    const button = panel === "help" ? "help" : "settings";
    handOff(
      () => setPanel(null),
      () => (opener.current?.isConnected ? opener.current : document.querySelector(`.topbar [data-action=${button}]`)),
    );
  };
  const showTerminal = () =>
    handOff(
      () => {
        setPanel(null);
        terminal?.setOpen(true);
      },
      () => terminalButton.current,
    );
  const beside = usePressBeside(cover && (listCovers ? closeList : inspecting ? () => controls.close(true) : closePanel));
  const settingsOpen = panel !== null && panel !== "help";
  const openHelp = (tab: HelpTab, from: HTMLElement | null = null) => {
    setHelpTab(tab);
    openPanel("help", from);
  };
  const searchFrom = useRef<HTMLElement | null>(null);
  const openPalette = () => {
    searchFrom.current = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    setPalette(true);
  };
  const closePalette = () =>
    handOff(
      () => setPalette(false),
      () => (searchFrom.current === document.body ? null : searchFrom.current),
    );
  const toStart = () => {
    flushSync(() => {
      setPanel(null);
      setInspecting(false);
      setPalette(false);
      if (listCovers) list?.onToggle();
      onNew();
    });
    workspace.current?.querySelector<HTMLElement>('[data-focus="start"]')?.focus();
  };
  const startShown = idle && !refusal && !starting;
  const handle = (side: IslandSide) => {
    const island = islands[side];
    return (
      island && (
        <WidthHandle
          side={side}
          name={side === "list" && outlineShown ? "widthOutline" : undefined}
          {...island}
          onWidth={(width, keep) => settings.setIslandWidth(side, width, keep)}
        />
      )
    );
  };
  const planLine = () => workspace.current?.querySelector<HTMLElement>("button.planline");
  const planConvert = () => workspace.current?.querySelector<HTMLElement>("button[data-plan-convert]:not([aria-disabled])");
  const openSetting = (row: RouteRow) => {
    const line = row.inAdjust ? planLine() : null;
    if (!line) return inspect.show({ level: "all", row: row.id });
    flushSync(() => line.click());
    workspace.current?.querySelector<HTMLElement>(`.adjust [data-setting="${row.id}"] :is(select, input)`)?.focus();
  };
  const onDropRoutes = Object.entries(settings.routes)
    .filter(([, route]) => route.onDrop)
    .map(([from, route]) => ({ from: formatShortName(from, t), to: formatShortName(route.to, t) }));

  return (
    <div className="frame" data-platform={platform()} data-maximized={maximized} {...keeper}>
      <TopBar
        maximized={maximized}
        onStart={toStart}
        onNew={phase.name === "idle" ? null : onNew}
        conversions={list && { open: listDrawn, onToggle: toggleList }}
        onSearch={openPalette}
        help={{ open: panel === "help", onToggle: () => (panel === "help" ? closePanel() : openPanel("help")) }}
        settings={{ open: settingsOpen, onToggle: () => (settingsOpen ? closePanel() : openPanel("root")) }}
      />
      <div
        ref={islandsHost}
        className="frame__body"
        {...beside}
        style={{ "--list-w": islands.list && `${islands.list.width}px`, "--panel-w": islands.panel && `${islands.panel.width}px` } as CSSProperties}
      >
        {list && listDrawn && (
          <RunList rows={list.rows} openId={list.openId} now={list.now} covers={listCovers} onSelect={chooseRun}>
            {handle("list")}
          </RunList>
        )}
        {outlineShown && (
          <nav className="outline" aria-label={t(OUTLINE_HEADINGS[outlineKind])} data-region="outline">
            <div ref={setOutlineHost} />
            {handle("list")}
          </nav>
        )}
        <div className="frame__main">
          <div className="stage" data-drop={dropping ? "" : undefined}>
            {firstLight && <FirstLight {...firstLight} idle={startShown} dragging={dropping} />}
            <main ref={workspace} className="app" data-region="stage">
              <h1 className="visually-hidden">Iqleb</h1>
              <AnnounceContext.Provider value={setAnnouncement}>
                <InspectContext.Provider value={inspect}>
                  <RemoveShownContext.Provider
                    value={
                      removeShown &&
                      (() => {
                        setInspecting(false);
                        removeShown();
                      })
                    }
                  >
                    {children}
                  </RemoveShownContext.Provider>
                </InspectContext.Provider>
              </AnnounceContext.Provider>
              {idle && refusal && <RefusalBlock refusal={refusal} onOpen={onOpen} />}
              {startShown && whatsNew && <WhatsNew {...whatsNew} />}
              {startShown && (
                <StartScreen
                  heading={dropping ? heading : null}
                  onOpen={onOpen}
                  onOpenFolder={onOpenFolder}
                  onFormats={(from) => openHelp("formats", from)}
                  onDropRoutes={onDropRoutes}
                />
              )}
            </main>
            <StageGlow phase={phase} />
          </div>
          {terminal && terminalShown && (
            <Terminal
              lines={terminal.lines}
              closing={!terminalOpen}
              onClosed={() => setTerminalShown(false)}
              onHide={hideTerminal}
              onError={settings.onError}
            />
          )}
        </div>
        <PanelHandle.Provider value={handle("panel")}>
          {panel === "help" && (
            <HelpPanel
              tab={helpTab}
              onTab={setHelpTab}
              onClose={closePanel}
              onSearch={openPalette}
              onTerminal={showTerminal}
              onSettings={openPanel}
            />
          )}
          {settingsOpen && (
            <SettingsPanel
              page={panel}
              onPage={setPanel}
              onClose={closePanel}
              onClearConversions={list ? clearList : undefined}
              control={settings}
            />
          )}
          {inspecting && <EndPanel label={t("inspector")} host={setInspectHost} />}
        </PanelHandle.Provider>
      </div>
      <StatusLine
        word={statusWord(phase, error)}
        refused={refusedName && t("statusCantConvert", { name: shownName(refusedName, t) })}
        title={statusTitle(phase, t, target, error)}
        onAbout={(from) => openPanel("about", from)}
        outdated={settings.dismissBuildAge !== undefined}
        keptAside={keptAside}
        notSaved={notSaved}
        terminal={terminal && { open: terminalOpen, onToggle: toggleTerminal, buttonRef: terminalButton }}
      />
      <p className="visually-hidden" aria-live="polite" aria-atomic="true" data-opened-file="">
        {openedFile}
      </p>
      <p className="visually-hidden" aria-live="polite" aria-atomic="true">
        {announcement}
      </p>
      <p className="visually-hidden" aria-live="polite" aria-atomic="true" data-drag-heading="">
        {heading}
      </p>
      {palette && (
        <Palette
          onClose={closePalette}
          fileOpen={formats !== null}
          items={paletteItems(t, {
            rows: runs?.rows ?? [],
            now: runs?.now ?? 0,
            onSelect: chooseRun,
            formats: formats && { ...formats, onChoose: onStage(formats.onChoose), current: target },
            busy,
            idle,
            onOpen,
            onOpenFolder,
            onNew,
            list: list && { open: listDrawn, onToggle: toggleList, onClear: clearList },
            command: command && (() => copyCommand(command.text, setAnnouncement, t)),
            terminal: terminal ? { open: terminalOpen, toggle: toggleTerminal } : null,
            inspect: inspectButton() ? { open: inspecting, toggle: () => inspectButton()?.click() } : null,
            onSettings: openPanel,
            onHelp: openHelp,
            onAdjust: planLine() ? onStage(() => planLine()?.click()) : null,
            convert: planConvert() ? { label: planConvert()?.textContent ?? "", run: onStage(() => planConvert()?.click()) } : null,
            onAllTypes: allTypes.current && onStage(allTypes.current),
            routeRows: routeRows.current,
            onSetting: onStage(openSetting),
            settings,
          })}
        />
      )}
    </div>
  );
}
