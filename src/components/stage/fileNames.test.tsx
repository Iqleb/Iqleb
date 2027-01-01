import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";

const mocks = vi.hoisted(() => ({ invoke: vi.fn(() => new Promise(() => {})) }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));

import { FilePanel } from "./FilePanel";
import { ImageThumbnail } from "./ImagePreview";
import { UnreadStage } from "./UnreadStage";
import { I18nContext } from "../../hooks/useI18n";
import { errorBody, makeTranslator, type Lang } from "../../i18n";
import { NO_DIALECT } from "../../state";
import type { ConvertOutcome, DesktopInspection } from "../../ipc.generated";
import { filePanel } from "../../testing/stagePanels";

afterEach(cleanup);

const OVERRIDE = "invoice\u202Evsc.pdf";
const ESCAPED = "invoice<U+202E>vsc.pdf";
const noop = () => {};

function withLang(lang: Lang, node: React.ReactNode) {
  return render(<I18nContext.Provider value={makeTranslator(lang)}>{node}</I18nContext.Provider>);
}

const INFO = { format: "xlsx", family: "tabular", columns: [], sheetNames: [] as string[], notes: [], noteDetails: [], sample: [], previewBlocks: [], statsScope: { source: "scan", rows: 0, complete: true }, fileBytes: null, image: null, pdf: null, document: null } as unknown as DesktopInspection;

function done(outputPath: string) {
  return panel({
    name: "done",
    path: "/tmp/in.csv",
    info: INFO,
    to: "parquet",
    outcome: { rows: 2, inputBytes: 10, outputBytes: 20, outputPath, document: null } as ConvertOutcome,
  });
}

function sheetsPanel(path: string, sheets: string[]) {
  return panel({ name: "ready", path, info: { ...INFO, sheetNames: sheets }, sheet: null });
}

function panel(phase: Parameters<typeof FilePanel>[0]["phase"]) {
  return filePanel(phase, {}, { onAgain: undefined });
}

describe("done header names", () => {
  it.each(["en", "es", "fr"] as const)("leaves the name unmarked in %s", (lang) => {
    withLang(lang, done("out/(draft) data.parquet"));
    const title = document.querySelector(".filename")!;
    expect(title.textContent).toBe("(draft) data.parquet");
    expect(title.textContent).not.toMatch(/[\u2066-\u2069]/);
  });

  it("isolates the name in the Arabic header", () => {
    withLang("ar", done("out/(draft) data.parquet"));
    expect(document.querySelector(".filename")!.textContent).toBe("⁨(draft) data.parquet⁩");
  });

  it("shows a bidirectional override as a visible escape", () => {
    withLang("en", done(`out/${OVERRIDE}`));
    expect(document.querySelector(".filename")!.textContent).toContain(ESCAPED);
  });

  it("keeps a backslash in a POSIX output name", () => {
    withLang("en", done("/home/u/back\\slash.parquet"));
    expect(document.querySelector(".filename")!.textContent).toContain("back\\slash.parquet");
  });
});

describe("file panel names", () => {
  it("escapes controls in the header and the sheet options but keeps the sheet value", () => {
    withLang("en", sheetsPanel(`/tmp/${OVERRIDE}`, [`s\u202Eheet`, "plain"]));
    expect(document.querySelector(".filename")!.textContent).toBe(ESCAPED);
    const options = [...document.querySelectorAll("option")];
    expect(options[0].textContent).toBe("s<U+202E>heet");
    expect(options[0].getAttribute("value")).toBe("s\u202Eheet");
  });

  it("keeps Arabic, Hebrew, ZWJ and ZWNJ names unchanged", () => {
    const names = ["تقرير.csv", "דוח.csv", "👨\u200D👩\u200D👧.csv", "می\u200Cخواهم.csv"];
    for (const name of names) {
      withLang("en", sheetsPanel(`/tmp/${name}`, ["a", "b"]));
      expect(document.querySelector(".filename")!.textContent).toBe(name);
      cleanup();
    }
  });
});

describe("preview names", () => {
  it("isolates and escapes the image preview label", () => {
    withLang("ar", <ImageThumbnail path={`/tmp/${OVERRIDE}`} />);
    expect(screen.getByRole("img", { hidden: true }).getAttribute("aria-label")).toContain(`\u2068${ESCAPED}\u2069`);
  });
});

describe("error names", () => {
  it("escapes controls in the path of an error body", () => {
    const body = errorBody(makeTranslator("en"), { kind: "io", message: "x", fields: { path: OVERRIDE, detail: "" } });
    expect(body).toContain(ESCAPED);
  });
});

describe("unread header names", () => {
  function unread() {
    return (
      <UnreadStage
        phase={{ name: "unread", path: `/tmp/${OVERRIDE}`, sheet: null }}
        rereading={false}
        target="parquet"
        dialect={NO_DIALECT}
        applyDialect={noop}
        columnTypesDefault="guessed"
        onReset={noop}
        error={null}
      />
    );
  }

  it("escapes the header of an unread file", () => {
    withLang("en", unread());
    expect(document.querySelector(".filename")!.textContent).toBe(ESCAPED);
  });

  it("isolates the header of an unread file in Arabic", () => {
    withLang("ar", unread());
    expect(document.querySelector(".filename")!.textContent).toBe(`\u2068${ESCAPED}\u2069`);
  });
});
