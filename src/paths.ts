import { displayName } from "./names";

const separatorOf = (path: string) => (path.includes("\\") ? "\\" : "/");

export function folderOf(path: string): string {
  const cut = path.lastIndexOf(separatorOf(path));
  return cut > 0 ? path.slice(0, cut) : path.slice(0, cut + 1);
}

export function sharedFolder([first, ...rest]: readonly string[]): string {
  const separator = separatorOf(first);
  let folder = folderOf(first);
  while (!rest.every((path) => path.startsWith(folder.endsWith(separator) ? folder : folder + separator))) {
    const above = folderOf(folder);
    if (above === folder || (separator === "\\" && above.length < 2)) return folderOf(first);
    folder = above;
  }
  return folder;
}

export function cutPath(path: string, max = 48): string {
  const separator = separatorOf(path);
  if (path.length <= max || !path.includes(separator)) return displayName(path);
  const parts = path.split(separator);
  let kept = parts.pop() ?? "";
  while (parts.length > 0 && kept.length + parts[parts.length - 1].length + 3 <= max) kept = `${parts.pop()}${separator}${kept}`;
  return displayName(`…${separator}${kept}`);
}
