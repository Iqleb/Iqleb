import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { makeTranslator } from "../../i18n";
import type { LogLine } from "../../terminalLog";
import { Terminal } from "./Terminal";

const t = makeTranslator("en");

const LINES = [
  { id: 1, kind: "command", text: "iqleb convert a.csv --to json", sentence: "", at: 0 },
  { id: 2, kind: "command", text: "iqleb convert b.csv --to json", sentence: "", at: 0 },
  { id: 3, kind: "result", input: "a.csv", output: "a.json", outputPath: "/d/a.json", bytes: 1, durationMs: 1, verified: false },
] as unknown as LogLine[];

afterEach(cleanup);

describe("terminal line buttons", () => {
  const show = () => {
    render(<Terminal lines={LINES} onHide={vi.fn()} onError={vi.fn()} />);
  };

  it("says which command each copy button copies", () => {
    show();
    const said = screen
      .getAllByRole("button", { name: t("terminalCopy") })
      .map((button) => document.getElementById(button.getAttribute("aria-describedby") ?? "")?.textContent);
    expect(said).toEqual(["› iqleb convert a.csv --to json", "› iqleb convert b.csv --to json"]);
  });

  it("says that the written file's button shows it in its folder", () => {
    show();
    expect(screen.getByRole("button", { name: "a.json" }).getAttribute("aria-description")).toBe(t("showInFolder"));
  });
});
