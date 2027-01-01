import { describe, expect, it } from "vitest";
import { diagnosticMessages, foundMessages } from "./messages";
import { makeTranslator } from "./i18n";
import type { Diagnostic, NoteDetail, NoteKind } from "./ipc.generated";

const t = makeTranslator("en");

const note = (kind: NoteKind): NoteDetail => ({ kind, key: null, columns: ["a", "b"], count: 1 });

describe("details that list names", () => {
  it.each<[NoteKind, string]>([
    ["typeRecovery", "read-as-text"],
    ["emptyObjects", "empty-objects"],
    ["pdfTablesDetected", "pdf-tables-detected"],
    ["audioTagsDropped", "audio-tags-dropped"],
    ["typeNormalized", "type-normalized"],
    ["valueDetailLost", "value-detail-lost"],
  ])("marks the %s list as names", (kind, id) => {
    const message = foundMessages([note(kind)], t).find((found) => found.id === id);
    expect(message?.details).toEqual(["a", "b"]);
    expect(message?.detailsAreNames).toBe(true);
  });

  it("leaves diagnostic sentences unmarked", () => {
    const diagnostic: Diagnostic = {
      code: "unsupported-content",
      severity: "warning",
      location: { packagePart: null, page: 2, slide: null, object: null },
      construct: "table",
      action: "omitted",
      fidelityImpact: "partial-content",
      message: "Borders dropped.",
    };
    const [message] = diagnosticMessages([diagnostic], t);
    expect(message.details).toHaveLength(1);
    expect(message.detailsAreNames).toBeUndefined();
  });
});
