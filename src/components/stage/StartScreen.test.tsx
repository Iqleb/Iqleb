import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { I18nContext } from "../../hooks/useI18n";
import { makeTranslator, type Lang } from "../../i18n";
import { setPlatform } from "../../platform";
import { StartScreen } from "./StartScreen";

afterEach(cleanup);

function renderStart(lang: Lang, heading: string | null = null) {
  const props = { onOpen: vi.fn(), onOpenFolder: vi.fn(), onFormats: vi.fn() };
  setPlatform("windows");
  render(
    <I18nContext.Provider value={makeTranslator(lang)}>
      <StartScreen heading={heading} {...props} />
    </I18nContext.Provider>,
  );
  return props;
}

describe("StartScreen", () => {
  it("names the region by its heading and says where results go", () => {
    renderStart("en");
    expect(screen.getByRole("region", { name: "Drop files or a folder" })).toBeTruthy();
    expect(screen.getByRole("heading", { level: 2, name: "Drop files or a folder" })).toBeTruthy();
    expect(
      screen.getByText(
        "Check what was found, then convert. By default, each result is saved next to its original, which never changes.",
      ),
    ).toBeTruthy();
  });

  it("opens files, a folder and the supported formats", () => {
    const props = renderStart("en");
    fireEvent.click(screen.getByRole("button", { name: "Open files" }));
    expect(props.onOpen).toHaveBeenCalledOnce();
    fireEvent.click(screen.getByRole("button", { name: "Open a folder" }));
    expect(props.onOpenFolder).toHaveBeenCalledOnce();
    const formats = screen.getByRole("button", { name: "Supported formats" });
    expect(formats.getAttribute("aria-description")).toBe("Every format Iqleb reads and writes, in Help");
    fireEvent.click(formats);
    expect(props.onFormats).toHaveBeenCalledWith(formats);
  });

  it("carries the registered shortcuts without printing them", () => {
    renderStart("en");
    const open = screen.getByRole("button", { name: "Open files" });
    const folder = screen.getByRole("button", { name: "Open a folder" });
    expect(open.getAttribute("aria-keyshortcuts")).toBe("Control+O");
    expect(folder.getAttribute("aria-keyshortcuts")).toBe("Control+Shift+O");
    expect(open.getAttribute("data-focus")).toBe("start");
    expect(document.body.textContent).not.toMatch(/Ctrl|Control/);
  });

  it("changes only the heading while a file is over the window", () => {
    renderStart("en", "Drop to open orders.csv");
    expect(screen.getByRole("heading", { level: 2 }).textContent).toBe("Drop to open orders.csv");
    expect(screen.getByRole("region").hasAttribute("data-dragging")).toBe(true);
    expect(screen.getByRole("button", { name: "Open files" })).toBeTruthy();
  });

  it("reads in Arabic", () => {
    renderStart("ar");
    expect(screen.getByRole("heading", { level: 2 }).textContent).toBe("أفلِت ملفات أو مجلدًا");
    expect(screen.getByRole("button", { name: "فتح ملفات" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "فتح مجلد" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "الصيغ المدعومة" })).toBeTruthy();
  });
});
