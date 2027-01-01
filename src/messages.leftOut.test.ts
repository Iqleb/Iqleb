import { describe, expect, it } from "vitest";
import { makeTranslator, type Lang } from "./i18n";
import type { NoteDetail, NoteKind } from "./ipc.generated";
import { batchRowMessages } from "./messages";
import { CHECKS, CODES } from "./testing/locales";

const said = (kind: NoteKind, lang: Lang, count = 3) => {
  const [message] = batchRowMessages([{ kind, key: null, columns: [], count } as NoteDetail], [], makeTranslator(lang));
  return message;
};

describe.each(CODES)("what a new file left out, in %s", (lang) => {
  const { mapItems, comicFiles } = CHECKS[lang].says;

  it("counts items of a map, a row without a location among them", () => {
    const [title, reason] = mapItems;
    expect(said("geodataDropped", lang)).toMatchObject({ title, body: expect.stringContaining(reason) });
  });

  it("calls the other files of a comic extra files, which cannot be read as pages left out", () => {
    expect([1, 3].map((count) => said("comicEntriesIgnored", lang, count).title)).toEqual(comicFiles);
  });
});

it("says in French that picture details were left out with the word every other notice uses", () => {
  expect(said("cameraDataNotCarried", "fr").title).toBe("Détails de l’image (EXIF) omis");
});
