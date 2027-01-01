import { describe, expect, it } from "vitest";
import { createRequestQueue } from "./requestQueue";
import { deferred } from "./testing/deferred";

const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

describe("createRequestQueue", () => {
  it("keeps at most the limit outstanding and starts the rest as earlier ones finish", async () => {
    const enqueue = createRequestQueue(4);
    const gates = Array.from({ length: 300 }, () => deferred<void>());
    let started = 0;
    let outstanding = 0;
    let peak = 0;
    gates.forEach((gate) =>
      enqueue(() => {
        started++;
        outstanding++;
        peak = Math.max(peak, outstanding);
        return gate.promise.then(() => {
          outstanding--;
        });
      }),
    );
    expect(started).toBe(4);
    for (let i = 0; i < 300; i++) {
      gates[i].resolve();
      await settle();
      expect(started).toBe(Math.min(300, i + 5));
    }
    expect(peak).toBe(4);
    expect(outstanding).toBe(0);
  });

  it("drops a cancelled request that has not started and never starts it", async () => {
    const enqueue = createRequestQueue(1);
    const first = deferred<void>();
    const started: string[] = [];
    enqueue(() => (started.push("first"), first.promise));
    const second = enqueue(() => (started.push("second"), Promise.resolve()));
    enqueue(() => (started.push("third"), Promise.resolve()));
    second.cancel();
    first.resolve();
    await settle();
    expect(started).toEqual(["first", "third"]);
  });

  it("frees the slot when a request fails", async () => {
    const enqueue = createRequestQueue(1);
    const failing = enqueue(() => Promise.reject(new Error("decode failed")));
    const next = enqueue(() => Promise.resolve("ok"));
    await expect(failing.result).rejects.toThrow("decode failed");
    await expect(next.result).resolves.toBe("ok");
  });
});
