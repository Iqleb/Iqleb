import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { useState } from "react";
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

const fileSizes = vi.hoisted(() => vi.fn<() => Promise<(number | null)[]>>());
let chosenFolder: string | null = null;

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (command: string) => {
    if (command === "file_sizes") return fileSizes();
    if (command === "choose_output_folder") return chosenFolder ? Promise.resolve(chosenFolder) : Promise.reject({ kind: "internal", message: "no dialog" });
    if (command === "app_info") return Promise.resolve({ version: "0.1.0", platform: "", cliInstalled: true });
    return new Promise(() => {});
  },
}));
vi.mock("@tauri-apps/api/app", () => ({ getVersion: () => Promise.resolve("0.1.0") }));

import type { TerminalControl } from "./components/AppShell";
import { RemovedNotice } from "./components/stage/RemovedNotice";
import { KeymapContext } from "./hooks/useKeymap";
import { makeTranslator, toAppError } from "./i18n";
import { resolveKeymap } from "./keymap";
import type { AppError, HistoryEntry } from "./ipc.generated";
import { loadAppInfo } from "./platform";
import type { Preset } from "./presets";
import type { SettingValues } from "./settingsRegistry";
import { historyEntry } from "./testing/sessionFixtures";
import { runRows, type RunRow } from "./sessions/runRows";
import { NO_DIALECT, type Phase } from "./state";
import { handlers, folderPlan, ok, PLAN, ready, running } from "./testing/folderPlan";
import { defaults, inspection } from "./testing/inspection";
import { InspectShell } from "./testing/inspectShell";
import { settingsControl } from "./testing/settingsControl";
import { LivePanel, inspector, openAllSettings } from "./testing/settingsTab";
import { PHASES, filePanel, pastPanel } from "./testing/stagePanels";
import { readyPhase, tableStage, typedTable } from "./testing/tableViews";

const t = makeTranslator("en");
const showModal = HTMLDialogElement.prototype.showModal;

const blurDisabled = new MutationObserver(() => {
  if (document.activeElement instanceof HTMLElement && document.activeElement.matches(":disabled")) document.activeElement.blur();
});

beforeAll(() => {
  HTMLDialogElement.prototype.showModal = function open(this: HTMLDialogElement) {
    this.setAttribute("open", "");
  };
  blurDisabled.observe(document.body, { subtree: true, attributes: true, attributeFilter: ["disabled"] });
});

afterAll(() => {
  HTMLDialogElement.prototype.showModal = showModal;
  blurDisabled.disconnect();
});

beforeEach(() => void fileSizes.mockReset().mockResolvedValue([1024]));
afterEach(cleanup);

const IDLE: Phase = { name: "idle" };
const OTHER = { ...PHASES.ready, path: "/d/clients.csv", info: inspection({ rowCount: 2 }) };
const FINISHED = running(ready(), PLAN.files.filter((file) => file.format).map((file) => ok(file.path)), true);
const HAND: Partial<SettingValues> = { codec: "zstd", dialect: { ...defaults().dialect, delimiter: ";" } };

let drive: (phase: Phase) => void = () => {};
const cancel = vi.fn();

function Flow({ start, after = IDLE, again = PHASES.converting }: { start: Phase; after?: Phase; again?: Phase }) {
  const [phase, setPhase] = useState(start);
  const [removed, setRemoved] = useState<{ name: string } | null>(null);
  drive = setPhase;
  const toIdle = () => setPhase(IDLE);
  const file = phase.name === "ready" || phase.name === "converting" || phase.name === "done";
  return (
    <InspectShell
      phase={phase}
      onNew={toIdle}
      remove={() => {
        setRemoved({ name: "orders.csv" });
        setPhase(after);
      }}
    >
      {file && filePanel(phase, {}, { onReset: toIdle, onAgain: () => setPhase(again), onCancel: cancel })}
      {phase.name === "plan" && folderPlan(phase, { ...handlers(), onChangeAgain: () => setPhase(ready()), onReset: toIdle })}
      <RemovedNotice removed={removed} />
    </InspectShell>
  );
}

const host = (phase: Phase) => act(() => drive(phase));
const button = (name: string) => screen.getByRole("button", { name });
const press = (name: string) => {
  const control = button(name);
  control.focus();
  fireEvent.click(control);
};
const escape = () => fireEvent.keyDown(document.activeElement ?? document.body, { key: "Escape", code: "Escape" });
const openFiles = () => button(t("startOpenFiles"));
const convert = () => document.querySelector<HTMLElement>(".bar button.primary[data-action='convert']")!;
const more = () => button(t("more"));
const inspect = () => button(t("inspect"));
const typeButton = () => document.querySelector<HTMLElement>(".data__typebtn")!;
const showTable = () =>
  render(
    tableStage(readyPhase(typedTable()), {
      dialect: NO_DIALECT,
      columnTypesTouched: true,
      types: { hand: [], guessed: null, onColumn: vi.fn(), onAll: vi.fn(), onGuess: vi.fn() },
    }),
  );

type Handoff = { action: string; run: () => void; lands: () => HTMLElement };

const HANDOFFS: Handoff[] = [
  {
    action: "Convert finishes with focus on Convert",
    run: () => {
      render(<Flow start={PHASES.ready} />);
      convert().focus();
      host(PHASES.converting);
      host(PHASES.done);
    },
    lands: () => button(t("showInFolder")),
  },
  {
    action: "Convert again",
    run: () => {
      render(<Flow start={PHASES.done} />);
      press(t("convertAgain"));
    },
    lands: () => button(t("cancel")),
  },
  {
    action: "Convert again for a file that needs a choice first",
    run: () => {
      render(<Flow start={PHASES.done} again={PHASES.ready} />);
      press(t("convertAgain"));
    },
    lands: convert,
  },
  {
    action: "Change and convert again",
    run: () => {
      render(<Flow start={FINISHED} />);
      press(t("planChangeAgain"));
    },
    lands: () => document.querySelector<HTMLElement>("button[data-plan-convert]")!,
  },
  {
    action: "Convert another",
    run: () => {
      render(<Flow start={PHASES.done} />);
      press(t("convertAnother"));
    },
    lands: openFiles,
  },
  {
    action: "New conversion",
    run: () => {
      render(<Flow start={PHASES.done} />);
      press(t("newConversion"));
    },
    lands: openFiles,
  },
  {
    action: "the mark",
    run: () => {
      render(<Flow start={PHASES.done} />);
      press(t("startScreenName"));
    },
    lands: openFiles,
  },
  {
    action: "Remove from the list, with another conversion left",
    run: () => {
      render(<Flow start={PHASES.done} after={OTHER} />);
      fireEvent.click(more());
      fireEvent.click(screen.getByRole("menuitem", { name: t("removeFromList") }));
    },
    lands: more,
  },
  {
    action: "Remove from the list, with the list left empty",
    run: () => {
      render(<Flow start={PHASES.done} />);
      fireEvent.click(more());
      fireEvent.click(screen.getByRole("menuitem", { name: t("removeFromList") }));
    },
    lands: openFiles,
  },
  {
    action: "Reset in Adjust",
    run: () => {
      render(<LivePanel phase={PHASES.ready} start={HAND} />);
      fireEvent.click(document.querySelector<HTMLElement>("button.planline")!);
      press(t("adjustReset"));
    },
    lands: () => document.querySelector<HTMLElement>(".adjust")!,
  },
  {
    action: "Reset all in Inspect",
    run: () => {
      render(<LivePanel phase={PHASES.ready} start={HAND} />);
      openAllSettings();
      press(t("inspectResetAll"));
    },
    lands: () => within(inspector()!).getByRole("textbox", { name: t("inspectFind") }),
  },
  {
    action: "Escape in a column's type menu",
    run: () => {
      showTable();
      fireEvent.click(typeButton());
      escape();
    },
    lands: typeButton,
  },
  {
    action: "Escape in the open end panel",
    run: () => {
      render(<Flow start={PHASES.ready} />);
      press(t("settings"));
      escape();
    },
    lands: () => button(t("settings")),
  },
  {
    action: "Escape in the palette",
    run: () => {
      render(<Flow start={PHASES.ready} />);
      const search = document.querySelector<HTMLElement>(".topbar__search")!;
      search.focus();
      fireEvent.click(search);
      escape();
    },
    lands: () => document.querySelector<HTMLElement>(".topbar__search")!,
  },
];

const ARCHIVE: Preset = { id: "a", name: "Archive", target: "parquet", options: { kind: "tabular", codec: "zstd", zstdLevel: 9, rowGroupSize: 1024 } };
const PAST_ROW: RunRow = { id: "p", name: "clients.csv", to: "json", status: "done", failures: false, at: 0, selected: false, conversionId: null, entry: { id: "p" } as HistoryEntry };
const SESSION_ROW: RunRow = { id: "r", name: "orders.csv", to: "parquet", status: "done", failures: false, at: 0, selected: false, conversionId: "r", entry: null };

type SettledProps = { shortcuts?: Record<string, string | null>; terminalOpen?: boolean; startRows?: RunRow[]; clearHistory?: () => Promise<boolean | null> };

function Settled({ shortcuts: start = {}, terminalOpen = false, startRows = [PAST_ROW], clearHistory = () => Promise.resolve(true) }: SettledProps) {
  const [shortcuts, setShortcuts] = useState(start);
  const [presets, setPresets] = useState([ARCHIVE]);
  const [rows, setRows] = useState(startRows);
  const [open, setOpen] = useState(terminalOpen);
  const base = settingsControl();
  const terminal: TerminalControl = { lines: [], open, setOpen };
  const onClear = async () => {
    const cleared = await clearHistory();
    if (cleared) setRows((now) => now.filter((row) => row.entry === null));
    return cleared;
  };
  return (
    <KeymapContext.Provider value={resolveKeymap(shortcuts)}>
      <InspectShell
        phase={IDLE}
        terminal={terminal}
        runs={{ rows, openId: "open", now: 0, open: false, onToggle: () => {}, onSelect: () => {}, onClear }}
        settings={settingsControl({
          shortcuts,
          setShortcut: (action, chord) =>
            setShortcuts((now) => {
              const rest = Object.fromEntries(Object.entries(now).filter(([key]) => key !== action));
              return chord === undefined ? rest : { ...rest, [action]: chord };
            }),
          resetShortcuts: () => setShortcuts({}),
          presets: {
            ...base.presets,
            list: presets,
            onRename: (id, name) => {
              setPresets((now) => now.map((preset) => (preset.id === id ? { ...preset, name } : preset)));
              return null;
            },
            onDelete: (id) => setPresets((now) => now.filter((preset) => preset.id !== id)),
          },
        })}
      />
    </KeymapContext.Provider>
  );
}

const settle = () => act(() => new Promise<void>((done) => window.setTimeout(done)));
const nav = (page: string) => {
  press(t("settings"));
  if (page !== "root") fireEvent.click(document.querySelector<HTMLElement>(`[data-nav="${page}"]`)!);
};
const keyRow = (action: string) => document.querySelector<HTMLElement>(`button[data-key="${action}"]`)!;
const doing = (name: string) => document.querySelector<HTMLElement>(`[data-do="${name}"]`)!;
const editShortcut = (action: string) => {
  nav("keyboard");
  fireEvent.click(keyRow(action));
};
const toggleTerminal = () => document.querySelector<HTMLElement>('[data-action="toggleTerminal"]')!;
const shellSaid = () => document.querySelector("p[aria-live]:not([data-opened-file], [data-drag-heading])")!.textContent;
const keysSaid = () => document.querySelector(".keys > p[role=status]")!.textContent;

const SETTINGS_HANDOFFS: Handoff[] = [
  {
    action: "Hide the terminal by its shortcut with focus in the terminal",
    run: () => {
      render(<Settled terminalOpen />);
      screen.getByRole("log").focus();
      fireEvent.keyDown(document.activeElement!, { key: "`", code: "Backquote", ctrlKey: true });
    },
    lands: toggleTerminal,
  },
  {
    action: "Hide the terminal from the search with focus in the terminal",
    run: () => {
      render(<Settled terminalOpen />);
      screen.getByRole("log").focus();
      fireEvent.click(document.querySelector<HTMLElement>(".topbar__search")!);
      fireEvent.click(screen.getByRole("option", { name: new RegExp(t("terminalHide")) }));
    },
    lands: toggleTerminal,
  },
  {
    action: "Reset all shortcuts",
    run: () => {
      render(<Settled shortcuts={{ open: "Control+M" }} />);
      nav("keyboard");
      press(t("kbResetAll"));
    },
    lands: () => button(t("kbResetAll")),
  },
  {
    action: "Turn off in the shortcut editor",
    run: () => {
      render(<Settled />);
      editShortcut("open");
      doing("off").focus();
      fireEvent.click(doing("off"));
    },
    lands: () => keyRow("open"),
  },
  {
    action: "Reset in the shortcut editor",
    run: () => {
      render(<Settled shortcuts={{ open: "Control+M" }} />);
      editShortcut("open");
      doing("reset").focus();
      fireEvent.click(doing("reset"));
    },
    lands: () => keyRow("open"),
  },
  {
    action: "Escape with focus on an open shortcut editor's row",
    run: () => {
      render(<Settled />);
      editShortcut("open");
      keyRow("open").focus();
      escape();
    },
    lands: () => keyRow("open"),
  },
  {
    action: "Delete the last preset",
    run: () => {
      render(<Settled />);
      nav("presets");
      press(t("presetDeleteNamed", { name: ARCHIVE.name }));
    },
    lands: () => button(t("settingsBack")),
  },
  {
    action: "Clear the conversions list",
    run: () => {
      render(<Settled />);
      nav("root");
      press(t("clearConversions"));
    },
    lands: () => document.querySelector<HTMLElement>('[data-nav="about"]')!,
  },
];

describe("focus is handed on in the Settings panel and from the terminal", () => {
  it.each(SETTINGS_HANDOFFS)("$action", async ({ run, lands }) => {
    run();
    await settle();
    expect(document.activeElement).not.toBe(document.body);
    expect(document.activeElement).toBe(lands());
  });

  it.each(["Enter", "Escape"])("goes straight from a preset's name to Rename on %s", async (key) => {
    render(<Settled />);
    nav("presets");
    press(t("presetRenameNamed", { name: ARCHIVE.name }));
    const went: (string | null)[] = [];
    const note = ({ target }: FocusEvent) => went.push((target as HTMLElement).getAttribute("aria-label"));
    document.addEventListener("focusin", note);
    fireEvent.keyDown(doing("name"), { key });
    await settle();
    document.removeEventListener("focusin", note);
    expect(went).toEqual([t("presetRenameNamed", { name: ARCHIVE.name })]);
    expect(document.activeElement).toBe(doing("rename"));
  });

  it("closes an open shortcut editor on Escape from the panel's head, then the panel", () => {
    render(<Settled />);
    editShortcut("open");
    button(t("settingsBack")).focus();
    escape();
    expect(document.querySelector(".keyedit")).toBeNull();
    expect(screen.queryByRole("complementary")).toBeTruthy();
    expect(document.activeElement).toBe(button(t("settingsBack")));
    escape();
    expect(screen.queryByRole("complementary")).toBeNull();
    expect(document.activeElement).toBe(button(t("settings")));
  });

  it("closes only the shortcut editor on Escape while the Adjust popover is open too", () => {
    render(<Flow start={PHASES.ready} />);
    fireEvent.click(document.querySelector<HTMLElement>("button.planline")!);
    editShortcut("open");
    escape();
    expect(document.querySelector(".keyedit")).toBeNull();
    expect(document.querySelector(".adjust")).toBeTruthy();
  });

  it("says once that every shortcut is back to its default", async () => {
    render(<Settled shortcuts={{ open: "Control+M" }} />);
    nav("keyboard");
    press(t("kbResetAll"));
    await settle();
    expect(keysSaid()).toBe(t("kbAllReset"));
    expect(button(t("kbResetAll")).getAttribute("aria-disabled")).toBe("true");
    expect(shellSaid()).toBe("");
  });

  it("says once that the conversions list was cleared", async () => {
    render(<Settled />);
    nav("root");
    press(t("clearConversions"));
    await settle();
    expect(shellSaid()).toBe(t("conversionsCleared"));
  });

  it("says that past conversions were cleared while this session's stay, focus staying on the button", async () => {
    render(<Settled startRows={[SESSION_ROW, PAST_ROW]} />);
    nav("root");
    button(t("clearConversions")).focus();
    press(t("clearConversions"));
    await settle();
    expect(shellSaid()).toBe("Cleared past conversions. Conversions from this session stay in the list.");
    expect(document.activeElement).toBe(button(t("clearConversions")));
  });

  it("says from the search that the conversions list was cleared", async () => {
    render(<Settled />);
    fireEvent.click(document.querySelector<HTMLElement>(".topbar__search")!);
    fireEvent.click(screen.getByRole("option", { name: t("clearConversions") }));
    await settle();
    expect(shellSaid()).toBe(t("conversionsCleared"));
  });

  it("says that nothing was cleared when the host left the conversions list alone", async () => {
    render(<Settled clearHistory={() => Promise.resolve(false)} />);
    nav("root");
    press(t("clearConversions"));
    await settle();
    expect(shellSaid()).toBe("Nothing was cleared: a newer version of Iqleb wrote this list.");
    expect(button(t("clearConversions"))).toBeTruthy();
  });

  it("says nothing about a conversions list the host failed to clear", async () => {
    render(<Settled clearHistory={() => Promise.resolve(null)} />);
    nav("root");
    press(t("clearConversions"));
    await settle();
    expect(shellSaid()).toBe("");
    expect(button(t("clearConversions"))).toBeTruthy();
  });
});

describe("focus is handed to the named control after each action", () => {
  it.each(HANDOFFS)("$action", ({ run, lands }) => {
    run();
    expect(document.activeElement).not.toBe(document.body);
    expect(document.activeElement).toBe(lands());
  });
});

describe("Escape closes one thing per press", () => {
  it("closes a column's type menu, then Inspect, focus landing on each opener", () => {
    showTable();
    fireEvent.click(inspect());
    expect(inspector()).toBeTruthy();
    fireEvent.click(typeButton());
    expect(screen.getByRole("menu")).toBeTruthy();
    escape();
    expect(screen.queryByRole("menu")).toBeNull();
    expect(inspector()).toBeTruthy();
    expect(document.activeElement).toBe(typeButton());
    escape();
    expect(inspector()).toBeNull();
    expect(document.activeElement).toBe(inspect());
  });

  it("goes straight to the version that opened About, not by way of the gear", async () => {
    await loadAppInfo();
    render(<Flow start={PHASES.done} />);
    press(t("statusVersion", { version: "0.1.0" }));
    expect(screen.getByRole("complementary").contains(document.activeElement)).toBe(true);
    const visited: EventTarget[] = [];
    const visit = (event: FocusEvent) => void visited.push(event.target!);
    document.addEventListener("focusin", visit);
    escape();
    document.removeEventListener("focusin", visit);
    expect(visited).toEqual([button(t("statusVersion", { version: "0.1.0" }))]);
  });

  it("cancels a running conversion only after the More menu and Inspect are closed", () => {
    cancel.mockReset();
    render(<Flow start={PHASES.converting} />);
    fireEvent.click(inspect());
    fireEvent.click(more());
    expect(screen.getByRole("menu")).toBeTruthy();
    escape();
    expect(screen.queryByRole("menu")).toBeNull();
    expect(document.activeElement).toBe(more());
    expect(cancel).not.toHaveBeenCalled();
    escape();
    expect(inspector()).toBeNull();
    expect(document.activeElement).toBe(inspect());
    expect(cancel).not.toHaveBeenCalled();
    escape();
    expect(cancel).toHaveBeenCalledTimes(1);
  });
});

const PAST_DONE = historyEntry({ id: "done", finishedAt: 3 });
const PAST_FAILED = historyEntry({ id: "failed", name: "clients.csv", status: "failed", outputs: [], outputCount: 0, finishedAt: 2 });
const PAST_ALSO_DONE = historyEntry({ id: "also", name: "stock.csv", outputs: ["/data/out/stock.parquet"], finishedAt: 1 });
const LIVE_ROW: RunRow = { id: "live", name: "today.csv", to: "json", status: "done", failures: false, at: 4, selected: false, conversionId: "live", entry: null };

let emptyHistory: () => void = () => {};

function Conversions({ entries = [PAST_DONE, PAST_FAILED], open = true, session = [] }: { entries?: (typeof PAST_DONE)[]; open?: boolean; session?: RunRow[] }) {
  const [phase, setPhase] = useState<Phase>({ name: "past", entry: entries[0] });
  const [past, setPast] = useState(entries);
  const [listOpen, setListOpen] = useState(open);
  const shown = phase.name === "past" ? phase.entry.id : null;
  const rows = [...session, ...runRows([], "", past, "json").map((row) => ({ ...row, selected: row.entry?.id === shown }))];
  emptyHistory = () => setPast([]);
  return (
    <InspectShell
      phase={phase}
      runs={{
        rows,
        openId: shown ?? "new",
        now: 0,
        open: listOpen,
        onToggle: () => setListOpen(!listOpen),
        onSelect: (row) => row.entry && setPhase({ name: "past", entry: row.entry }),
        onClear: () => Promise.resolve(false),
      }}
    >
      {phase.name === "past" && pastPanel(phase.entry)}
    </InspectShell>
  );
}

const conversions = () => button(t("conversions"));
const row = (id: string) => document.querySelector<HTMLElement>(`[data-run="${id}"]`)!;
const search = () => [...document.querySelectorAll<HTMLElement>('[data-action="search"]')].at(-1)!;
const chord = (init: KeyboardEventInit) => fireEvent.keyDown(document.activeElement ?? document.body, init);
const toggleList = () => chord({ key: "b", code: "KeyB", ctrlKey: true });
const stepDown = () => chord({ key: "ArrowDown", code: "ArrowDown", altKey: true });
const clearFrom = (control: HTMLElement) => {
  control.focus();
  chord({ key: "k", code: "KeyK", ctrlKey: true });
  fireEvent.click(screen.getByRole("option", { name: t("clearConversions") }));
  expect(document.activeElement).toBe(control);
  act(() => emptyHistory());
};

type LaterHandoff = { action: string; run: () => void | Promise<void>; lands: () => HTMLElement };

const CLOSED_UNDER_FOCUS: LaterHandoff[] = [
  {
    action: "The wheel closes a column's type menu",
    run: () => {
      showTable();
      fireEvent.click(typeButton());
      expect(document.activeElement?.getAttribute("role")).toBe("menuitemradio");
      fireEvent.scroll(document.querySelector(".data__scroll")!);
      expect(screen.queryByRole("menu")).toBeNull();
    },
    lands: typeButton,
  },
  {
    action: "Control+B with focus on a row of the Conversions list",
    run: () => {
      render(<Conversions />);
      row("failed").focus();
      toggleList();
      expect(row("failed")).toBeNull();
    },
    lands: conversions,
  },
  {
    action: "Control+B with focus on the list's width handle",
    run: () => {
      render(<Conversions />);
      screen.getByRole("separator", { name: t("widthList") }).focus();
      toggleList();
    },
    lands: conversions,
  },
  {
    action: "Alt+Down from Show in folder to a failed conversion",
    run: async () => {
      render(<Conversions />);
      await settle();
      button(t("showInFolder")).focus();
      stepDown();
      await settle();
    },
    lands: () => document.querySelector<HTMLElement>(".filename")!,
  },
  {
    action: "Alt+Down from Show in folder to another finished conversion",
    run: async () => {
      render(<Conversions entries={[PAST_DONE, PAST_ALSO_DONE]} />);
      await settle();
      button(t("showInFolder")).focus();
      stepDown();
      await settle();
    },
    lands: () => document.querySelector<HTMLElement>(".filename")!,
  },
  {
    action: "Clear from the search opened from a row, the list emptied",
    run: () => {
      render(<Conversions />);
      clearFrom(row("failed"));
    },
    lands: search,
  },
  {
    action: "Clear from the search opened from a row, this session's conversions left",
    run: () => {
      render(<Conversions session={[LIVE_ROW]} />);
      clearFrom(row("failed"));
    },
    lands: () => row("live"),
  },
  {
    action: "Clear from the search opened from the Conversions button",
    run: () => {
      render(<Conversions open={false} />);
      clearFrom(conversions());
    },
    lands: search,
  },
];

const REFUSED = { name: "IMG_0412.heic", format: "HEIC", reason: "patent", addon: true } as const;
const start = (over: Partial<Parameters<typeof InspectShell>[0]>) => <InspectShell phase={IDLE} {...over} />;
const listBeside = { rows: [LIVE_ROW], openId: "live", now: 0, open: true, onToggle: () => {}, onSelect: () => {}, onClear: () => Promise.resolve(false) };

const SCREEN_CHANGES: LaterHandoff[] = [
  {
    action: "Control+N with Settings open and focus in the stage",
    run: () => {
      render(<Flow start={PHASES.done} />);
      press(t("settings"));
      more().focus();
      chord({ key: "n", code: "KeyN", ctrlKey: true });
    },
    lands: openFiles,
  },
  {
    action: "Control+N with Help open and focus in the stage",
    run: () => {
      render(<Flow start={PHASES.done} />);
      press(t("help"));
      more().focus();
      chord({ key: "n", code: "KeyN", ctrlKey: true });
    },
    lands: openFiles,
  },
  {
    action: "Another file opens with focus in Inspect",
    run: () => {
      render(<Flow start={PHASES.ready} />);
      fireEvent.click(inspect());
      expect(inspector()!.contains(document.activeElement)).toBe(true);
      host(OTHER);
      expect(inspector()).toBeNull();
    },
    lands: inspect,
  },
  {
    action: "Another file that takes a while to read opens with focus in Inspect",
    run: () => {
      render(<Flow start={PHASES.ready} />);
      fireEvent.click(inspect());
      host({ name: "inspecting", path: OTHER.path });
      expect(document.activeElement).toBe(document.body);
      host(OTHER);
    },
    lands: () => button(t("convert")),
  },
];

const PARTS_GO: LaterHandoff[] = [
  {
    action: "Control+B with focus in Inspect",
    run: () => {
      render(
        <InspectShell phase={PHASES.ready} runs={listBeside}>
          {filePanel(PHASES.ready)}
        </InspectShell>,
      );
      fireEvent.click(inspect());
      expect(inspector()!.contains(document.activeElement)).toBe(true);
      toggleList();
      expect(row("live")).toBeTruthy();
    },
    lands: inspect,
  },
  {
    action: "A file Iqleb does not know opens from a refusal",
    run: () => {
      const { rerender } = render(start({ refusal: REFUSED }));
      button(t("chooseAnother")).focus();
      rerender(start({ refusal: null }));
    },
    lands: openFiles,
  },
  {
    action: "A narrower window hides the list beside Settings, with focus on a row",
    run: () => {
      window.innerWidth = 1280;
      HTMLElement.prototype.checkVisibility = function drawn(this: HTMLElement) {
        return !(window.innerWidth < 1280 && document.querySelector(".endpanel") && this.closest(".runlist"));
      };
      render(<Conversions />);
      press(t("settings"));
      row("failed").focus();
      window.innerWidth = 1100;
      fireEvent(window, new Event("resize"));
    },
    lands: conversions,
  },
];

const HIDDEN_AT: [string, (width: number) => boolean][] = [
  [".topbar__new", (width) => width <= 560],
  [".topbar__search", (width) => width <= 800],
  [".topbar__search-icon", (width) => width > 800],
  [".planline", (width) => width < 640],
];
const resizeWith = (control: string, from: number, to: number) => () => {
  HTMLElement.prototype.checkVisibility = function drawn(this: HTMLElement) {
    return !HIDDEN_AT.some(([hidden, at]) => this.matches(hidden) && at(window.innerWidth));
  };
  window.innerWidth = from;
  render(<Flow start={PHASES.ready} />);
  document.querySelector<HTMLElement>(control)!.focus();
  window.innerWidth = to;
  fireEvent(window, new Event("resize"));
};

const HIDDEN_BY_SIZE: LaterHandoff[] = [
  {
    action: "A narrower window hides New conversion, with focus on it",
    run: resizeWith(".topbar__new", 1024, 560),
    lands: () => button(t("startScreenName")),
  },
  {
    action: "A narrower window turns the search field into an icon, with focus on it",
    run: resizeWith(".topbar__search", 1024, 780),
    lands: () => document.querySelector<HTMLElement>(".topbar__search-icon")!,
  },
  {
    action: "A wider window turns the search icon into a field, with focus on it",
    run: resizeWith(".topbar__search-icon", 780, 1024),
    lands: () => document.querySelector<HTMLElement>(".topbar__search")!,
  },
  {
    action: "A narrower stage hides the plan line, with focus on it",
    run: resizeWith(".planline", 1024, 560),
    lands: convert,
  },
];

const saveTo = () => screen.getByRole("combobox", { name: t("saveTo") });

function Choosing() {
  const [error, setError] = useState<AppError | null>(null);
  return <LivePanel phase={PHASES.ready} over={{ error, onError: (reason) => setError(toAppError(reason)) }} />;
}

const READ_ONLY: AppError = { kind: "output-folder-read-only", message: "", fields: { path: "/d/out" } };

function RefusedPlan() {
  const [error, setError] = useState<AppError | null>(READ_ONLY);
  return (
    <InspectShell phase={ready()}>
      {folderPlan(ready(), { ...handlers(), onError: (reason) => setError(toAppError(reason)), onDismissError: () => setError(null) }, { error })}
    </InspectShell>
  );
}

const CANNOT_OPEN: AppError = { kind: "open-failed", message: "", fields: { path: "/d/orders.parquet", detail: "no app" } };

function OpenRefused({ phase }: { phase: typeof PHASES.done | typeof PHASES.converting }) {
  const [error, setError] = useState<AppError | null>(CANNOT_OPEN);
  return <InspectShell phase={phase}>{filePanel(phase, {}, { error, onDismissError: () => setError(null) })}</InspectShell>;
}

const dismissUnder = (phase: Parameters<typeof OpenRefused>[0]["phase"]) => async () => {
  render(<OpenRefused phase={phase} />);
  await settle();
  press(t("dismiss"));
};

const CHOICES_FAIL: LaterHandoff[] = [
  {
    action: "The message under a finished conversion is dismissed",
    run: dismissUnder(PHASES.done),
    lands: () => button(t("showInFolder")),
  },
  {
    action: "The message under a running conversion is dismissed",
    run: dismissUnder(PHASES.converting),
    lands: () => button(t("cancel")),
  },
  {
    action: "The folder window fails to open from Adjust",
    run: async () => {
      render(<Choosing />);
      fireEvent.click(document.querySelector<HTMLElement>("button.planline")!);
      saveTo().focus();
      fireEvent.change(saveTo(), { target: { value: ":choose" } });
      await settle();
    },
    lands: saveTo,
  },
  {
    action: "Another folder is chosen for a folder plan whose output folder is refused",
    run: async () => {
      chosenFolder = "/d/other";
      render(<RefusedPlan />);
      press(t("saveToChoose"));
      await settle();
      chosenFolder = null;
    },
    lands: () => document.querySelector<HTMLElement>("[data-plan-convert]")!,
  },
  {
    action: "The folder window fails to open from a folder plan whose output folder is refused",
    run: async () => {
      render(<RefusedPlan />);
      press(t("saveToChoose"));
      await settle();
      expect(document.querySelector(".bar [role=status]")!.textContent).toBe(t("saveToFailed"));
    },
    lands: () => button(t("saveToChoose")),
  },
];

describe("focus is handed on when the screen or a part of the window goes away under it", () => {
  const wide = window.innerWidth;
  const lands = async ({ run, lands: expected }: LaterHandoff) => {
    await run();
    expect(document.activeElement).not.toBe(document.body);
    expect(document.activeElement).toBe(expected());
  };

  afterEach(() => {
    window.innerWidth = wide;
    Reflect.deleteProperty(HTMLElement.prototype, "checkVisibility");
  });

  it.each(SCREEN_CHANGES)("$action", lands);
  it.each(PARTS_GO)("$action", lands);
  it.each(CHOICES_FAIL)("$action", lands);
  it.each(HIDDEN_BY_SIZE)("$action", lands);
});

describe("focus is handed on when a menu, a list or a result closes under it", () => {
  it.each(CLOSED_UNDER_FOCUS)("$action", async ({ run, lands }) => {
    await run();
    expect(document.activeElement).not.toBe(document.body);
    expect(document.activeElement).toBe(lands());
  });

  it("leaves focus in Settings when the page scrolls after a shortcut took it from the type menu", () => {
    showTable();
    fireEvent.click(typeButton());
    chord({ key: ",", code: "Comma", ctrlKey: true });
    const held = document.activeElement;
    expect(held?.closest(".endpanel")).toBeTruthy();
    fireEvent.scroll(document.querySelector(".endpanel")!);
    expect(screen.queryByRole("menu")).toBeNull();
    expect(document.activeElement).toBe(held);
  });

  it("goes to the current row at once when a narrower window takes the list's width handle away", () => {
    render(<Conversions />);
    screen.getByRole("separator", { name: t("widthList") }).focus();
    const wide = window.innerWidth;
    window.innerWidth = 880;
    fireEvent(window, new Event("resize"));
    window.innerWidth = wide;
    expect(screen.queryByRole("separator", { name: t("widthList") })).toBeNull();
    expect(document.activeElement).toBe(row("done"));
  });

  it("goes to the Conversions button when clearing past rows also closes the list", () => {
    const shell = (rows: RunRow[]) => (
      <InspectShell phase={IDLE} runs={{ rows, openId: "open", now: 0, open: rows.length >= 2, onToggle: () => {}, onSelect: () => {}, onClear: () => Promise.resolve(false) }} />
    );
    const past = runRows([], "", [PAST_FAILED], "json");
    const { rerender } = render(shell([LIVE_ROW, ...past]));
    row("failed").focus();
    rerender(shell([LIVE_ROW]));
    expect(document.activeElement).toBe(conversions());
  });

  it("moves no focus when a row the person has left goes away", () => {
    render(<Conversions session={[LIVE_ROW]} />);
    row("failed").focus();
    row("failed").blur();
    act(() => emptyHistory());
    expect(document.activeElement).toBe(document.body);
  });

  it("checks a past result again before offering it after a step to a failed conversion and back", async () => {
    render(<Conversions />);
    await settle();
    expect(button(t("showInFolder"))).toBeTruthy();
    fireEvent.click(row("failed"));
    fileSizes.mockReturnValue(new Promise(() => {}));
    fireEvent.click(row("done"));
    expect(screen.queryByRole("button", { name: t("showInFolder") })).toBeNull();
  });

  it("opens Inspect with focus on its tab when that hides the list under a focused row", () => {
    render(
      <InspectShell
        phase={PHASES.ready}
        runs={{ rows: [LIVE_ROW], openId: "live", now: 0, open: true, onToggle: () => {}, onSelect: () => {}, onClear: () => Promise.resolve(false) }}
      >
        {filePanel(PHASES.ready)}
      </InspectShell>,
    );
    row("live").focus();
    fireEvent.click(inspect());
    expect(row("live")).toBeNull();
    expect(inspector()!.contains(document.activeElement)).toBe(true);
  });

  it("opens the Conversions list on Control+B with focus left in the stage", () => {
    render(<Conversions open={false} />);
    button(t("more")).focus();
    toggleList();
    expect(row("done")).toBeTruthy();
    expect(document.activeElement).toBe(button(t("more")));
  });
});
