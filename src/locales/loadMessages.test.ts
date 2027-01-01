import { expect, it, vi } from "vitest";

it("starts with English alone and adds a language when it is loaded", async () => {
  vi.resetModules();
  const { en, loadMessages, MESSAGES } = await import("./index");
  expect(Object.keys(MESSAGES)).toEqual(["en"]);
  await loadMessages("fr");
  expect(Object.keys(MESSAGES)).toEqual(["en", "fr"]);
  expect(Object.keys(MESSAGES.fr).sort()).toEqual(Object.keys(en).sort());
  const loaded = MESSAGES.fr;
  await loadMessages("fr");
  expect(MESSAGES.fr).toBe(loaded);
});
