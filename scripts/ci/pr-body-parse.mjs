export const FULL = /^[0-9a-f]{40}$/i;
export const PREFIX = /^[0-9a-f]{12,40}$/i;
export const RUN_PREFIX = /^[0-9a-f]{8,40}$/i;
export const CLOSING_KEYWORD = /^[\s>*-]*(?:closes|fixes|resolves)\s+#\d+/im;
export const KEYWORD_LINE = /^[\s>*-]*(?:closes|fixes|resolves|refs)\s+#\d+/i;
export const RUN_KINDS = ["differential", "mutation sweep", "corpus replay"];
const SUMMARY_TITLE = /^=== preflight summary/;
const CLOSING_REF = /\b(?:close[sd]?|fix(?:e[sd])?|resolve[sd]?):?\s+#(\d+)/gi;
const FENCE = /^ {0,3}(`{3,}(?!.*`)|~{3,})/;

export function closingRefs(body) {
  const refs = [];
  let fence = "";
  for (const line of body.split("\n")) {
    const marker = line.match(FENCE)?.[1] ?? "";
    if (!fence && marker) fence = marker;
    else if (fence && marker[0] === fence[0] && marker.length >= fence.length && line.trim() === marker) fence = "";
    else if (!fence) {
      for (const match of line.replace(/(`+).*?\1/g, " ").matchAll(CLOSING_REF)) refs.push({ number: Number(match[1]), line });
    }
  }
  return refs;
}

export function proseClosingRefs(body) {
  return closingRefs(body).filter((ref) => !CLOSING_KEYWORD.test(ref.line));
}

export function field(body, name) {
  const match = body.match(new RegExp(`^[\\s>*-]*\\*{0,2}${name}(?: sha)?(?: \\([^)]*\\))?\\*{0,2}:\\*{0,2}\\s*(\\S+)`, "im"));
  return match?.[1].replace(/^[`*]+|[`*]+$/g, "");
}

export function kindField(body, name, kind) {
  const match = body.match(new RegExp(`^[\\s>*-]*\\*{0,2}${name} \\(${kind}\\)\\*{0,2}:\\*{0,2}[ \\t]*(.*)$`, "im"));
  return match?.[1].replace(/[`*]/g, "").trim();
}

export function summaryLines(body) {
  const lines = body.split("\n");
  let start = lines.findIndex((line) => SUMMARY_TITLE.test(line));
  if (start < 0) start = lines.findIndex((line) => /^HEAD\s+[0-9a-f]{12,}/i.test(line)) - 1;
  if (start < 0) return null;
  const end = lines.findIndex((line, i) => i > start && line.startsWith("```"));
  return lines.slice(start + 1, end < 0 ? undefined : end);
}

export function section(body, title) {
  const match = body.match(new RegExp(`^#+\\s*${title}\\s*$([\\s\\S]*?)(?=^#+\\s|(?![\\s\\S]))`, "im"));
  return match === null ? null : match[1].trim();
}
