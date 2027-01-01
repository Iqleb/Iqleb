import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => new Promise(() => {}) }));
vi.mock("@tauri-apps/api/app", () => ({ getVersion: () => Promise.resolve("0.1.0") }));
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    setTitle: () => Promise.resolve(),
    isMaximized: () => Promise.resolve(false),
    onResized: () => Promise.resolve(() => {}),
  }),
}));

import { LivePanel, inspector, openAllSettings, ready, settingRows } from "../../testing/settingsTab";

afterEach(cleanup);

const LABEL = "Read the tables on the page";
const page = ready({ format: "html", family: "document" }, "/d/page.html");
const tables = ready({ format: "htmltables", sheetNames: ["table-1", "table-2"] }, "/d/page.html");
const choice = () => within(inspector()!).getByRole<HTMLInputElement>("checkbox", { name: new RegExp(`^${LABEL}`) });

describe("FilePanel for an HTML page", () => {
  it("offers its tables, off at first", () => {
    const onHtmlTables = vi.fn();
    render(<LivePanel phase={page} target="docx" over={{ onHtmlTables }} />);
    openAllSettings();

    expect(choice().checked).toBe(false);
    fireEvent.click(choice());
    expect(onHtmlTables).toHaveBeenCalledWith(true);
  });

  it("offers a choice of table once they are read, and the way back", () => {
    const onHtmlTables = vi.fn();
    render(<LivePanel phase={tables} target="csv" over={{ onHtmlTables }} />);
    openAllSettings();

    const picker = screen.getAllByRole("combobox", { name: "Table" })[0];
    expect(within(picker).getAllByRole("option").map((option) => option.textContent)).toEqual(["table-1", "table-2", "All tables"]);
    expect(choice().checked).toBe(true);
    fireEvent.click(choice());
    expect(onHtmlTables).toHaveBeenCalledWith(false);
  });

  it("goes back to the document when every setting is put back", () => {
    const onHtmlTables = vi.fn();
    render(<LivePanel phase={{ ...tables, sheet: "table-2" }} target="csv" over={{ onHtmlTables }} />);
    openAllSettings();
    fireEvent.click(screen.getByRole("button", { name: "Reset all" }));
    expect(onHtmlTables).toHaveBeenCalledExactlyOnceWith(false);
  });

  it("does not offer the choice for another document", () => {
    render(<LivePanel phase={ready({ format: "markdown", family: "document" }, "/d/page.md")} target="docx" over={{ onHtmlTables: vi.fn() }} />);
    openAllSettings();
    expect(settingRows().map((row) => row.dataset.setting)).not.toContain("htmlTables");
  });
});
