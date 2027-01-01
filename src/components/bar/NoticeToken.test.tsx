import { act, cleanup, fireEvent, render, renderHook, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));

import { beforeConvert } from "../../beforeConvert";
import { I18nContext } from "../../hooks/useI18n";
import { useKeymap } from "../../hooks/useKeymap";
import { useSettings } from "../../hooks/useSettings";
import { LANGS, makeTranslator } from "../../i18n";
import { COMMAND_LOAD_SETTINGS, COMMAND_SAVE_SETTINGS } from "../../ipc.generated";
import { KEYMAP } from "../../keymap";
import type { Message } from "../../messages";
import { inspection } from "../../testing/inspection";
import { nameHoldsLabel } from "../../testing/labelInName";
import { NoticeToken } from "./NoticeToken";

const t = makeTranslator("en");
const loss: Message = { id: "a", title: "Page 4 stays a picture", body: "Scanned: its text can’t be edited or searched.", tone: "loss" };
const note: Message = { id: "b", title: "Front matter left out", body: "The block at the top isn’t read.", tone: "note" };
const third: Message = { id: "c", title: "Table alignment left out", tone: "note" };

beforeEach(() => {
  mocks.invoke.mockReset();
  window.localStorage.clear();
});

afterEach(cleanup);

const token = () => screen.getByRole("button", { name: /^Before you convert/ });

describe("NoticeToken", () => {
  it("renders nothing when there is nothing to say", () => {
    const { container } = render(<NoticeToken notices={[]} />);
    expect(container.innerHTML).toBe("");
  });

  it("names one note by its title and shows no count", () => {
    render(<NoticeToken notices={[note]} />);
    expect(token().getAttribute("aria-label")).toBe("Before you convert: Front matter left out");
    expect(token().dataset.tone).toBe("note");
    expect(token().dataset.count).toBe("1");
    expect(token().querySelector("[aria-hidden='true']:not(.icon)")).toBeNull();
    expect(token().querySelector(".icon--info-circle")).toBeTruthy();
  });

  it("names a loss by its title alone and marks it with the warning icon", () => {
    render(<NoticeToken notices={[loss]} />);
    expect(token().getAttribute("aria-label")).toBe("Before you convert: Page 4 stays a picture");
    expect(token().dataset.tone).toBe("loss");
    expect(token().querySelector(".icon--alert-triangle")).toBeTruthy();
  });

  it("states the count in its name and shows the rest as a chip", () => {
    render(<NoticeToken notices={[loss, note, third]} />);
    expect(token().getAttribute("aria-label")).toBe("Before you convert: Page 4 stays a picture, 2 more");
    expect(token().dataset.count).toBe("3");
    expect(token().textContent).toBe("Page 4 stays a picture+2");
  });

  it.each(LANGS)("holds the words it shows in its name in $label", ({ code }) => {
    for (const done of [false, true]) {
      for (const notices of [[loss], [loss, note], [loss, note, third]]) {
        render(
          <I18nContext.Provider value={makeTranslator(code)}>
            <NoticeToken notices={notices} done={done} />
          </I18nContext.Provider>,
        );
        const name = screen.getByRole("button").getAttribute("aria-label")!;
        for (const shown of document.querySelectorAll(".ntoken__title, .ntoken__more")) {
          expect(nameHoldsLabel(name, shown.textContent!), `${name} for ${shown.textContent}`).toBe(true);
        }
        cleanup();
      }
    }
  });

  it.each([
    [[loss, note], "+1"],
    [Array.from({ length: 12 }, (_, i) => ({ ...note, id: String(i) })), "+11"],
  ])("draws the plus before the number of other notices in a right-to-left line", (notices, shown) => {
    render(<NoticeToken notices={notices} />);
    expect(token().querySelector("[dir=ltr]")?.textContent).toBe(shown);
  });

  it("opens the popover by mouse and closes it on a click outside", () => {
    render(<NoticeToken notices={[loss, note]} />);
    expect(token().getAttribute("aria-expanded")).toBe("false");
    fireEvent.click(token());
    expect(token().getAttribute("aria-expanded")).toBe("true");
    expect(screen.getByRole("dialog", { name: "Before you convert: 2 notices" })).toBeTruthy();
    fireEvent.pointerDown(document.body);
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("opens from the keyboard, takes focus, and gives it back on Escape", () => {
    render(<NoticeToken notices={[loss, note]} />);
    token().focus();
    fireEvent.click(token(), { detail: 0 });
    const dialog = screen.getByRole("dialog");
    expect(document.activeElement).toBe(dialog);
    expect(dialog.hasAttribute("data-dismissable")).toBe(true);
    fireEvent.keyDown(dialog, { key: "Escape" });
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(document.activeElement).toBe(token());
  });

  it("closes on Escape while focus is still on the token", () => {
    render(<NoticeToken notices={[loss]} />);
    fireEvent.click(token());
    token().focus();
    fireEvent.keyDown(token(), { key: "Escape" });
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(document.activeElement).toBe(token());
  });

  it("says when it is opened", () => {
    const onOpen = vi.fn();
    render(<NoticeToken notices={[loss]} onOpen={onOpen} />);
    fireEvent.click(token());
    expect(onOpen).toHaveBeenCalledTimes(1);
    fireEvent.click(token());
    expect(onOpen).toHaveBeenCalledTimes(1);
  });

  it("leaves Escape to a dialog that is open above it", () => {
    render(<NoticeToken notices={[loss]} />);
    fireEvent.click(token());
    token().focus();
    const above = document.body.appendChild(document.createElement("dialog"));
    above.setAttribute("open", "");
    fireEvent.keyDown(token(), { key: "Escape" });
    above.remove();
    expect(screen.getByRole("dialog", { name: /^Before you convert/ })).toBeTruthy();
  });

  it("stays closed when its notices go away and come back", () => {
    const shown = render(<NoticeToken notices={[loss, note]} />);
    fireEvent.click(token());
    shown.rerender(<NoticeToken notices={[]} />);
    shown.rerender(<NoticeToken notices={[loss, note]} />);
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(token().getAttribute("aria-expanded")).toBe("false");
  });

  it.each(["dialog", "token"])("closes on one Escape from the %s without cancelling through the keymap", (from) => {
    const cancel = vi.fn();
    const Shell = () => {
      useKeymap(KEYMAP, { cancel });
      return <NoticeToken notices={[loss, note]} />;
    };
    render(<Shell />);
    fireEvent.click(token());
    if (from === "token") token().focus();
    fireEvent.keyDown(from === "token" ? token() : screen.getByRole("dialog"), { key: "Escape" });
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(cancel).not.toHaveBeenCalled();
    fireEvent.keyDown(token(), { key: "Escape" });
    expect(cancel).toHaveBeenCalledTimes(1);
  });

  it("shows a beta note once per route and remembers Got it across a restart", async () => {
    let stored: Record<string, unknown> = {};
    mocks.invoke.mockImplementation((command: string, args: { patch?: Record<string, unknown> }) => {
      if (command === COMMAND_SAVE_SETTINGS) stored = { ...stored, ...args.patch };
      return Promise.resolve(command === COMMAND_LOAD_SETTINGS ? stored : undefined);
    });
    const started = async () => {
      const settings = renderHook(() => useSettings());
      await waitFor(() => expect(settings.result.current.loaded).toBe(true));
      return settings;
    };
    const notices = (settings: Awaited<ReturnType<typeof started>>["result"]) =>
      beforeConvert(
        {
          info: inspection(),
          target: "parquet",
          allFrames: false,
          betaRoutes: ["csv>parquet"].filter((route) => !settings.current.betaNoticesSeen.includes(route)),
        },
        t,
        { readWith: () => {}, gotIt: (route) => settings.current.markBetaSeen([route]) },
      );

    const first = await started();
    const shown = render(<NoticeToken notices={notices(first.result)} />);
    fireEvent.click(token());
    act(() => fireEvent.click(screen.getByRole("button", { name: "Got it" })));
    shown.rerender(<NoticeToken notices={notices(first.result)} />);
    expect(screen.queryByRole("button", { name: /^Before you convert/ })).toBeNull();
    await waitFor(() => expect(stored.betaNoticesSeen).toEqual(["csv>parquet"]));
    cleanup();

    const second = await started();
    expect(notices(second.result)).toEqual([]);
  });
});
