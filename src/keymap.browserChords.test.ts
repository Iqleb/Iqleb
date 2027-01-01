import { afterEach, describe, expect, it } from "vitest";
import { inTextField, isBrowserChord, keptBySystem } from "./keymap";
import { detectPlatform, setPlatform } from "./platform";

const key = (over: Partial<KeyboardEvent>) =>
  ({ key: "", code: "", ctrlKey: false, metaKey: false, shiftKey: false, altKey: false, ...over }) as KeyboardEvent;

describe("browser accelerators", () => {
  it.each([
    ["find next", { key: "F3" }],
    ["reload", { key: "F5" }],
    ["hard reload", { key: "F5", ctrlKey: true }],
    ["reload with Shift", { key: "F5", shiftKey: true }],
    ["caret browsing", { key: "F7" }],
    ["Ctrl+R", { key: "r", code: "KeyR", ctrlKey: true }],
    ["Ctrl+Shift+R", { key: "R", code: "KeyR", ctrlKey: true, shiftKey: true }],
    ["Ctrl+R on an Arabic layout", { key: "ق", code: "KeyR", ctrlKey: true }],
    ["print", { key: "p", code: "KeyP", ctrlKey: true }],
    ["view source", { key: "u", code: "KeyU", ctrlKey: true }],
    ["find again", { key: "g", code: "KeyG", ctrlKey: true }],
    ["downloads", { key: "j", code: "KeyJ", ctrlKey: true }],
    ["history", { key: "h", code: "KeyH", ctrlKey: true }],
    ["back", { key: "ArrowLeft", altKey: true }],
    ["forward", { key: "ArrowRight", altKey: true }],
    ["zoom in", { key: "+", code: "Equal", ctrlKey: true, shiftKey: true }],
    ["zoom in unshifted", { key: "=", code: "Equal", ctrlKey: true }],
    ["zoom out", { key: "-", code: "Minus", ctrlKey: true }],
    ["zoom reset", { key: "0", code: "Digit0", metaKey: true }],
  ])("swallows %s", (_name, event) => {
    expect(isBrowserChord(key(event))).toBe(true);
  });

  it.each([
    ["copy", { key: "c", code: "KeyC", ctrlKey: true }],
    ["paste", { key: "v", code: "KeyV", ctrlKey: true }],
    ["select all", { key: "a", code: "KeyA", ctrlKey: true }],
    ["undo", { key: "z", code: "KeyZ", ctrlKey: true }],
    ["a plain letter", { key: "r", code: "KeyR" }],
    ["a plain zero", { key: "0", code: "Digit0" }],
    ["an arrow", { key: "ArrowLeft" }],
    ["Tab", { key: "Tab" }],
  ])("leaves %s alone", (_name, event) => {
    expect(isBrowserChord(key(event))).toBe(false);
  });

  it("treats text inputs, text areas and editable regions as text fields", () => {
    const make = (html: string) => {
      const host = document.createElement("div");
      host.innerHTML = html;
      return host.firstElementChild;
    };
    expect(inTextField(make("<input>"))).toBe(true);
    expect(inTextField(make('<input type="number">'))).toBe(true);
    expect(inTextField(make("<textarea></textarea>"))).toBe(true);
    expect(inTextField(make('<div contenteditable="true"></div>'))).toBe(true);
    expect(inTextField(make('<input type="checkbox">'))).toBe(false);
    expect(inTextField(make("<button></button>"))).toBe(false);
    expect(inTextField(null)).toBe(false);
  });
});

describe("browser accelerators on macOS", () => {
  afterEach(() => setPlatform(detectPlatform(navigator.userAgent)));

  it.each([
    ["Cmd+H, which hides the app", "Control+H", { key: "h", code: "KeyH", metaKey: true }],
    ["Option+Left, which moves by word", "Alt+ArrowLeft", { key: "ArrowLeft", altKey: true }],
    ["Option+Right, which moves by word", "Alt+ArrowRight", { key: "ArrowRight", altKey: true }],
  ])("leaves %s to the system and still refuses it as a shortcut", (_name, chord, event) => {
    setPlatform("macos");
    expect(isBrowserChord(key(event))).toBe(false);
    expect(keptBySystem(chord)).toBe(true);
  });

  it("still swallows print and reload", () => {
    setPlatform("macos");
    expect(isBrowserChord(key({ key: "p", code: "KeyP", metaKey: true }))).toBe(true);
    expect(isBrowserChord(key({ key: "r", code: "KeyR", metaKey: true }))).toBe(true);
  });
});
