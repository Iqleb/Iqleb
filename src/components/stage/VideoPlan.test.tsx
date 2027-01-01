import { cleanup, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import { errorBody, errorTitle, makeTranslator } from "../../i18n";
import { Stage } from "../../testing/stagePanels";
import { DEFAULT_VIDEO_SELECTION } from "../../video";
import { VideoPlan } from "./VideoPlan";

afterEach(cleanup);

const t = makeTranslator("ar");

async function failure(error: { kind: string; message: string; fields: Record<string, string> }) {
  invoke.mockRejectedValue(error);
  render(
    <Stage lang="ar">
      <VideoPlan path="/d/clip.mov" target="mp4" selection={DEFAULT_VIDEO_SELECTION} stripMetadata onPlan={() => {}} />
    </Stage>,
  );
  await waitFor(() => expect(screen.getByRole("status").textContent).not.toBe(t("videoPlanChecking")));
  return screen.getByRole("status").textContent;
}

it("says in the user's language why a video could not be looked at", async () => {
  const error = { kind: "io", message: "Could not read '/d/clip.mov': Permission denied (os error 13)", fields: { path: "/d/clip.mov", detail: "Permission denied (os error 13)", detailTag: "foreign" } };
  expect(await failure(error)).toBe(errorBody(t, error));
  expect(errorBody(t, error)).not.toBe(error.message);
});

const refused = (refusal: string) => ({ kind: "video-refused", message: "'/d/clip.mov' is protected", fields: { refusal, message: "'/d/clip.mov' is protected" } });

it("says what to do about a video the engine refuses", async () => {
  expect(await failure(refused("video-protected"))).toBe(t("errorBodyVideoProtected"));
});

it("names a refusal that has no translated sentence instead of showing the engine's", async () => {
  expect(await failure(refused("video-unheard-of"))).toBe(errorTitle(t, "video-refused"));
});
