import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { makeTranslator } from "../../i18n";
import { UpdateCheck } from "./UpdateCheck";

HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) {
  this.open = true;
};

const t = makeTranslator("en");
const url = "https://example.test/releases";
const dialog = () => screen.queryByRole("dialog");
const press = (name: string) => act(async () => void fireEvent.click(screen.getByRole("button", { name })));
const trigger = () => screen.getByRole("button", { name: t("updateCheck") });

async function openDialog(onConfirm = vi.fn(() => Promise.resolve())) {
  const outside = vi.fn();
  render(
    <div onKeyDown={outside}>
      <UpdateCheck url={url} onConfirm={onConfirm} />
    </div>,
  );
  await press(t("updateCheck"));
  return { onConfirm, outside };
}

afterEach(cleanup);

describe("update check", () => {
  it("shows the exact address, described and unlinked, with Cancel focused", async () => {
    const { onConfirm } = await openDialog();
    const shown = screen.getByText(url);
    expect(shown.tagName).toBe("BDI");
    expect(shown.parentElement!.getAttribute("dir")).toBe("ltr");
    expect(document.querySelector("a")).toBeNull();
    expect(screen.getByRole("dialog", { name: t("updateCheck") }).getAttribute("aria-describedby")!.split(" ").map((id) => document.getElementById(id)!.textContent)).toEqual([t("updatePageSends"), url]);
    expect(document.activeElement).toBe(screen.getByRole("button", { name: t("cancel") }));
    expect(onConfirm).not.toHaveBeenCalled();
  });

  it("confirms once however often Open is pressed, then closes and returns focus", async () => {
    let done = () => {};
    const { onConfirm } = await openDialog(vi.fn(() => new Promise<void>((resolve) => (done = resolve))));
    await press(t("open"));
    await press(t("open"));
    await act(async () => done());
    expect(onConfirm).toHaveBeenCalledOnce();
    expect(dialog()).toBeNull();
    expect(document.activeElement).toBe(trigger());
  });

  it.each([
    ["Cancel", () => press(t("cancel"))],
    ["Escape", () => act(async () => void fireEvent.keyDown(screen.getByRole("dialog"), { key: "Escape" }))],
    ["the native close request", () => act(async () => void fireEvent(screen.getByRole("dialog"), new Event("cancel", { cancelable: true })))],
    ["a press beside", () => act(async () => void fireEvent.click(screen.getByRole("dialog")))],
  ])("closes on %s without confirming, keeps the key from what surrounds it and returns focus", async (_, leave) => {
    const { onConfirm, outside } = await openDialog();
    await leave();
    expect(dialog()).toBeNull();
    expect(onConfirm).not.toHaveBeenCalled();
    expect(outside).not.toHaveBeenCalled();
    expect(document.activeElement).toBe(trigger());
  });

  it("stays open and says to copy the address when no browser opens", async () => {
    const { onConfirm } = await openDialog(vi.fn(() => Promise.reject(new Error("no browser"))));
    await press(t("open"));
    expect(screen.getByRole("alert").textContent).toBe(t("updatePageFailed"));
    expect(screen.getByText(url)).toBeTruthy();
    await press(t("open"));
    expect(onConfirm).toHaveBeenCalledTimes(2);
  });
});
