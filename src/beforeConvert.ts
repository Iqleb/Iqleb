import { familyOf, formatShortName, isImageTarget } from "./formats";
import { MESSAGES, type TKey, type Translator } from "./i18n";
import type { BatchFileOutcome, ConvertOutcome, DesktopInspection, Diagnostic, DiagnosticAction, VideoPlan } from "./ipc.generated";
import {
  dataMessages,
  diagnosticDetail,
  diagnosticMessages,
  doneMessages,
  foundMessages,
  freshDiagnostics,
  knownDiagnostics,
  lost,
  madeWhite,
  predictedActions,
  railMessages,
  readingMessages,
  reasonKey,
  slidesNeedOption,
  XLSX_MAX_DATA_ROWS,
  type Message,
} from "./messages";
import { replaceRule } from "./saving";
import { modelKeeps, tagsLeftOut } from "./stageFacts";
import { PICTURE_PAGES, slideMarks } from "./stageMarks";
import { tooLongForExcel } from "./targets";
import { planMessages } from "./video";

type Before = {
  info: DesktopInspection;
  target: string;
  allFrames: boolean;
  blocking?: readonly Message[];
  plan?: VideoPlan | null;
  replaces?: string | null;
  mayReplace?: boolean;
  remembered?: string;
  betaRoutes?: readonly string[];
};

type BeforeActions = { readWith: (delimiter: string) => void; readAs?: (encoding: string) => void; gotIt: (route: string) => void };

const NO_ACTIONS: BeforeActions = { readWith: () => {}, gotIt: () => {} };
const LOSS_ACTIONS: readonly DiagnosticAction[] = ["omitted", "rasterized", "refused"];
const NOTE_REASONS: readonly string[] = ["markdown-metadata-block-omitted", "markdown-table-alignment-dropped", "markdown-code-block-normalized"];
const NOTE_IDS: readonly string[] = ["pdf-reflow", "transparency"];
const DONE_TITLES: Record<string, TKey> = { "plain-text": "changedPlainText" };
const NOT_REPEATED: readonly string[] = ["excel-rows", "transparency-lost", "slide-objects-unsupported", "audio-tags-dropped", "model-features-dropped"];

export function reasonTitleKey(id: string): string {
  return reasonKey(id).replace(/^reason/, "reasonTitle");
}

function losesContent(diagnostic: Diagnostic): boolean {
  return (
    diagnostic.fidelityImpact !== "none" &&
    diagnostic.fidelityImpact !== "minor" &&
    !NOTE_REASONS.includes(diagnostic.reason?.id ?? "")
  );
}

function reasonNotices(diagnostics: Diagnostic[], t: Translator): Message[] {
  const groups = new Map<string, Diagnostic[]>();
  const untitled: Diagnostic[] = [];
  for (const diagnostic of diagnostics) {
    const title = (MESSAGES.en as Record<string, string>)[reasonTitleKey(diagnostic.reason?.id ?? "")];
    if (title !== undefined) groups.set(title, [...(groups.get(title) ?? []), diagnostic]);
    else untitled.push(diagnostic);
  }
  const titled = [...groups.values()].map((group): Message => {
    const id = group[0].reason!.id;
    const count = group.reduce((sum, { reason }) => sum + (typeof reason?.params.count === "number" ? reason.params.count : 1), 0);
    const [body, ...details] = [...new Set(group.map((diagnostic) => diagnosticDetail(diagnostic, t)))];
    return {
      id: `reason-${id}`,
      title: t(reasonTitleKey(id) as TKey, { count }),
      body,
      details: details.length > 0 ? details : undefined,
      tone: group.some(losesContent) ? "loss" : "note",
    };
  });
  const byAction = diagnosticMessages(untitled, t).map(
    (message): Message => ({
      ...message,
      tone:
        LOSS_ACTIONS.some((action) => message.id === `diagnostic-${action}`) ||
        untitled.some((diagnostic) => message.id === `diagnostic-${diagnostic.action}` && losesContent(diagnostic))
          ? "loss"
          : "note",
    }),
  );
  return [...titled, ...byAction];
}

const isScanLeftOut = ({ reason }: Diagnostic) => reason?.id === "pdf-image-only-page-omitted";

export function scansLeftOut({ pdf }: DesktopInspection, target: string): number {
  return pdf && !PICTURE_PAGES.includes(target) ? pdf.imageFallbackPages : 0;
}

function scanned(count: number, diagnostics: Diagnostic[], t: Translator, target: string, done: boolean): Message {
  const pages = diagnostics.filter((d) => (d.action === "rasterized" || isScanLeftOut(d)) && d.location.page !== null);
  const page = count === 1 && pages.length === 1 ? pages[0].location.page : null;
  const kept = PICTURE_PAGES.includes(target);
  const [one, many]: [TKey, TKey] = !kept ? ["scannedOutPage", "scannedOutPages"] : done ? ["scannedDonePage", "scannedDonePages"] : ["scannedPage", "scannedPages"];
  return {
    id: "pdf-scanned",
    title: page === null ? t(many, { count }) : t(one, { n: page }),
    body: kept ? t(count === 1 ? "scannedBody" : "scannedBodyPages") : t("scannedOutBody", { count }),
    details: kept && pages.length > 1 ? pages.map((d) => diagnosticDetail(d, t)) : undefined,
    tone: "loss",
    place: page === null ? undefined : { kind: "page", id: page },
  };
}

function partsLeftOut({ info, target, allFrames }: Before, t: Translator): Message[] {
  const drawn = isImageTarget(target) || target === "pdf";
  const every = allFrames || !slidesNeedOption(info, target);
  const boxes = info.presentation && drawn ? [...slideMarks(info.presentation)].filter(([slide, { boxed }]) => boxed && (every || slide === 1)).length : 0;
  const tags = (info.audio && tagsLeftOut(info.audio, target)) ?? [];
  const parts = (info.model && modelKeeps(info.model, target)?.leftOut) ?? [];
  const messages: Message[] = [];
  if (boxes > 0) messages.push(lost("slide-objects-unsupported", t("noticeSlideBoxesTitle", { count: boxes }), t("noticeSlideObjectsBody")));
  if (tags.length > 0) messages.push(...foundMessages([{ kind: "audioTagsDropped", key: null, columns: tags, count: tags.length }], t));
  if (parts.length > 0) {
    messages.push({
      ...lost("model-features-dropped", t("noticeModelPartsTitle"), t("noticeModelFeaturesDroppedBody")),
      details: parts.map((key) => t(key)),
      detailsAreNames: true,
    });
  }
  return messages;
}

export function lossesFirst(messages: Message[]): Message[] {
  const toned = messages.map((message): Message => ({ tone: "note", ...message }));
  return [...toned.filter((message) => message.tone === "loss"), ...toned.filter((message) => message.tone !== "loss")];
}

function betaNotice(info: DesktopInspection, route: string, t: Translator, gotIt: (route: string) => void): Message {
  const target = route.split(">")[1] ?? "";
  const [title, body] =
    info.pdf && familyOf(target) === "tabular"
      ? [t("betaTitleSheets"), t("betaBodySheets")]
      : info.family === "presentation"
        ? [t("betaTitleDeck"), t("betaBody")]
        : info.family === "model"
          ? [t("betaTitleModel"), t("betaBodyModel", { target: formatShortName(target, t) })]
          : [t("betaTitle"), t("betaBody")];
  return {
    id: `beta:${route}`,
    title,
    body,
    tone: "note",
    once: true,
    action: { label: t("betaNoticeDismiss"), run: () => gotIt(route) },
  };
}

export function beforeConvert(input: Before, t: Translator, actions: BeforeActions = NO_ACTIONS): Message[] {
  const { info, target, plan } = input;
  const skip = predictedActions(info, target);
  const rail = railMessages(info, target, input.allFrames, t)
    .filter((message) => !message.id.startsWith("diagnostic-"))
    .map((message): Message =>
      message.id === "pdf-scanned" ? scanned(info.pdf!.imageFallbackPages, info.pdf!.diagnostics, t, target, false) : { ...message, tone: NOTE_IDS.includes(message.id) ? "note" : "loss" },
    );
  const reasons = reasonNotices(knownDiagnostics(info).filter((diagnostic) => !skip.has(diagnostic.action)), t);
  const planned = plan
    ? planMessages(plan, t).map((message, i): Message => ({ ...message, tone: plan.outcome === "refuse" || i > 0 ? "loss" : "note" }))
    : [];
  const data = dataMessages(info, t, actions.readWith, actions.readAs).map((message): Message => ({ ...message, tone: "note" }));
  const replaced: Message[] = input.replaces
    ? [{ id: "replaces", title: t("planReplaces", { name: input.replaces }), body: t("planReplacesTitle", { name: input.replaces }), tone: "note" }]
    : input.mayReplace
      ? [{ id: "replaces", title: replaceRule(t), body: t("ifExistsReplaceTitle"), tone: "note" }]
      : [];
  const steered: Message[] =
    target === "csv" && input.remembered !== "csv" && tooLongForExcel(info.format, info.rowCount)
      ? [
          {
            id: "excel-rows-csv",
            title: t("noticeExcelRowsTitle"),
            body: t("noticeExcelRowsBody", { max: XLSX_MAX_DATA_ROWS, count: info.rowCount }),
            tone: "note",
          },
        ]
      : [];
  const all = [...(input.blocking ?? []).map((message): Message => ({ ...message, tone: "loss" })), ...replaced, ...rail, ...partsLeftOut(input, t), ...reasons, ...planned, ...steered, ...data];
  return [
    ...lossesFirst(all),
    ...(input.betaRoutes ?? []).map((route) => betaNotice(info, route, t, actions.gotIt)),
  ];
}

export function whatChanged(input: Before, outcome: ConvertOutcome, t: Translator): Message[] {
  const losses = beforeConvert({ info: input.info, target: input.target, allFrames: input.allFrames }, t)
    .filter((message) => message.tone === "loss" && !NOT_REPEATED.includes(message.id))
    .map((message): Message =>
      message.id === "pdf-scanned"
        ? scanned(input.info.pdf!.imageFallbackPages, input.info.pdf!.diagnostics, t, input.target, true)
        : message.id === "frames"
          ? lost(message.id, t("changedFrames", { count: input.info.image?.frames ?? 0 }))
          : message.id in DONE_TITLES
            ? { ...message, title: t(DONE_TITLES[message.id]) }
            : message,
    );
  const found = doneMessages(input.info, outcome, input.target, t).filter((message) => !message.id.startsWith("diagnostic-"));
  const fresh = freshDiagnostics(input.info, outcome, input.target).filter((diagnostic) => !isScanLeftOut(diagnostic));
  const reasons = reasonNotices(fresh, t).filter(({ id }) => !losses.some((loss) => loss.id === id));
  return lossesFirst([...losses, ...madeWhite(outcome.noteDetails, input.target, t), ...reasons, ...found]);
}

export function outcomeChanges({ input, document, noteDetails = [] }: BatchFileOutcome, target: string, t: Translator, place: TKey = "inspect"): Message[] {
  const { fallbackPages = 0, fidelity, diagnostics = [] } = document ?? {};
  const plain = target === "plain-text";
  const reflowed = target === "docx" && fidelity === "reflowed-editable";
  const said = (diagnostic: Diagnostic) =>
    (fallbackPages > 0 && diagnostic.action === "rasterized") || isScanLeftOut(diagnostic) || (diagnostic.action === "flattened" && (plain || reflowed));
  const frames = new Set(noteDetails.filter(({ kind }) => kind === "frameChosen").map(({ count }) => count ?? 0));
  return lossesFirst([
    ...(fallbackPages > 0 ? [scanned(fallbackPages, diagnostics, t, target, true)] : []),
    ...(plain ? [lost("plain-text", t("changedPlainText"), t("noticePlainTextBody"))] : []),
    ...[...frames].map((count, i) => lost(i === 0 ? "frames" : `frames-${count}`, t("changedFrames", { count }))),
    ...madeWhite(noteDetails, target, t),
    ...reasonNotices(diagnostics.filter((diagnostic) => !said(diagnostic)), t),
    ...readingMessages(noteDetails, input, t, place),
    ...foundMessages(noteDetails, t, target),
  ]);
}
