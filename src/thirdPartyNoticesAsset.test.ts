// @vitest-environment node
import { describe, expect, it } from "vitest";
import notices from "../THIRD-PARTY-NOTICES.md?raw";

const configPath = "../vite.config.ts";

describe("third-party notices asset", () => {
  it("emits the root notices into the licenses folder of the build", async () => {
    const config = (await import(configPath)).default;
    const plugin = config.plugins
      .flat()
      .find((each: { name: string }) => each.name === "third-party-notices-asset");
    const emitted: unknown[] = [];

    plugin.generateBundle.call({ emitFile: (file: unknown) => emitted.push(file) });

    expect(emitted).toEqual([
      { type: "asset", fileName: "licenses/THIRD-PARTY-NOTICES.md", source: notices },
    ]);
  });
});
