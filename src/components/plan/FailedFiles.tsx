import { useEffect, useId, useRef } from "react";
import { formatShortName } from "../../formats";
import { useT } from "../../hooks/useI18n";
import { failureMessage } from "../../messages";
import { displayName } from "../../names";
import { baseName } from "../../state";
import { Tooltip } from "../controls/Tooltip";
import { unlessWaiting } from "../controls/waiting";
import { settingsTitle, sharedNames, type Failure, type Fix, type PlanPhase } from "./model";
import { ParentFolder } from "./PlanTable";

const FIX_KEYS = { retry: "tryAgain", choose: "planChooseFormat", alone: "planOpenAlone" } as const;

export function FailedFiles(props: { phase: PlanPhase; failures: readonly Failure[]; waitFor?: string; onFix: (fix: Fix, path: string) => void }) {
  const t = useT();
  const place = settingsTitle(props.phase);
  const shared = sharedNames(props.phase);
  const heading = useId();
  const first = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    const held = document.activeElement;
    if (held === document.body || held?.closest(".stage")) first.current?.focus();
  }, []);
  return (
    <div className="plan__failed">
      <h3 id={heading} className="plan__failedhead">
        {t("planFailedHeading", { count: props.failures.length })}
      </h3>
      <table aria-labelledby={heading}>
        <thead>
          <tr>
            <th scope="col">{t("planFailedColFile")}</th>
            <th scope="col">{t("planFailedColTo")}</th>
            <th scope="col">{t("planFailedColProblem")}</th>
            <th scope="col">{t("planFailedColFix")}</th>
          </tr>
        </thead>
        <tbody>
          {props.failures.map(({ file, to, outcome, fix }, index) => {
            const message = outcome.error ? failureMessage(outcome.error, t, place) : { title: t("statusFailed"), body: undefined };
            const waitFor = fix === "retry" ? props.waitFor : undefined;
            return (
              <tr key={file.path}>
                <th scope="row">
                  <span className="plan__name">
                    <span className="icon icon--circle-x plan__mark" aria-hidden="true" />
                    <span className="plan__path" id={`${heading}${index}`} dir="ltr">
                      {displayName(file.rel)}
                    </span>
                    {shared.has(baseName(file.path)) && <ParentFolder path={file.path} id={`${heading}${index}-folder`} />}
                  </span>
                </th>
                <td>{formatShortName(to, t)}</td>
                <td className="plan__problem">
                  <span>{message.title}</span>
                  {message.body && <span className="plan__why">{message.body}</span>}
                </td>
                <td>
                  <Tooltip label={waitFor ?? ""} disabled={waitFor === undefined}>
                    <button
                      ref={index === 0 ? first : undefined}
                      type="button"
                      className="plan__fix"
                      id={`${heading}${index}-fix`}
                      aria-labelledby={`${heading}${index}-fix ${heading}${index} ${heading}${index}-folder`}
                      {...unlessWaiting(waitFor, () => props.onFix(fix, file.path))}
                    >
                      {t(FIX_KEYS[fix])}
                    </button>
                  </Tooltip>
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}
