import { Fragment, useEffect, useId, useRef } from "react";
import { outcomeChanges } from "../../beforeConvert";
import { formatShortName, isBetaRoute } from "../../formats";
import { useT } from "../../hooks/useI18n";
import { displayName } from "../../names";
import { REASON_KEYS, type TKey, type Translator } from "../../i18n";
import type { BatchFileOutcome, Family, PlannedFile } from "../../ipc.generated";
import { failureMessage } from "../../messages";
import { platform } from "../../platform";
import { baseName, formatBytes } from "../../state";
import { ChangedLine } from "../bar/ChangedLine";
import { Tooltip } from "../controls/Tooltip";
import { FAMILY_ICONS } from "../stage/StageHeader";
import { WrittenFile } from "../stage/WrittenFile";
import {
  FILES_SHOWN,
  ONE_PDF,
  OTHER_FILES,
  SKIP,
  failed,
  fileTarget,
  kindTargets,
  latestOutcomes,
  notStarted,
  planTarget,
  settingsTitle,
  sharedNames,
  writingOnePdf,
  type Kind,
  type PlanPhase,
  type SkippedGroup,
} from "./model";

const KIND_KEYS: Record<Family, TKey> = {
  tabular: "planKindTabular",
  image: "planKindImage",
  document: "planKindDocument",
  presentation: "planKindPresentation",
  audio: "planKindAudio",
  video: "planKindVideo",
  subtitle: "planKindSubtitle",
  archive: "planKindArchive",
  font: "planKindFont",
  model: "planKindModel",
};

export const kindName = (kind: Pick<Kind, "format" | "family">, t: Translator) =>
  t(KIND_KEYS[kind.family], { format: formatShortName(kind.format, t) });

function skipText(file: PlannedFile, t: Translator): string {
  const skip = file.skip;
  if (skip?.kind === "unsupported") {
    const key = REASON_KEYS[skip.reason as keyof typeof REASON_KEYS] ?? "refusalNoEngine";
    const reason = t("planSkippedReason", { reason: t(key, { format: skip.name }) });
    return platform() === "macos" && skip.name === "HEIC" ? `${reason} ${t("refusalAddonMacHeic")}` : reason;
  }
  if (skip?.kind === "no-extension") return t("planNoExtension");
  if (skip?.kind === "not-a-regular-file") return t("planNotRegular");
  if (skip?.kind === "unreadable-folder") return t("planUnreadable");
  return t("planUnknownExtension");
}

function Disclosure({ id, count, open, onToggle }: { id: string; count: number; open: boolean; onToggle: (id: string) => void }) {
  const t = useT();
  const label = t(open ? "planHideFiles" : "planShowFiles", { count });
  return (
    <Tooltip label={label}>
      <button type="button" className="iconbtn plan__disclose" aria-expanded={open} aria-label={label} onClick={() => onToggle(id)}>
        <span className={`icon icon--chevron-${open ? "down" : "right"}`} aria-hidden="true" />
      </button>
    </Tooltip>
  );
}

type Ticked = boolean | "mixed";

const tickedOf = (paths: readonly string[], ticked: ReadonlySet<string>): Ticked => {
  const on = paths.filter((path) => ticked.has(path)).length;
  return on === 0 ? false : on === paths.length ? true : "mixed";
};

function Check({ label, state, onTick, all }: { label: string; state: Ticked; onTick: (on: boolean) => void; all?: boolean }) {
  const box = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (box.current) box.current.indeterminate = state === "mixed";
  }, [state]);
  return (
    <input
      ref={box}
      type="checkbox"
      className="plan__check"
      aria-label={label}
      checked={state === true}
      aria-checked={state === "mixed" ? "mixed" : undefined}
      data-select-all={all ? "" : undefined}
      onChange={(e) => onTick(state === "mixed" || e.target.checked)}
    />
  );
}

export function ParentFolder({ path, id }: { path: string; id: string }) {
  return (
    <span className="muted plan__parent" id={id} dir="ltr">
      {displayName(baseName(path.slice(0, path.length - baseName(path).length - 1)))}
    </span>
  );
}

function FileResult({ target, place, underway, outcome, nameId, onError }: { target: string; place: TKey; underway?: boolean; outcome?: BatchFileOutcome; nameId: string; onError: (e: unknown) => void }) {
  const t = useT();
  const format = formatShortName(target, t);
  if (!outcome) return <span className="plan__status">{underway ? t("convertingTo", { format }) : t("planWaiting", { target: format })}</span>;
  if (notStarted(outcome)) return <span className="plan__status">{t("statusStopped")}</span>;
  if (!outcome.ok || !outcome.outputPath) {
    const { title, body } = outcome.error ? failureMessage(outcome.error, t, place) : { title: t("statusFailed"), body: undefined };
    return (
      <div className="plan__problem">
        <span className="plan__status" data-tone={outcome.skipped ? undefined : "danger"}>
          {title}
        </span>
        {outcome.input === ONE_PDF && body && <span className="plan__why">{body}</span>}
      </div>
    );
  }
  return (
    <WrittenFile path={outcome.outputPath} bytes={outcome.outputBytes} nameId={nameId} onError={onError}>
      <ChangedLine changed={outcomeChanges(outcome, target, t, place)} />
    </WrittenFile>
  );
}

export function PlanTable(props: {
  name: string;
  phase: PlanPhase;
  kinds: Kind[];
  skipped: SkippedGroup[];
  open: ReadonlySet<string>;
  onToggle: (id: string) => void;
  onKind: (format: string, target: string) => void;
  onFile: (path: string, target: string | null) => void;
  onOpenAlone: (path: string) => void;
  onError: (e: unknown) => void;
  ticked: ReadonlySet<string>;
  onTick: (paths: readonly string[], on: boolean) => void;
}) {
  const t = useT();
  const ids = useId();
  const { phase } = props;
  const ready = !phase.started;
  const tick = (paths: readonly string[], label: string, all?: boolean) =>
    ready && <Check label={label} state={tickedOf(paths, props.ticked)} onTick={(on) => props.onTick(paths, on)} all={all} />;
  const outcomes = latestOutcomes(phase);
  const underway = new Set(phase.underway);
  const shared = sharedNames(phase);
  const place = settingsTitle(phase);
  const page = (path: string) => phase.together.indexOf(path) + 1;
  const pageEach = outcomes.get(ONE_PDF)?.document?.pages === phase.together.length;
  const size = (bytes: number) => formatBytes(bytes, t.lang);
  const more = (files: readonly PlannedFile[]) =>
    files.length > FILES_SHOWN && (
      <tr className="plan__file">
        <td colSpan={2} className="plan__more">
          {t("planMore", { count: files.length - FILES_SHOWN })}
        </td>
        <td />
        <td />
      </tr>
    );

  const kindRow = (kind: Kind) => {
    const open = props.open.has(kind.format);
    const target = phase.kinds[kind.format] ?? SKIP;
    const own = kind.files.filter((file) => file.path in phase.files).length;
    const name = kindName(kind, t);
    const paths = new Set(kind.files.map((file) => file.path));
    const items = phase.items.filter((item) => paths.has(item.input) && !outcomes.get(item.input)?.skipped);
    const done = kind.files.filter((file) => {
      const outcome = outcomes.get(file.path);
      return outcome !== undefined && !outcome.skipped && !notStarted(outcome);
    }).length;
    const shownTarget = planTarget(items);
    const failures = kind.files.filter((file) => {
      const outcome = outcomes.get(file.path);
      return outcome !== undefined && failed(outcome);
    }).length;
    const written = kind.files.filter((file) => outcomes.get(file.path)?.ok).length;
    const choices = (
      <>
        {kindTargets(kind.format).map((option) => (
          <option key={option} value={option}>
            {isBetaRoute(kind.format, option) ? t("betaOption", { name: formatShortName(option, t) }) : formatShortName(option, t)}
          </option>
        ))}
        <option value={SKIP}>{t("planSkip")}</option>
      </>
    );
    return (
      <Fragment key={kind.format}>
        <tr className="plan__kind" data-failed={failures > 0 ? "" : undefined}>
          <th scope="row" aria-labelledby={`${ids}kind-${kind.format} ${ids}own-${kind.format}`}>
            <span className="plan__name">
              {tick(kind.files.map((file) => file.path), t("planSelectKind", { kind: name }))}
              <Disclosure id={kind.format} count={kind.files.length} open={open} onToggle={props.onToggle} />
              <span className={`icon icon--${FAMILY_ICONS[kind.family]}`} aria-hidden="true" />
              <span>
                <span id={`${ids}kind-${kind.format}`}>{name}</span>
                {own > 0 && <> <span className="plan__own" id={`${ids}own-${kind.format}`}>{t("planSetOnOwn", { count: own })}</span></>}
              </span>
            </span>
          </th>
          <td className="plan__num">{kind.files.length.toLocaleString(t.lang)}</td>
          <td className="plan__num">{size(kind.bytes)}</td>
          <td className="plan__becomes">
            {ready ? (
              <select aria-label={t("planWhatKind", { kind: name })} value={target} onChange={(e) => props.onKind(kind.format, e.target.value)}>
                {choices}
              </select>
            ) : (
              items.length > 0 &&
              (phase.finished && failures > 0 ? (
                <span className="plan__status" data-tone="danger">
                  {t("planKindFailed", { count: failures, done: written, total: items.length })}
                </span>
              ) : (
                <span className="plan__status">
                  {t("planKindProgress", {
                    count: items.length,
                    done: Math.min(done, items.length),
                    total: items.length,
                    target: shownTarget === "mixed" ? t("planMixed") : formatShortName(shownTarget, t),
                  })}
                </span>
              ))
            )}
          </td>
        </tr>
        {open &&
          kind.files.slice(0, FILES_SHOWN).map((file, index) => {
            const chosen = phase.files[file.path];
            const fileName = baseName(file.path);
            const id = `${ids}file-${kind.format}-${index}`;
            return (
              <tr key={file.path} className="plan__file">
                <th scope="row" colSpan={2} aria-labelledby={`${id} ${id}-folder ${id}-own`}>
                  <span className="plan__name">
                    {tick([file.path], t("planSelectFile", { name: fileName }))}
                    <span className="plan__path" id={id} dir="ltr">
                      {displayName(file.rel)}
                    </span>
                    {shared.has(fileName) && <ParentFolder path={file.path} id={`${id}-folder`} />}
                    {chosen !== undefined && (
                      <Tooltip label={t("planSetHere")}>
                        <span className="plan__dot" id={`${id}-own`} role="img" aria-label={t("planSetHere")} />
                      </Tooltip>
                    )}
                  </span>
                </th>
                <td className="plan__num">{size(file.bytes)}</td>
                <td className="plan__becomes">
                  {ready ? (
                    <span className="plan__choose">
                      <select
                        aria-label={t("planWhatFile", { name: fileName })}
                        data-path={file.path}
                        value={chosen ?? ""}
                        onChange={(e) => props.onFile(file.path, e.target.value === "" ? null : e.target.value)}
                      >
                        <option value="">{t("planSameAs", { target: target === SKIP ? t("planSkip") : formatShortName(target, t) })}</option>
                        {choices}
                      </select>
                      <Tooltip label={t("planOpenAloneTitle")}>
                        <button
                          type="button"
                          className="ghost small"
                          id={`${id}-alone`}
                          aria-labelledby={`${id}-alone ${id} ${id}-folder`}
                          aria-description={t("planOpenAloneTitle")}
                          onClick={() => props.onOpenAlone(file.path)}
                        >
                          {t("planOpenAlone")}
                        </button>
                      </Tooltip>
                    </span>
                  ) : (
                    fileTarget(phase, file) !== SKIP &&
                    (page(file.path) > 0 ? (
                      <span className="plan__status">{pageEach ? t("planOnePdfPage", { page: page(file.path) }) : t("planInOnePdf")}</span>
                    ) : (
                      <FileResult
                        target={fileTarget(phase, file)}
                        place={place}
                        underway={underway.has(file.path)}
                        outcome={outcomes.get(file.path)}
                        nameId={`${id} ${id}-folder`}
                        onError={props.onError}
                      />
                    ))
                  )}
                </td>
              </tr>
            );
          })}
        {open && more(kind.files)}
      </Fragment>
    );
  };

  const skippedRow = (group: SkippedGroup, index: number) => {
    const other = group.id === OTHER_FILES;
    const open = other && props.open.has(OTHER_FILES);
    const reason = other ? t("planOtherWhy") : skipText(group.files[0], t);
    return (
      <Fragment key={group.id}>
        <tr className="plan__kind plan__skipped" data-gap={index === 0 ? "" : undefined}>
          <th scope="row" aria-labelledby={`${ids}skipped-${index}`}>
            <span className="plan__name">
              {other ? (
                <Disclosure id={OTHER_FILES} count={group.files.length} open={open} onToggle={props.onToggle} />
              ) : (
                <span className="plan__disclose" />
              )}
              <span className="icon icon--file-off" aria-hidden="true" />
              <span id={`${ids}skipped-${index}`}>{other ? t("planOtherFiles") : group.name}</span>
            </span>
          </th>
          <td className="plan__num">{group.files.length.toLocaleString(t.lang)}</td>
          <td className="plan__num">{size(group.bytes)}</td>
          <td className="plan__becomes">
            <span className="plan__status">{reason}</span>
          </td>
        </tr>
        {open &&
          group.files.slice(0, FILES_SHOWN).map((file) => (
            <tr key={file.path} className="plan__file plan__skipped">
              <th scope="row" colSpan={2}>
                <span className="plan__path" dir="ltr">
                  {displayName(file.rel)}
                </span>
              </th>
              <td className="plan__num">{size(file.bytes)}</td>
              <td className="plan__becomes">
                <span className="plan__status">{skipText(file, t)}</span>
              </td>
            </tr>
          ))}
        {open && more(group.files)}
      </Fragment>
    );
  };

  return (
    <div className="plan__table" role="region" aria-label={t("planRegion", { name: props.name })} tabIndex={0}>
      <table>
        <thead>
          <tr>
            <th scope="col" aria-labelledby={ready ? `${ids}kinds` : undefined}>
              {ready ? (
                <span className="plan__name">
                  {tick(
                    props.kinds.flatMap((kind) => kind.files.map((file) => file.path)),
                    t("planSelectEvery"),
                    true,
                  )}
                  <span id={`${ids}kinds`}>{t("planColKind")}</span>
                </span>
              ) : (
                t("planColKind")
              )}
            </th>
            <th scope="col" className="plan__num">
              {t("planColFiles")}
            </th>
            <th scope="col" className="plan__num">
              {t("planColSize")}
            </th>
            <th scope="col">{t(ready ? "planColBecomes" : "planColResult")}</th>
          </tr>
        </thead>
        <tbody>
          {props.kinds.map(kindRow)}
          {phase.started && phase.together.length > 0 && (
            <tr className="plan__kind" data-one-pdf="">
              <th scope="row">
                <span className="plan__name">
                  <span className="plan__disclose" />
                  <span className={`icon icon--${FAMILY_ICONS.document}`} aria-hidden="true" />
                  <span id={`${ids}one-pdf`}>{t("planOnePdfPart")}</span>
                </span>
              </th>
              <td className="plan__num">{phase.together.length.toLocaleString(t.lang)}</td>
              <td />
              <td className="plan__becomes">
                <FileResult
                  target="pdf"
                  place={place}
                  underway={writingOnePdf(phase)}
                  outcome={outcomes.get(ONE_PDF)}
                  nameId={`${ids}one-pdf`}
                  onError={props.onError}
                />
              </td>
            </tr>
          )}
          {props.skipped.map(skippedRow)}
        </tbody>
      </table>
    </div>
  );
}
