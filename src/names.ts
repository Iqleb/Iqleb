const BIDI_CONTROLS = new RegExp("[\\u061C\\u200E\\u200F\\u202A-\\u202E\\u2066-\\u2069]", "g");

export function displayName(name: string): string {
  return name.replace(BIDI_CONTROLS, (c) => `<U+${c.charCodeAt(0).toString(16).toUpperCase().padStart(4, "0")}>`);
}

export function isolatedName(name: string, rtl: boolean): string {
  const shown = displayName(name);
  return rtl ? `${String.fromCharCode(0x2068)}${shown}${String.fromCharCode(0x2069)}` : shown;
}

export const NAME_PARAMS = [
  "addon",
  "path",
  "output",
  "name",
  "file",
  "folder",
  "dir",
  "available",
  "closest",
  "column",
  "key",
  "entry",
  "sheet",
  "sheets",
  "table",
] as const;
