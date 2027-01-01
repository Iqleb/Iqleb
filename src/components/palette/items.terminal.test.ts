import { describe, expect, it, vi } from "vitest";
import { makeTranslator } from "../../i18n";
import { paletteItems } from "./items";
import { paletteSource } from "../../testing/paletteSource";

const t = makeTranslator("en");

const find = (items: ReturnType<typeof paletteItems>, id: string) => items.find((item) => item.id === id);

describe("the command and terminal palette entries", () => {
  it("lists Copy as command in the Conversion group only while a command exists", () => {
    expect(find(paletteItems(t, paletteSource()), "command-copy-command")).toBeUndefined();
    const copy = vi.fn();
    const item = find(paletteItems(t, paletteSource({ command: copy })), "command-copy-command")!;
    expect(item).toMatchObject({ label: "Copy as command", hint: "Conversion" });
    if ("run" in item) item.run();
    expect(copy).toHaveBeenCalled();
  });

  it("shows or hides the terminal from the Panel group", () => {
    const toggle = vi.fn();
    expect(find(paletteItems(t, paletteSource({ terminal: { open: false, toggle } })), "command-terminal")).toMatchObject({
      label: "Show the terminal",
      hint: "Panel",
    });
    expect(find(paletteItems(t, paletteSource({ terminal: { open: true, toggle } })), "command-terminal")).toMatchObject({
      label: "Hide the terminal",
    });
  });
});
