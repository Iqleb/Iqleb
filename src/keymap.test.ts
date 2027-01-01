import { afterEach, describe, expect, it } from "vitest";
import {
  ACTIONS,
  KEYMAP,
  actionsFor,
  ariaKeys,
  firesInTextField,
  isBrowserChord,
  keptByControl,
  matches,
  parseChord,
  resolveKeymap,
  typedKey,
  type Keymap,
} from "./keymap";
import { detectPlatform, setPlatform } from "./platform";

const key = (over: Partial<KeyboardEvent>) =>
  ({ key: "", code: "", ctrlKey: false, metaKey: false, shiftKey: false, altKey: false, ...over }) as KeyboardEvent;

const actionFor = (event: KeyboardEvent, keymap: Keymap) => actionsFor(event, keymap)[0] ?? null;

afterEach(() => setPlatform(detectPlatform(navigator.userAgent)));

describe("keymap matching", () => {
  it("registers only the actions that exist today, each with a valid chord", () => {
    expect(ACTIONS).toEqual([
      "open",
      "openFolder",
      "newConversion",
      "toggleConversions",
      "toggleTerminal",
      "previousConversion",
      "nextConversion",
      "convert",
      "convertAgain",
      "target",
      "savePreset",
      "cancel",
      "closePanel",
      "settings",
      "help",
      "search",
      "nextRegion",
      "previousRegion",
    ]);
    for (const action of ACTIONS) expect(parseChord(KEYMAP[action]), action).not.toBeNull();
    expect(KEYMAP.closePanel).toBe(KEYMAP.cancel);
    expect(new Set(Object.values(KEYMAP)).size).toBe(ACTIONS.length - 1);
  });

  it("matches a Latin letter by the character it prints, whatever its case", () => {
    expect(actionFor(key({ key: "o", code: "KeyO", ctrlKey: true }), KEYMAP)).toBe("open");
    expect(actionFor(key({ key: "O", code: "KeyO", metaKey: true }), KEYMAP)).toBe("open");
    expect(actionFor(key({ key: "o", code: "KeyO" }), KEYMAP)).toBeNull();
    expect(actionFor(key({ key: "O", code: "KeyO", ctrlKey: true, shiftKey: true }), KEYMAP)).toBe("openFolder");
    expect(actionFor(key({ key: "o", code: "KeyO", ctrlKey: true, altKey: true }), KEYMAP)).toBeNull();
  });

  it("keeps Ctrl+Z and Ctrl+A on the printed keys of an AZERTY layout", () => {
    expect(matches(key({ key: "z", code: "KeyW", ctrlKey: true }), "Control+Z")).toBe(true);
    expect(matches(key({ key: "w", code: "KeyZ", ctrlKey: true }), "Control+Z")).toBe(false);
    expect(matches(key({ key: "a", code: "KeyQ", ctrlKey: true }), "Control+A")).toBe(true);
    expect(matches(key({ key: "q", code: "KeyA", ctrlKey: true }), "Control+A")).toBe(false);
  });

  it("reaches chords through the physical key on an Arabic layout", () => {
    expect(actionFor(key({ key: "خ", code: "KeyO", ctrlKey: true }), KEYMAP)).toBe("open");
    expect(actionFor(key({ key: "ى", code: "KeyN", ctrlKey: true }), KEYMAP)).toBe("newConversion");
    expect(actionFor(key({ key: "و", code: "Comma", ctrlKey: true }), KEYMAP)).toBe("settings");
    expect(actionFor(key({ key: ";", code: "Comma", ctrlKey: true }), KEYMAP)).toBeNull();
    expect(typedKey(key({ key: "٣", code: "Digit3" }))).toBe("3");
  });

  it("reaches chords through the physical key where the layout has a dead key", () => {
    const dead = { key: "Dead", code: "Backquote" };
    expect(typedKey(key(dead))).toBe("`");
    expect(actionFor(key({ ...dead, ctrlKey: true }), KEYMAP)).toBe("toggleTerminal");
    expect(actionFor(key(dead), KEYMAP)).toBeNull();
    expect(actionFor(key({ ...dead, ctrlKey: true, shiftKey: true }), KEYMAP)).toBeNull();
  });

  it("matches named keys by name", () => {
    expect(actionFor(key({ key: "Enter", code: "Enter", ctrlKey: true }), KEYMAP)).toBe("convert");
    expect(actionFor(key({ key: "Enter", code: "Enter" }), KEYMAP)).toBeNull();
    expect(actionFor(key({ key: "Escape", code: "Escape" }), KEYMAP)).toBe("cancel");
    expect(actionFor(key({ key: "F1", code: "F1" }), KEYMAP)).toBe("help");
    expect(actionFor(key({ key: "F6", code: "F6" }), KEYMAP)).toBe("nextRegion");
    expect(actionFor(key({ key: "F6", code: "F6", shiftKey: true }), KEYMAP)).toBe("previousRegion");
  });

  it("lets only modified chords and function keys fire from a text field", () => {
    expect(firesInTextField("Control+O")).toBe(true);
    expect(firesInTextField("F6")).toBe(true);
    expect(firesInTextField("Control+Enter")).toBe(false);
    expect(firesInTextField("Escape")).toBe(false);
    expect(firesInTextField(null)).toBe(false);
  });
});

describe("the modifier on macOS", () => {
  it("is Command alone, so Control stays the text-editing key", () => {
    setPlatform("macos");
    expect(actionFor(key({ key: "o", code: "KeyO", metaKey: true }), KEYMAP)).toBe("open");
    expect(actionFor(key({ key: "o", code: "KeyO", ctrlKey: true }), KEYMAP)).toBeNull();
    expect(actionFor(key({ key: "n", code: "KeyN", ctrlKey: true }), KEYMAP)).toBeNull();
    expect(isBrowserChord(key({ key: "h", code: "KeyH", ctrlKey: true }))).toBe(false);
    expect(isBrowserChord(key({ key: "p", code: "KeyP", ctrlKey: true }))).toBe(false);
    expect(isBrowserChord(key({ key: "p", code: "KeyP", metaKey: true }))).toBe(true);
    expect(isBrowserChord(key({ key: "0", code: "Digit0", ctrlKey: true }))).toBe(false);
    expect(isBrowserChord(key({ key: "0", code: "Digit0", metaKey: true }))).toBe(true);
  });
});

describe("keymap overrides", () => {
  it("returns the defaults for anything that is not an object", () => {
    for (const stored of [undefined, null, 3, "Control+O", []]) expect(resolveKeymap(stored)).toEqual(KEYMAP);
  });

  it("applies a valid chord, turns an action off with null and ignores the rest", () => {
    const keymap = resolveKeymap({ open: "Control+Shift+O", help: null, settings: "ctrl-comma", convert: 7, nope: "F9" });
    expect(keymap.open).toBe("Control+Shift+O");
    expect(keymap.help).toBeNull();
    expect(keymap.settings).toBe(KEYMAP.settings);
    expect(keymap.convert).toBe(KEYMAP.convert);
    expect(Object.keys(keymap)).toEqual(ACTIONS);
    expect(actionFor(key({ key: "F1", code: "F1" }), keymap)).toBeNull();
  });

  it("never moves or turns off Escape", () => {
    expect(resolveKeymap({ cancel: "F9" }).cancel).toBe("Escape");
    expect(resolveKeymap({ cancel: null }).cancel).toBe("Escape");
  });
});

describe("aria-keyshortcuts value", () => {
  it("names Control everywhere except macOS, which uses Meta", () => {
    setPlatform("windows");
    expect(ariaKeys("Control+O")).toBe("Control+O");
    setPlatform("linux");
    expect(ariaKeys("Control+Enter")).toBe("Control+Enter");
    setPlatform("macos");
    expect(ariaKeys("Control+,")).toBe("Meta+,");
    expect(ariaKeys("Shift+F6")).toBe("Shift+F6");
  });
});

describe("keys a control keeps", () => {
  it("leaves Alt and a vertical arrow to a select, and nothing else", () => {
    const select = document.createElement("select");
    const button = document.createElement("button");
    expect(keptByControl(select, KEYMAP.nextConversion)).toBe(true);
    expect(keptByControl(select, KEYMAP.previousConversion)).toBe(true);
    expect(keptByControl(select, KEYMAP.open)).toBe(false);
    expect(keptByControl(select, null)).toBe(false);
    expect(keptByControl(button, KEYMAP.nextConversion)).toBe(false);
    expect(keptByControl(null, KEYMAP.nextConversion)).toBe(false);
  });
});
