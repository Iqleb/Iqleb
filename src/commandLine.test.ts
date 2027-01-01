import { describe, expect, it } from "vitest";
import { commandArgs, commandText, quoteArg, type ConvertRequest } from "./commandLine";
import type { PlannedOutput } from "./ipc.generated";
import fixtureFile from "./testing/commandLines.json";

type Fixture = { name: string; request: ConvertRequest; planned: PlannedOutput[]; args: string[] };

const fixtures = fixtureFile.fixtures as unknown as Fixture[];
const byName = (name: string) => fixtures.find((fixture) => fixture.name === name)!;

function splitPosix(line: string): string[] {
  const words: string[] = [];
  let word: string | null = null;
  let quote: "'" | '"' | null = null;
  for (let i = 0; i < line.length; i += 1) {
    const ch = line[i];
    if (quote === "'") {
      if (ch === "'") quote = null;
      else word += ch;
    } else if (quote === '"') {
      if (ch === '"') quote = null;
      else if (ch === "\\" && i + 1 < line.length && '$`"\\'.includes(line[i + 1])) word += line[++i];
      else word += ch;
    } else if (ch === " ") {
      if (word !== null) words.push(word);
      word = null;
    } else {
      word ??= "";
      if (ch === "'" || ch === '"') quote = ch;
      else if (ch === "\\") word += line[++i];
      else word += ch;
    }
  }
  if (word !== null) words.push(word);
  return words;
}

const NAMES = [
  "/data/my orders.csv",
  "/data/it's.csv",
  '/data/say "hi".csv',
  "/data/$HOME.csv",
  "/data/100%.csv",
  "/data/back`tick`.csv",
  "/data/a&b.csv",
  "/data/مبيعات.csv",
  "-report.csv",
];

describe("the command for a plan", () => {
  it.each(fixtures.map((fixture) => [fixture.name, fixture] as const))("builds the fixture argument list for %s", (_, fixture) => {
    expect(commandArgs(fixture.request, fixture.planned)).toEqual(fixture.args);
  });

  it("is iqleb convert <input> --to <target> -o <output> for a default plan", () => {
    const fixture = byName("a default single file");
    expect(commandArgs(fixture.request, fixture.planned)).toEqual([
      "iqleb",
      "convert",
      "/data/orders.csv",
      "--to",
      "parquet",
      "-o",
      "/data/orders.parquet",
    ]);
  });

  it("changes with the target and with a setting", () => {
    const { request, planned } = byName("a default single file");
    const csv = { ...request, args: { ...request.args, to: "json" } };
    expect(commandArgs(csv, [{ ...planned[0], path: "/data/orders.json" }])).toEqual([
      "iqleb",
      "convert",
      "/data/orders.csv",
      "--to",
      "json",
      "-o",
      "/data/orders.json",
    ]);
    const zstd = { ...request, args: { ...request.args, codec: "zstd:3" } };
    expect(commandArgs(zstd, planned)).toContain("zstd:3");
  });

  it("is absent when no exact CLI spelling exists", () => {
    const several = byName("Save to a folder");
    expect(commandArgs(several.request, [several.planned[0], { ...several.planned[1], renamed: true }])).toBeNull();
    const mixed = { ...several.request, args: { ...several.request.args, items: [{ input: "/data/a.csv", to: "json" }, { input: "/data/b.csv", to: "parquet" }] } };
    expect(commandArgs(mixed, several.planned)).toBeNull();
    const single = byName("a default single file");
    expect(commandArgs({ ...single.request, command: "convert_members" }, single.planned)).toBeNull();
    expect(commandArgs(null, single.planned)).toBeNull();
    expect(commandArgs(single.request, null)).toBeNull();
    expect(commandArgs(single.request, [])).toBeNull();
    const subfolders = byName("Keep subfolders");
    const numbered = { ...subfolders.request.args, extras: { saving: { folder: "/out", onExisting: "number" as const } } };
    expect(commandArgs({ ...subfolders.request, args: numbered }, subfolders.planned)).toBeNull();
    const keep = { ...subfolders.request.args, extras: { saving: { folder: "/out", onExisting: "replace" as const, keep: ["/out/x/a.parquet"] } } };
    expect(commandArgs({ ...subfolders.request, args: keep }, subfolders.planned)).toBeNull();
  });

  it("is the same command when an old choice about camera data comes with the request", () => {
    const { request, planned } = byName("PNG settings");
    const image = { ...request.args.image!, stripMetadata: false };
    const command = commandArgs({ ...request, args: { ...request.args, image } }, planned);
    expect(command).not.toBeNull();
    expect(command).toEqual(commandArgs(request, planned));
  });

  it("strips the private tags of a video and of the photos in a document when the app does", () => {
    const { request, planned } = byName("PNG settings");
    const line = (format: string, to: string, stripMetadata: boolean) =>
      commandArgs({ ...request, formats: [format], args: { ...request.args, to, image: { ...request.args.image!, stripMetadata } } }, planned);
    for (const [from, to] of [["mov", "mkv"], ["mov", "m4a"], ["docx", "odt"], ["pdf", "docx"], ["epub", "html"], ["md", "epub"], ["odp", "pptx"]]) {
      expect(line(from, to, true)).toContain("--strip-metadata");
      expect(line(from, to, false)).not.toContain("--strip-metadata");
    }
    expect(line("docx", "txt", true)).not.toContain("--strip-metadata");
    expect(line("png", "webp", true)).not.toContain("--strip-metadata");
  });

  const NO_DIALECT = { delimiter: null, quote: null, escape: null, comment: null, fixedWidths: null, noHeader: false, allStrings: false };
  it.each([
    ["a separator", { delimiter: ";" }, ["csv", "tsv"], ["--delimiter", ";"]],
    ["a separator", { delimiter: ";" }, ["csv", "xlsx"], null],
    ["every column as text", { allStrings: true }, ["csv", "fwf"], ["--all-strings"]],
    ["every column as text", { allStrings: true }, ["csv", "json"], null],
    ["every column as text", { allStrings: true }, ["json", "xlsx"], []],
    ["no heading row", { noHeader: true }, ["tsv", "parquet"], null],
    ["an encoding", { encoding: "windows-1256" }, ["csv", "txt"], ["--input-encoding", "windows-1256"]],
    ["an encoding", { encoding: "windows-1256" }, ["srt", "vtt"], ["--input-encoding", "windows-1256"]],
    ["an encoding", { encoding: "windows-1256" }, ["srt", "docx"], null],
    ["no text setting", {}, ["csv", "xlsx"], []],
  ])("has a command for %s (%o) only when every file of %o takes it", (_, set, formats, flags) => {
    const { request, planned } = byName("Save to a folder");
    const line = (dialect: object) => commandArgs({ ...request, formats, args: { ...request.args, dialect: { ...NO_DIALECT, ...dialect } } }, planned);
    const plain = line({})!;
    expect(line(set)?.filter((word) => !plain.includes(word)) ?? null).toEqual(flags);
  });

  it("has no command for a sheet that is called all, which the command line reads as every sheet", () => {
    const { request, planned } = byName("a default single file");
    const line = (sheet: string) => commandArgs({ ...request, formats: ["xlsx"], args: { ...request.args, sheet } }, planned);
    expect(line("All")).toContain("All");
    expect(line("all")).toBeNull();
  });
});

describe("quoting", () => {
  it.each(NAMES)("round-trips %s through a POSIX word splitter on Linux", (name) => {
    const args = ["iqleb", "convert", name, "--to", "parquet", "-o", `${name}.parquet`];
    const line = commandText(args, "linux");
    expect(line).not.toContain("\n");
    expect(splitPosix(line)).toEqual(args);
  });

  it("leaves safe arguments bare and single-quotes the rest on Linux", () => {
    expect(quoteArg("/data/orders.csv", "linux")).toBe("/data/orders.csv");
    expect(quoteArg("--verify=values", "linux")).toBe("--verify=values");
    expect(quoteArg("/data/my orders.csv", "linux")).toBe("'/data/my orders.csv'");
    expect(quoteArg("/data/it's.csv", "linux")).toBe("'/data/it'\\''s.csv'");
    expect(quoteArg("/data/$HOME.csv", "linux")).toBe("'/data/$HOME.csv'");
    expect(quoteArg("/data/a&b.csv", "linux")).toBe("'/data/a&b.csv'");
    expect(quoteArg("/data/مبيعات.csv", "linux")).toBe("'/data/مبيعات.csv'");
    expect(quoteArg("-report.csv", "linux")).toBe("-report.csv");
  });

  it("uses double quotes on Windows unless a character is special to Command Prompt or PowerShell", () => {
    expect(quoteArg("C:\\Data\\orders.csv", "windows")).toBe("C:\\Data\\orders.csv");
    expect(quoteArg("--verify=values", "windows")).toBe("--verify=values");
    expect(quoteArg("C:\\Data\\my orders.csv", "windows")).toBe('"C:\\Data\\my orders.csv"');
    expect(quoteArg("C:\\Data\\it's.csv", "windows")).toBe('"C:\\Data\\it\'s.csv"');
    expect(quoteArg("C:\\Data\\a&b.csv", "windows")).toBe('"C:\\Data\\a&b.csv"');
    expect(quoteArg("C:\\Data\\مبيعات.csv", "windows")).toBe('"C:\\Data\\مبيعات.csv"');
    expect(quoteArg('C:\\Data\\say "hi".csv', "windows")).toBe("'C:\\Data\\say \"hi\".csv'");
    expect(quoteArg("C:\\Data\\$HOME.csv", "windows")).toBe("'C:\\Data\\$HOME.csv'");
    expect(quoteArg("C:\\Data\\100%.csv", "windows")).toBe("'C:\\Data\\100%.csv'");
    expect(quoteArg("C:\\Data\\back`tick`.csv", "windows")).toBe("'C:\\Data\\back`tick`.csv'");
    expect(quoteArg("C:\\Data\\it's 100%.csv", "windows")).toBe("'C:\\Data\\it''s 100%.csv'");
    expect(quoteArg("-report.csv", "windows")).toBe('"-report.csv"');
  });

  it("treats PowerShell's typographic quotes as quotes on Windows", () => {
    expect(quoteArg("C:\\Data\\it’s 100%.csv", "windows")).toBe("'C:\\Data\\it’’s 100%.csv'");
    expect(quoteArg("C:\\Data\\‘a’ $b.csv", "windows")).toBe("'C:\\Data\\‘‘a’’ $b.csv'");
    expect(quoteArg("C:\\Data\\“report”.csv", "windows")).toBe("'C:\\Data\\“report”.csv'");
    expect(quoteArg("C:\\Data\\„low”.csv", "windows")).toBe("'C:\\Data\\„low”.csv'");
  });

  it("spells the whole command on one line with no path shortened", () => {
    const fixture = byName("a numbered output");
    const args = commandArgs(fixture.request, fixture.planned)!;
    expect(commandText(args, "linux")).toBe("iqleb convert /data/orders.csv --to parquet -o '/data/orders (2).parquet'");
    expect(commandText(args, "windows")).toBe('iqleb convert /data/orders.csv --to parquet -o "/data/orders (2).parquet"');
  });
});
