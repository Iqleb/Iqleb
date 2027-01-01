import type { Translator } from "./i18n";
import type { CheckLevel } from "./ipc.generated";
import { displayName } from "./names";
import { checkCover } from "./proof";
import { baseName, durationText, formatBytes } from "./state";

export type Summary = {
  output: string;
  source: string;
  sources?: number;
  to: string;
  written: string | null;
  inputBytes?: number | null;
  outputBytes?: number | null;
  durationMs?: number | null;
  verification?: CheckLevel | null;
  replaced?: boolean;
  options?: Record<string, string>;
  version?: string | null;
};

export function copySummary(summary: Summary, t: Translator): string {
  const cover = checkCover(summary.verification, summary.to);
  const { mode: _, ...asked } = summary.options ?? {};
  const options = Object.entries(asked).map(([name, value]) => `${name}: ${value}`);
  const output = displayName(baseName(summary.output));
  const { sources = 1 } = summary;
  const facts = [
    summary.written,
    summary.inputBytes != null && summary.outputBytes != null
      ? t("sizeTransition", {
          from: formatBytes(summary.inputBytes, t.lang),
          to: formatBytes(summary.outputBytes, t.lang),
        })
      : null,
    summary.durationMs != null ? durationText(summary.durationMs, t) : null,
    summary.replaced ? t("proofReplaced") : null,
  ].filter((fact) => fact !== null);
  return [
    sources > 1 ? t("summaryFiles", { output, count: sources }) : t("summaryFile", { output, source: displayName(baseName(summary.source)) }),
    facts.join(" · "),
    summary.verification ? t("summaryCheck", { claim: t(cover?.claim ?? "planReadBack") }) : t("summaryNotChecked"),
    options.length > 0 ? t("summaryOptions", { options: options.join(", ") }) : null,
    summary.version ? t("summaryVersion", { version: summary.version }) : null,
  ]
    .filter((line) => line !== null && line !== "")
    .join("\n");
}
