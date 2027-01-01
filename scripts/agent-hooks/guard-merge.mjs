import { readLocks } from "../merge-lock.mjs";
import { readStdin } from "./lib.mjs";

const START = String.raw`(?:^|[\n;&|(]|\s--\s|\b(?:ba)?sh\s+-\w*c\s+["'])\s*(?:(?:\w+=\S*|if|elif|else|while|until|then|do|!|\{|time|env|sudo|nohup|setsid|timeout\s+\S+)\s+)*`;
const GH_FLAGS = String.raw`(?:\s+-\S+(?:\s+[^\s-]\S*)?)*`;
const HEREDOC_TEXT = /<<-?\s*(['"]?)(\w+)\1([^\n]*)[\s\S]*?\n\s*\2\b/g;
const MERGE_COMMANDS = [
  String.raw`gh${GH_FLAGS}\s+pr${GH_FLAGS}\s+merge\b`,
  String.raw`gh\s+api\b[^\n;&|]*\bpulls/[^\s/]+/merge\b`,
  String.raw`git(?:\s+-[cC]\s+\S+|\s+--\S+)*\s+push\b[^\n;&|#]*(?:[\s:+"']|refs/heads/)main(?![\w./:-])`,
].map((command) => new RegExp(START + command));

export function mergeDenial({ session_id: session, tool_name: tool = "", tool_input: input }, read = readLocks) {
  const command = String(input?.command ?? "").replace(HEREDOC_TEXT, "$3").replace(/[\\`]\r?\n/g, " ");
  if (!tool.endsWith("merge_pull_request") && !MERGE_COMMANDS.some((pattern) => pattern.test(command))) return "";
  let holder;
  try {
    [holder] = read();
  } catch {
    return "";
  }
  if (!holder || holder.session === session) return "";
  return (
    `Not merged: session ${holder.session} holds the merge lock until ${holder.expires}, and a merge now would restart its check. ` +
    "Open or queue the pull request and go on, or merge after that. See docs/contributing/merge-lock.md."
  );
}

export async function runMergeGuard(onDeny) {
  const reason = mergeDenial(JSON.parse(await readStdin()));
  if (reason) onDeny(reason);
}
