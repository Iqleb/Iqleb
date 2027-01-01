import { errorTitle, isRtl, type Translator } from "../../i18n";
import { displayName } from "../../names";
import { metaItems } from "../../stageFacts";
import { durationText, formatBytes } from "../../state";
import type { LogLine, LogName } from "../../terminalLog";

type Piece = { text: string; dir?: "ltr" | "rtl"; path?: string };
export type Part = string | Piece | Part[];

function summaryWords({ ok, total, lossy = 0, skipped, notStarted }: Extract<LogLine, { kind: "summary" }>, t: Translator): string {
  const sent = total - skipped || total;
  return [
    ...(notStarted > 0
      ? [t("planStopped", { count: sent, done: sent - notStarted, total: sent }), t("planNotStarted", { count: notStarted })]
      : [t("terminalSummary", { done: ok, count: sent })]),
    ...(lossy > 0 ? [t("planLossy", { count: lossy })] : []),
    ...(skipped > 0 ? [t("planSkipped", { count: skipped })] : []),
  ].join(" · ");
}

export const words = (text: string, t: Translator): Piece => ({ text, dir: isRtl(t.lang) ? "rtl" : "ltr" });

const ISOLATES = { ltr: "\u2066", rtl: "\u2067", auto: "\u2068" };

const spelled = (part: Part): string => {
  if (typeof part === "string") return part;
  if (Array.isArray(part)) return part.map(spelled).join("");
  return `${ISOLATES[part.dir ?? "auto"]}${part.text}\u2069`;
};

export const lineText = (entry: LogLine, t: Translator): string => `\u2066${spelled(logParts(entry, t))}\u2069`;

export function logParts(entry: LogLine, t: Translator): Part[] {
  const nameOf = (name: LogName) => (typeof name === "string" ? { text: displayName(name) } : words(t(name.words), t));
  const facts = (...texts: string[]): Part[] => texts.flatMap((text) => [" · ", words(text, t)]);
  switch (entry.kind) {
    case "opened":
      return [words(t("terminalOpened"), t), " ", nameOf(entry.name), facts(...metaItems(entry.info, t))];
    case "command":
      return [entry.text === null ? words(entry.sentence, t) : { text: entry.text, dir: "ltr" }];
    case "result":
      return [
        nameOf(entry.input),
        " → ",
        { ...nameOf(entry.output), path: entry.outputPath },
        [...facts(formatBytes(entry.bytes, t.lang), durationText(entry.durationMs, t)), entry.verified ? " ✓" : ""],
      ];
    case "notice":
      return [words(entry.text, t)];
    case "summary":
      return [nameOf(entry.name), " → ", words(summaryWords(entry, t), t), facts(durationText(entry.durationMs, t))];
    case "failed":
      return [nameOf(entry.name), ": ", words(errorTitle(t, entry.error.kind, entry.error.fields), t)];
    case "stopped":
      return [nameOf(entry.name), ": ", words(t("terminalStopped"), t)];
  }
}
