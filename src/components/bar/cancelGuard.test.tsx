import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn(() => Promise.resolve()));
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import { I18nContext } from "../../hooks/useI18n";
import { KeymapContext, useKeymap } from "../../hooks/useKeymap";
import { makeTranslator } from "../../i18n";
import { KEYMAP } from "../../keymap";
import { GUARD_MS } from "../../motion";
import { BarError, ConvertingFace, DoneFace, FailedFace, ReadyFace } from "./ActionBar";

const t = makeTranslator("en");

function Keys() {
  useKeymap(KEYMAP, {});
  return null;
}

function renderConverting() {
  const onCancel = vi.fn();
  render(
    <I18nContext.Provider value={t}>
      <KeymapContext.Provider value={KEYMAP}>
        <Keys />
        <ConvertingFace
          operationId="op"
          percent={10}
          stageKey="rows"
          title="Converting to Parquet"
          progressName="Converting a.csv"
          detail={null}
          note="note"
          cancelRequested={false}
          onCancel={onCancel}
        />
      </KeymapContext.Provider>
    </I18nContext.Provider>,
  );
  return onCancel;
}

beforeEach(() => vi.useFakeTimers());

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  invoke.mockClear();
});

describe("the pointer guard on a control that takes another's place", () => {
  it("is half a second long", () => {
    expect(GUARD_MS).toBe(500);
  });

  it("ignores a pointer click on Cancel until the guard has passed", () => {
    const onCancel = renderConverting();
    const cancel = screen.getByRole("button", { name: "Cancel" });
    fireEvent.click(cancel, { detail: 2 });
    vi.advanceTimersByTime(GUARD_MS - 1);
    fireEvent.click(cancel, { detail: 1 });
    expect(onCancel).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    fireEvent.click(cancel, { detail: 1 });
    expect(onCancel).toHaveBeenCalledOnce();
  });

  it.each([
    ["the second click, when the guard ignored the first one", [GUARD_MS - 1, GUARD_MS - 1]],
    ["the third click, when the pauses are as long as Windows allows", [GUARD_MS - 1, 900, 900]],
  ])("hears %s of somebody who presses Cancel again and again", (_, pauses) => {
    const onCancel = renderConverting();
    const cancel = screen.getByRole("button", { name: "Cancel" });
    pauses.forEach((pause, index) => {
      expect(onCancel).not.toHaveBeenCalled();
      vi.advanceTimersByTime(pause);
      fireEvent.click(cancel, { detail: index + 1 });
    });
    expect(onCancel).toHaveBeenCalledOnce();
  });

  it("ignores the second click of the double click that brought a message, so its Dismiss does not take it away", () => {
    const onDismiss = vi.fn();
    render(<BarError error={{ kind: "reveal-failed", message: "", fields: {} }} onDismiss={onDismiss} />);
    const dismiss = screen.getByRole("button", { name: "Dismiss" });
    fireEvent.click(dismiss, { detail: 2 });
    expect(onDismiss).not.toHaveBeenCalled();
    vi.advanceTimersByTime(GUARD_MS);
    fireEvent.click(dismiss, { detail: 1 });
    expect(onDismiss).toHaveBeenCalledOnce();
  });

  it("cancels on Escape while the tooltip of Cancel is open", () => {
    const onCancel = renderConverting();
    fireEvent.mouseEnter(screen.getByRole("button", { name: "Cancel" }));
    act(() => {
      vi.advanceTimersByTime(2000);
    });
    expect(document.querySelector(".tooltip")).not.toBeNull();
    fireEvent.keyDown(document.body, { key: "Escape" });
    expect(onCancel).toHaveBeenCalledOnce();
  });

  it("cancels from the keyboard at once", () => {
    const onCancel = renderConverting();
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }), { detail: 0 });
    expect(onCancel).toHaveBeenCalledOnce();
  });

  it("cancels with Escape at once", () => {
    const onCancel = renderConverting();
    fireEvent.keyDown(window, { key: "Escape", code: "Escape" });
    expect(onCancel).toHaveBeenCalledOnce();
  });

  it("does not cancel on the repeats of a key held when focus lands on Cancel", () => {
    renderConverting();
    const cancel = screen.getByRole("button", { name: "Cancel" });
    expect(fireEvent.keyDown(cancel, { key: "Enter", repeat: true })).toBe(false);
    expect(fireEvent.keyDown(cancel, { key: "Enter" })).toBe(true);
  });

  it("guards the Convert that replaces Cancel after a stop", () => {
    const onConvert = vi.fn();
    render(
      <I18nContext.Provider value={t}>
        <ReadyFace
          targets={[{ value: "parquet", label: "Parquet" }]}
          target="parquet"
          setTarget={() => {}}
          estimate={null}
          convertLabel="Convert"
          onConvert={onConvert}
          blocked={false}
          stopped
        />
      </I18nContext.Provider>,
    );
    const convert = screen.getByRole("button", { name: "Convert" });
    fireEvent.click(convert, { detail: 2 });
    expect(onConvert).not.toHaveBeenCalled();
    fireEvent.click(convert, { detail: 0 });
    vi.advanceTimersByTime(GUARD_MS);
    fireEvent.click(convert, { detail: 1 });
    expect(onConvert).toHaveBeenCalledTimes(2);
  });

  it("moves focus to a control that is there when a failure is dismissed and nothing can convert", () => {
    const Harness = () => {
      const [failed, setFailed] = useState(true);
      return (
        <div className="panel">
          <button type="button">Choose another file</button>
          {failed && <FailedFace error={{ kind: "unsupported-format", message: "x", fields: {} }} onRetry={() => {}} onDismiss={() => setFailed(false)} />}
        </div>
      );
    };
    render(
      <I18nContext.Provider value={t}>
        <Harness />
      </I18nContext.Provider>,
    );
    fireEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Choose another file" }));
  });

  it("guards the buttons that replace Cancel when the conversion is done", () => {
    render(
      <I18nContext.Provider value={t}>
        <DoneFace title="Converted to Parquet" outputPath="/a/b.parquet" onReset={() => {}} onError={() => {}} />
      </I18nContext.Provider>,
    );
    const reveal = screen.getByRole("button", { name: "Show in folder" });
    fireEvent.click(reveal, { detail: 1 });
    expect(invoke).not.toHaveBeenCalled();
    vi.advanceTimersByTime(GUARD_MS);
    fireEvent.click(reveal, { detail: 1 });
    expect(invoke).toHaveBeenCalledOnce();
  });

  it("ignores the second click of a double click later too, because what the first one brought can move a button under the pointer", () => {
    render(<DoneFace title="Converted to Parquet" outputPath="/a/b.parquet" onReset={() => {}} onError={() => {}} />);
    vi.advanceTimersByTime(2 * GUARD_MS);
    const open = screen.getByRole("button", { name: "Open" });
    fireEvent.click(open, { detail: 2 });
    expect(invoke).not.toHaveBeenCalled();
    fireEvent.click(open, { detail: 1 });
    expect(invoke).toHaveBeenCalledOnce();
  });
});
