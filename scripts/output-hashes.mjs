import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";

function hashFile(file, buffer) {
  const hash = createHash("sha256");
  const fd = fs.openSync(file, "r");
  try {
    let count;
    while ((count = fs.readSync(fd, buffer)) > 0) {
      hash.update(buffer.subarray(0, count));
    }
    return hash.digest("hex");
  } finally {
    fs.closeSync(fd);
  }
}

export function outputHashes(root, ignore = []) {
  const ignored = new Set(ignore);
  const files = new Map();
  let buffer;
  function visit(dir) {
    for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
      const file = path.join(dir, entry.name);
      if (entry.isDirectory()) {
        visit(file);
        continue;
      }
      const key = path.relative(root, file).split(path.sep).join("/");
      if (ignored.has(key)) continue;
      buffer ??= Buffer.allocUnsafe(64 * 1024);
      files.set(key, hashFile(file, buffer));
    }
  }
  visit(root);
  return files;
}
