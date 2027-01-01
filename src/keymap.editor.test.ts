import { afterEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ platform: "windows" }));
vi.mock("./platform", () => ({ platform: () => mocks.platform }));

import { ACTIONS, FIXED, KEYMAP, actionsFor, chordCaps, chordOf, conflictOf, keptBySystem, resolveKeymap } from "./keymap";

const key = (init: Partial<KeyboardEventInit>) => ({
  key: "",
  code: "",
  ctrlKey: false,
  metaKey: false,
  shiftKey: false,
  altKey: false,
  ...init,
});

afterEach(() => {
  mocks.platform = "windows";
});

describe("chordOf", () => {
  it("names a captured chord in the registry's own order", () => {
    expect(chordOf(key({ key: "k", code: "KeyK", ctrlKey: true }))).toBe("Control+K");
    expect(chordOf(key({ key: "K", code: "KeyK", ctrlKey: true, shiftKey: true, altKey: true }))).toBe("Control+Shift+Alt+K");
    expect(chordOf(key({ key: "ArrowUp", code: "ArrowUp", altKey: true }))).toBe("Alt+ArrowUp");
    expect(chordOf(key({ key: "F2", code: "F2" }))).toBe("F2");
    expect(chordOf(key({ key: "F2", code: "F2", shiftKey: true }))).toBe("Shift+F2");
  });

  it("reads the physical key on a layout that types another letter", () => {
    expect(chordOf(key({ key: "و", code: "Comma", ctrlKey: true }))).toBe("Control+,");
  });

  it("reads the physical key where the layout has a dead key", () => {
    const dead = { key: "Dead", code: "Backquote" };
    expect(chordOf(key({ ...dead, ctrlKey: true }))).toBe("Control+`");
    expect(chordOf(key(dead))).toBeNull();
    expect(chordOf(key({ key: "Dead", code: "", ctrlKey: true }))).toBeNull();
  });

  it("takes no key that lacks a modifier or is itself one", () => {
    expect(chordOf(key({ key: "k", code: "KeyK" }))).toBeNull();
    expect(chordOf(key({ key: "K", code: "KeyK", shiftKey: true }))).toBeNull();
    expect(chordOf(key({ key: "Control", code: "ControlLeft", ctrlKey: true }))).toBeNull();
    expect(chordOf(key({ key: "Tab", code: "Tab", ctrlKey: true }))).toBeNull();
    expect(chordOf(key({ key: "Escape", code: "Escape", ctrlKey: true }))).toBeNull();
  });

  it("stores the command key as the platform modifier on macOS", () => {
    mocks.platform = "macos";
    expect(chordOf(key({ key: "k", code: "KeyK", metaKey: true }))).toBe("Control+K");
    expect(chordOf(key({ key: "k", code: "KeyK", ctrlKey: true }))).toBeNull();
  });
});

describe("keptBySystem", () => {
  it.each(["Alt+F4", "Control+W", "Control+R", "F5", "F11", "F12", "Control+P", "Control+Shift+I", "Control+A", "Control+C", "Control+V", "Control+X", "Control+Z", "Control+Y", "Control+Shift+Z", "Control+0", "Control+=", "Control+Shift++"])(
    "refuses %s",
    (chord) => expect(keptBySystem(chord)).toBe(true),
  );

  it.each(["Control+K", "F2", "Alt+ArrowUp", "Control+Alt+0", ...Object.values(KEYMAP)])("allows %s", (chord) =>
    expect(keptBySystem(chord)).toBe(false),
  );

  it.each(["Control+Q", "Control+M", "Control+Alt+H"])("refuses %s on macOS, where the app menu takes it, and nowhere else", (chord) => {
    for (const system of ["windows", "linux"]) {
      mocks.platform = system;
      expect(keptBySystem(chord), system).toBe(false);
    }
    mocks.platform = "macos";
    expect(keptBySystem(chord)).toBe(true);
  });

  it("allows every default shortcut on macOS", () => {
    mocks.platform = "macos";
    for (const chord of Object.values(KEYMAP)) expect(keptBySystem(chord), chord).toBe(false);
  });
});

describe("conflictOf", () => {
  it("names the other action that holds a chord, however the chord is spelled", () => {
    expect(conflictOf(resolveKeymap({}), "Control+O", "convert")).toBe("open");
    expect(conflictOf(resolveKeymap({}), "Control+o", "convert")).toBe("open");
    expect(conflictOf(resolveKeymap({}), "Escape", "open")).toBe("cancel");
  });

  it("finds none for the action's own chord, a free chord or a chord that was turned off", () => {
    expect(conflictOf(resolveKeymap({}), "Control+O", "open")).toBeNull();
    expect(conflictOf(resolveKeymap({}), "Control+M", "open")).toBeNull();
    expect(conflictOf(resolveKeymap({ open: null }), "Control+O", "convert")).toBeNull();
  });
});

describe("resolveKeymap on a hand-edited file", () => {
  it("drops a chord another action already holds and keeps both actions reachable", () => {
    const keymap = resolveKeymap({ convert: "Control+O" });
    expect(keymap.open).toBe("Control+O");
    expect(keymap.convert).toBe(KEYMAP.convert);
    expect(actionsFor(key({ key: "o", code: "KeyO", ctrlKey: true }), keymap)).toEqual(["open"]);
  });

  it("turns an action off when its default went to an earlier action", () => {
    const keymap = resolveKeymap({ open: KEYMAP.convert });
    expect(keymap.open).toBe(KEYMAP.convert);
    expect(keymap.convert).toBeNull();
  });

  it("leaves a chord saved before the search existed with its action and turns the search shortcut off", () => {
    const keymap = resolveKeymap({ open: KEYMAP.search });
    expect(keymap.open).toBe(KEYMAP.search);
    expect(keymap.search).toBeNull();
    expect(actionsFor(key({ key: "k", code: "KeyK", ctrlKey: true }), keymap)).toEqual(["open"]);
  });

  it("drops a chord the system keeps, a bare Escape and a duplicate among the overrides", () => {
    const keymap = resolveKeymap({ open: "Control+C", convert: "Escape", help: "Control+K", settings: "Control+k" });
    expect(keymap.open).toBe(KEYMAP.open);
    expect(keymap.convert).toBe(KEYMAP.convert);
    expect(keymap.settings).toBe("Control+k");
    expect(keymap.help).toBe(KEYMAP.help);
  });

  it("returns a stored app menu chord to the default on macOS only", () => {
    expect(resolveKeymap({ open: "Control+Q" }).open).toBe("Control+Q");
    mocks.platform = "macos";
    expect(resolveKeymap({ open: "Control+Q" }).open).toBe(KEYMAP.open);
  });

  it("keeps what the editor writes: a swap, a take-over and a turned-off shortcut", () => {
    expect(resolveKeymap({ open: KEYMAP.newConversion, newConversion: KEYMAP.open })).toMatchObject({
      open: KEYMAP.newConversion,
      newConversion: KEYMAP.open,
    });
    expect(resolveKeymap({ newConversion: null, open: KEYMAP.newConversion })).toMatchObject({ open: KEYMAP.newConversion, newConversion: null });
  });
});

describe("chordCaps", () => {
  it("splits a chord into the caps the Keyboard page draws", () => {
    expect(chordCaps("Control+Shift+O")).toEqual(["Ctrl", "Shift", "O"]);
    expect(chordCaps("Alt+ArrowUp")).toEqual(["Alt", "↑"]);
    expect(chordCaps("Escape")).toEqual(["Esc"]);
    expect(chordCaps("Control+,")).toEqual(["Ctrl", ","]);
    expect(chordCaps("nonsense chord")).toEqual([]);
  });

  it("draws the command and Option keys on macOS", () => {
    mocks.platform = "macos";
    expect(chordCaps("Control+O")).toEqual(["Cmd", "O"]);
    expect(chordCaps("Alt+ArrowUp")).toEqual(["Option", "↑"]);
  });
});

describe("fixed shortcuts", () => {
  it("keeps Esc on both layers whatever the settings file says", () => {
    const keymap = resolveKeymap({ cancel: null, closePanel: "Control+K" });
    for (const action of FIXED) expect(keymap[action]).toBe("Escape");
    expect(actionsFor(key({ key: "Escape", code: "Escape" }), keymap)).toEqual(["cancel", "closePanel"]);
  });

  it("gives every other action one chord of its own", () => {
    const free = ACTIONS.filter((action) => !FIXED.includes(action));
    expect(new Set(free.map((action) => KEYMAP[action])).size).toBe(free.length);
    for (const action of free) expect(conflictOf(resolveKeymap({}), KEYMAP[action], action)).toBeNull();
  });
});
