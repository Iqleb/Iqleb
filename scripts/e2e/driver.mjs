import fs from "node:fs";

const POINTER_SETTLE_MS = 600;
const DRAG_MOVES = 8;

const KEYS = {
  Enter: { code: "Enter", keyCode: 13, text: "\r" },
  Escape: { code: "Escape", keyCode: 27 },
  Tab: { code: "Tab", keyCode: 9 },
  End: { code: "End", keyCode: 35 },
  Home: { code: "Home", keyCode: 36 },
  ArrowLeft: { code: "ArrowLeft", keyCode: 37 },
  ArrowUp: { code: "ArrowUp", keyCode: 38 },
  ArrowRight: { code: "ArrowRight", keyCode: 39 },
  ArrowDown: { code: "ArrowDown", keyCode: 40 },
  F1: { code: "F1", keyCode: 112 },
  F6: { code: "F6", keyCode: 117 },
  ",": { code: "Comma", keyCode: 188, text: "," },
  "`": { code: "Backquote", keyCode: 192, text: "`" },
};
const MODIFIERS = { Alt: 1, Control: 2, Meta: 4, Shift: 8 };

export function parseChord(chord) {
  const parts = chord.split("+");
  const key = parts.pop();
  let modifiers = 0;
  for (const part of parts) {
    if (!(part in MODIFIERS)) throw new Error(`unknown modifier '${part}' in '${chord}'`);
    modifiers |= MODIFIERS[part];
  }
  const known = KEYS[key] ?? (key.length === 1 ? { code: `Key${key.toUpperCase()}`, keyCode: key.toUpperCase().charCodeAt(0), text: key } : null);
  if (!known) throw new Error(`unknown key '${key}' in '${chord}'`);
  return { key, modifiers, ...known };
}

export const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

export function dragPath({ x, y }, dx, dy = 0) {
  return Array.from({ length: DRAG_MOVES }, (_, i) => ({ x: x + (dx * (i + 1)) / DRAG_MOVES, y: y + (dy * (i + 1)) / DRAG_MOVES }));
}

export function pageHelpers(evaluate) {
  const waitFor = async (code, { timeoutMs = 15000, what, args = [] } = {}) => {
    const deadline = Date.now() + timeoutMs;
    let last;
    for (;;) {
      try {
        last = await evaluate(code, ...args);
        if (last) return last;
      } catch (error) {
        last = error.message;
      }
      if (Date.now() > deadline) {
        throw new Error(`timed out after ${timeoutMs}ms waiting for ${what ?? String(code)} (last: ${JSON.stringify(last)})`);
      }
      await sleep(100);
    }
  };

  const centre = (selector) =>
    waitFor(
      (sel) => {
        const element = document.querySelector(sel);
        if (!element) return null;
        element.scrollIntoView({ block: "center", inline: "center" });
        const box = element.getBoundingClientRect();
        if (box.width === 0 || box.height === 0) return null;
        return { x: box.left + box.width / 2, y: box.top + box.height / 2 };
      },
      { what: `a visible ${selector}`, args: [selector] },
    );

  const settledCentre = async (selector) => {
    await centre(selector);
    await sleep(POINTER_SETTLE_MS);
    return centre(selector);
  };

  const text = (selector) =>
    evaluate((sel) => {
      const element = document.querySelector(sel);
      return element ? element.innerText : null;
    }, selector);

  return { waitFor, settledCentre, text };
}

export function createDriver(cdp) {
  const evaluate = async (code, ...args) => {
    const expression = typeof code === "function" ? `(${code})(...${JSON.stringify(args)})` : code;
    const { result, exceptionDetails } = await cdp.send("Runtime.evaluate", {
      expression,
      awaitPromise: true,
      returnByValue: true,
      userGesture: true,
    });
    if (exceptionDetails) {
      const message = exceptionDetails.exception?.description ?? exceptionDetails.text;
      throw new Error(`page threw: ${message}`);
    }
    return result.value;
  };

  const { waitFor, settledCentre, text } = pageHelpers(evaluate);

  const mouse = (type, { x, y }, held = {}) => cdp.send("Input.dispatchMouseEvent", { type, x, y, ...held });

  const dragAlong = async (from, moves) => {
    await mouse("mouseMoved", from);
    await mouse("mousePressed", from, { button: "left", buttons: 1, clickCount: 1 });
    for (const point of moves) await mouse("mouseMoved", point, { button: "left", buttons: 1 });
    await mouse("mouseReleased", moves.at(-1) ?? from, { button: "left", buttons: 0, clickCount: 1 });
  };

  const click = async (selector) => dragAlong(await settledCentre(selector), []);

  const hover = async (selector) => mouse("mouseMoved", await settledCentre(selector));

  const drag = async (selector, dx, dy) => {
    const from = await settledCentre(selector);
    await dragAlong(from, dragPath(from, dx, dy));
  };

  const press = async (chord) => {
    const { key, code, keyCode, text, modifiers } = parseChord(chord);
    const common = { key, code, windowsVirtualKeyCode: keyCode, nativeVirtualKeyCode: keyCode, modifiers };
    await cdp.send("Input.dispatchKeyEvent", { type: text && !modifiers ? "keyDown" : "rawKeyDown", text: modifiers ? undefined : text, ...common });
    await cdp.send("Input.dispatchKeyEvent", { type: "keyUp", ...common });
  };

  const screenshot = async (file) => {
    const { data } = await cdp.send("Page.captureScreenshot", { format: "png" });
    fs.writeFileSync(file, Buffer.from(data, "base64"));
  };

  return { evaluate, click, hover, drag, press, waitFor, text, screenshot };
}
