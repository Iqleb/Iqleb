import { describe, expect, it, vi } from "vitest";
import { LANGS, makeTranslator } from "./i18n";
import type { ConvertOutcome, DesktopInspection, NoteDetail, TextReading } from "./ipc.generated";
import { backgroundFacts, batchRowMessages, dataMessages, doneMessages } from "./messages";
import { inspection } from "./testing/inspection";

const t = makeTranslator("en");
const noop = () => {};

function reading(over: Partial<TextReading> = {}): TextReading {
  return { delimiter: ",", delimiterSource: "default", encoding: "Windows-1256", encodingSource: "detected", ...over };
}

function info(over: Partial<DesktopInspection> = {}): DesktopInspection {
  return inspection({
    rowCount: 3,
    statsScope: { source: "scan", rows: 3, complete: true },
    textReading: reading(),
    ...over,
  });
}

function detected(key: string | null = "Windows-1252"): NoteDetail {
  return { kind: "detectedEncoding", key, columns: [], count: null };
}

const outcome: ConvertOutcome = { rows: 3, inputBytes: 1, outputBytes: 1, durationMs: 1, outputPath: "out.xlsx" };

describe("a detected code page", () => {
  it("is named above the preview with where to change it", () => {
    expect(dataMessages(info(), t, noop)).toEqual([
      { id: "encoding", title: "Read as Windows-1256", body: "Not UTF-8. If the text looks wrong, pick another encoding in Inspect." },
    ]);
  });

  it("comes before a detected separator", () => {
    const messages = dataMessages(info({ suggestedDelimiter: ";" }), t, noop);
    expect(messages.map((message) => message.id)).toEqual(["encoding", "separator"]);
  });

  it("is named again when the conversion is done", () => {
    expect(doneMessages(info(), outcome, "xlsx", t).map((message) => message.title)).toEqual(["Read as Windows-1256"]);
  });

  it.each(["chosen", "declared", "default"] as const)("is not announced when the encoding is %s", (encodingSource) => {
    const read = info({ textReading: reading({ encoding: "UTF-8", encodingSource }) });
    expect(dataMessages(read, t, noop)).toEqual([]);
    expect(doneMessages(read, outcome, "xlsx", t)).toEqual([]);
  });

  it("is not announced for a file with no text reading", () => {
    const image = info({ textReading: null });
    expect(dataMessages(image, t, noop)).toEqual([]);
    expect(doneMessages(image, outcome, "xlsx", t)).toEqual([]);
  });

  it("is named once on a batch row, before the separator", () => {
    const details = [detected(), detected(), { ...detected(";"), kind: "suggestedDelimiter" as const }];
    const messages = batchRowMessages(details, [], t, "prix.csv");
    expect(messages.map((message) => message.title)).toEqual(["Read as Windows-1252", "Read with semicolons as the separator"]);
  });

  it("is skipped on a batch row whose detail names no encoding", () => {
    expect(batchRowMessages([detected(null)], [], t, "prix.csv")).toEqual([]);
  });

  it("hides the engine's English sentence on a batch row and in the facts", () => {
    const note = "This file was read as Windows-1252, the code page its bytes show, because it is not UTF-8.";
    expect(backgroundFacts([note], [detected()], t)).toEqual([]);
  });

  it.each(LANGS.map((language) => language.code))("names the code page in %s", (lang) => {
    const [message] = dataMessages(info(), makeTranslator(lang), noop);
    expect(message?.title).toContain("Windows-1256");
    expect(message?.body).toContain("UTF-8");
  });
});

describe("a detected code page whose letters fit another", () => {
  const encodingChoices = [
    { value: "windows-1252", name: "Windows-1252", line: "1,Gyõr" },
    { value: "windows-1250", name: "Windows-1250", line: "1,Győr" },
  ];
  const twoWays = info({ textReading: reading({ encoding: "Windows-1252", encodingChoices }) });

  it("shows the same line read both ways and reads the file the way that is picked", () => {
    const readAs = vi.fn();
    const [message] = dataMessages(twoWays, t, noop, readAs);
    expect(message).toMatchObject({ id: "encoding", title: "Windows-1252 or Windows-1250?" });
    expect(message?.choices?.map(({ label, line }) => [label, line])).toEqual([
      ["Read as Windows-1252", "1,Gyõr"],
      ["Read as Windows-1250", "1,Győr"],
    ]);
    message?.choices?.[1]?.run();
    expect(readAs).toHaveBeenCalledExactlyOnceWith("windows-1250");
  });

  it("only names the code page that was used while the file is converted and when that is done", () => {
    const used = [{ id: "encoding", title: "Read as Windows-1252", body: "Not UTF-8. If the text looks wrong, pick another encoding in Inspect." }];
    expect(dataMessages(twoWays, t, noop)).toEqual(used);
    expect(doneMessages(twoWays, outcome, "xlsx", t)).toEqual(used);
  });

  it.each(LANGS.map((language) => language.code))("names both code pages in %s", (lang) => {
    const [message] = dataMessages(twoWays, makeTranslator(lang), noop, noop);
    expect(message?.title).toMatch(/Windows-1252.*Windows-1250/);
    expect(message?.choices?.[1]?.label).toContain("Windows-1250");
  });
});
