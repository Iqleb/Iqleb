import { cleanup, render } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { KeymapContext, useBinding } from "./hooks/useKeymap";
import { ACTIONS, KEYMAP, resolveKeymap, type ActionId, type Keymap } from "./keymap";
import { detectPlatform, setPlatform } from "./platform";

const sources = import.meta.glob<string>(["./**/*.tsx", "./**/*.ts", "!./**/*.test.*"], {
  query: "?raw",
  import: "default",
  eager: true,
});

const HANDLED_BY_THE_SHELL: ActionId[] = ["nextRegion", "previousRegion"];

function Bound({ action }: { action: ActionId }) {
  return <button type="button" {...useBinding(action)} />;
}

function attributes(action: ActionId, keymap: Keymap = KEYMAP) {
  const { container } = render(
    <KeymapContext.Provider value={keymap}>
      <Bound action={action} />
    </KeymapContext.Provider>,
  );
  const button = container.querySelector("button")!;
  return [button.getAttribute("data-action"), button.getAttribute("aria-keyshortcuts")];
}

afterEach(() => {
  cleanup();
  setPlatform(detectPlatform(navigator.userAgent));
});

describe("aria-keyshortcuts", () => {
  it("comes from the registry for every action", () => {
    setPlatform("windows");
    for (const action of ACTIONS) expect(attributes(action)).toEqual([action, KEYMAP[action]]);
  });

  it("follows an override and disappears with an action that is turned off", () => {
    setPlatform("linux");
    const keymap = resolveKeymap({ open: "Control+Shift+O", help: null });
    expect(attributes("open", keymap)).toEqual(["open", "Control+Shift+O"]);
    expect(attributes("help", keymap)).toEqual(["help", null]);
  });

  it("names Meta on macOS", () => {
    setPlatform("macos");
    expect(attributes("open")).toEqual(["open", "Meta+O"]);
  });

  it("binds every action to a control, except those the shell handles itself", () => {
    const bound = new Set(
      Object.values(sources).flatMap((source) => [...source.matchAll(/useBinding\("(\w+)"\)/g)].map((match) => match[1])),
    );
    expect([...bound].sort()).toEqual(ACTIONS.filter((action) => !HANDLED_BY_THE_SHELL.includes(action)).sort());
  });

  it("is written nowhere by hand", () => {
    for (const [path, source] of Object.entries(sources)) {
      if (path === "./hooks/useKeymap.ts") continue;
      expect(source, path).not.toMatch(/aria-keyshortcuts|ariaKeyShortcuts/);
    }
  });
});
