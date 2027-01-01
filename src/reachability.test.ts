import { describe, expect, it } from "vitest";

const sources = import.meta.glob<string>("./**/*.{ts,tsx}", { query: "?raw", import: "default", eager: true });

const exempt = (file: string) =>
  /\.test\.tsx?$/.test(file) || file.startsWith("./testing/") || file.startsWith("./tests/") || file === "./vite-env.d.ts";

function resolve(from: string, specifier: string, files: Set<string>) {
  const parts = from.split("/").slice(0, -1);
  for (const part of specifier.split("?")[0].split("/")) {
    if (part === "..") parts.pop();
    else if (part !== ".") parts.push(part);
  }
  const base = parts.join("/");
  return [base, `${base}.ts`, `${base}.tsx`, `${base}/index.ts`, `${base}/index.tsx`].find((path) => files.has(path));
}

function unreachable(all: Record<string, string>) {
  const files = new Set(Object.keys(all));
  const seen = new Set<string>();
  const queue = ["./main.tsx"];
  while (queue.length > 0) {
    const file = queue.pop()!;
    if (seen.has(file)) continue;
    seen.add(file);
    for (const [, specifier] of all[file].matchAll(/\b(?:from|import)\s*["'](\.{1,2}\/[^"']+)["']/g)) {
      const target = resolve(file, specifier, files);
      if (target) queue.push(target);
    }
  }
  return [...files].filter((file) => !exempt(file) && !seen.has(file)).sort();
}

describe("reachability", () => {
  it("reaches every non-test module under src from main.tsx", () => {
    expect(unreachable(sources)).toEqual([]);
  });

  it("names a module that nothing imports", () => {
    const orphan = "./components/Orphan.tsx";
    expect(unreachable({ ...sources, [orphan]: "export const Orphan = 1;" })).toEqual([orphan]);
  });
});
