import { describe, expect, it } from "vitest";
import { askDragKind, dragHeading } from "./dragOver";
import type { PathKind } from "./ipc.generated";
import { makeTranslator } from "./i18n";

const en = makeTranslator("en");

describe("drag-over headings", () => {
  it("names one file", () => {
    expect(dragHeading(["C:\\data\\orders.csv"], en)).toBe("Drop to open orders.csv");
    expect(dragHeading(["/home/a/.config/notes.md"], en)).toBe("Drop to open notes.md");
  });

  it("counts several files", () => {
    expect(dragHeading(["/a/one.csv", "/a/two.csv", "/a/three.csv"], en)).toBe("Drop to open 3 files");
  });

  it("names a single path without calling it a file or a folder, since the payload cannot tell", () => {
    expect(dragHeading(["/home/a/Scans"], en)).toBe("Drop to open Scans");
    expect(dragHeading(["/home/a/Makefile"], en)).toBe("Drop to open Makefile");
    expect(dragHeading(["/home/a/.gitignore"], en)).toBe("Drop to open .gitignore");
    expect(dragHeading(["/home/a/Reports.2024"], en)).toBe("Drop to open Reports.2024");
  });

  it("stays neutral when the payload names nothing", () => {
    expect(dragHeading([], en)).toBe("Drop to open");
  });

  it("isolates the name in Arabic and uses its plural forms", () => {
    const ar = makeTranslator("ar");
    expect(dragHeading(["/a/orders.csv"], ar)).toBe("أفلِت لفتح \u2068\u2068orders.csv\u2069\u2069");
    expect(dragHeading(["/a/1.csv", "/a/2.csv"], ar)).toBe("أفلِت لفتح ملفين");
    expect(dragHeading(["/a/1.csv", "/a/2.csv", "/a/3.csv"], ar)).toContain("ملفات");
  });

  it("calls one path a folder once the host says it is one", () => {
    expect(dragHeading(["/home/a/Reports"], en, "folder")).toBe("Drop to open the folder Reports");
    expect(dragHeading(["C:\\Users\\a\\Reports"], en, "folder")).toBe("Drop to open the folder Reports");
    expect(dragHeading(["/home/a/orders.csv"], en, "file")).toBe("Drop to open orders.csv");
    expect(dragHeading(["/a/one", "/a/two"], en, "folder")).toBe("Drop to open 2 files");
    expect(dragHeading([], en, "folder")).toBe("Drop to open");
  });

  it("isolates the folder name in Arabic as it does a file name", () => {
    expect(dragHeading(["/a/Reports"], makeTranslator("ar"), "folder")).toBe("أفلِت لفتح المجلد \u2068\u2068Reports\u2069\u2069");
  });

  it("shows a bidirectional control in a name as written", () => {
    expect(dragHeading(["/a/invoice\u202Evsc.pdf"], en)).toBe("Drop to open invoice<U+202E>vsc.pdf");
  });
});

describe("asking whether one dragged path is a folder", () => {
  type Pending = { paths: string[]; resolve: (kinds: (PathKind | null)[]) => void; reject: () => void };
  const setup = () => {
    const pending: Pending[] = [];
    const answers: [string[], PathKind | null][] = [];
    const drag = askDragKind(
      (paths) => new Promise((resolve, reject) => pending.push({ paths, resolve, reject: () => reject(new Error("x")) })),
      (paths, kind) => answers.push([paths, kind]),
    );
    return { pending, answers, drag };
  };

  it("asks for exactly one path and passes the answer on", async () => {
    const { pending, answers, drag } = setup();
    const paths = ["/home/a/Reports"];
    drag(paths);
    expect(pending.map((p) => p.paths)).toEqual([paths]);
    pending[0].resolve(["folder"]);
    await Promise.resolve();
    expect(answers).toEqual([[paths, "folder"]]);
  });

  it("does not ask for several paths or none", () => {
    const { pending, drag } = setup();
    drag(["/a/one.csv", "/a/two.csv"]);
    drag([]);
    expect(pending).toEqual([]);
  });

  it("drops a late answer for an earlier drag", async () => {
    const { pending, answers, drag } = setup();
    drag(["/home/a/Reports"]);
    const second = ["/home/a/orders.csv"];
    drag(second);
    pending[0].resolve(["folder"]);
    pending[1].resolve(["file"]);
    await Promise.resolve();
    await Promise.resolve();
    expect(answers).toEqual([[second, "file"]]);
  });

  it("drops an answer that arrives after the drag left", async () => {
    const { pending, answers, drag } = setup();
    drag(["/home/a/Reports"]);
    drag([]);
    pending[0].resolve(["folder"]);
    await Promise.resolve();
    expect(answers).toEqual([]);
  });

  it("keeps the file heading when the host cannot answer", async () => {
    const { pending, answers, drag } = setup();
    drag(["/home/a/Reports"]);
    pending[0].reject();
    await Promise.resolve();
    await Promise.resolve();
    expect(answers).toEqual([]);
  });
});
