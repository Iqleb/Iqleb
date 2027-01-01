import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { makeTranslator } from "../../i18n";
import { ConvertingFace } from "./ActionBar";

afterEach(cleanup);

const t = makeTranslator("en");

function show(cancelRequested: boolean) {
  const onCancel = vi.fn();
  render(
    <ConvertingFace
      operationId="op"
      percent={10}
      stageKey="rows"
      title="Converting"
      progressName="Converting a.csv"
      detail={null}
      note="note"
      cancelRequested={cancelRequested}
      onCancel={onCancel}
    />,
  );
  return onCancel;
}

describe("Cancel while cancelling", () => {
  it("stays focusable and ignores clicks, announcing itself as disabled", () => {
    const onCancel = show(true);
    const button = screen.getByRole("button", { name: t("cancelling") }) as HTMLButtonElement;
    expect(button.disabled).toBe(false);
    expect(button.getAttribute("aria-disabled")).toBe("true");
    button.focus();
    fireEvent.click(button);
    expect(onCancel).not.toHaveBeenCalled();
    expect(document.activeElement).toBe(button);
  });

  it("is not aria-disabled before cancellation and reports the click", () => {
    const onCancel = show(false);
    const button = screen.getByRole("button", { name: t("cancel") });
    expect(button.hasAttribute("aria-disabled")).toBe(false);
    fireEvent.click(button);
    expect(onCancel).toHaveBeenCalledTimes(1);
  });
});
