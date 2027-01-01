import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { I18nContext } from "../../hooks/useI18n";
import { makeTranslator, type Lang } from "../../i18n";
import type { Message } from "../../messages";
import { NoticesPopover } from "./NoticesPopover";

afterEach(cleanup);

const loss: Message = { id: "a", title: "Page 4 stays a picture", body: "Scanned: its text can’t be edited or searched.", tone: "loss" };
const note: Message = { id: "b", title: "Front matter left out", tone: "note", details: ["Page 1 · first", "Page 2 · second"] };
const once = (run: () => void): Message => ({ id: "beta:csv>parquet", title: "Beta route: check the result", tone: "note", once: true, action: { label: "Got it", run } });

function show(notices: Message[], lang: Lang = "en", onClose = () => {}) {
  return render(
    <I18nContext.Provider value={makeTranslator(lang)}>
      <div role="group">
        <button type="button" data-focus="file">
          Convert
        </button>
        <NoticesPopover notices={notices} onClose={onClose} />
      </div>
    </I18nContext.Provider>,
  );
}

describe("NoticesPopover", () => {
  it("is a dismissable dialog named by its count, with the heading and the count", () => {
    show([loss, note]);
    const dialog = screen.getByRole("dialog", { name: "Before you convert: 2 notices" });
    expect(dialog.hasAttribute("data-dismissable")).toBe(true);
    expect(within(dialog).getByRole("heading", { name: "Before you convert" })).toBeTruthy();
    expect(within(dialog).getByText("2 notices")).toBeTruthy();
    expect(document.activeElement).toBe(dialog);
  });

  it("is a Tab stop, so that the keyboard can come back and scroll notices without a button", () => {
    show([loss, note]);
    expect(screen.getByRole("dialog").tabIndex).toBe(0);
  });

  it("uses the singular for one notice", () => {
    show([note]);
    expect(screen.getByRole("dialog", { name: "Before you convert: 1 notice" })).toBeTruthy();
  });

  it("gives each row its title, detail and tone mark", () => {
    show([loss, note]);
    const [first, second] = within(screen.getByRole("dialog")).getAllByRole("listitem").filter((row) => row.hasAttribute("data-tone"));
    expect(first.dataset.tone).toBe("loss");
    expect(first.querySelector("b")?.textContent).toBe("Warning: Page 4 stays a picture");
    expect(first.querySelector(".icon--alert-triangle")).toBeTruthy();
    expect(first.textContent).toContain("Scanned: its text can’t be edited or searched.");
    expect(second.dataset.tone).toBe("note");
    expect(second.querySelector("b")?.textContent).toBe("Front matter left out");
    expect(second.querySelector(".icon--info-circle")).toBeTruthy();
    expect(Array.from(second.querySelectorAll("li"), (item) => item.textContent)).toEqual(["Page 1 · first", "Page 2 · second"]);
  });

  it("closes on Escape without letting the key travel further", () => {
    const onClose = vi.fn();
    const outer = vi.fn();
    show([loss], "en", onClose);
    window.addEventListener("keydown", outer);
    fireEvent.keyDown(screen.getByRole("dialog"), { key: "Escape" });
    window.removeEventListener("keydown", outer);
    expect(onClose).toHaveBeenCalledOnce();
    expect(outer).not.toHaveBeenCalled();
  });

  it("runs Got it on a once note and keeps focus in the dialog while notices remain", () => {
    const run = vi.fn();
    show([loss, once(run)]);
    const row = document.querySelector("[data-once]")!;
    fireEvent.click(within(row as HTMLElement).getByRole("button", { name: "Got it" }));
    expect(run).toHaveBeenCalledOnce();
    expect(document.activeElement).toBe(screen.getByRole("dialog"));
  });

  it("moves focus to Convert when Got it dismisses the last notice", () => {
    show([once(() => {})]);
    fireEvent.click(screen.getByRole("button", { name: "Got it" }));
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Convert" }));
  });

  it.each([
    ["ar", "قبل التحويل"],
    ["es", "Antes de convertir"],
    ["fr", "Avant de convertir"],
  ] as const)("is headed in %s", (lang, heading) => {
    show([loss, note], lang);
    expect(screen.getByRole("heading", { name: heading })).toBeTruthy();
    expect(screen.getByRole("dialog").getAttribute("aria-label")).toContain(heading);
  });
});
