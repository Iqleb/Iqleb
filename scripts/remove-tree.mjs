import fs from "node:fs";

const BUSY = new Set(["EBUSY", "EPERM", "ENOTEMPTY"]);

export function removeTree(dir, { retries = 5, delayMs = 200 } = {}) {
  for (let attempt = 0; ; attempt += 1) {
    try {
      return fs.rmSync(dir, { recursive: true, force: true });
    } catch (error) {
      if (!BUSY.has(error.code) || attempt >= retries) throw error;
      Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, delayMs);
    }
  }
}
