import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { I18nContext } from "../../hooks/useI18n";
import { KeymapContext, useBinding, useKeymap } from "../../hooks/useKeymap";
import { makeTranslator } from "../../i18n";
import { ACTIONS, FIXED, resolveKeymap, type ActionId } from "../../keymap";
import { KEY_GROUPS, KeyboardPage } from "./KeyboardPage";

const t = makeTranslator("en");
const onOpen = vi.fn();
const onClosePanel = vi.fn();
const saved = vi.fn();

function Bound({ overrides }: { overrides: Record<string, string | null> }) {
  useKeymap(resolveKeymap(overrides), { open: onOpen });
  const close = useBinding("closePanel");
  return (
    <aside data-dismissable="" data-panel="">
      <button type="button" onClick={onClosePanel} {...close}>
        Close
      </button>
    </aside>
  );
}

function Host({ start = {} }: { start?: Record<string, string | null> }) {
  const [overrides, setOverrides] = useState(start);
  saved(overrides);
  return (
    <I18nContext.Provider value={t}>
      <KeymapContext.Provider value={resolveKeymap(overrides)}>
        <Bound overrides={overrides} />
        <KeyboardPage
          overrides={overrides}
          onSet={(action, chord) =>
            setOverrides((current) => {
              const rest = Object.fromEntries(Object.entries(current).filter(([key]) => key !== action));
              return chord === undefined ? rest : { ...rest, [action]: chord };
            })
          }
          onResetAll={() => setOverrides({})}
        />
      </KeymapContext.Provider>
    </I18nContext.Provider>
  );
}

const row = (action: ActionId) => document.querySelector<HTMLElement>(`[data-key="${action}"]`)!;
const caps = (action: ActionId) => [...row(action).querySelectorAll(".keycap")].map((cap) => cap.textContent);
const edit = (action: ActionId) => {
  fireEvent.click(row(action));
  return document.querySelector<HTMLElement>("[data-capture]")!;
};
const act = (name: string) => document.querySelector<HTMLButtonElement>(`[data-do="${name}"]`)!;
const status = () => document.querySelector(".keyedit > p")!.textContent;
const heard = () => screen.getByRole("status").textContent;
const ctrlK = { key: "m", code: "KeyM", ctrlKey: true };
const overrides = () => saved.mock.lastCall![0];

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

describe("Keyboard page", () => {
  it("lists every action once, in named groups, with its shortcut drawn as caps", () => {
    render(<Host />);
    expect(
      KEY_GROUPS.flatMap(([, actions]) => actions)
        .flatMap((action) => (typeof action === "object" ? action.pair : action))
        .sort(),
    ).toEqual([...ACTIONS].sort());
    expect(screen.getAllByRole("group").map((group) => within(group).getByRole("heading", { level: 3 }).textContent)).toEqual(
      KEY_GROUPS.map(([title]) => t(title)),
    );
    expect(document.querySelectorAll("[data-key]")).toHaveLength(ACTIONS.length);
    expect(caps("openFolder")).toEqual(["Ctrl", "Shift", "O"]);
    expect(caps("previousConversion")).toEqual(["Alt", "↑"]);
    expect(row("open").querySelector(".keycaps")!.getAttribute("dir")).toBe("ltr");
  });

  it("draws Previous and Next as one row of two shortcuts, each changed on its own", async () => {
    render(<Host />);
    const pair = row("previousConversion").closest(".keyrow")!;
    expect(pair).toBe(row("nextConversion").closest(".keyrow"));
    expect(pair.textContent).toContain(t("kbPreviousOrNext"));
    expect(pair.querySelector(".keyrow__pair")!.textContent).toBe(`${t("kbPrevious")}Alt↑${t("kbOr")}${t("kbNext")}Alt↓`);
    expect(row("nextRegion").closest(".keyrow")).toBe(row("previousRegion").closest(".keyrow"));
    expect(KEY_GROUPS.map(([, rows]) => rows.length)).toEqual([3, 5, 1, 7]);
    fireEvent.keyDown(edit("nextConversion"), ctrlK);
    expect(overrides()).toEqual({ nextConversion: "Control+M" });
    expect(caps("nextConversion")).toEqual(["Ctrl", "M"]);
    expect(caps("previousConversion")).toEqual(["Alt", "↑"]);
    expect(row("nextConversion").textContent).toContain(t("setByYou"));
    expect(pair.hasAttribute("data-set")).toBe(true);
    await waitFor(() => expect(document.activeElement).toBe(row("nextConversion")));
  });

  it("announces every outcome in one lasting status, again when the same refusal repeats", async () => {
    render(<Host />);
    const capture = edit("open");
    const system = { key: "w", code: "KeyW", ctrlKey: true };
    fireEvent.keyDown(capture, system);
    await waitFor(() => expect(heard()).toBe(t("kbSystem")));
    fireEvent.keyDown(capture, system);
    expect(heard()).toBe("");
    await waitFor(() => expect(heard()).toBe(t("kbSystem")));
    fireEvent.keyDown(capture, { key: "n", code: "KeyN", ctrlKey: true });
    await waitFor(() => expect(heard()).toBe(t("kbConflict", { action: t("newConversion") })));
    fireEvent.keyDown(capture, { key: "K", code: "KeyK", ctrlKey: true, shiftKey: true });
    await waitFor(() => expect(heard()).toBe(t("kbChanged", { action: t("startOpenFiles"), keys: "Ctrl+Shift+K" })));
    edit("open");
    fireEvent.click(act("off"));
    await waitFor(() => expect(heard()).toBe(t("kbNowOff", { action: t("startOpenFiles") })));
  });

  it("refuses the keys that edit text", () => {
    render(<Host />);
    const capture = edit("convert");
    for (const code of ["A", "C", "V", "X", "Z", "Y"]) {
      fireEvent.keyDown(capture, { key: code.toLowerCase(), code: `Key${code}`, ctrlKey: true });
      expect(status()).toBe(t("kbSystem"));
    }
    expect(overrides()).toEqual({});
  });

  it("lists the arrow keys as fixed, after the editable rows of Panels, with nothing to open", () => {
    render(<Host />);
    const arrows = document.querySelector<HTMLElement>('[data-fixed="arrows"]')!;
    expect(arrows.tagName).toBe("DIV");
    expect(arrows.querySelector("button")).toBeNull();
    expect(arrows.firstElementChild!.textContent).toBe(`${t("helpKeysArrowsDo")}, ${t("kbFixed")}, ${t("helpKeysArrows")}`);
    expect([...arrows.querySelectorAll(".keycap")].map((cap) => cap.textContent)).toEqual(["←", "→"]);
    expect(arrows.querySelector(".keycaps")!.getAttribute("aria-hidden")).toBe("true");
    expect(arrows.closest('[role="group"]')!.querySelector("h3")!.textContent).toBe(t("kbGroupPanels"));
    expect(arrows.nextElementSibling).toBeNull();
    expect(document.querySelectorAll("[data-fixed]")).toHaveLength(1);
  });

  it("shows the two Esc rows as fixed, with nothing to open", () => {
    render(<Host />);
    for (const action of FIXED) {
      expect(row(action).tagName).toBe("DIV");
      expect(row(action).textContent).toContain(t("kbFixed"));
      expect(caps(action)).toEqual(["Esc"]);
    }
  });

  it("captures a chord, applies it at once and returns focus to the row", async () => {
    render(<Host />);
    const capture = edit("open");
    expect(document.activeElement).toBe(capture);
    expect(capture.textContent).toBe(t("kbPress"));
    expect(screen.getByRole("group", { name: t("kbNewFor", { action: t("startOpenFiles") }) })).toBeTruthy();
    fireEvent.keyDown(capture, ctrlK);
    expect(onOpen).not.toHaveBeenCalled();
    expect(overrides()).toEqual({ open: "Control+M" });
    expect(document.querySelector(".keyedit")).toBeNull();
    expect(caps("open")).toEqual(["Ctrl", "M"]);
    expect(row("open").textContent).toContain(t("setByYou"));
    await waitFor(() => expect(document.activeElement).toBe(row("open")));
    fireEvent.keyDown(window, ctrlK);
    expect(onOpen).toHaveBeenCalledOnce();
    fireEvent.keyDown(window, { key: "o", code: "KeyO", ctrlKey: true });
    expect(onOpen).toHaveBeenCalledOnce();
  });

  it("waits through modifier keys and lets Tab, Enter and Space work the editor", () => {
    render(<Host />);
    const capture = edit("open");
    for (const key of ["Control", "Shift", "Alt"]) fireEvent.keyDown(capture, { key, ctrlKey: key === "Control" });
    for (const key of ["Tab", "Enter", " "]) expect(fireEvent.keyDown(capture, { key })).toBe(true);
    expect(status()).toBe("");
    expect(overrides()).toEqual({});
  });

  it("asks for a modifier when a plain key is pressed", () => {
    render(<Host />);
    const capture = edit("open");
    expect(fireEvent.keyDown(capture, { key: "k", code: "KeyK" })).toBe(false);
    expect(status()).toBe(t("kbNeedsModifier"));
    expect(overrides()).toEqual({});
    fireEvent.keyDown(capture, { key: "F2", code: "F2" });
    expect(overrides()).toEqual({ open: "F2" });
  });

  it("refuses a chord the system keeps and says so", () => {
    render(<Host />);
    const capture = edit("open");
    for (const chord of [
      { key: "F4", code: "F4", altKey: true },
      { key: "w", code: "KeyW", ctrlKey: true },
      { key: "F5", code: "F5" },
      { key: "0", code: "Digit0", ctrlKey: true },
    ]) {
      expect(fireEvent.keyDown(capture, chord)).toBe(false);
      expect(status()).toBe(t("kbSystem"));
    }
    expect(overrides()).toEqual({});
    expect(act("take")).toBeNull();
  });

  it("names the action that already has the chord and changes nothing until it is taken", () => {
    render(<Host />);
    const capture = edit("open");
    fireEvent.keyDown(capture, { key: "n", code: "KeyN", ctrlKey: true });
    expect(status()).toBe(t("kbConflict", { action: t("newConversion") }));
    expect([...capture.querySelectorAll(".keycap")].map((cap) => cap.textContent)).toEqual(["Ctrl", "N"]);
    expect(overrides()).toEqual({});
    fireEvent.click(act("take"));
    expect(overrides()).toEqual({ newConversion: null, open: "Control+N" });
    expect(row("newConversion").textContent).toContain(t("kbOff"));
    expect(caps("open")).toEqual(["Ctrl", "N"]);
  });

  it("starts the capture over when the capture control is pressed", () => {
    render(<Host />);
    const capture = edit("open");
    fireEvent.keyDown(capture, { key: "n", code: "KeyN", ctrlKey: true });
    fireEvent.click(capture);
    expect(status()).toBe("");
    expect(capture.textContent).toBe(t("kbPress"));
    expect(act("take")).toBeNull();
  });

  it("clears a conflict when a free chord is pressed next", () => {
    render(<Host />);
    const capture = edit("open");
    fireEvent.keyDown(capture, { key: "n", code: "KeyN", ctrlKey: true });
    fireEvent.keyDown(capture, ctrlK);
    expect(overrides()).toEqual({ open: "Control+M" });
  });

  it("treats the action's own chord as no change", () => {
    render(<Host />);
    fireEvent.keyDown(edit("open"), { key: "o", code: "KeyO", ctrlKey: true });
    expect(overrides()).toEqual({});
    expect(document.querySelector(".keyedit")).toBeNull();
  });

  it("turns a shortcut off so its key does nothing", () => {
    render(<Host />);
    edit("open");
    expect(act("reset").getAttribute("aria-disabled")).toBe("true");
    fireEvent.click(act("off"));
    expect(overrides()).toEqual({ open: null });
    expect(row("open").textContent).toContain(t("kbOff"));
    fireEvent.keyDown(window, { key: "o", code: "KeyO", ctrlKey: true });
    expect(onOpen).not.toHaveBeenCalled();
    edit("open");
    expect(act("off").getAttribute("aria-disabled")).toBe("true");
  });

  it("resets one shortcut and leaves the others", () => {
    render(<Host start={{ open: "Control+M", help: null }} />);
    edit("open");
    fireEvent.click(act("reset"));
    expect(overrides()).toEqual({ help: null });
    expect(caps("open")).toEqual(["Ctrl", "O"]);
  });

  it("reports a conflict when the default being restored now belongs to another action", () => {
    render(<Host start={{ open: "Control+M", convert: "Control+O" }} />);
    edit("open");
    fireEvent.click(act("reset"));
    expect(status()).toBe(t("kbConflict", { action: t("convert") }));
    fireEvent.click(act("take"));
    expect(overrides()).toEqual({ convert: null });
  });

  it("resets every shortcut at once, and only when something was changed", () => {
    render(<Host start={{ open: "Control+M", help: null }} />);
    fireEvent.click(act("reset-all"));
    expect(overrides()).toEqual({});
    expect(caps("open")).toEqual(["Ctrl", "O"]);
    expect(act("reset-all").getAttribute("aria-disabled")).toBe("true");
  });

  it.each<{ name: string; start: Record<string, null>; control: string }>([
    { name: "Reset all", start: {}, control: "reset-all" },
    { name: "Reset", start: {}, control: "reset" },
    { name: "Turn off", start: { open: null }, control: "off" },
  ])("ignores a click on $name while it has nothing to do", async ({ start, control }) => {
    render(<Host start={start} />);
    edit("open");
    expect(act(control).getAttribute("aria-disabled")).toBe("true");
    const renders = saved.mock.calls.length;
    fireEvent.click(act(control));
    await new Promise((done) => window.setTimeout(done));
    expect(saved.mock.calls).toHaveLength(renders);
    expect(document.querySelector(".keyedit")).toBeTruthy();
    expect(heard()).toBe("");
  });

  it("keeps Turn off and Reset together, so a long word for one never leaves the other on a line alone", () => {
    render(<Host />);
    edit("open");
    const back = document.querySelector(".keyedit > .keyedit__back")!;
    expect([...back.children]).toEqual([act("off"), act("reset")]);
  });

  it("keeps the editor open on Escape from outside the page", () => {
    render(<Host />);
    edit("open");
    fireEvent.keyDown(screen.getByRole("button", { name: "Close" }), { key: "Escape", code: "Escape" });
    expect(document.querySelector(".keyedit")).toBeTruthy();
    expect(onClosePanel).not.toHaveBeenCalled();
  });

  it("closes only the editor on Escape, then the panel on the next", async () => {
    render(<Host />);
    const capture = edit("open");
    fireEvent.keyDown(capture, { key: "Escape", code: "Escape" });
    expect(document.querySelector(".keyedit")).toBeNull();
    expect(onClosePanel).not.toHaveBeenCalled();
    expect(overrides()).toEqual({});
    await waitFor(() => expect(document.activeElement).toBe(row("open")));
    fireEvent.keyDown(row("open"), { key: "Escape", code: "Escape" });
    expect(onClosePanel).toHaveBeenCalledOnce();
  });

  it("opens one editor at a time and closes it from its own row", () => {
    render(<Host />);
    edit("open");
    edit("help");
    expect(document.querySelectorAll(".keyedit")).toHaveLength(1);
    expect(row("help").getAttribute("aria-expanded")).toBe("true");
    fireEvent.click(row("help"));
    expect(document.querySelector(".keyedit")).toBeNull();
  });
});
