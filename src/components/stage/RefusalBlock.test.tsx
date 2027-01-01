import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { useRef } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { COMMAND_FILE_SIZES } from "../../ipc.generated";
import { knownUnsupported } from "../../formats";
import { KNOWN_UNSUPPORTED, type UnsupportedReason } from "../../formats.generated";
import { I18nContext } from "../../hooks/useI18n";
import { usePhaseFocus } from "../../hooks/usePhaseFocus";
import { makeTranslator, type Lang } from "../../i18n";
import { detectPlatform, setPlatform } from "../../platform";
import { RefusalBlock } from "./RefusalBlock";
import { CHECKS, CODES } from "../../testing/locales";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));

const REASONS: Record<UnsupportedReason, string> = {
  patent: "It isn’t built in because HEIC isn’t confirmed free of patent claims.",
  "no-specification": "It isn’t built in because HEIC has no published specification.",
  "no-qualifying-engine": "It isn’t built in because no reader for HEIC meets Iqleb’s rules.",
  "would-edit-content":
    "It isn’t built in because turning HEIC sensor data into a picture means editing it, which Iqleb never does.",
};

function show(reason: UnsupportedReason = "patent", lang: Lang = "en", format = "HEIC", path?: string, addon = false) {
  const onOpen = vi.fn();
  render(
    <I18nContext.Provider value={makeTranslator(lang)}>
      <RefusalBlock refusal={{ name: "IMG_0412.heic", path, format, reason, addon }} onOpen={onOpen} />
    </I18nContext.Provider>,
  );
  return onOpen;
}

afterEach(() => {
  cleanup();
  mocks.invoke.mockReset();
  setPlatform(detectPlatform(navigator.userAgent));
});

describe("RefusalBlock", () => {
  it("names the format in a status region, with a decorative icon", () => {
    show();
    const block = screen.getByRole("status");
    expect(block.getAttribute("data-reason")).toBe("patent");
    const title = block.querySelector("h2")!;
    expect(title.textContent).toBe("Iqleb doesn’t convert HEIC");
    expect(block.getAttribute("aria-labelledby")).toBe(title.id);
    expect(block.querySelector(".icon--file-off")!.getAttribute("aria-hidden")).toBe("true");
  });

  it.each(Object.entries(REASONS) as [UnsupportedReason, string][])("gives the reason for %s", (reason, sentence) => {
    show(reason);
    expect(screen.getByRole("status").querySelector("p")!.textContent).toBe(sentence);
  });

  it.each(["en", "ar", "es", "fr"] as const)("says in %s that an add-on can convert the format, and only when one can", (lang) => {
    show("patent", lang, "HEIC", undefined, true);
    const line = screen.getByRole("status").querySelector('[data-refusal="missing-addon"]')!;
    expect(line.textContent).toContain("HEIC");
    expect(line.textContent).toContain("iqleb addons");
    expect(screen.getByRole("status").querySelector("a")).toBeNull();
    cleanup();
    show("patent", lang);
    expect(document.querySelector('[data-refusal="missing-addon"]')).toBeNull();
  });

  it.each([
    ["HEIC", "Add-ons are not available on macOS. Open the photo in Preview, choose File > Export, pick JPEG, then convert that file."],
    ["AAC", "Add-ons are not available on macOS, so Iqleb can’t convert AAC on a Mac."],
  ])("says on macOS that no add-on can be installed for %s, and never names the command line", (format, says) => {
    setPlatform("macos");
    show("patent", "en", format, undefined, true);
    expect(screen.getByRole("status").querySelector('[data-refusal="missing-addon"]')!.textContent).toBe(says);
  });

  it("names the file and its format in the stage header above the block", () => {
    show();
    const stage = screen.getByRole("region", { name: "IMG_0412.heic" });
    const header = stage.querySelector(".filehead")!;
    expect(header.nextElementSibling).toBe(screen.getByRole("status"));
    expect(header.querySelector(".filename")!.textContent).toBe("IMG_0412.heic");
    expect([...header.querySelectorAll(".meta > li")].map((fact) => fact.textContent)).toEqual(["HEIC"]);
    expect(mocks.invoke).not.toHaveBeenCalled();
  });

  it("adds the file's size to the facts once it is known", async () => {
    mocks.invoke.mockResolvedValue([2_202_009]);
    show("patent", "en", "HEIC", "/d/IMG_0412.heic");
    expect(mocks.invoke).toHaveBeenCalledWith(COMMAND_FILE_SIZES, { paths: ["/d/IMG_0412.heic"] });
    await waitFor(() => expect(document.querySelectorAll(".meta > li")).toHaveLength(2));
    expect(document.querySelectorAll(".meta > li")[1].textContent).toBe("2.1 MB");
  });

  it("drops the size of the file shown before while the next file's size is unread", async () => {
    mocks.invoke.mockResolvedValueOnce([2_202_009]).mockReturnValue(new Promise(() => {}));
    const block = (path: string) => (
      <I18nContext.Provider value={makeTranslator("en")}>
        <RefusalBlock refusal={{ name: "IMG_0412.heic", path, format: "HEIC", reason: "patent", addon: true }} onOpen={vi.fn()} />
      </I18nContext.Provider>
    );
    const { rerender } = render(block("/d/IMG_0412.heic"));
    await waitFor(() => expect(document.querySelectorAll(".meta > li")).toHaveLength(2));
    rerender(block("/d/IMG_0413.heic"));
    expect(mocks.invoke).toHaveBeenLastCalledWith(COMMAND_FILE_SIZES, { paths: ["/d/IMG_0413.heic"] });
    expect(document.querySelectorAll(".meta > li")).toHaveLength(1);
  });

  it("keeps the facts to the format when the size can't be read", async () => {
    mocks.invoke.mockResolvedValue([null]);
    show("patent", "en", "HEIC", "/d/IMG_0412.heic");
    await waitFor(() => expect(mocks.invoke).toHaveBeenCalled());
    expect(document.querySelectorAll(".meta > li")).toHaveLength(1);
  });

  it("offers one action, which opens another file", () => {
    const onOpen = show();
    const buttons = screen.getAllByRole("button");
    expect(buttons.map((button) => button.textContent)).toEqual(["Choose another file"]);
    expect(buttons[0].getAttribute("data-focus")).toBe("start");
    fireEvent.click(buttons[0]);
    expect(onOpen).toHaveBeenCalledTimes(1);
  });

  it("draws that action as the primary button", () => {
    show();
    expect([...document.querySelectorAll("button.primary")]).toEqual([screen.getByRole("button", { name: "Choose another file" })]);
  });

  it("offers no add-on, download or link", () => {
    show();
    expect(screen.getByRole("status").querySelector("a, [href]")).toBeNull();
    expect(screen.getByRole("status").textContent).not.toMatch(/add-on|download|install/i);
  });

  it.each(CODES)("states the patent reason as unconfirmed, not as fact, in %s", (lang) => {
    show("patent", lang, "XPS");
    const sentence = screen.getByRole("status").querySelector("p")!.textContent!;
    expect(sentence).not.toMatch(/is patented|compression|patentada|compresión|brevetée|محميّ|ضغط/);
    expect(sentence).toContain(CHECKS[lang].notConfirmed);
  });

  it.each(CODES)("names the format in every sentence in %s", (lang) => {
    for (const reason of Object.keys(REASONS) as UnsupportedReason[]) {
      show(reason, lang, "JPEG XL");
      const block = screen.getByRole("status");
      expect(block.querySelector("h2")!.textContent).toContain("JPEG XL");
      expect(block.querySelector("p")!.textContent).toContain("JPEG XL");
      expect(block.querySelector("button")!.textContent).toBe(makeTranslator(lang)("chooseAnother"));
      cleanup();
    }
  });
});

function Idle({ file }: { file?: string }) {
  const root = useRef<HTMLElement>(null);
  usePhaseFocus("idle", root);
  return (
    <I18nContext.Provider value={makeTranslator("en")}>
      <button type="button">Settings</button>
      <main ref={root}>
        {file ? (
          <RefusalBlock
            refusal={{ name: file, path: `/d/${file}`, format: "HEIC", reason: "patent", addon: true }}
            onOpen={vi.fn()}
          />
        ) : (
          <button type="button" data-focus="start">Open files</button>
        )}
      </main>
    </I18nContext.Provider>
  );
}

describe("RefusalBlock focus", () => {
  const button = (name: string) => screen.getByRole("button", { name });
  const another = () => button("Choose another file");
  const quiet = () => another().hasAttribute("data-quiet-focus");
  const byKeyboard = () => fireEvent.keyDown(document.body, { key: "Enter" });
  const byPointer = () => fireEvent.pointerDown(document.body);
  const start = () => {
    mocks.invoke.mockReturnValue(new Promise(() => {}));
    return render(<Idle />).rerender;
  };

  it("takes focus, with its ring, when the keyboard opened the file from the start screen", () => {
    const rerender = start();
    button("Open files").focus();
    byKeyboard();
    rerender(<Idle file="IMG_0412.heic" />);
    expect(document.activeElement).toBe(another());
    expect(quiet()).toBe(false);
  });

  it("takes focus without a ring after a pointer, until a key is pressed", () => {
    const rerender = start();
    button("Open files").focus();
    byPointer();
    rerender(<Idle file="IMG_0412.heic" />);
    expect(document.activeElement).toBe(another());
    expect(quiet()).toBe(true);
    byKeyboard();
    expect(document.activeElement).toBe(another());
    expect(quiet()).toBe(false);
  });

  it("shows the ring again when focus leaves and comes back", () => {
    const rerender = start();
    byPointer();
    rerender(<Idle file="IMG_0412.heic" />);
    expect(quiet()).toBe(true);
    button("Settings").focus();
    another().focus();
    expect(quiet()).toBe(false);
  });

  it("takes focus when nothing had it, as after a drop", () => {
    const rerender = start();
    expect(document.activeElement).toBe(document.body);
    rerender(<Idle file="IMG_0412.heic" />);
    expect(document.activeElement).toBe(another());
  });

  it("takes focus without a ring when there was no input yet, as for a drop at startup", async () => {
    vi.resetModules();
    const { RefusalBlock: Fresh } = await import("./RefusalBlock");
    const { I18nContext: FreshI18n } = await import("../../hooks/useI18n");
    render(
      <FreshI18n.Provider value={makeTranslator("en")}>
        <Fresh refusal={{ name: "IMG_0412.heic", format: "HEIC", reason: "patent", addon: true }} onOpen={vi.fn()} />
      </FreshI18n.Provider>,
    );
    expect(document.activeElement).toBe(another());
    expect(quiet()).toBe(true);
  });

  it("leaves focus on a control that is still on screen, for the first refusal and the next", () => {
    const rerender = start();
    button("Settings").focus();
    byKeyboard();
    rerender(<Idle file="IMG_0412.heic" />);
    expect(document.activeElement).toBe(button("Settings"));
    rerender(<Idle file="IMG_0413.heic" />);
    expect(document.activeElement).toBe(button("Settings"));
  });

  it("keeps focus when a second refusal replaces the first", () => {
    const rerender = start();
    byKeyboard();
    rerender(<Idle file="IMG_0412.heic" />);
    rerender(<Idle file="IMG_0413.heic" />);
    expect(screen.getByRole("region", { name: "IMG_0413.heic" }).contains(document.activeElement)).toBe(true);
    expect(document.activeElement).toBe(another());
  });

  it("takes lost focus back for a second refusal, but not for a redraw of the same one", () => {
    const rerender = start();
    byKeyboard();
    rerender(<Idle file="IMG_0412.heic" />);
    another().blur();
    rerender(<Idle file="IMG_0412.heic" />);
    expect(document.activeElement).toBe(document.body);
    rerender(<Idle file="IMG_0413.heic" />);
    expect(document.activeElement).toBe(another());
  });
});

describe("known unsupported formats", () => {
  it("finds a format by the file's extension, whatever its case", () => {
    expect(knownUnsupported("IMG_0412.HEIC")).toMatchObject({ name: "HEIC", reason: "patent" });
    expect(knownUnsupported("/d/holiday.arw")).toMatchObject({ name: "Camera RAW", reason: "would-edit-content" });
    expect(knownUnsupported("clip.wmv")).toMatchObject({ reason: "no-qualifying-engine" });
  });

  it("marks exactly the formats an add-on can convert", () => {
    expect(KNOWN_UNSUPPORTED.filter((entry) => entry.addon).map((entry) => entry.name)).toEqual(["HEIC", "AAC"]);
  });

  it("names nothing for an unknown extension, a supported one, or none", () => {
    expect(knownUnsupported("notes.xyz")).toBeNull();
    expect(knownUnsupported("orders.csv")).toBeNull();
    expect(knownUnsupported("README")).toBeNull();
    expect(knownUnsupported("")).toBeNull();
  });
});
