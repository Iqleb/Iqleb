import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { I18nContext } from "../../hooks/useI18n";
import { makeTranslator, type Lang } from "../../i18n";
import { ProofRow, type Proof } from "./ProofRow";
import { CODES } from "../../testing/locales";

afterEach(cleanup);

function show(proof: Proof, lang: Lang = "en") {
  render(
    <I18nContext.Provider value={makeTranslator(lang)}>
      <ProofRow proof={proof} />
    </I18nContext.Provider>,
  );
  return [...document.querySelectorAll(".bar__proof > span")].map((span) => span.textContent);
}

const openList = () => {
  fireEvent.click(screen.getByRole("button", { expanded: false }));
  return within(screen.getByRole("list", { name: "What the check covers" }))
    .getAllByRole("listitem")
    .map((item) => [...item.querySelectorAll("b, span:not(.icon)")].map((part) => part.textContent));
};

describe("proof row", () => {
  it("states the rows, the claim and the untouched original for a counted table", () => {
    expect(show({ written: "All 1,200 rows written", problems: 0, level: "counts", to: "parquet" })).toEqual([
      "All 1,200 rows written",
      "rows and columns checked by reading the file back",
      "the original is unchanged",
    ]);
    expect(document.querySelector(".bar__proof")?.getAttribute("data-proof")).toBe("counts");
  });

  it("counts what there is to look at", () => {
    expect(show({ written: "All 3 rows written", problems: 2, level: "counts", to: "csv" })[1]).toBe("2 to look at");
  });

  it.each(CODES)("says nothing about problems when there is nothing to look at, in %s", (lang) => {
    expect(show({ written: "W", problems: 0, level: null, to: "pdf" }, lang)).toEqual(["W", makeTranslator(lang)("proofOriginal")]);
  });

  it("makes no claim on a route that is not checked", () => {
    expect(show({ written: "The file was written", problems: 0, level: null, to: "pdf" })).toEqual([
      "The file was written",
      "the original is unchanged",
    ]);
    expect(screen.queryByRole("button")).toBeNull();
    expect(document.querySelector(".bar__proof")?.getAttribute("data-proof")).toBe("none");
  });

  it.each([
    ["sample-exact", "png", "every pixel checked by reading the file back"],
    ["structural", "jpg", "size checked by reading the file back"],
    ["structural", "docx", "text and tables checked by reading the file back"],
    ["structural", "markdown", "text and structure checked by reading the file back"],
    ["values", "csv", "every value checked by reading the file back"],
  ] as const)("names the %s check of a %s result", (level, to, claim) => {
    expect(show({ written: "The file was written", level, to })).toEqual([
      "The file was written",
      claim,
      "the original is unchanged",
    ]);
  });

  it("opens the list of what the check covers from the claim and closes it again", () => {
    show({ written: "All 2 rows written", problems: 0, level: "counts", to: "parquet" });
    expect(screen.queryByRole("list")).toBeNull();
    const claim = screen.getByRole("button", { name: "rows and columns checked by reading the file back" });
    expect(claim.hasAttribute("aria-controls")).toBe(false);

    expect(openList()).toEqual([
      ["The new file opens", "Read back from the folder after it was saved."],
      ["The row count matches", "Against the rows Iqleb read from the original."],
      ["The column count matches", "Against the columns Iqleb read from the original."],
      ["Not checked", "The values in the cells."],
    ]);
    expect(claim.getAttribute("aria-expanded")).toBe("true");
    expect(claim.getAttribute("aria-controls")).toBe(screen.getByRole("list").id);

    fireEvent.click(claim);
    expect(screen.queryByRole("list")).toBeNull();
    expect(claim.hasAttribute("aria-controls")).toBe(false);
  });

  it("leaves the first span out when nothing was counted", () => {
    expect(show({ problems: 0, level: null, to: "pdf" })).toEqual(["The original is unchanged"]);
    expect(document.querySelector("[data-written]")).toBeNull();
  });

  it.each([
    ["en", ["Size checked by reading the file back", "the older file was replaced", "the original is unchanged"], "The older file was replaced", "The original is unchanged"],
    ["es", ["Tamaño comprobado al releer el archivo", "se reemplazó el archivo anterior", "el original no ha cambiado"], "Se reemplazó el archivo anterior", "El original no ha cambiado"],
    ["fr", ["Taille vérifiée en relisant le fichier", "l’ancien fichier a été remplacé", "l’original est inchangé"], "L’ancien fichier a été remplacé", "L’original est inchangé"],
  ] as const)("starts with a capital letter whatever comes first, in %s", (lang, checked, replaced, original) => {
    expect(show({ level: "structural", to: "jpg", replaced: true }, lang)).toEqual(checked);
    cleanup();
    expect(show({ level: null, to: "pdf", replaced: true }, lang)[0]).toBe(replaced);
    cleanup();
    expect(show({ level: null, to: "pdf" }, lang)).toEqual([original]);
  });

  it("lists what a pixel-exact picture check covers", () => {
    show({ level: "sample-exact", to: "png" });
    expect(openList()).toEqual([
      ["The new file opens", "Opened again before it was saved."],
      ["The size matches", "Width and height, in pixels."],
      ["Every pixel matches", "Transparency included."],
      ["The colour profile matches", "Where the format keeps one."],
      ["Not checked", "Details stored beside the picture, such as the camera and the date."],
    ]);
  });

  it("says what a document check leaves out", () => {
    show({ written: "All 12 pages written", level: "structural", to: "docx" });
    expect(openList()).toEqual([
      ["The new file opens", "Every part and picture, opened again before it was saved."],
      ["The text matches, in order", "Each paragraph, against what Iqleb read from the original."],
      ["The counts match", "Tables, cells, pictures and links."],
      ["Not checked", "Layout, styles and fonts."],
    ]);
  });

  it("says a lossy picture's pixels are not compared", () => {
    show({ written: "The file was written", level: "structural", to: "jpg" });
    expect(openList().at(-1)).toEqual(["Not checked", "The pixels; this format changes them by design."]);
  });

  it("speaks the app language", () => {
    expect(show({ written: "كُتب الملف", problems: 0, level: "counts", to: "parquet" }, "ar")).toEqual([
      "كُتب الملف",
      "فُحصت الصفوف والأعمدة بقراءة الملف من جديد",
      "الأصل لم يتغيّر",
    ]);
  });
});
