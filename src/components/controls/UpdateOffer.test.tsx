import { invoke } from "@tauri-apps/api/core";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { makeTranslator } from "../../i18n";
import { COMMAND_OPEN_UPDATE_PAGE, type AppInfo } from "../../ipc.generated";
import { appInfo } from "../../platform";
import { ErrorNotice } from "../bar/ErrorNotice";
import { FailedFace } from "../bar/ActionBar";
import { RefusalBlock } from "../stage/RefusalBlock";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(() => Promise.resolve()) }));
vi.mock("../../platform", async (load) => ({ ...(await load<typeof import("../../platform")>()), appInfo: vi.fn() }));

HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) {
  this.open = true;
};

const t = makeTranslator("en");
const page = "https://example.test/releases?from=app";
const press = (name: string) => act(async () => void fireEvent.click(screen.getByRole("button", { name })));
const supports = (extension: string) => t("updateCheckSupports", { extension });
const refused = { name: "old.doc", format: "DOC", reason: "no-qualifying-engine" as const, addon: false };
const unknown = { kind: "unsupported-input" as const, message: "m", fields: { name: "notes.xyz" } };
const surfaces = [
  ["the refusal block", <RefusalBlock refusal={refused} onOpen={() => {}} />, "doc"],
  ["the error notice", <ErrorNotice error={unknown} onDismiss={() => {}} />, "xyz"],
  ["the failed bar", <FailedFace error={unknown} onRetry={() => {}} />, "xyz"],
] as const;

beforeEach(() => void vi.mocked(appInfo).mockReturnValue({ installKind: "other", updatePageUrl: page } as AppInfo));
afterEach(cleanup);

describe("the offer to check for support", () => {
  it.each(surfaces)("on %s shows the exact address and opens it", async (_, surface, extension) => {
    render(surface);
    await press(supports(extension));
    expect(screen.getByRole("dialog", { name: t("updateCheck") })).toBeTruthy();
    expect(screen.getByText(`${page}&ext=${extension}`)).toBeTruthy();
    await press(t("open"));
    expect(invoke).toHaveBeenCalledWith(COMMAND_OPEN_UPDATE_PAGE, { extension });
    expect(document.activeElement).toBe(screen.getByRole("button", { name: supports(extension) }));
  });

  it.each(surfaces)("on %s is absent from a Microsoft Store install", (_, surface, extension) => {
    vi.mocked(appInfo).mockReturnValue({ installKind: "microsoft-store", updatePageUrl: page } as AppInfo);
    render(surface);
    expect(screen.queryByRole("button", { name: supports(extension) })).toBeNull();
  });

  it("asks without an extension for a missing column type", async () => {
    render(<ErrorNotice error={{ kind: "unsupported-arrow-column", message: "m", fields: {} }} onDismiss={() => {}} />);
    await press(t("updateCheck"));
    expect(screen.getByText(page)).toBeTruthy();
    await press(t("open"));
    expect(invoke).toHaveBeenLastCalledWith(COMMAND_OPEN_UPDATE_PAGE, undefined);
  });

  it("leaves the refusal's focus on Choose another file", () => {
    render(<RefusalBlock refusal={refused} onOpen={() => {}} />);
    expect(document.activeElement).toBe(screen.getByRole("button", { name: t("chooseAnother") }));
  });
});
