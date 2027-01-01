import { cleanup } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { makeTranslator } from "../../i18n";
import { formatNumber } from "../../numbers";
import { formatBytes } from "../../state";
import { inspection } from "../../testing/inspection";
import { zip } from "../../testing/stageFixtures";
import { captionItems, gridColumns, gridRows, showPreview } from "../../testing/stagePreview";

afterEach(cleanup);

const t = makeTranslator("en");
const archive = (over: Parameters<typeof zip>[0] = {}) => inspection({ format: "zip", family: "archive", archive: zip(over) });
const OVERRIDE = "invoice\u202Evsc.pdf";
const ESCAPED = "invoice<U+202E>vsc.pdf";

describe("archive entry list", () => {
  it("shows one row per top-level folder with the files and declared size the inspection holds", () => {
    const info = archive();
    showPreview(info);
    expect(gridColumns()).toEqual(["Name", "Files", "Declared size"]);
    expect(gridRows()).toEqual(
      info.archive!.topLevelEntries!.map((entry) => [`${entry.name}/`, formatNumber("en", entry.files), formatBytes(entry.bytes, "en")]),
    );
    expect(gridRows()).toHaveLength(4);
    expect(document.querySelector("tfoot")).toBeNull();
    expect(captionItems()).toEqual(["Read from the archive’s list of entries: nothing is unpacked to look"]);
  });

  it("ends a folder name in one slash and leaves a file name as it is", () => {
    showPreview(
      archive({
        topLevelEntries: [
          { name: "docs/", directory: true, files: 2, bytes: 10 },
          { name: "README.md", directory: false, files: 1, bytes: 10 },
        ],
      }),
    );
    expect(gridRows().map((row) => row[0])).toEqual(["docs/", "README.md"]);
  });

  it("adds a last line when the list is cut short", () => {
    showPreview(archive({ topLevelTruncated: true }));
    expect(document.querySelector("tfoot")!.textContent).toBe(t("archiveMoreEntries"));
    expect(gridRows()).toHaveLength(4);
  });

  it("draws no grid and no caption when the inspection holds no entry list", () => {
    const { container } = showPreview(archive({ topLevelEntries: undefined }));
    expect(container.querySelector("table")).toBeNull();
    expect(container.innerHTML).toBe("");
  });

  it("renders a name with right-to-left and control characters as inert text", () => {
    showPreview(
      archive({
        topLevelEntries: [
          { name: OVERRIDE, directory: false, files: 1, bytes: 10 },
          { name: "<img src=x onerror=alert(1)>", directory: false, files: 1, bytes: 10 },
          { name: "تقارير", directory: true, files: 3, bytes: 10 },
        ],
      }),
    );
    const names = [...document.querySelectorAll("tbody td:nth-child(2) > *")];
    expect(names.map((name) => name.textContent)).toEqual([ESCAPED, "<img src=x onerror=alert(1)>", "تقارير/"]);
    expect(names.every((name) => name.getAttribute("dir") === "auto" && name.classList.contains("factlist__text"))).toBe(true);
    expect(document.querySelector("tbody img")).toBeNull();
    expect(document.body.textContent).not.toContain("\u202E");
  });
});
