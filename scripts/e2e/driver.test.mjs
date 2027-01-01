import assert from "node:assert/strict";
import { test } from "node:test";
import { createDriver, parseChord } from "./driver.mjs";

test("a chord names its key, key code and modifier bits", () => {
  assert.deepEqual(parseChord("Control+,"), { key: ",", code: "Comma", keyCode: 188, text: ",", modifiers: 2 });
  assert.deepEqual(parseChord("Escape"), { key: "Escape", code: "Escape", keyCode: 27, modifiers: 0 });
  assert.equal(parseChord("Control+Shift+k").modifiers, 10);
  assert.throws(() => parseChord("Hyper+k"), /unknown modifier 'Hyper'/);
  assert.throws(() => parseChord("F13"), /unknown key 'F13'/);
});

test("the help and region keys, the row and column keys and the terminal chord name a real key", () => {
  assert.deepEqual(
    ["F1", "F6", "Home", "End", "ArrowLeft", "ArrowRight", "Control+`"].map((chord) => {
      const { key, code, keyCode, modifiers } = parseChord(chord);
      return [key, code, keyCode, modifiers];
    }),
    [
      ["F1", "F1", 112, 0],
      ["F6", "F6", 117, 0],
      ["Home", "Home", 36, 0],
      ["End", "End", 35, 0],
      ["ArrowLeft", "ArrowLeft", 37, 0],
      ["ArrowRight", "ArrowRight", 39, 0],
      ["`", "Backquote", 192, 2],
    ],
  );
});

function fakeCdp(values) {
  const sent = [];
  return {
    sent,
    async send(method, params) {
      sent.push({ method, params });
      const value = values.shift();
      if (value instanceof Error) return { exceptionDetails: { exception: { description: value.message } } };
      return { result: { value } };
    },
  };
}

test("evaluate sends a function with its arguments and returns the value", async () => {
  const cdp = fakeCdp([42]);
  assert.equal(await createDriver(cdp).evaluate((a, b) => a + b, 40, 2), 42);
  assert.equal(cdp.sent[0].params.expression, "((a, b) => a + b)(...[40,2])");
  assert.equal(cdp.sent[0].params.awaitPromise, true);
});

test("evaluate turns a page exception into an error", async () => {
  await assert.rejects(createDriver(fakeCdp([new Error("boom")])).evaluate("x"), /page threw: boom/);
});

test("hovering moves the mouse to the element's centre and presses nothing", async () => {
  const cdp = fakeCdp([{ x: 30, y: 12 }, { x: 30, y: 12 }]);
  await createDriver(cdp).hover(".status");
  assert.deepEqual(cdp.sent.filter(({ method }) => method === "Input.dispatchMouseEvent").map(({ params }) => params), [{ type: "mouseMoved", x: 30, y: 12 }]);
});

test("a drag presses at the element's centre, moves with the button held and releases where it ends", async () => {
  const cdp = fakeCdp([{ x: 100, y: 40 }, { x: 100, y: 40 }]);
  await createDriver(cdp).drag(".handle", -80, 8);
  const mouse = cdp.sent.filter(({ method }) => method === "Input.dispatchMouseEvent").map(({ params }) => params);
  assert.deepEqual(mouse.slice(0, 2).map(({ type, x, y, buttons }) => [type, x, y, buttons ?? 0]), [["mouseMoved", 100, 40, 0], ["mousePressed", 100, 40, 1]]);
  const moves = mouse.slice(2, -1);
  assert.ok(moves.length > 2 && moves.every(({ type, buttons }) => type === "mouseMoved" && buttons === 1), JSON.stringify(moves));
  assert.deepEqual([moves.at(-1).x, moves.at(-1).y], [20, 48]);
  assert.deepEqual([mouse.at(-1).type, mouse.at(-1).x, mouse.at(-1).y, mouse.at(-1).buttons], ["mouseReleased", 20, 48, 0]);
});

test("waitFor returns the first truthy value and names what timed out", async () => {
  assert.equal(await createDriver(fakeCdp([false, null, "ready"])).waitFor("x"), "ready");
  await assert.rejects(
    createDriver(fakeCdp(Array(100).fill(false))).waitFor("x", { timeoutMs: 150, what: "the done face" }),
    /timed out after 150ms waiting for the done face/,
  );
});
