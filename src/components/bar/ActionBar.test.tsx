import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn(() => Promise.resolve()));
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import { I18nContext } from "../../hooks/useI18n";
import { errorBody, makeTranslator } from "../../i18n";
import { COMMAND_OPEN_OUTPUT_PATH, COMMAND_REVEAL_OUTPUT_PATH } from "../../ipc.generated";
import { detectPlatform, setPlatform, type Platform } from "../../platform";
import { BarError, ConvertingFace, DoneFace, FailedFace, ReadyFace } from "./ActionBar";

const t = makeTranslator("en");
const show = (node: React.ReactNode) => render(<I18nContext.Provider value={t}>{node}</I18nContext.Provider>);

afterEach(() => {
  cleanup();
  invoke.mockClear();
  setPlatform(detectPlatform(navigator.userAgent));
});

const readyProps = {
  targets: [
    { value: "parquet", label: "Parquet" },
    { value: "csv", label: "CSV" },
  ],
  target: "parquet",
  setTarget: vi.fn(),
  estimate: "about 40 seconds",
  convertLabel: "Convert",
  onConvert: vi.fn(),
  blocked: false,
};

function converting(overrides: Partial<Parameters<typeof ConvertingFace>[0]> = {}) {
  const onCancel = vi.fn();
  show(
    <ConvertingFace
      operationId="op"
      percent={58}
      stageKey="rows"
      title="Converting to Parquet"
      progressName="Converting orders.csv"
      detail="Reading row 1,200"
      note="The Parquet file appears when it’s complete. Cancel leaves nothing behind."
      cancelRequested={false}
      onCancel={onCancel}
      {...overrides}
    />,
  );
  return onCancel;
}

function done(platform: Platform, outputPath: string) {
  setPlatform(platform);
  const handlers = { onReset: vi.fn(), onError: vi.fn() };
  show(<DoneFace title="Converted to Parquet" outputPath={outputPath} elapsedMs={5000} {...handlers} />);
  return handlers;
}

describe("an action that failed on a file that stays open", () => {
  it("shows the mark of a failure before its words and can be dismissed", () => {
    const onDismiss = vi.fn();
    show(<BarError error={{ kind: "open-failed", message: "", fields: { path: "/d/orders.csv", detail: "no app" } }} onDismiss={onDismiss} />);
    const mark = document.querySelector(".icon--circle-x.bar__mark")!;
    expect(mark.getAttribute("aria-hidden")).toBe("true");
    expect(mark.nextElementSibling).toBe(screen.getByRole("alert"));
    fireEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    expect(onDismiss).toHaveBeenCalledOnce();
  });
});

describe("action bar, ready", () => {
  it("is a group named Conversion with the target, the estimate and Convert", () => {
    const onConvert = vi.fn();
    const setTarget = vi.fn();
    show(<ReadyFace {...readyProps} onConvert={onConvert} setTarget={setTarget} />);
    const bar = screen.getByRole("group", { name: "Conversion" });
    expect(bar.getAttribute("data-face")).toBe("ready");
    fireEvent.click(within(bar).getByRole("button", { name: "Convert to: Parquet. Choose target" }));
    expect(within(bar).getAllByRole("option").map((option) => option.textContent)).toEqual(["Parquet", "CSV"]);
    fireEvent.click(within(bar).getByRole("option", { name: "CSV" }));
    expect(setTarget).toHaveBeenCalledWith("csv");
    expect(within(bar).getByText("about 40 seconds")).toBeTruthy();
    const convert = within(bar).getByRole("button", { name: "Convert" });
    expect(convert.getAttribute("aria-keyshortcuts")).toBe("Control+Enter");
    expect(convert.getAttribute("data-focus")).toBe("file");
    expect(convert.hasAttribute("aria-disabled")).toBe(false);
    fireEvent.click(convert);
    expect(onConvert).toHaveBeenCalledOnce();
  });

  it("shows no estimate when there is none", () => {
    show(<ReadyFace {...readyProps} estimate={null} />);
    expect(document.querySelector(".bar__estimate")).toBeNull();
  });

  it("holds the notice and Convert in one group, so a row that wraps cannot part them", () => {
    show(<ReadyFace {...readyProps} notices={[{ id: "a", title: "2 pages are pictures", tone: "loss" }]} />);
    const group = screen.getByRole("button", { name: "Convert" }).closest(".bar__acts")!;
    expect([...group.querySelectorAll("button")].map((button) => button.className)).toEqual(["ntoken", "primary"]);
  });

  it("keeps a blocked Convert focusable, says why and ignores the click", () => {
    const onConvert = vi.fn();
    show(<ReadyFace {...readyProps} onConvert={onConvert} blocked blockedTitle={t("convertWaitRows")} busy />);
    const convert = screen.getByRole("button", { name: "Convert" }) as HTMLButtonElement;
    expect(convert.disabled).toBe(false);
    expect(convert.getAttribute("aria-disabled")).toBe("true");
    expect(convert.getAttribute("aria-description")).toBe("Waiting for the first rows");
    expect(convert.getAttribute("aria-busy")).toBe("true");
    fireEvent.click(convert);
    expect(onConvert).not.toHaveBeenCalled();
    expect(t("convertChooseFormat")).toBe("Choose a format first");
  });
});

describe("action bar, stopped", () => {
  it("keeps the ready controls and says no new file was saved", () => {
    show(<ReadyFace {...readyProps} stopped />);
    expect(screen.getByRole("group", { name: "Conversion" }).getAttribute("data-face")).toBe("stopped");
    expect(document.querySelector(".bar__note")!.textContent).toBe("Stopped. No new file was saved; the original is unchanged.");
    expect(screen.getByRole("button", { name: "Convert" })).toBeTruthy();
  });
});

describe("action bar, converting", () => {
  it("names the state, the progress bar and its values", () => {
    converting();
    const bar = screen.getByRole("group", { name: "Conversion" });
    expect(bar.getAttribute("data-face")).toBe("converting");
    expect(within(bar).getByText("Converting to Parquet")).toBeTruthy();
    const progress = within(bar).getByRole("progressbar", { name: "Converting orders.csv" });
    expect(progress.getAttribute("aria-valuemin")).toBe("0");
    expect(progress.getAttribute("aria-valuemax")).toBe("100");
    expect(progress.getAttribute("aria-valuenow")).toBe("58");
    expect((progress.firstElementChild as HTMLElement).style.getPropertyValue("inline-size")).toBe("58%");
    expect(bar.querySelector(".bar__figures")!.textContent).toBe("58%");
  });

  it("shows the row line only when the engine reports rows, and always the promise", () => {
    converting();
    expect(screen.getByText("Reading row 1,200")).toBeTruthy();
    expect(screen.getByText("The Parquet file appears when it’s complete. Cancel leaves nothing behind.")).toBeTruthy();
    cleanup();
    converting({ detail: null });
    expect(document.querySelector(".bar__plan")).toBeNull();
    expect(document.querySelector(".bar__assure")).not.toBeNull();
  });

  it("has no value before the first progress report", () => {
    converting({ percent: null });
    const progress = screen.getByRole("progressbar");
    expect(progress.hasAttribute("aria-valuenow")).toBe(false);
    expect(progress.firstElementChild?.className).toContain("progress__fill--indeterminate");
    expect(document.querySelector(".bar__figures")!.textContent).toBe("");
  });

  it("describes Cancel and binds it to the registered key", () => {
    const onCancel = converting();
    const cancel = screen.getByRole("button", { name: "Cancel" });
    expect(cancel.getAttribute("aria-description")).toBe("Stops and removes the unfinished file. The original is untouched.");
    expect(cancel.getAttribute("aria-keyshortcuts")).toBe("Escape");
    expect(cancel.getAttribute("data-focus")).toBe("progress");
    fireEvent.click(cancel);
    expect(onCancel).toHaveBeenCalledOnce();
  });

  it("stays focusable and ignores clicks while cancelling", () => {
    const onCancel = converting({ cancelRequested: true });
    const cancel = screen.getByRole("button", { name: "Cancelling…" }) as HTMLButtonElement;
    expect(cancel.disabled).toBe(false);
    expect(cancel.getAttribute("aria-disabled")).toBe("true");
    fireEvent.click(cancel);
    expect(onCancel).not.toHaveBeenCalled();
  });
});

describe("action bar, done", () => {
  it("says what was made and where it was saved", () => {
    done("windows", "C:\\Users\\a\\Documents\\orders.parquet");
    const bar = screen.getByRole("group", { name: "Conversion" });
    expect(bar.getAttribute("data-face")).toBe("done");
    expect(bar.querySelector(".bar__state")!.textContent).toBe("Converted to Parquet");
    expect(Array.from(bar.querySelectorAll(".bar__res > span"), (part) => part.textContent)).toEqual(["Saved in C:\\Users\\a\\Documents", "5 seconds"]);
    expect(bar.querySelector(".bar__row")?.contains(bar.querySelector(".bar__res"))).toBe(true);
    expect(bar.querySelector(".bar__path")?.getAttribute("dir")).toBe("ltr");
  });

  it("says what an action could not do above its buttons, so the one that was pressed stays under the pointer", () => {
    const failed = <BarError error={{ kind: "output-missing", message: "", fields: { path: "/d/orders.parquet" } }} onDismiss={vi.fn()} />;
    show(
      <DoneFace title="Converted to Parquet" outputPath="/d/orders.parquet" onReset={vi.fn()} onError={vi.fn()}>
        {failed}
      </DoneFace>,
    );
    const rows = [...document.querySelectorAll(".bar__row")];
    expect(rows.findIndex((row) => row.contains(screen.getByRole("alert")))).toBe(0);
    expect(rows.findIndex((row) => row.contains(screen.getByRole("button", { name: "Open" })))).toBe(1);
    cleanup();
    converting({ children: failed });
    expect(document.querySelector(".bar__row")!.contains(screen.getByRole("alert"))).toBe(true);
  });

  it("opens the result, shows it in its folder and starts over", () => {
    const path = "C:\\Users\\a\\Documents\\orders.parquet";
    const handlers = done("windows", path);
    fireEvent.click(screen.getByRole("button", { name: "Open" }));
    expect(invoke).toHaveBeenLastCalledWith(COMMAND_OPEN_OUTPUT_PATH, { path });
    const reveal = screen.getByRole("button", { name: "Show in folder" });
    expect(reveal.getAttribute("data-focus")).toBe("done");
    fireEvent.click(reveal);
    expect(invoke).toHaveBeenLastCalledWith(COMMAND_REVEAL_OUTPUT_PATH, { path });
    fireEvent.click(screen.getByRole("button", { name: "Convert another" }));
    expect(handlers.onReset).toHaveBeenCalledOnce();
  });

  it("words the folder action for Windows", () => {
    done("windows", "C:\\Users\\a\\Documents\\orders.parquet");
    expect(screen.getByRole("button", { name: "Show in folder" }).getAttribute("aria-description")).toBe(
      "Opens C:\\Users\\a\\Documents with orders.parquet selected",
    );
  });

  it("words the folder action for Linux and writes the path as it is on disk", () => {
    done("linux", "/home/a/Documents/orders.parquet");
    expect(screen.getByRole("button", { name: "Show in folder" }).getAttribute("aria-description")).toBe(
      "Opens /home/a/Documents in your file manager",
    );
    expect(document.querySelector(".bar__path")?.textContent).toBe("/home/a/Documents");
  });

  it("cuts a long folder from the start and keeps the whole path in the description", () => {
    const folder = "/home/someone/Documents/Projects/2026/Quarterly/Exports/Scans";
    done("linux", `${folder}/orders.parquet`);
    expect(document.querySelector(".bar__path")?.textContent).toBe("…/Projects/2026/Quarterly/Exports/Scans");
    expect(screen.getByRole("button", { name: "Show in folder" }).getAttribute("aria-description")).toContain(folder);
  });

  it("reports a failed open to its caller", async () => {
    invoke.mockRejectedValueOnce("no");
    const handlers = done("windows", "C:\\a\\b.parquet");
    fireEvent.click(screen.getByRole("button", { name: "Open" }));
    await vi.waitFor(() => expect(handlers.onError).toHaveBeenCalledWith("no"));
  });
});

describe("action bar, failed", () => {
  const failure = { kind: "write-failed", message: "disk", fields: {} };

  it("gives the title, one sentence and the promise that no new file was saved", () => {
    show(<FailedFace error={failure} onRetry={vi.fn()} onDismiss={vi.fn()} />);
    const bar = screen.getByRole("group", { name: "Conversion" });
    expect(bar.getAttribute("data-face")).toBe("failed");
    const alert = within(bar).getByRole("alert");
    expect(alert.querySelector("strong")?.textContent).toBeTruthy();
    expect(alert.querySelector("p")?.textContent).toBeTruthy();
    expect(within(bar).getByText("No new file was saved; the original is unchanged.")).toBeTruthy();
    expect(bar.querySelector(".icon--circle-x")?.getAttribute("aria-hidden")).toBe("true");
  });

  it("keeps the notice of a failed file with the buttons, away from the sentence", () => {
    show(<FailedFace error={failure} onRetry={vi.fn()} onDismiss={vi.fn()} notices={[{ id: "white", tone: "loss", title: "Transparency becomes white" }]} />);
    const together = screen.getByRole("button", { name: /Transparency becomes white/ }).closest(".bar__acts")!;
    expect(within(together as HTMLElement).getAllByRole("button").map((button) => button.textContent)).toEqual(["Transparency becomes white", "Try again", "Dismiss"]);
    expect(within(together as HTMLElement).queryByRole("alert")).toBeNull();
  });

  it("names the whole folder a refused file was kept in", () => {
    const folder = "/home/someone/Documents/Projects/2026/Quarterly/Exports/Scans";
    show(<FailedFace error={{ ...failure, fields: { publishedPath: `${folder}/orders.parquet` } }} onRetry={vi.fn()} onDismiss={vi.fn()} />);
    expect(document.querySelector("[data-kept]")!.textContent).toContain(folder);
  });

  it("says why the folder of a kept file could not be shown, in place of where it is", async () => {
    const path = "/home/someone/Exports/orders.parquet";
    const refused = { kind: "reveal-failed", message: "x", fields: { path, detail: "no file manager answered", detailTag: "foreign" } };
    invoke.mockRejectedValueOnce(refused);
    show(<FailedFace error={{ ...failure, fields: { publishedPath: path } }} onRetry={vi.fn()} onDismiss={vi.fn()} />);
    const line = document.querySelector("[data-kept]")!;
    const said = within(line as HTMLElement).getByRole("status");
    expect(said.textContent).toBe("");
    fireEvent.click(screen.getByRole("button", { name: "Show in folder" }));
    await waitFor(() => expect(said.textContent).toBe(errorBody(t, refused)));
    expect(line.textContent).toBe(said.textContent);
  });

  it("offers Try again where a retry can help, and Dismiss always", () => {
    const onRetry = vi.fn();
    const onDismiss = vi.fn();
    show(<FailedFace error={failure} onRetry={onRetry} onDismiss={onDismiss} />);
    const retry = screen.getByRole("button", { name: "Try again" });
    expect(retry.getAttribute("data-focus")).toBe("file");
    fireEvent.click(retry);
    expect(onRetry).toHaveBeenCalledOnce();
    fireEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    expect(onDismiss).toHaveBeenCalledOnce();
    cleanup();
    show(<FailedFace error={{ kind: "unsupported-conversion", message: "", fields: {} }} onRetry={onRetry} onDismiss={onDismiss} />);
    expect(screen.queryByRole("button", { name: "Try again" })).toBeNull();
    expect(screen.getByRole("button", { name: "Dismiss" }).getAttribute("data-focus")).toBe("file");
  });
});
