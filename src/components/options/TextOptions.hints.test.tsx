import { afterEach, describe, expect, it } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { TextOptions } from "./TextOptions";
import { NO_DIALECT } from "../../state";
import { makeTranslator } from "../../i18n";

afterEach(cleanup);

const t = makeTranslator("en");
const FIELDS = [
  ["delimiter", "delimiterHint"],
  ["quote", "quoteHint"],
  ["escape", "escapeHint"],
  ["comment", "commentHint"],
] as const;

describe("TextOptions hints", () => {
  it("shows each hint as a help line linked to its field, not as a placeholder", () => {
    render(<TextOptions dialect={NO_DIALECT} apply={() => {}} />);
    for (const [label, hint] of FIELDS) {
      const input = screen.getByLabelText(t(label)) as HTMLInputElement;
      expect(input.placeholder).toBe("");
      expect(document.getElementById(input.getAttribute("aria-describedby") ?? "")?.textContent).toBe(t(hint));
    }
  });

  it("keeps the help line while the field has text", () => {
    render(<TextOptions dialect={NO_DIALECT} apply={() => {}} />);
    fireEvent.change(screen.getByLabelText(t("delimiter")), { target: { value: ";" } });
    expect(screen.getByText(t("delimiterHint"))).toBeTruthy();
  });
});
