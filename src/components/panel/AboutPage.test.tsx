import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { I18nContext } from "../../hooks/useI18n";
import { LANGS, makeTranslator, type Lang } from "../../i18n";
import { COMMAND_APP_INFO, COMMAND_OPEN_UPDATE_PAGE } from "../../ipc.generated";
import { loadAppInfo } from "../../platform";
import { AboutPage } from "./AboutPage";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) {
  this.open = true;
};

const t = makeTranslator("en");
const onNotices = vi.fn();

async function renderAbout(info: object | null, lang: Lang = "en") {
  invoke.mockImplementation((command: string) =>
    command === COMMAND_APP_INFO && info ? Promise.resolve(info) : Promise.reject(new Error("no host")),
  );
  await loadAppInfo();
  return render(
    <I18nContext.Provider value={makeTranslator(lang)}>
      <AboutPage onNotices={onNotices} />
    </I18nContext.Provider>,
  );
}

const update = () => document.querySelector('[data-about="update"] p')!.textContent;
const brand = () => [...document.querySelectorAll(".about__brand p")].map((line) => line.textContent);

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

describe("About page", () => {
  it("names the app, its version and its date beside the mark, then how to update, the details and the notices", async () => {
    await renderAbout({ version: "0.4.2", releaseDate: "2026-11-30", platform: "windows", installKind: "other" });
    expect(brand()).toEqual(["Iqleb 0.4.2 إقلب", "Released 30 November 2026"]);
    expect(screen.getByText("إقلب").getAttribute("lang")).toBe("ar");
    expect(screen.getAllByRole("heading", { level: 3 }).map((heading) => heading.textContent)).toEqual(["How to update", "Details", "Open-source notices"]);
    expect(screen.queryByRole("button", { name: t("updateCheck") })).toBeNull();
  });

  it("gives the licence, the promise and what it does with streams as labelled facts, and the notices, word for word", async () => {
    await renderAbout({ version: "0.4.2", arch: "x64", platform: "windows", installKind: "other" });
    expect([...document.querySelector("dl")!.children].map((child) => [child.tagName, child.textContent])).toEqual([
      ["DT", "Build"],
      ["DD", "0.4.2 · x64"],
      ["DT", "Publisher"],
      ["DD", "Not signed"],
      ["DT", "Licence"],
      ["DD", "Open source under the MIT License. ©\u00a02026\u00a0Ahed\u00a0Jneed."],
      ["DT", "Privacy"],
      ["DD", "Works offline. Iqleb’s own code contains no networking; the app window uses the system web view."],
      ["DT", "Video and audio"],
      ["DD", t("aboutCopyOnly")],
    ]);
    const notices = [...document.querySelectorAll(".about__notices li")].map((item) => item.textContent);
    expect(notices).toHaveLength(5);
    expect(notices[0]).toBe("Inter · Copyright 2016 The Inter Project Authors · SIL Open Font License 1.1");
    expect(notices[1]).toBe("Readex Pro · Copyright 2019 The Readex Pro Project Authors · SIL Open Font License 1.1");
    expect(notices[3]).toContain("Tabler Icons");
    expect(notices[4]).toBe("Apple Lossless Audio Codec decoder and encoder · Copyright (c) 2011 Apple Inc. · Apache License 2.0");
  });

  it("names the commit of the build and who signed it", async () => {
    await renderAbout({ version: "0.4.2", commit: "1a2b3c4d5", arch: "arm64", publisher: "Iqleb project", platform: "windows", installKind: "other" });
    expect(document.querySelector(".about__build")!.textContent).toBe("0.4.2 · arm64 · 1a2b3c4d5");
    expect(screen.getByText("Publisher").nextElementSibling!.textContent).toBe("Signed · Iqleb project");
  });

  it("leaves the version, the build and the publisher out when the host cannot give them", async () => {
    await renderAbout(null);
    expect(brand()).toEqual(["Iqleb إقلب"]);
    expect([...document.querySelectorAll("dt")].map((term) => term.textContent)).toEqual(["Licence", "Privacy", "Video and audio"]);
    expect(update()).toBe(t("aboutUpdate"));
  });

  it.each(LANGS.map(({ code }) => code))("dates the release under the name in the words of the status line, in %s", (lang) => {
    const say = makeTranslator(lang);
    expect(say("statusVersionReleased", { version: "0.4.2", date: "2026" }).toLowerCase()).toContain(say("aboutReleased", { date: "2026" }).toLowerCase());
  });

  it.each([
    ["windows-installer", "aboutUpdateInstaller"],
    ["windows-zip", "aboutUpdateZip"],
    ["deb", "aboutUpdateDeb"],
  ] as const)("tells a %s copy how to move to a newer version", async (installKind, step) => {
    await renderAbout({ version: "0.4.2", platform: "windows", installKind });
    expect(screen.getByRole("heading", { level: 3, name: t("aboutUpdateTitle") })).toBeTruthy();
    expect(update()).toBe(`${t("aboutUpdate")} ${t(step)}`);
    expect(update()).toContain("Iqleb never checks for updates itself. Iqleb’s own code contains no networking.");
  });

  it("gives another kind of copy the note with no install step", async () => {
    await renderAbout({ version: "0.4.2", platform: "linux", installKind: "other" });
    expect(update()).toBe(t("aboutUpdate"));
  });

  it("tells a microsoft-store copy that updates come through Microsoft Store with no update button", async () => {
    await renderAbout({ version: "0.4.2", platform: "windows", installKind: "microsoft-store", updatePageUrl: "https://example.test/releases" });
    expect(screen.queryByRole("button", { name: t("updateCheck") })).toBeNull();
    expect(screen.getByRole("heading", { level: 3, name: t("aboutUpdateTitle") })).toBeTruthy();
    expect(update()).toBe(t("aboutUpdateStore"));
    expect(update()).toContain("Iqleb never checks for updates. Iqleb’s own code contains no networking.");
    expect(document.body.textContent).not.toContain("github.com/Iqleb/Iqleb/releases");
  });

  it("shows the Arabic Microsoft Store update note without the GitHub releases address", async () => {
    await renderAbout({ version: "0.4.2", platform: "windows", installKind: "microsoft-store" }, "ar");
    expect(update()).toBe(makeTranslator("ar")("aboutUpdateStore"));
  });

  it("offers no link, no update button without an address from the host, and one row that opens the notices", async () => {
    const { container } = await renderAbout({ version: "0.4.2", platform: "windows", installKind: "deb" });
    expect(container.querySelector("a, kbd")).toBeNull();
    const buttons = screen.getAllByRole("button");
    expect(buttons.map((button) => button.textContent)).toEqual([t("aboutNoticesOpen")]);
    fireEvent.click(buttons[0]);
    expect(onNotices).toHaveBeenCalledOnce();
  });

  it("offers to open the host's update page in place of a printed address", async () => {
    const url = "https://example.test/releases";
    const { container } = await renderAbout({ version: "0.4.2", platform: "windows", installKind: "deb", updatePageUrl: url });
    expect(container.textContent).not.toContain("github.com");
    expect(container.querySelector("a")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: t("updateCheck") }));
    expect(screen.getByText(url)).toBeTruthy();
    invoke.mockClear();
    invoke.mockResolvedValue(undefined);
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: t("open") })));
    expect(invoke).toHaveBeenCalledExactlyOnceWith(COMMAND_OPEN_UPDATE_PAGE);
  });

  it("says an old copy may be out of date beside Check for updates, and Dismiss leaves focus there", async () => {
    await renderAbout({ version: "0.4.2", platform: "windows", installKind: "deb", updatePageUrl: "https://example.test/releases" });
    cleanup();
    const onDismiss = vi.fn();
    render(
      <I18nContext.Provider value={t}>
        <AboutPage onNotices={onNotices} onDismissBuildAge={onDismiss} />
      </I18nContext.Provider>,
    );
    expect(screen.getByText(t("aboutBuildAge"))).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: t("aboutBuildAgeDismiss") }));
    expect(onDismiss).toHaveBeenCalledOnce();
    expect(document.activeElement).toBe(screen.getByRole("button", { name: t("updateCheck") }));
  });

  it("says nothing about age unless it is asked to", async () => {
    await renderAbout({ version: "0.4.2", platform: "windows", installKind: "deb", updatePageUrl: "https://example.test/releases" });
    expect(screen.queryByText(t("aboutBuildAge"))).toBeNull();
    expect(screen.queryByRole("button", { name: t("aboutBuildAgeDismiss") })).toBeNull();
  });

  it("keeps the notice lines in English inside an Arabic page, and the full stop after MIT on the Arabic side", async () => {
    await renderAbout({ version: "0.4.2", platform: "windows", installKind: "other" }, "ar");
    for (const item of document.querySelectorAll(".about__notices li")) expect(item.getAttribute("lang")).toBe("en");
    expect(screen.getByText(makeTranslator("ar")("aboutLicenseLabel")).nextElementSibling!.textContent).toContain("\u2066MIT\u2069. ");
    expect(update()).toBe(makeTranslator("ar")("aboutUpdate"));
  });
});
