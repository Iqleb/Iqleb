import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { copySummary } from "../../copySummary";
import { formatShortName, isBetaRoute } from "../../formats";
import { useT } from "../../hooks/useI18n";
import { errorSentence } from "../../i18n";
import { COMMAND_FILE_SIZES, COMMAND_REVEAL_OUTPUT_PATH, type HistoryEntry } from "../../ipc.generated";
import { displayName } from "../../names";
import { folderOf, sharedFolder } from "../../paths";
import { checkCover } from "../../proof";
import { MIXED } from "../plan/model";
import { whenText } from "../../sessions/runRows";
import { showInFolderLabel, showInFolderTitle, shownName } from "../../shownName";
import { baseName, durationText, formatBytes, sizeChange } from "../../state";
import { storedOutcome } from "../../status";
import { AgainButton, DoneFace } from "../bar/ActionBar";
import { Tooltip } from "../controls/Tooltip";
import { StageHeader } from "./StageHeader";

export function PastPanel({
  entry,
  now,
  onReset,
  onError,
  onAgain,
  waitFor,
}: {
  entry: HistoryEntry;
  now: number;
  onReset: () => void;
  onError: (e: unknown) => void;
  onAgain?: () => void;
  waitFor?: string;
}) {
  const t = useT();
  const folder = entry.outputs.length > 1 ? sharedFolder(entry.outputs) : undefined;
  const output = entry.outputs.find((path) => folderOf(path) === folder) ?? entry.outputs[0] ?? null;
  const done = entry.status === "done";
  const [checked, setChecked] = useState<{ output: string; present: boolean } | null>(null);
  const present = checked !== null && checked.output === output ? checked.present : null;

  useEffect(() => {
    setChecked(null);
    if (output === null) return;
    let live = true;
    void Promise.resolve()
      .then(() => invoke<(number | null)[]>(COMMAND_FILE_SIZES, { paths: [output] }))
      .then(
        (sizes) => live && setChecked({ output, present: Array.isArray(sizes) && sizes[0] !== null }),
        () => live && setChecked({ output, present: false }),
      );
    return () => {
      live = false;
    };
  }, [output]);

  const name = shownName(entry.name, t, false);
  const source = entry.inputs[0] ?? null;
  const ofSource = source !== null && baseName(source) === entry.name;
  const original = ofSource ? ({ path: source, role: "source" } as const) : null;
  const open =
    !done || output === null || entry.outputCount !== 1
      ? original
      : present === true
        ? ({ path: output, role: "result" } as const)
        : present === false
          ? original
          : null;
  const sizes =
    entry.inputBytes != null && entry.outputBytes != null
      ? t("sizeTransition", { from: formatBytes(entry.inputBytes, t.lang), to: formatBytes(entry.outputBytes, t.lang) })
      : null;
  const facts = [whenText(entry.finishedAt, now, t), sizes].filter((fact) => fact !== null);
  const { partly } = storedOutcome(entry);
  const counts = partly ? [t("statusPartly", partly)] : [];
  const line =
    entry.status === "stopped"
      ? [t("statusStoppedTitle"), ...counts].join(" · ")
      : entry.status === "failed"
        ? [...counts, entry.error ? errorSentence(t, entry.error) : t("statusFailedTitle")].join(" · ")
        : output === null
          ? entry.outputCount === 0
            ? t("planNothing")
            : t("pastOutputsUnavailable")
          : present === false
            ? t("pastMissing", { folder: displayName(folderOf(output)) })
            : null;
  const rerun = onAgain && ofSource && entry.inputCount === 1 && entry.options.mode === undefined ? onAgain : undefined;
  const sourceFolder = source !== null ? folderOf(source) : "";
  const outputFolder = output !== null ? (folder ?? folderOf(output)) : "";
  const outputLabel =
    output !== null
      ? entry.outputCount > 1
        ? t("planResults", { count: entry.outputCount })
        : baseName(output)
      : done && entry.outputCount > 0
        ? t("planResults", { count: entry.outputCount })
        : done
          ? t("rowStatusSkipped")
          : entry.status === "stopped"
            ? t("statusStopped")
            : t("statusFailed");
  const sizeDelta =
    entry.inputBytes != null && entry.outputBytes != null
      ? sizeChange(entry.inputBytes, entry.outputBytes, t)
      : null;
  const cover = checkCover(entry.verification, entry.to);
  const optionEntries = Object.entries(entry.options)
    .filter(([key]) => key !== "mode")
    .map(([key, value]) => `${key}: ${value}`);
  const hasSummaryCard = entry.verification !== null || entry.durationMs > 0 || optionEntries.length > 0;

  return (
    <section className="panel filestage" aria-label={name} data-past={entry.status}>
      <StageHeader name={name} icon={!ofSource && source?.includes(entry.name) ? "folder" : undefined} facts={facts} tools={{ copyName: entry.name, removable: true, open, onError }}>
        {line !== null && (
          <>
            {!done && output !== null && present === true && (
              <Tooltip label={showInFolderTitle(output, t)}>
                <button
                  type="button"
                  aria-description={showInFolderTitle(output, t)}
                  onClick={() => void invoke(COMMAND_REVEAL_OUTPUT_PATH, { path: output }).catch(onError)}
                >
                  <span className="icon icon--folder-open" aria-hidden="true" />
                  {showInFolderLabel(t)}
                </button>
              </Tooltip>
            )}
            {rerun && <AgainButton onAgain={rerun} waitFor={waitFor} />}
            <button className="ghost" type="button" onClick={onReset}>
              {t("startOver")}
            </button>
          </>
        )}
      </StageHeader>
      <div className="past__grid">
        <section className="past__card">
          <h3 className="past__heading">{t("pastSource")}</h3>
          <dl className="past__list">
            <dt>{t("inspectName")}</dt>
            <dd>
              <bdi>{displayName(entry.name)}</bdi>
            </dd>
            {sourceFolder !== "" && (
              <>
                <dt>{t("inspectFolder")}</dt>
                <dd>
                  <bdi>{displayName(sourceFolder)}</bdi>
                </dd>
              </>
            )}
            {entry.from !== "" && (
              <>
                <dt>{t("inspectFormat")}</dt>
                <dd>
                  <bdi>{formatShortName(entry.from, t)}</bdi>
                </dd>
              </>
            )}
            {entry.inputCount > 1 && (
              <>
                <dt>{t("planColFiles")}</dt>
                <dd>{t("planFiles", { count: entry.inputCount })}</dd>
              </>
            )}
            {entry.inputBytes != null && (
              <>
                <dt>{t("inspectSize")}</dt>
                <dd>{formatBytes(entry.inputBytes, t.lang)}</dd>
              </>
            )}
          </dl>
        </section>
        <section className="past__card">
          <h3 className="past__heading">{t("pastOutput")}</h3>
          <dl className="past__list">
            <dt>{t("inspectName")}</dt>
            <dd>
              <bdi>{output !== null && entry.outputCount === 1 ? displayName(outputLabel) : outputLabel}</bdi>
            </dd>
            {outputFolder !== "" && (
              <>
                <dt>{t("inspectFolder")}</dt>
                <dd>
                  <bdi>{displayName(outputFolder)}</bdi>
                </dd>
              </>
            )}
            {entry.to !== "" && (
              <>
                <dt>{t("inspectFormat")}</dt>
                <dd>
                  <bdi>{entry.to === MIXED ? t("planMixed") : formatShortName(entry.to, t)}</bdi>
                </dd>
              </>
            )}
            {entry.outputBytes != null && (
              <>
                <dt>{t("inspectSize")}</dt>
                <dd>
                  {sizeDelta
                    ? `${formatBytes(entry.outputBytes, t.lang)} · ${sizeDelta}`
                    : formatBytes(entry.outputBytes, t.lang)}
                </dd>
              </>
            )}
          </dl>
        </section>
        {hasSummaryCard && (
          <section className="past__card past__card--summary">
            <h3 className="past__heading">{t("pastVerification")}</h3>
            <dl className="past__list">
              {entry.verification !== null && (
                <>
                  <dt>{t("pastVerification")}</dt>
                  <dd>{t(cover?.claim ?? "planReadBack")}</dd>
                </>
              )}
              {entry.durationMs > 0 && (
                <>
                  <dt>{t("pastDuration")}</dt>
                  <dd>{durationText(entry.durationMs, t)}</dd>
                </>
              )}
              {optionEntries.length > 0 && (
                <>
                  <dt>{t("pastOptions")}</dt>
                  <dd>
                    <bdi>{optionEntries.join(t("listSeparator"))}</bdi>
                  </dd>
                </>
              )}
            </dl>
          </section>
        )}
      </div>
      {line !== null && (
        <p className="muted status-line" role="status">
          {line}
        </p>
      )}
      {done && output !== null && present === true && (
        <DoneFace
          title={
            (folder !== undefined || entry.to === MIXED) && entry.options.mode === undefined
              ? t("planConverted", { count: entry.inputCount, done: entry.outputCount, total: entry.inputCount })
              : t("convertedTo", { format: formatShortName(entry.to, t) })
          }
          beta={isBetaRoute(entry.from, entry.to)}
          outputPath={output}
          sharedFolder={folder}
          elapsedMs={entry.durationMs}
          onReset={onReset}
          onError={onError}
          onAgain={rerun}
          waitFor={waitFor}
          proof={{ level: entry.verification, to: entry.to, originals: folder !== undefined && entry.options.mode !== undefined ? 1 : entry.inputCount, results: entry.outputs.length }}
          summary={(version) =>
            copySummary(
              {
                output: entry.outputs[0],
                source: ofSource ? source : entry.name,
                sources: entry.outputCount === 1 ? entry.inputCount : 1,
                to: entry.to,
                written: null,
                inputBytes: entry.inputBytes,
                outputBytes: entry.outputBytes,
                durationMs: entry.durationMs,
                verification: entry.verification,
                options: entry.options,
                version,
              },
              t,
            )
          }
        />
      )}
    </section>
  );
}
