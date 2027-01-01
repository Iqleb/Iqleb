const COMMIT_HOOK = /^[^a-z0-9]*(co-authored-by:.*(claude|codex|copilot|chatgpt|gemini|anthropic|openai)|claude-session:|generated (with|by) \[?(claude|codex))/i;
const SESSION_LINK = /https?:\/\/claude\.ai\/code\/session_\w+/i;
const SESSION_LINE = /^<?https?:\/\/claude\.ai\/code\/session_\w+>?$/i;
const RULE = /^---+$/;
const FOOTER_LINE = /^(_|\*)[^_*\n]*\[[^\]\n]+\]\(https?:\/\/[^)\s]+\)[^_*\n]*\1$/;

function trimBlank(lines) {
  while (lines.length > 0 && lines.at(-1).trim() === "") lines.pop();
}

function authorPart(body) {
  const lines = body.split("\n").map((line) => line.trimEnd());
  trimBlank(lines);
  for (let first = true; ; first = false) {
    const footer = lines.length >= 2 && FOOTER_LINE.test(lines.at(-1).trim()) && RULE.test(lines.at(-2).trim());
    if (footer) {
      lines.length -= 2;
      trimBlank(lines);
    }
    if ((footer || first) && lines.length > 0 && SESSION_LINE.test(lines.at(-1).trim())) lines.pop();
    if (!footer) return lines.join("\n");
    trimBlank(lines);
  }
}

export function attributionDefects(body) {
  const defects = [];
  authorPart(body).split("\n").forEach((line, index) => {
    if (COMMIT_HOOK.test(line) || SESSION_LINK.test(line)) defects.push(`line ${index + 1} carries tool attribution or a session link in the author-written text (AGENTS.md; the commit-msg hook refuses the same patterns): ${line.trim()}`);
  });
  return defects;
}
