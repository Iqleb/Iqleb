import { afterEach, describe, expect, it } from "vitest";
import { detectPlatform, platform, setPlatform } from "./platform";

const WINDOWS = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.0.0 Safari/537.36 Edg/142.0.0.0";
const LINUX = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Safari/605.1.15";
const MACOS = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko)";

describe("platform", () => {
  const initial = platform();
  afterEach(() => setPlatform(initial));

  it("reads the platform from the user agent", () => {
    expect(detectPlatform(WINDOWS)).toBe("windows");
    expect(detectPlatform(LINUX)).toBe("linux");
    expect(detectPlatform(MACOS)).toBe("macos");
  });

  it("falls back to windows for an unknown user agent", () => {
    expect(detectPlatform("")).toBe("windows");
    expect(detectPlatform("Mozilla/5.0 (jsdom)")).toBe("windows");
  });

  it("starts from the navigator and takes a later override", () => {
    expect(initial).toBe(detectPlatform(navigator.userAgent));
    setPlatform("linux");
    expect(platform()).toBe("linux");
    setPlatform("macos");
    expect(platform()).toBe("macos");
  });
});
