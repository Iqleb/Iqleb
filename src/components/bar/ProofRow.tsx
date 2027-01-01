import { useId, useState, type ReactNode } from "react";
import { useT } from "../../hooks/useI18n";
import { capitalized } from "../../i18n";
import type { CheckLevel } from "../../ipc.generated";
import { checkCover } from "../../proof";
import { Tooltip } from "../controls/Tooltip";

export type Proof = { written?: string | null; problems?: number; level?: CheckLevel | null; replaced?: boolean; to: string; originals?: number; results?: number };

export function ProofRow({ proof, children }: { proof: Proof; children?: ReactNode }) {
  const t = useT();
  const id = useId();
  const [open, setOpen] = useState(false);
  const { originals = 1, results = 1 } = proof;
  const cover = results > 1 ? null : checkCover(proof.level, proof.to);
  const parts = [
    proof.written,
    proof.problems ? t("proofProblems", { count: proof.problems }) : null,
    proof.level ? t(cover?.claim ?? "planReadBack") : null,
    proof.replaced ? t("proofReplaced") : null,
    t(originals > 1 ? "planOriginals" : "proofOriginal"),
  ];
  const first = parts.findIndex(Boolean);
  const [written, problems, claim, replaced, original] = parts.map((part, index) => (part && index === first ? capitalized(part, t.lang) : part));
  return (
    <>
      {cover && open && (
        <div className="bar__checks" id={id} role="list" aria-label={t("checkCovers")}>
          {cover.rows.map(([title, detail]) => (
            <div key={title} className="bar__check" role="listitem">
              <span className="icon icon--check" aria-hidden="true" />
              <b>{t(title)}</b>
              <span>{t(detail)}</span>
            </div>
          ))}
          <div className="bar__check" role="listitem" data-unchecked="">
            <span className="icon icon--info" aria-hidden="true" />
            <b>{t("checkNotChecked")}</b>
            <span>{t(cover.unchecked)}</span>
          </div>
        </div>
      )}
      <div className="bar__row">
        <p className="bar__proof" data-proof={proof.level ?? "none"}>
          {written && <span data-written="">{written}</span>}
          {problems && <span>{problems}</span>}
          {claim && !cover && <span>{claim}</span>}
          {cover && (
            <span>
              <Tooltip label={t("checkShow")} disabled={open}>
                <button
                  type="button"
                  className="bar__claim"
                  aria-expanded={open}
                  aria-controls={open ? id : undefined}
                  aria-description={open ? undefined : t("checkShow")}
                  onClick={() => setOpen(!open)}
                >
                  {claim}
                </button>
              </Tooltip>
            </span>
          )}
          {replaced && <span>{replaced}</span>}
          <span>{original}</span>
        </p>
        {children}
      </div>
    </>
  );
}
