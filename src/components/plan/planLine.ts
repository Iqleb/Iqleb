import { formatShortName } from "../../formats";
import type { Translator } from "../../i18n";
import { setParts, type PlanPart } from "../../plan";
import { place, replaceRule, type Saving } from "../../saving";
import type { SettingValues } from "../../settingsRegistry";
import { SKIP, combining, keepsSubfolders, offersKeep, planSettingIds, readyRun, takesEveryFrame, toSend, type PlanPhase } from "./model";

export function planLineParts(phase: PlanPhase, saving: Saving, live: SettingValues, t: Translator): PlanPart[] {
  const values = (phase.started && phase.values) || live;
  const { saveTo } = saving;
  const targets = [...new Set(Object.values(phase.kinds).concat(Object.values(phase.files)))].filter((target) => target !== SKIP);
  const shape = [
    ...(offersKeep(phase, saveTo) ? [t(keepsSubfolders(phase, saveTo) ? "planSubfoldersKept" : "planOneFlatFolder")] : []),
    ...(combining(phase) ? [t("planOnePdfPart")] : []),
    ...(takesEveryFrame(phase) ? [t("planEveryFrame")] : []),
  ];
  const rule = replaceRule(t);
  const replaces = saving.ifExists === "replace" ? [{ id: "ifExists", text: rule, said: rule, set: false, strong: true }] : [];
  const chosen = [...targets.map((target) => [target, formatShortName(target, t)]), ...shape.map((text) => [text, text])].map(([id, text]) => ({
    id,
    text,
    said: text,
    set: false,
  }));
  return [...setParts(planSettingIds(toSend(readyRun(phase)), phase.plan, values.codec), values, t), ...replaces, ...place(saving, null, t).parts, ...chosen];
}

export function planLineSentence(phase: PlanPhase, saving: Saving, live: SettingValues, t: Translator): string {
  const used = phase.started ? { ...saving, saveTo: phase.saving?.folder ?? null, ifExists: phase.saving?.onExisting ?? "number" } : saving;
  return planLineParts(phase, used, live, t).map((part) => part.text).join(" · ");
}
