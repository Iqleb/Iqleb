import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => new Promise(() => {}) }));

import { inspection } from "../../testing/inspection";
import { LivePanel, openAllSettings, ready, settingRows } from "../../testing/settingsTab";
import { PHASES, Stage, filePanel } from "../../testing/stagePanels";

afterEach(cleanup);

const prose = { format: "plaintext", family: "document", textReading: null } as const;

describe("FilePanel for a UTF-8 plain-text document", () => {
  it("offers the separator, the encoding and the fixed widths, which can turn it into a table", () => {
    render(<LivePanel phase={ready(prose, "/d/letter.txt")} target="docx" />);
    openAllSettings();

    expect(settingRows().map((row) => row.dataset.setting).sort()).toEqual(["encoding", "fixedWidths", "ifExists", "saveTo", "separator"]);
  });

  it("names the target instead of a zero row count while it converts", () => {
    const phase = { ...PHASES.converting, path: "/d/letter.txt", info: inspection(prose) };
    const { container } = render(<Stage>{filePanel(phase, {}, { target: "docx" })}</Stage>);

    expect(screen.getByText(/^Converting to/)).toBeTruthy();
    expect(container.textContent).not.toMatch(/\brows?\b/i);
  });
});
