import { afterEach, describe, expect, it, vi } from "vitest";
import { copyText } from "./clipboard";

const setClipboard = (value: unknown) => Object.defineProperty(navigator, "clipboard", { configurable: true, value });

function command(result: boolean | Error) {
  const seen: { value: string; selected: string; hidden: boolean }[] = [];
  document.execCommand = vi.fn((name: string) => {
    const field = document.activeElement as HTMLTextAreaElement;
    seen.push({
      value: `${name}:${field.value}`,
      selected: field.value.slice(field.selectionStart, field.selectionEnd),
      hidden: field.className === "visually-hidden",
    });
    if (result instanceof Error) throw result;
    return result;
  });
  return seen;
}

afterEach(() => {
  document.body.replaceChildren();
});

describe("copy text", () => {
  it("writes to the clipboard at once and needs nothing else when that works", async () => {
    const writeText = vi.fn((_text: string) => Promise.resolve());
    setClipboard({ writeText });
    const seen = command(true);
    const copying = copyText("a\nb");
    expect(writeText).toHaveBeenCalledWith("a\nb");
    expect(await copying).toBe(true);
    expect(seen).toEqual([]);
  });

  it("falls back to the copy command on a hidden selected field, then puts the focus back", async () => {
    setClipboard({ writeText: () => Promise.reject(new Error("denied")) });
    const button = document.body.appendChild(document.createElement("button"));
    button.focus();
    const seen = command(true);
    expect(await copyText("a\nb")).toBe(true);
    expect(seen).toEqual([{ value: "copy:a\nb", selected: "a\nb", hidden: true }]);
    expect(document.querySelector("textarea")).toBeNull();
    expect(document.activeElement).toBe(button);
  });

  it("puts the focus back quietly, so the button's tooltip does not open over what is said next", async () => {
    setClipboard({ writeText: () => Promise.reject(new Error("denied")) });
    const button = document.body.appendChild(document.createElement("button"));
    button.focus();
    const quiet: boolean[] = [];
    button.addEventListener("focus", () => quiet.push(button.hasAttribute("data-quiet-focus")));
    command(false);
    await copyText("x");
    expect(quiet).toEqual([true]);
    expect(button.hasAttribute("data-quiet-focus")).toBe(false);
  });

  it("uses the copy command when the page has no clipboard", async () => {
    setClipboard(undefined);
    const seen = command(true);
    expect(await copyText("x")).toBe(true);
    expect(seen).toHaveLength(1);
  });

  it.each([false, new Error("blocked")])("says so when both ways are refused (%s)", async (result) => {
    setClipboard({ writeText: () => Promise.reject(new Error("denied")) });
    command(result);
    expect(await copyText("x")).toBe(false);
    expect(document.querySelector("textarea")).toBeNull();
  });
});
