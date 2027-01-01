import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import type { ReactElement } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => Promise.resolve(true) }));

import type { AppError } from "../../ipc.generated";
import { historyEntry } from "../../testing/sessionFixtures";
import { PHASES, Stage, filePanel } from "../../testing/stagePanels";
import { PastPanel } from "../stage/PastPanel";

const WAIT = "Wait for b.csv to finish";
const error = (kind: AppError["kind"], fields: Record<string, string> = {}): AppError => ({ kind, message: "", fields });
const DATE = error("excel-date-out-of-range", { path: "/d/orders.csv", column: "born", value: "1899-12-30" });

type Drawn = (run: () => void, waitFor?: string) => ReactElement;

const BUTTONS: [string, string, Drawn][] = [
  ["a file that failed", "Try again", (onConvert, waitFor) => filePanel(PHASES.failed, { error: error("write-failed") }, { onConvert, waitFor })],
  [
    "a file Excel cannot hold",
    "Read every column as text",
    (onConvertAsText, waitFor) => filePanel(PHASES.failed, { error: DATE }, { target: "xlsx", onConvertAsText, waitFor }),
  ],
  [
    "a file whose conversion was stopped",
    "Convert again",
    (onConvert, waitFor) => filePanel(PHASES.stopped, {}, { onConvert, waitFor }),
  ],
  ["a finished file", "Convert again", (onAgain, waitFor) => filePanel(PHASES.done, {}, { onAgain, waitFor })],
  [
    "a past conversion that failed",
    "Convert again",
    (onAgain, waitFor) => <PastPanel entry={historyEntry({ status: "failed" })} now={0} onReset={vi.fn()} onError={vi.fn()} onAgain={onAgain} waitFor={waitFor} />,
  ],
];

afterEach(cleanup);

describe("a button that would convert while another conversion runs", () => {
  it.each(BUTTONS)("waits and says for what: %s, %s", async (_, name, drawn) => {
    const run = vi.fn();
    render(<Stage>{drawn(run, WAIT)}</Stage>);
    const button = screen.getByRole("button", { name });
    expect(button.getAttribute("aria-disabled")).toBe("true");
    expect(button.getAttribute("aria-description")).toBe(WAIT);
    fireEvent.mouseEnter(button.closest(".tooltip-anchor")!);
    await waitFor(() => expect(document.querySelector(".tooltip")?.textContent).toBe(WAIT));
    fireEvent.click(button);
    expect(run).not.toHaveBeenCalled();
    cleanup();
    render(<Stage>{drawn(run)}</Stage>);
    const free = screen.getByRole("button", { name });
    expect(free.hasAttribute("aria-disabled")).toBe(false);
    expect(free.getAttribute("aria-description")).not.toBe(WAIT);
    fireEvent.click(free);
    expect(run).toHaveBeenCalledOnce();
  });
});
