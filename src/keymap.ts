import { platform } from "./platform";

export const KEYMAP = {
  open: "Control+O",
  openFolder: "Control+Shift+O",
  newConversion: "Control+N",
  toggleConversions: "Control+B",
  toggleTerminal: "Control+`",
  previousConversion: "Alt+ArrowUp",
  nextConversion: "Alt+ArrowDown",
  convert: "Control+Enter",
  convertAgain: "Control+Shift+Enter",
  target: "Control+T",
  savePreset: "Control+S",
  cancel: "Escape",
  closePanel: "Escape",
  settings: "Control+,",
  help: "F1",
  search: "Control+K",
  nextRegion: "F6",
  previousRegion: "Shift+F6",
} as const;

export type ActionId = keyof typeof KEYMAP;
export type Keymap = Record<ActionId, string | null>;
type Chord = { mod: boolean; shift: boolean; alt: boolean; key: string };
type KeyEvent = Pick<KeyboardEvent, "key" | "code" | "ctrlKey" | "metaKey" | "shiftKey" | "altKey">;

export const ACTIONS = Object.keys(KEYMAP) as ActionId[];

export const FIXED: readonly ActionId[] = ["cancel", "closePanel"];
const CHORD = /^((?:(?:Control|Shift|Alt)\+)*)([!-~]|[A-Z][A-Za-z0-9]+)$/;
const CODE_KEYS: Record<string, string> = {
  Comma: ",",
  Period: ".",
  Slash: "/",
  Semicolon: ";",
  Quote: "'",
  BracketLeft: "[",
  BracketRight: "]",
  Backslash: "\\",
  Backquote: "`",
  Minus: "-",
  Equal: "=",
};
const BROWSER_CHORDS = [
  "F3",
  "F5",
  "F7",
  "Shift+F5",
  "Control+F5",
  "Control+R",
  "Control+Shift+R",
  "Control+P",
  "Control+U",
  "Control+G",
  "Control+J",
  "Control+H",
  "Alt+ArrowLeft",
  "Alt+ArrowRight",
];
const ZOOM_KEYS = ["+", "=", "-", "_", "0"];
const EDITING_CHORDS = ["A", "C", "V", "X", "Z", "Y", "Shift+Z"].map((key) => `Control+${key}`);
const SYSTEM_CHORDS = [...BROWSER_CHORDS, ...EDITING_CHORDS, "Alt+F4", "Control+W", "F11", "F12", "Control+Shift+I"];
const MACOS_MENU_CHORDS = ["Control+Q", "Control+M", "Control+Alt+H"];
const MACOS_OWN_CHORDS = ["Control+H", "Alt+ArrowLeft", "Alt+ArrowRight"];
const NEVER_CAPTURED = ["Control", "Shift", "Alt", "AltGraph", "Meta", "Tab", "Escape", "Process", "Unidentified"];
const CAP_NAMES: Record<string, string> = {
  Control: "Ctrl",
  Escape: "Esc",
  ArrowUp: "↑",
  ArrowDown: "↓",
  ArrowLeft: "←",
  ArrowRight: "→",
};
const TEXT_ENTRY = "textarea, input:not([type=checkbox]):not([type=radio]):not([type=range]), [contenteditable]";

export function parseChord(chord: unknown): Chord | null {
  const match = typeof chord === "string" ? CHORD.exec(chord) : null;
  if (!match) return null;
  return {
    mod: match[1].includes("Control"),
    shift: match[1].includes("Shift"),
    alt: match[1].includes("Alt"),
    key: match[2].length === 1 ? match[2].toUpperCase() : match[2],
  };
}

export function typedKey(e: Pick<KeyboardEvent, "key" | "code">): string {
  if (e.key.length > 1 && e.key !== "Dead") return e.key;
  if (/^[!-~]$/.test(e.key)) return e.key.toUpperCase();
  return CODE_KEYS[e.code] ?? e.code.replace(/^(Key|Digit)/, "");
}

function modifier(e: KeyEvent): boolean {
  return platform() === "macos" ? e.metaKey : e.ctrlKey || e.metaKey;
}

export function matches(e: KeyEvent, chord: string | null): boolean {
  const parsed = parseChord(chord);
  return (
    parsed !== null &&
    modifier(e) === parsed.mod &&
    e.shiftKey === parsed.shift &&
    e.altKey === parsed.alt &&
    typedKey(e) === parsed.key
  );
}

export function resolveKeymap(overrides: unknown): Keymap {
  const given = typeof overrides === "object" && overrides !== null ? (overrides as Record<string, unknown>) : {};
  const keymap = Object.fromEntries(ACTIONS.map((action) => [action, FIXED.includes(action) ? KEYMAP[action] : null])) as Keymap;
  for (const action of ACTIONS) {
    const chord = Object.hasOwn(given, action) ? given[action] : undefined;
    if (FIXED.includes(action) || chord === null) continue;
    const wanted = typeof chord === "string" && parseChord(chord) && !keptBySystem(chord) ? [chord, KEYMAP[action]] : [KEYMAP[action]];
    keymap[action] = wanted.find((free) => conflictOf(keymap, free, action) === null) ?? null;
  }
  return keymap;
}

export function actionsFor(e: KeyEvent, keymap: Keymap): ActionId[] {
  return ACTIONS.filter((action) => matches(e, keymap[action]));
}

export function chordOf(e: KeyEvent): string | null {
  const key = typedKey(e);
  const mod = modifier(e);
  if (NEVER_CAPTURED.includes(key) || !(mod || e.altKey || /^F\d+$/.test(key))) return null;
  const chord = `${mod ? "Control+" : ""}${e.shiftKey ? "Shift+" : ""}${e.altKey ? "Alt+" : ""}${key}`;
  return parseChord(chord) ? chord : null;
}

function sameChord(a: string | null, b: string | null): boolean {
  const [x, y] = [parseChord(a), parseChord(b)];
  return x !== null && y !== null && x.mod === y.mod && x.shift === y.shift && x.alt === y.alt && x.key === y.key;
}

export function keptBySystem(chord: string): boolean {
  const parsed = parseChord(chord);
  const kept = platform() === "macos" ? [...SYSTEM_CHORDS, ...MACOS_MENU_CHORDS] : SYSTEM_CHORDS;
  return (
    kept.some((taken) => sameChord(taken, chord)) ||
    (parsed !== null && parsed.mod && !parsed.alt && ZOOM_KEYS.includes(parsed.key))
  );
}

export function conflictOf(keymap: Keymap, chord: string, action: ActionId): ActionId | null {
  return ACTIONS.find((other) => other !== action && sameChord(keymap[other], chord)) ?? null;
}

export function chordCaps(chord: string): string[] {
  const parsed = parseChord(chord);
  if (!parsed) return [];
  const mac = platform() === "macos";
  const mods = [parsed.mod && (mac ? "Cmd" : "Control"), parsed.shift && "Shift", parsed.alt && (mac ? "Option" : "Alt")];
  return [...mods.filter((name) => name !== false), parsed.key].map((name) => CAP_NAMES[name] ?? name);
}

export function firesInTextField(chord: string | null): boolean {
  const parsed = parseChord(chord);
  return parsed !== null && parsed.key !== "Enter" && (parsed.mod || /^F\d+$/.test(parsed.key));
}

export function inTextField(target: EventTarget | null): boolean {
  return target instanceof Element && target.matches(TEXT_ENTRY);
}

export function keptByControl(target: EventTarget | null, chord: string | null): boolean {
  const parsed = parseChord(chord);
  return (
    target instanceof Element &&
    target.matches("select") &&
    parsed !== null &&
    parsed.alt &&
    (parsed.key === "ArrowUp" || parsed.key === "ArrowDown")
  );
}

export function isBrowserChord(e: KeyEvent): boolean {
  if (platform() === "macos" && MACOS_OWN_CHORDS.some((chord) => matches(e, chord))) return false;
  return (
    BROWSER_CHORDS.some((chord) => matches(e, chord)) ||
    (modifier(e) && !e.altKey && ZOOM_KEYS.includes(typedKey(e)))
  );
}

export function ariaKeys(chord: string): string {
  return platform() === "macos" ? chord.replace("Control", "Meta") : chord;
}
