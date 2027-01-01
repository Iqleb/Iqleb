import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => Promise.resolve([null]) }));

import { makeTranslator } from "../../i18n";
import { historyEntry } from "../../testing/sessionFixtures";
import { Stage } from "../../testing/stagePanels";
import { PastPanel } from "./PastPanel";

afterEach(cleanup);

it.each([
  ["en", "/data/clients/northern-region/quarterly-reports/2026/signed-and-sent"],
  ["ar", "C:\\Users\\dana\\Documents\\Clients\\Northern region\\Quarterly reports\\2026"],
] as const)("names the whole folder a result is gone from, in %s", async (lang, folder) => {
  const separator = folder.includes("\\") ? "\\" : "/";
  render(
    <Stage lang={lang}>
      <PastPanel entry={historyEntry({ outputs: [`${folder}${separator}orders.parquet`] })} now={6000} onReset={vi.fn()} onError={vi.fn()} />
    </Stage>,
  );
  expect((await screen.findByRole("status")).textContent).toBe(makeTranslator(lang)("pastMissing", { folder }));
});
