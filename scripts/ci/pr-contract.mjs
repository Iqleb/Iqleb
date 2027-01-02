import { CLOSING_KEYWORD, KEYWORD_LINE } from "./pr-body-parse.mjs";

export const SECTIONS = ["Behavior and scope", "Falsifying scenario", "Risks and coverage gaps"];
export const APPLICABLE_SECTIONS = ["Native manual evidence", "Independent fixtures"];
export const RUN_PATH = /^(?:core|iqleb-image)\/src\//;
export const READER_PATH = /^(?:core\/src\/read[/.]|iqleb-image\/src\/)/;
const NATIVE_PATH = /^src-tauri\/.*(?<!\.md)$|^xtask\/src\/sparse_manifest|^scripts\/windows\/|\/src\/(?:.*\/)?windows\w*(?:\/|\.rs$)/;
const PROSE_PATH = /\.md$|^docs\//;
const HIGH_RISK = [
  ["reads untrusted files", READER_PATH],
  ["parses untrusted file content", /^core\/src\/(?:archive|audio|comic|deck_image|document_security|font|image|image_icon|image_pdf|iso_bmff|rich_content|shared_archive|sniff|subtitle|video)(?:\/|\.rs$)/],
  ["dependency, lockfile or toolchain", /(?:^|\/)Cargo\.(?:toml|lock)$|^(?:pnpm-lock\.yaml|pnpm-workspace\.yaml|package\.json|deny\.toml|rust-toolchain\.toml)$|^\.cargo\//],
  ["desktop permissions, packaging or shell integration", /^src-tauri\/(?:tauri(?:\.\w+)?\.conf\.json$|capabilities\/|windows\/|shell-ext\/)|^xtask\/src\/sparse_manifest|^scripts\/windows\//],
  ["merge gate, verification policy or credentials", /(?:^|\/)(?:AGENTS|CLAUDE)\.md$|^scripts\/(?:watch-command|mutation-sweep|diff-fixtures|diff-run)[\w.-]*\.mjs$|^scripts\/(?:ci|agent-hooks|corpus)\/|^xtask\/src\/(?:preflight|merge_check|pr_evidence|deny|network_crates)(?:\/|\.rs$)|^\.githooks\/|^\.agents\/policy\/|^\.(?:claude|codex)\/(?:hooks|agents)\/|^\.claude\/settings\.json$|^\.github\/(?:workflows|actions)\/|^docs\/(?:ci|ci\/(?:solo-maintainer-policy|local-preflight)|contributing\/workflow\/verification-and-delivery)\.md$/],
];
const PLACEHOLDER = /^[^\p{L}\p{N}]*(?:none|n\/a|not applicable|tbd|todo)?[^\p{L}\p{N}]*$/iu;
const NOT_RUN = /^\W*not run\b(?![^\p{L}\p{N}]*[\p{L}\p{N}].{9,})/isu;
const NONE = /^\W*none\b(?!\s+of\s+(?!the above\b)\S.{18,})/is;
const REASONED_NONE = /^\W*none\W+because\s+\S.{18,}/is;
const DIFFERENTIAL = /diff-fixtures\.mjs|^[ \t>*-]*Differential\*{0,2}:[ \t*]*not applicable[ \t]+[-\u2013\u2014][ \t]+\S.{19,}$/im;

const CODE_OR_COMMENT = /^ {0,3}(`{3,}(?!.*`)|~{3,}).*$[^]*?(?:^ {0,3}\1[`~]*[ \t]*$|(?![^]))|(?<!`)(`+)(?!`).*?(?<!`)\2(?!`)|<!--[^]*?(?:-->|(?![^]))/gm;
const FENCE_LINE = /^ {0,3}(?:`{3,}(?!.*`)|~{3,}).*$/gm;

const uncommented = (body) => body.replace(CODE_OR_COMMENT, (match) => (match.startsWith("<!--") ? "" : match));

function part(body, title) {
  const text = uncommented(body);
  const headings = [...text.replace(CODE_OR_COMMENT, (match) => "x".repeat(match.length)).matchAll(/^(#+)[ \t]+(.*)$/gm)];
  const at = headings.findIndex((heading) => heading[2].trim().toLowerCase() === title.toLowerCase());
  if (at < 0) return null;
  const next = headings.slice(at + 1).find((heading) => heading[1].length <= headings[at][1].length);
  return text.slice(headings[at].index + headings[at][0].length, next?.index).trim();
}

export function written(body, title) {
  const text = part(body, title);
  return text === null || PLACEHOLDER.test(text.replace(FENCE_LINE, "")) ? null : text;
}

export const usesContract = (body) => SECTIONS.some((title) => part(body, title) !== null);

export function riskOf(files) {
  if (files.length === 0) return { level: "high", reasons: ["the changed paths are unknown"] };
  const reasons = files.flatMap((file) => HIGH_RISK.filter(([, paths]) => paths.test(file)).map(([reason]) => `${file}: ${reason}`));
  return { level: reasons.length > 0 ? "high" : files.every((file) => PROSE_PATH.test(file)) ? "low" : "standard", reasons };
}

export function contractFlags(files) {
  return {
    native: files.some((file) => NATIVE_PATH.test(file)),
    highRisk: files.some((file) => file !== "" && riskOf([file]).level === "high"),
    replay: files.some((file) => RUN_PATH.test(file) && !READER_PATH.test(file)),
  };
}

export function contractDefects(body, { native = false, readers = false, replay = false }) {
  const defects = [];
  const answered = (title, noneAllowed) => {
    const text = written(body, title);
    return text !== null && (!NONE.test(text) || (noneAllowed && REASONED_NONE.test(text)));
  };
  for (const title of SECTIONS) if (!answered(title, title === "Risks and coverage gaps")) defects.push(`no non-empty ${title} section`);
  if (native && (!answered("Native manual evidence", false) || NOT_RUN.test(written(body, "Native manual evidence")))) defects.push("no non-empty Native manual evidence section (say what was run on which system, or `not run: <reason>`)");
  if (readers && !answered("Independent fixtures", true)) defects.push("no non-empty Independent fixtures section (name the file and the program other than Iqleb that wrote it, or `none, because <reason>`)");
  if (replay && !DIFFERENTIAL.test(uncommented(body))) defects.push("no differential: name the `diff-fixtures.mjs` command or write `Differential: not applicable - <reason of at least 20 characters>`");
  if (!CLOSING_KEYWORD.test(body) && body.split("\n").some((line) => KEYWORD_LINE.test(line)) && part(body, "left undone") === null) defects.push("Refs without a Left undone section (list the follow-up issue numbers)");
  return defects;
}
