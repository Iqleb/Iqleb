import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { I18nContext } from "../../hooks/useI18n";
import { errorTitle, makeTranslator, type Lang } from "../../i18n";
import { COMMAND_REVEAL_OUTPUT_PATH } from "../../ipc.generated";
import type { LogLine } from "../../terminalLog";
import { inspection } from "../../testing/inspection";
import { StatusLine } from "./StatusLine";
import { Terminal } from "./Terminal";

const invoke = vi.hoisted(() => vi.fn(() => Promise.resolve()));
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

const t = makeTranslator("en");

const LINES: LogLine[] = [
  { id: 1, kind: "opened", name: "orders.csv", info: inspection() },
  { id: 2, kind: "command", at: 0, text: "iqleb convert /data/orders.csv --to parquet", sentence: "orders.csv → Parquet" },
  { id: 3, kind: "result", input: "orders.csv", output: "orders.parquet", outputPath: "/data/orders.parquet", bytes: 40, durationMs: 120, verified: true },
  { id: 4, kind: "command", at: 0, text: null, sentence: "photo.png → JPEG" },
];

const SUMMARY = { id: 1, kind: "summary", name: "shoot", ok: 1, total: 3, skipped: 0, notStarted: 0, durationMs: 400 } as const;

function show(lines: readonly LogLine[] = LINES, lang: Lang = "en") {
  const props = { onHide: vi.fn(), onError: vi.fn() };
  render(
    <I18nContext.Provider value={makeTranslator(lang)}>
      <Terminal lines={lines} {...props} />
    </I18nContext.Provider>,
  );
  return props;
}

afterEach(() => {
  cleanup();
  invoke.mockClear();
});

describe("the terminal island", () => {
  it("is a left-to-right Terminal region with no place to type", () => {
    show();
    const island = screen.getByRole("region", { name: t("terminal") });
    expect(island.getAttribute("dir")).toBe("ltr");
    expect(island.getAttribute("data-region")).toBe("terminal");
    expect(island.querySelector("input, textarea, [contenteditable]")).toBeNull();
    expect(screen.getByRole("log").tabIndex).toBe(0);
  });

  it("takes no focus while it closes", () => {
    const { rerender } = render(<Terminal lines={LINES} onHide={vi.fn()} onError={vi.fn()} />);
    const island = document.querySelector(".term")!;
    expect(island.hasAttribute("inert")).toBe(false);
    rerender(<Terminal lines={LINES} closing onHide={vi.fn()} onError={vi.fn()} />);
    expect(island.hasAttribute("inert")).toBe(true);
  });

  it("holds only the empty-state sentence when nothing has happened", () => {
    show([]);
    expect(screen.getByRole("log").textContent).toBe(t("terminalEmpty"));
  });

  it("copies a command line's text and offers no Copy for a line without a command", () => {
    const writeText = vi.fn(() => Promise.resolve());
    Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText } });
    show();
    const copies = screen.getAllByRole("button", { name: t("terminalCopy") });
    expect(copies).toHaveLength(1);
    fireEvent.click(copies[0]);
    expect(writeText).toHaveBeenCalledWith("iqleb convert /data/orders.csv --to parquet");
    expect(screen.getByText("photo.png → JPEG")).toBeTruthy();
  });

  it("reveals the output when its name is clicked and ends a verified result with a check", () => {
    show();
    const output = screen.getByRole("button", { name: "orders.parquet" });
    expect(output.closest("p")!.textContent).toMatch(/✓$/);
    fireEvent.click(output);
    expect(invoke).toHaveBeenCalledWith(COMMAND_REVEAL_OUTPUT_PATH, { path: "/data/orders.parquet" });
  });

  it("draws a stopped line in the muted colour, not the error colour", () => {
    show([{ id: 1, kind: "stopped", name: "orders.csv" }]);
    const line = screen.getByText(t("terminalStopped")).closest("p")!;
    expect(line.textContent).toBe(`orders.csv: ${t("terminalStopped")}`);
    expect(line.classList.contains("m")).toBe(true);
    expect(line.classList.contains("e")).toBe(false);
  });

  it.each<[Lang, string, string, string]>([
    ["en", "Stopped after 2 of 3 files · 1 not started · 1 skipped", "0 of 3 files converted · 3 skipped", "1 of 3 files converted"],
    ["es", "Detenido tras 2 de 3 archivos · 1 sin empezar · 1 omitido", "0 de 3 archivos convertidos · 3 omitidos", "1 de 3 archivos convertidos"],
    ["fr", "Arrêté après 2 sur 3 fichiers · 1 non commencé · 1 ignoré", "0 sur 3 fichiers convertis · 3 ignorés", "1 sur 3 fichiers convertis"],
    [
      "ar",
      "توقّف بعد \u20682\u2069 من \u20683\u2069 ملفات · ملف واحد لم يبدأ · ملف واحد متخطّى",
      "0 من 3 ملفات حُوّل · 3 ملفات متخطّاة",
      "1 من 3 ملفات حُوّل",
    ],
  ])("says in %s that a run stopped, skipped its files or finished", (lang, stopped, skipped, finished) => {
    show([{ ...SUMMARY, total: 4, skipped: 1, notStarted: 1 }, { ...SUMMARY, id: 2, ok: 0, skipped: 3 }, { ...SUMMARY, id: 3 }], lang);
    const direction = lang === "ar" ? "rtl" : "ltr";
    for (const words of [stopped, skipped, finished]) {
      const phrase = screen.getByText((_, element) => element?.tagName === "BDI" && element.textContent === words);
      expect(phrase.getAttribute("dir")).toBe(direction);
      const [name, , duration] = phrase.closest("p")!.querySelectorAll("bdi");
      expect([name.textContent, name.hasAttribute("dir")]).toEqual(["shoot", false]);
      expect([duration.textContent, duration.getAttribute("dir")]).toEqual([makeTranslator(lang)("durationUnderSecond"), direction]);
    }
  });

  it("leaves the skipped files of a run out of its total, as the bar does", () => {
    show([{ ...SUMMARY, ok: 3, total: 5, skipped: 1 }]);
    expect(screen.getByText("3 of 4 files converted · 1 skipped")).toBeTruthy();
  });

  it.each<[Lang, string, string]>([
    ["en", "Selected files", "One PDF"],
    ["ar", "الملفات المحدّدة", "PDF واحد"],
  ])("writes in %s the words for a selection and for the one PDF, each with the language's direction", (lang, selection, onePdf) => {
    const error = { kind: "io", message: "", fields: {} };
    show([{ ...SUMMARY, name: { words: "planSelection" } }, { id: 2, kind: "failed", name: { words: "planOnePdfPart" }, error }, { id: 3, kind: "stopped", name: "a.csv" }], lang);
    const direction = lang === "ar" ? "rtl" : "ltr";
    for (const words of [selection, onePdf, errorTitle(makeTranslator(lang), "io"), makeTranslator(lang)("terminalStopped")]) {
      expect(screen.getByText(words).getAttribute("dir")).toBe(direction);
    }
  });

  it("points down before the word Hide, which alone names the button", () => {
    show();
    const hide = screen.getByRole("button", { name: t("terminalHideShort") });
    expect(hide.firstElementChild?.className).toBe("icon icon--chevron-down");
    expect(hide.firstElementChild?.getAttribute("aria-hidden")).toBe("true");
    expect(hide.lastChild?.textContent).toBe(t("terminalHideShort"));
  });

  it("hides from its Hide button", () => {
    const { onHide } = show();
    fireEvent.click(screen.getByRole("button", { name: t("terminalHideShort") }));
    expect(onHide).toHaveBeenCalled();
  });
});

describe("the Terminal status item", () => {
  it("is a pressed toggle with the keyboard shortcut", () => {
    const onToggle = vi.fn();
    render(
      <I18nContext.Provider value={t}>
        <StatusLine word="ready" onAbout={vi.fn()} terminal={{ open: true, onToggle }} />
      </I18nContext.Provider>,
    );
    const toggle = screen.getByRole("button", { name: t("terminal") });
    expect(toggle.getAttribute("aria-pressed")).toBe("true");
    expect(toggle.getAttribute("aria-keyshortcuts")).toBe("Control+`");
    fireEvent.click(toggle);
    expect(onToggle).toHaveBeenCalled();
  });
});
