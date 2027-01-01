import { afterEach, describe, expect, it } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import { I18nContext } from "../../hooks/useI18n";
import { MESSAGES, makeTranslator, type Lang } from "../../i18n";
import type { TextReading } from "../../ipc.generated";
import { NO_DIALECT } from "../../state";
import { TextOptions } from "./TextOptions";

afterEach(cleanup);
const DETECTED: TextReading = {
  delimiter: ";",
  delimiterSource: "detected",
  encoding: "Windows-1252",
  encodingSource: "detected",
};

function show(reading: TextReading | null, lang: Lang = "en") {
  return render(
    <I18nContext.Provider value={makeTranslator(lang)}>
      <TextOptions dialect={NO_DIALECT} apply={() => {}} reading={reading} />
    </I18nContext.Provider>,
  );
}

describe("TextOptions reading", () => {
  it("names the delimiter and encoding in use and where each came from", () => {
    show(DETECTED);

    expect(screen.getByText("In use: semicolons (detected)")).toBeTruthy();
    expect(screen.getByText("In use: Windows-1252 (detected)")).toBeTruthy();
  });

  it.each([
    ["chosen", "chosen by you"],
    ["declared", "declared by the file"],
    ["default", "the default"],
  ] as const)("words a %s source", (source, words) => {
    show({ ...DETECTED, delimiterSource: source, encodingSource: source });

    expect(screen.getByText(`In use: semicolons (${words})`)).toBeTruthy();
    expect(screen.getByText(`In use: Windows-1252 (${words})`)).toBeTruthy();
  });

  it("quotes a delimiter that has no name", () => {
    show({ ...DETECTED, delimiter: "~" });

    expect(screen.getByText("In use: “~” (detected)")).toBeTruthy();
  });

  it("names only the encoding when a fixed-width layout leaves no delimiter", () => {
    show({ ...DETECTED, delimiter: null });

    expect(screen.queryByText(/semicolons/)).toBeNull();
  });

  it("shows nothing extra before the file is read", () => {
    show(null);

    expect(screen.queryByText(/In use/)).toBeNull();
  });

  it("isolates the Latin name inside the Arabic sentence so it lays out right to left", () => {
    show(DETECTED, "ar");

    expect(MESSAGES.ar.textInUse).toContain("⁦{name}⁩");
    expect(screen.getByText("المستخدم: ⁦Windows-1252⁩ (\u2068مكتشف تلقائيًا\u2069)")).toBeTruthy();
  });
});
