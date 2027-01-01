import { lossesFirst, outcomeChanges } from "../../beforeConvert";
import type { Translator } from "../../i18n";
import type { Message } from "../../messages";
import { displayName } from "../../names";
import { cutPath } from "../../paths";
import { latestOutcomes, settingsTitle, type PlanPhase } from "./model";

type Change = Message & { details: string[] };

export function planChanges(phase: PlanPhase, t: Translator): { lossy: number; changed: Message[] } {
  const files = new Map(phase.plan.files.map((file) => [file.path, displayName(cutPath(file.rel, 40))]));
  const outcomes = latestOutcomes(phase);
  const kinds = new Map<string, Map<string, Change>>();
  let lossy = 0;
  for (const { input, to } of phase.items) {
    const outcome = outcomes.get(input);
    const changes = outcome?.ok ? outcomeChanges(outcome, to, t, settingsTitle(phase)) : [];
    if (changes[0]?.tone === "loss") lossy += 1;
    for (const { id, title, body, tone } of changes) {
      const kind = kinds.get(id) ?? new Map<string, Change>();
      const change = kind.get(title) ?? { id: `${id} ${title}`, title, body, tone, details: [] };
      if (change.body !== body) change.body = undefined;
      change.details.push(files.get(input) ?? t("planOnePdfPart"));
      kinds.set(id, kind.set(title, change));
    }
  }
  return { lossy, changed: lossesFirst([...kinds.values()].flatMap((kind) => [...kind.values()])) };
}
