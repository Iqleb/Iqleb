import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { setPlatform } from "./platform";
import { completeInput } from "./webkitInput";

const focused = vi.spyOn(HTMLElement.prototype, "focus").mockImplementation(() => {});
const plain = HTMLElement.prototype.focus;
const presses: unknown[] = [];
document.addEventListener("pointerdown", ({ target, pointerId, button, clientX, clientY }) => presses.push([target, pointerId, button, clientX, clientY]));
let button: HTMLButtonElement;

beforeEach(() => {
  button = document.body.appendChild(document.createElement("button"));
});

afterEach(() => {
  button.remove();
  presses.length = 0;
  focused.mockClear();
});

const press = (type: string) => button.dispatchEvent(new MouseEvent(type, { bubbles: true, button: 0, clientX: 30, clientY: 40 }));

describe("the input of the web view", () => {
  it("stays as it is on Windows", () => {
    setPlatform("windows");
    completeInput();
    press("mousedown");
    expect(presses).toEqual([]);
    expect(HTMLElement.prototype.focus).toBe(plain);
  });

  it("gets the pointerdown on Linux that WebKitGTK leaves out of the press after a drop-down list", () => {
    setPlatform("linux");
    completeInput();
    press("pointerdown");
    press("mousedown");
    expect(presses.splice(0)).toHaveLength(1);
    press("mousedown");
    expect(presses).toEqual([[button, 1, 0, 30, 40]]);
  });

  it("gets nothing more when a press has its pointerdown", () => {
    for (let time = 0; time < 2; time++) {
      press("pointerdown");
      press("mousedown");
    }
    expect(presses).toHaveLength(2);
  });

  it("shows the focus ring on Linux when the last input was a key, also for a focus that comes later, and not after a press or a chord", async () => {
    const key = (init: KeyboardEventInit) => document.dispatchEvent(new KeyboardEvent("keydown", init));
    key({ key: "ArrowDown" });
    key({ key: "l", ctrlKey: true });
    await new Promise((later) => window.setTimeout(later));
    button.focus({ preventScroll: true });
    press("pointerdown");
    key({ key: "l", ctrlKey: true });
    button.focus();
    expect(focused.mock.calls).toEqual([[{ preventScroll: true, focusVisible: true }], [undefined]]);
  });
});
