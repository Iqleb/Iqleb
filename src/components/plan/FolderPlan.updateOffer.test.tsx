import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { makeTranslator } from "../../i18n";
import type { AppInfo, FileSkip } from "../../ipc.generated";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(() => Promise.resolve(null)) }));
vi.mock("../../platform", async (load) => ({
  ...(await load<typeof import("../../platform")>()),
  appInfo: () => ({ installKind: "other", updatePageUrl: "https://example.test/p?a=1" }) as AppInfo,
}));

import { folderPlan, handlers, ready } from "../../testing/folderPlan";
import { Stage } from "../../testing/stagePanels";

const t = makeTranslator("en");
const offers = () => screen.queryAllByRole("button", { name: /Iqleb supports|Check for updates/ }).map((button) => button.textContent);
const show = (...names: string[]) =>
  render(
    <Stage>
      {folderPlan(
        ready((phase) => ({
          ...phase,
          plan: {
            ...phase.plan,
            files: [...phase.plan.files, ...names.map((name) => ({ ...phase.plan.files[0], path: `/d/shoot/${name}`, format: undefined, skip: { kind: "unknown-extension" } as FileSkip }))],
          },
        })),
        handlers(),
      )}
    </Stage>,
  );

afterEach(cleanup);

describe("the folder plan's offer", () => {
  it("is one action naming the extension its unsupported files share", () => {
    show("a.xyz", "b.xyz");
    expect(offers()).toEqual([t("updateCheckSupports", { extension: "xyz" })]);
  });

  it("is one plain check for several extensions", () => {
    show("a.xyz", "b.abc");
    expect(offers()).toEqual([t("updateCheck")]);
  });

  it("is absent when nothing skipped can be asked about", () => {
    show();
    expect(offers()).toEqual([]);
  });
});
