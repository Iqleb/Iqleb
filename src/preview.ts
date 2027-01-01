import type { PreviewBlock } from "./ipc.generated";

type ListItem = { level: number; text: string };

export type ReadingItem =
  | { kind: "page"; page: number }
  | { kind: "heading"; level: number; text: string }
  | { kind: "paragraph"; text: string }
  | { kind: "quote"; text: string }
  | { kind: "list"; items: ListItem[] }
  | { kind: "code"; text: string }
  | { kind: "table"; rows: string[][] }
  | { kind: "scanned"; first: number; last: number }
  | { kind: "picture"; text: string };

export function readingItems(blocks: PreviewBlock[]): ReadingItem[] {
  const paged = new Set(blocks.map((block) => block.page).filter((page) => page !== null)).size > 1;
  const items: ReadingItem[] = [];
  let page: number | null = null;
  for (const block of blocks) {
    if (block.kind === "image" && block.text.trim() === "") continue;
    const last = items.at(-1);
    if (block.kind === "imagePage") {
      if (block.page === null) continue;
      if (last?.kind === "scanned" && last.last + 1 === block.page) last.last = block.page;
      else items.push({ kind: "scanned", first: block.page, last: block.page });
      page = block.page;
      continue;
    }
    if (paged && block.page !== null && block.page !== page) {
      items.push({ kind: "page", page: block.page });
      page = block.page;
    }
    const previous = items.at(-1);
    const level = Math.max(1, block.level ?? 1);
    if (block.kind === "heading") items.push({ kind: "heading", level, text: block.text });
    else if (block.kind === "quote") items.push({ kind: "quote", text: block.text });
    else if (block.kind === "listItem") {
      if (previous?.kind === "list") previous.items.push({ level, text: block.text });
      else items.push({ kind: "list", items: [{ level, text: block.text }] });
    } else if (block.kind === "code") {
      if (previous?.kind === "code") previous.text += `\n${block.text}`;
      else items.push({ kind: "code", text: block.text });
    } else if (block.kind === "tableRow") {
      const cells = block.text.split("\t");
      if (previous?.kind === "table") previous.rows.push(cells);
      else items.push({ kind: "table", rows: [cells] });
    } else if (block.kind === "image") items.push({ kind: "picture", text: block.text.trim() });
    else items.push({ kind: "paragraph", text: block.text });
  }
  return items;
}
