import { cleanup, render } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => Promise.resolve() }));

import { I18nContext } from "../../hooks/useI18n";
import { makeTranslator, type Lang } from "../../i18n";
import { DoneFace } from "./ActionBar";

afterEach(cleanup);

function show(replaced: boolean | undefined, lang: Lang = "en") {
  render(
    <I18nContext.Provider value={makeTranslator(lang)}>
      <DoneFace title="Converted to Parquet" outputPath="/d/orders.parquet" proof={{ replaced, to: "parquet" }} onReset={vi.fn()} onError={vi.fn()} />
    </I18nContext.Provider>,
  );
  return [...document.querySelectorAll(".bar__proof > span")].map((part) => part.textContent);
}

describe("done face, replaced", () => {
  it("says below the folder that the older file was replaced, so the folder stays in view", () => {
    expect(show(true)).toEqual(["The older file was replaced", "the original is unchanged"]);
    expect(document.querySelector(".bar__res > span")!.textContent).toBe("Saved in /d");
  });

  it.each([false, undefined])("says nothing about an older file when none was replaced (%s)", (replaced) => {
    expect(show(replaced)).toEqual(["The original is unchanged"]);
  });

  it.each([
    ["ar", "استُبدل الملف الأقدم"],
    ["es", "Se reemplazó el archivo anterior"],
    ["fr", "L’ancien fichier a été remplacé"],
  ] as const)("is written in %s", (lang, said) => {
    expect(show(true, lang)[0]).toBe(said);
  });
});
