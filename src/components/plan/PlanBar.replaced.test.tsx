import { cleanup, render } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => Promise.resolve(null) }));

import type { BatchFileOutcome } from "../../ipc.generated";
import type { Lang } from "../../i18n";
import { folderPlan, ok, ready, running } from "../../testing/folderPlan";
import { Stage } from "../../testing/stagePanels";
import { planItems } from "./model";

afterEach(cleanup);

function proof(replaced: number, lang: Lang = "en") {
  const results = planItems(ready()).map((item, index) => ({ ...ok(item.input), ...(index < replaced ? { replaced: true } : {}) }) as BatchFileOutcome);
  render(<Stage lang={lang}>{folderPlan(running(ready(), results, true))}</Stage>);
  return [...document.querySelectorAll(".bar__proof > span")].map((part) => part.textContent);
}

it("says after the files written how many older files the run replaced", () => {
  expect(proof(3).slice(0, 2)).toEqual(["5 files written", "3 older files replaced"]);
  cleanup();
  expect(proof(1).slice(0, 2)).toEqual(["5 files written", "1 older file replaced"]);
});

it("says nothing about older files when the run replaced none", () => {
  expect(proof(0).join(" ")).not.toContain("older");
});

it.each([
  ["ar", 1, "استُبدل ملف قديم واحد"],
  ["ar", 2, "استُبدل ملفان قديمان"],
  ["ar", 4, "استُبدلت 4 ملفات قديمة"],
  ["es", 3, "3 archivos anteriores reemplazados"],
  ["fr", 3, "3 anciens fichiers remplacés"],
] as const)("counts them in %s for %i", (lang, replaced, said) => {
  expect(proof(replaced, lang)[1]).toBe(said);
});
