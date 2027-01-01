import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it } from "vitest";
import { makeTranslator } from "../i18n";
import { folderPlan, handlers, ready } from "../testing/folderPlan";
import { InspectShell } from "../testing/inspectShell";

HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) {
  this.setAttribute("open", "");
};

const t = makeTranslator("en");

afterEach(cleanup);

it("offers the folder plan's Convert in the search, with its count, and presses it", () => {
  const on = handlers();
  render(<InspectShell phase={ready()}>{folderPlan(ready(), on)}</InspectShell>);
  const label = document.querySelector("button[data-plan-convert]")!.textContent!;
  expect(label).toBe(t("convertFiles", { count: 5 }));
  fireEvent.keyDown(window, { key: "k", code: "KeyK", ctrlKey: true });
  fireEvent.click(screen.getByRole("option", { name: label }));
  expect(on.onConvert).toHaveBeenCalledOnce();
});
