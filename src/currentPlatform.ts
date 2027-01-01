export type Platform = "windows" | "linux" | "macos";

export function detectPlatform(userAgent: string): Platform {
  if (/Mac OS X|Macintosh/.test(userAgent)) return "macos";
  if (/Linux|X11/.test(userAgent)) return "linux";
  return "windows";
}

let current = detectPlatform(navigator.userAgent);

export function platform(): Platform {
  return current;
}

export function setPlatform(next: Platform) {
  current = next;
}
