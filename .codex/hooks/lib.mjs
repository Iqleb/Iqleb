export function patchPaths(command = "") {
  const paths = new Set();
  const header =
    /^[\p{White_Space}--[\n\r\p{Zl}\p{Zp}]]*\*\*\* (?:(?:Add|Update|Delete) File|Move to): (.+)$/gmv;
  for (const match of command.matchAll(header)) {
    paths.add(match[1].replace(/^\p{White_Space}+|\p{White_Space}+$/gu, "").replaceAll("\\", "/"));
  }
  return [...paths];
}
