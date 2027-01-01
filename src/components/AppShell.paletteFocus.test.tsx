import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterAll, afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { I18nContext } from "../hooks/useI18n";
import { makeTranslator } from "../i18n";
import type { Phase } from "../state";
import { settingsControl } from "../testing/settingsControl";
import { AppShell } from "./AppShell";

const appWindow = vi.hoisted(() => ({
  setTitle: vi.fn(() => Promise.resolve()),
  isMaximized: vi.fn(() => Promise.resolve(false)),
  onResized: vi.fn(() => Promise.resolve(() => {})),
}));

vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => appWindow }));

const t = makeTranslator("en");
const focus = HTMLElement.prototype.focus;
const showModal = HTMLDialogElement.prototype.showModal;

beforeAll(() => {
  HTMLDialogElement.prototype.showModal = function open(this: HTMLDialogElement) {
    this.setAttribute("open", "");
  };
  HTMLElement.prototype.focus = function focusUnlessInert(this: HTMLElement, options?: FocusOptions) {
    const modal = document.querySelector("dialog[open]");
    if (modal && !modal.contains(this)) return;
    focus.call(this, options);
  };
});

afterAll(() => {
  HTMLElement.prototype.focus = focus;
  HTMLDialogElement.prototype.showModal = showModal;
});

afterEach(cleanup);

function renderShell(onNew = vi.fn()) {
  render(
    <I18nContext.Provider value={t}>
      <AppShell
        phase={{ name: "ready", path: "/data/orders.csv" } as Phase}
        dragging={false}
        target="parquet"
        settings={settingsControl()}
        onOpen={vi.fn()}
        onOpenFolder={vi.fn()}
        onNew={onNew}
      >
        <button type="button">In the stage</button>
      </AppShell>
    </I18nContext.Provider>,
  );
  const stage = screen.getByRole("button", { name: "In the stage" });
  stage.focus();
  fireEvent.keyDown(window, { key: "k", code: "KeyK", ctrlKey: true });
  return stage;
}

const input = () => screen.getByRole("combobox") as HTMLInputElement;
const dialog = () => screen.getByRole("dialog", { name: t("search") });

describe("focus after the search closes, with the page behind a modal dialog inert", () => {
  it("is in the search while it is open and cannot leave it", () => {
    const stage = renderShell();
    expect(document.activeElement).toBe(input());
    stage.focus();
    expect(document.activeElement).toBe(input());
  });

  it("returns to where it was on Esc", () => {
    const stage = renderShell();
    fireEvent.keyDown(input(), { key: "Escape", code: "Escape" });
    expect(document.activeElement).toBe(stage);
  });

  it.each([
    [".topbar__search", ".topbar__search-icon"],
    [".topbar__search-icon", ".topbar__search"],
  ])("goes from %s to %s when the window changed its width while the search was open", (before, after) => {
    renderShell();
    fireEvent.keyDown(input(), { key: "Escape", code: "Escape" });
    HTMLElement.prototype.checkVisibility = function drawn(this: HTMLElement) {
      return getComputedStyle(this).display !== "none";
    };
    const drawn = document.head.appendChild(document.createElement("style"));
    drawn.textContent = `${after} { display: none; }`;
    const button = document.querySelector<HTMLElement>(before)!;
    button.focus();
    fireEvent.click(button);
    expect(document.activeElement).toBe(input());
    drawn.textContent = `${before} { display: none; }`;
    fireEvent.keyDown(input(), { key: "Escape", code: "Escape" });
    expect(document.activeElement).toBe(document.querySelector(after));
    drawn.remove();
    Reflect.deleteProperty(HTMLElement.prototype, "checkVisibility");
  });

  it("returns to where it was on a click outside the search", () => {
    const stage = renderShell();
    fireEvent.click(dialog());
    expect(document.activeElement).toBe(stage);
  });

  it("returns to where it was after a command that opens nothing", () => {
    const onNew = vi.fn();
    const stage = renderShell(onNew);
    fireEvent.change(input(), { target: { value: t("newConversion") } });
    fireEvent.keyDown(input(), { key: "Enter", code: "Enter" });
    expect(onNew).toHaveBeenCalledOnce();
    expect(document.activeElement).toBe(stage);
  });

  it("returns without its ring after a choice with the pointer, and with it after one with the keyboard", () => {
    const query = { target: { value: t("newConversion") } };
    const stage = renderShell();
    fireEvent.change(input(), query);
    const option = screen.getAllByRole("option")[0];
    fireEvent.pointerDown(option);
    fireEvent.click(option);
    expect(document.activeElement).toBe(stage);
    expect(stage.hasAttribute("data-quiet-focus")).toBe(true);
    fireEvent.keyDown(stage, { key: "k", code: "KeyK", ctrlKey: true });
    fireEvent.change(input(), query);
    fireEvent.keyDown(input(), { key: "Enter", code: "Enter" });
    expect(document.activeElement).toBe(stage);
    expect(stage.hasAttribute("data-quiet-focus")).toBe(false);
  });

  it("goes nowhere and leaves the page no tab stop when nothing had it", () => {
    renderShell().blur();
    fireEvent.keyDown(input(), { key: "Escape", code: "Escape" });
    (document.activeElement as HTMLElement).blur();
    fireEvent.keyDown(window, { key: "k", code: "KeyK", ctrlKey: true });
    fireEvent.keyDown(input(), { key: "Escape", code: "Escape" });
    expect(document.activeElement).toBe(document.body);
    expect(document.body.hasAttribute("tabindex")).toBe(false);
  });

  it("moves into the panel a command opens", () => {
    renderShell();
    fireEvent.change(input(), { target: { value: t("settingsKeyboard") } });
    fireEvent.keyDown(input(), { key: "Enter", code: "Enter" });
    const panel = screen.getByRole("complementary", { name: t("settingsPage", { page: t("settingsKeyboard") }) });
    expect(panel.contains(document.activeElement)).toBe(true);
  });
});
