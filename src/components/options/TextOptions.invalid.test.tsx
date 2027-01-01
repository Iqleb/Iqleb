import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { makeTranslator } from "../../i18n";
import { NO_DIALECT } from "../../state";
import { TextOptions } from "./TextOptions";

afterEach(cleanup);

const t = makeTranslator("en");
const FIELDS = ["delimiter", "quote", "escape", "comment"] as const;

function renderOptions(invalidField?: (typeof FIELDS)[number]) {
  render(
    <>
      <p id="err">Invalid delimiter</p>
      <TextOptions dialect={NO_DIALECT} apply={vi.fn()} invalidField={invalidField} errorId="err" />
    </>,
  );
}

describe("TextOptions rejected field", () => {
  it.each(FIELDS)("marks only the rejected %s field invalid and ties it to the error", (field) => {
    renderOptions(field);
    for (const other of FIELDS) {
      const input = screen.getByLabelText(t(other));
      if (other === field) {
        expect(input.getAttribute("aria-invalid")).toBe("true");
        const ids = input.getAttribute("aria-describedby")!.split(" ");
        expect(ids).toHaveLength(2);
        expect(ids).toContain("err");
        const hint = document.getElementById(ids.find((id) => id !== "err")!);
        expect(hint?.textContent).toBe(t(`${other}Hint`));
      } else {
        expect(input.hasAttribute("aria-invalid")).toBe(false);
        expect(input.getAttribute("aria-describedby")).not.toContain("err");
      }
    }
  });

  it("marks nothing invalid when no field was rejected", () => {
    renderOptions();
    for (const field of FIELDS) {
      const input = screen.getByLabelText(t(field));
      expect(input.hasAttribute("aria-invalid")).toBe(false);
      expect(input.getAttribute("aria-describedby")).not.toContain("err");
    }
  });
});
