import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { I18nContext } from "../../hooks/useI18n";
import { makeTranslator, type Lang } from "../../i18n";
import type { LogLine } from "../../terminalLog";
import { COPIED_MS } from "../bar/ActionBar";
import { Terminal } from "./Terminal";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => Promise.resolve() }));

const command = (id: number): LogLine => ({ id, kind: "command", at: 0, text: `iqleb convert ${id}.csv --to parquet`, sentence: "" });
const writeText = vi.fn((_text: string) => Promise.resolve());

beforeEach(() => {
  vi.useFakeTimers();
  writeText.mockClear();
  document.execCommand = vi.fn(() => false);
  Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText } });
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

function show(lang: Lang) {
  const props = { onHide: vi.fn(), onError: vi.fn() };
  render(
    <I18nContext.Provider value={makeTranslator(lang)}>
      <Terminal lines={[command(1), command(2)]} {...props} />
    </I18nContext.Provider>,
  );
  return [...document.querySelectorAll<HTMLElement>(".term .cmd button")];
}

const shown = (button: HTMLElement) => {
  const label = button.cloneNode(true) as HTMLElement;
  label.querySelectorAll("[data-off]").forEach((off) => off.remove());
  return label.textContent;
};
const status = () => screen.getByRole("status").textContent;
const pass = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));

async function press(button: HTMLElement) {
  fireEvent.click(button);
  await pass(0);
}

describe.each<[Lang, string, string, string]>([
  ["en", "Copy", "Copied", "Couldn’t copy the command"],
  ["ar", "نسخ", "تم النسخ", "تعذّر نسخ الأمر"],
  ["es", "Copiar", "Copiado", "No se pudo copiar el comando"],
  ["fr", "Copier", "Copié", "Impossible de copier la commande"],
])("Copy on a terminal line in %s", (lang, copy, copied, refused) => {
  it("says Copied in its own place for as long as Copy summary does, and announces it once", async () => {
    const [first, second] = show(lang);
    expect(shown(first)).toBe(copy);
    await press(first);
    expect(writeText).toHaveBeenCalledWith("iqleb convert 1.csv --to parquet");
    expect([shown(first), shown(second)]).toEqual([copied, copy]);
    expect([first, second].map((button) => button.textContent)).toEqual([copy + copied, copy + copied]);
    expect(status()).toBe(copied);
    await pass(COPIED_MS - 1);
    expect(shown(first)).toBe(copied);
    await pass(1);
    expect(shown(first)).toBe(copy);
    expect(status()).toBe("");
  });

  it("says that the text could not be copied when the clipboard refuses, until a copy works", async () => {
    writeText.mockRejectedValueOnce(new Error("denied"));
    const [first, second] = show(lang);
    await press(first);
    expect(status()).toBe(refused);
    expect(screen.getByRole("status").querySelector(".visually-hidden")).toBeNull();
    expect(shown(first)).toBe(copy);
    await pass(COPIED_MS);
    expect(status()).toBe(refused);
    await press(second);
    expect(shown(second)).toBe(copied);
    expect(status()).toBe(copied);
  });
});

describe("Copy pressed on two terminal lines in a row", () => {
  it("moves Copied to the second line and keeps it there for its whole time", async () => {
    const [first, second] = show("en");
    await press(first);
    await pass(COPIED_MS - 100);
    await press(second);
    expect([shown(first), shown(second)]).toEqual(["Copy", "Copied"]);
    await pass(200);
    expect(shown(second)).toBe("Copied");
    await pass(COPIED_MS - 200);
    expect(shown(second)).toBe("Copy");
  });

  it("announces the same line again when it is copied again", async () => {
    const [first] = show("en");
    await press(first);
    fireEvent.click(first);
    expect(status()).toBe("");
    await pass(0);
    expect(status()).toBe("Copied");
  });
});
