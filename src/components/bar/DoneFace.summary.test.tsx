import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => Promise.resolve() }));
vi.mock("@tauri-apps/api/app", () => ({ getVersion: () => Promise.resolve("0.6.2") }));

import { I18nContext } from "../../hooks/useI18n";
import { makeTranslator, type Lang } from "../../i18n";
import { KEYMAP } from "../../keymap";
import { COPIED_MS, DoneFace, FailedFace, ReadyFace } from "./ActionBar";

const writeText = vi.fn((_text: string) => Promise.resolve());

beforeEach(() => {
  vi.useFakeTimers();
  writeText.mockClear();
  Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText } });
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

function show(node: React.ReactNode, lang: Lang = "en") {
  return render(<I18nContext.Provider value={makeTranslator(lang)}>{node}</I18nContext.Provider>);
}

function done(overrides: Partial<Parameters<typeof DoneFace>[0]> = {}, lang: Lang = "en") {
  const handlers = { onReset: vi.fn(), onError: vi.fn(), onAgain: vi.fn() };
  show(
    <DoneFace
      title="Converted to Parquet"
      outputPath="/d/orders.parquet"
      elapsedMs={5000}
      proof={{ written: "All 2 rows written", problems: 0, level: "counts", to: "parquet" }}
      summary={(version) => `orders.parquet\nIqleb ${version}`}
      {...handlers}
      {...overrides}
    />,
    lang,
  );
  return handlers;
}

const shownLabel = (button: HTMLElement) =>
  [...button.querySelectorAll(".bar__swap > span")].filter((span) => !span.hasAttribute("data-off")).map((span) => span.textContent);

describe("done face, copy summary", () => {
  it("copies the summary with the version and says Copied for 1.4 seconds without changing the button", async () => {
    done();
    const button = screen.getByRole("button", { name: "Copy summary" });
    const status = document.querySelector("[data-copied]")!;
    expect(status.getAttribute("role")).toBe("status");
    expect(status.textContent).toBe("");

    await act(() => vi.advanceTimersByTimeAsync(0));
    fireEvent.click(button);
    expect(writeText).toHaveBeenCalledWith("orders.parquet\nIqleb 0.6.2");
    await act(() => vi.advanceTimersByTimeAsync(0));

    expect(shownLabel(button)).toEqual(["Copied"]);
    expect(button.querySelectorAll(".bar__swap > span")).toHaveLength(2);
    expect(status.textContent).toBe("Copied");

    await act(() => vi.advanceTimersByTimeAsync(COPIED_MS - 1));
    expect(shownLabel(button)).toEqual(["Copied"]);
    await act(() => vi.advanceTimersByTimeAsync(1));
    expect(shownLabel(button)).toEqual(["Copy summary"]);
    expect(status.textContent).toBe("");
    expect(COPIED_MS).toBe(1400);
  });

  it("shows the summary selected for a manual copy when the clipboard refuses, and does not claim a copy", async () => {
    writeText.mockRejectedValueOnce(new Error("denied"));
    document.execCommand = vi.fn(() => false);
    const { onError } = done();
    await act(() => vi.advanceTimersByTimeAsync(0));
    expect(screen.queryByRole("textbox")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Copy summary" }));
    await act(() => vi.advanceTimersByTimeAsync(0));

    const field = screen.getByRole<HTMLTextAreaElement>("textbox", {
      name: "Couldn’t copy to the clipboard. The summary is selected below, ready to copy.",
    });
    expect(field.value).toBe("orders.parquet\nIqleb 0.6.2");
    expect(field.rows).toBe(2);
    expect(field.readOnly).toBe(true);
    expect(field.compareDocumentPosition(screen.getByRole("button", { name: "Show in folder" }))).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
    expect(document.activeElement).toBe(field);
    expect([field.selectionStart, field.selectionEnd]).toEqual([0, field.value.length]);
    expect(onError).not.toHaveBeenCalled();
    expect(document.querySelector("[data-copied]")?.textContent).toBe("");

    fireEvent.click(screen.getByRole("button", { name: "Copy summary" }));
    await act(() => vi.advanceTimersByTimeAsync(0));
    expect(screen.queryByRole("textbox")).toBeNull();
    expect(document.querySelector("[data-copied]")?.textContent).toBe("Copied");
  });

  it("names the copy field by the alert above it, which is not part of a label", async () => {
    writeText.mockRejectedValueOnce(new Error("denied"));
    document.execCommand = vi.fn(() => false);
    done();
    fireEvent.click(screen.getByRole("button", { name: "Copy summary" }));
    await act(() => vi.advanceTimersByTimeAsync(0));
    const alert = screen.getByRole("alert");
    expect(alert.closest("label")).toBeNull();
    expect(screen.getByRole("textbox").getAttribute("aria-labelledby")).toBe(alert.id);
    expect(alert.id).not.toBe("");
  });

  it("describes what the summary holds for the route", () => {
    done({ summaryTitle: "Copies the file, pages, size, time, checks and version" });
    expect(screen.getByRole("button", { name: "Copy summary" }).getAttribute("aria-description")).toBe(
      "Copies the file, pages, size, time, checks and version",
    );
  });

  it("answers in the app language", async () => {
    done({}, "ar");
    fireEvent.click(screen.getByRole("button", { name: "انسخ الملخّص" }));
    await act(() => vi.advanceTimersByTimeAsync(0));
    expect(document.querySelector("[data-copied]")?.textContent).toBe("تم النسخ");
  });

  it("says that Convert again takes the settings of now", () => {
    done();
    expect(screen.getByRole("button", { name: "Convert again" }).getAttribute("aria-description")).toBe("Converts this file again with your current settings");
  });

  it("has no Copy summary without a summary", () => {
    done({ summary: undefined });
    expect(screen.queryByRole("button", { name: "Copy summary" })).toBeNull();
  });
});

describe("convert again", () => {
  const bound = (button: HTMLElement) => [button.getAttribute("data-action"), button.getAttribute("aria-keyshortcuts")];

  it("is a bound control on the done face whose chord is never printed", () => {
    const { onAgain } = done();
    const button = screen.getByRole("button", { name: "Convert again" });
    expect(bound(button)).toEqual(["convertAgain", KEYMAP.convertAgain]);
    expect(KEYMAP.convertAgain).toBe("Control+Shift+Enter");
    expect(document.body.textContent).not.toMatch(/Ctrl|Control|Shift/);
    fireEvent.click(button);
    expect(onAgain).toHaveBeenCalledTimes(1);
  });

  it("is on the stopped face and not on the ready face", () => {
    const onConvert = vi.fn();
    const props = {
      targets: [{ value: "parquet", label: "Parquet" }],
      target: "parquet",
      setTarget: vi.fn(),
      estimate: null,
      convertLabel: "Convert",
      onConvert,
      blocked: false,
    };
    const view = show(<ReadyFace {...props} />);
    expect(screen.queryByRole("button", { name: "Convert again" })).toBeNull();
    view.unmount();

    show(<ReadyFace {...props} stopped />);
    const button = screen.getByRole("button", { name: "Convert again" });
    expect(bound(button)).toEqual(["convertAgain", KEYMAP.convertAgain]);
    fireEvent.click(button);
    expect(onConvert).toHaveBeenCalledTimes(1);
  });

  it("is on the failed face only where a second run can pass", () => {
    const onRetry = vi.fn();
    const names = () => screen.getAllByRole("button").map((button) => button.textContent);
    const view = show(
      <FailedFace error={{ kind: "invalid-data", message: "bad", fields: {} }} onRetry={onRetry} onDismiss={vi.fn()} />,
    );
    expect(names()).toEqual(["Dismiss"]);
    view.unmount();

    const kept = show(
      <FailedFace
        error={{ kind: "kept-for-a-look", message: "x", fields: { publishedPath: "/d/orders.tsv" } }}
        onRetry={onRetry}
        onDismiss={vi.fn()}
      />,
    );
    expect(names()).toEqual(["Show in folder", "Convert again", "Dismiss"]);
    const again = screen.getByRole("button", { name: "Convert again" });
    expect(bound(again)).toEqual(["convertAgain", KEYMAP.convertAgain]);
    fireEvent.click(again);
    expect(onRetry).toHaveBeenCalledTimes(1);
    kept.unmount();

    show(<FailedFace error={{ kind: "io", message: "busy", fields: {} }} onRetry={onRetry} onDismiss={vi.fn()} />);
    expect(bound(screen.getByRole("button", { name: "Try again" }))).toEqual(["convertAgain", KEYMAP.convertAgain]);
    expect(screen.queryByRole("button", { name: "Convert again" })).toBeNull();
  });
});

describe("failed face, a difference found after the file was written", () => {
  const error = {
    kind: "verify-mismatch",
    message: "raw",
    fields: {
      output: "C:\\data\\orders.tsv",
      expectedRows: "1200",
      actualRows: "1199",
      expectedColumns: "4",
      actualColumns: "4",
      publishedPath: "C:\\data\\orders.tsv",
    },
  };

  it("says the file was kept and where, and offers to show it", () => {
    show(<FailedFace error={error} onRetry={vi.fn()} onDismiss={vi.fn()} />);
    expect(screen.getByRole("alert").textContent).toBe(
      "The file was written, but the check found a difference" +
        "Iqleb read the new file back and found 1,199 rows and 4 columns, where it wrote 1,200 rows and 4 columns.",
    );
    expect(document.querySelector("[data-kept]")?.textContent).toBe(
      "The file was kept in C:\\data so you can look at it; the original is unchanged.",
    );
    expect(screen.getByRole("button", { name: "Show in folder" })).toBeTruthy();
    expect(document.body.textContent).not.toContain("No new file was saved");
  });

  it("still says no new file was saved when the failure came before publishing", () => {
    show(
      <FailedFace
        error={{ kind: "verify-image-mismatch", message: "raw", fields: { output: "a.png", level: "sample-exact", detail: "x" } }}
        onRetry={vi.fn()}
        onDismiss={vi.fn()}
      />,
    );
    expect(screen.getByRole("alert").textContent).toBe(
      "The new file did not pass the check" +
        "The new file, opened again, did not match what Iqleb read from the original, so it was not saved.",
    );
    expect(document.body.textContent).toContain("No new file was saved; the original is unchanged.");
    expect(screen.queryByRole("button", { name: "Show in folder" })).toBeNull();
  });
});
