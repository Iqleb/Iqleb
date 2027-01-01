import { cleanup } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { inspection } from "../../testing/inspection";
import { FAMILY_FIXTURES, collection } from "../../testing/stageFixtures";
import { gridColumns, showPreview } from "../../testing/stagePreview";

afterEach(cleanup);

const fonts = inspection({ format: "ttc", family: "font", font: collection() });
const marked = (row: Element) => [...row.children].slice(1).map((cell) => cell.hasAttribute("data-number"));

describe("the number columns of a short list", () => {
  it.each([
    ["the entries of an archive", FAMILY_FIXTURES.archive, ["Files", "Declared size"]],
    ["the fonts of a collection", fonts, ["Glyphs"]],
    ["the streams of a film", FAMILY_FIXTURES.video, ["Length"]],
    ["the stream of a sound", FAMILY_FIXTURES.audio, ["Sample rate", "Length"]],
    ["the times of a caption", FAMILY_FIXTURES.subtitle, []],
  ])("are marked in the heading and in every row for %s", (_list, info, numbers) => {
    showPreview(info);
    const expected = gridColumns().map((name) => (numbers as string[]).includes(name!));
    const rows = [...document.querySelectorAll("table.grid thead tr, table.grid tbody tr")];
    expect(rows.length).toBeGreaterThan(1);
    for (const row of rows) expect(marked(row)).toEqual(expected);
  });
});
