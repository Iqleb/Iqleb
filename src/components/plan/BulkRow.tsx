import { useContext } from "react";
import { formatShortName, isBetaRoute } from "../../formats";
import { AnnounceContext } from "../../hooks/useAnnounce";
import { useT } from "../../hooks/useI18n";
import { Tooltip } from "../controls/Tooltip";
import { SKIP, sharedTargets, type Kind } from "./model";

export function BulkRow(props: {
  kinds: readonly Kind[];
  ticked: ReadonlySet<string>;
  onFiles: (paths: readonly string[], target: string | null) => void;
  onClear: () => void;
}) {
  const t = useT();
  const announce = useContext(AnnounceContext);
  const paths = [...props.ticked];
  const count = paths.length;
  const formats = props.kinds.filter((kind) => kind.files.some((file) => props.ticked.has(file.path))).map((kind) => kind.format);
  const shared = sharedTargets(formats);
  const set = (target: string | null, said: string) => {
    props.onFiles(paths, target);
    announce(said);
  };
  return (
    <div className="bar__row plan__bulk" role="group" aria-label={t("planSelection")}>
      <span className="bar__state">{t("planSelectedCount", { count })}</span>
      {shared.length > 0 ? (
        <select
          aria-label={t("planBulkTo")}
          value=""
          onChange={(e) => {
            const to = e.target.value;
            if (to !== "") set(to, t("planSaidSet", { count, format: formatShortName(to, t) }));
          }}
        >
          <option value="">{t("planBulkPick")}</option>
          {shared.map((option) => (
            <option key={option} value={option}>
              {formats.some((format) => isBetaRoute(format, option)) ? t("betaOption", { name: formatShortName(option, t) }) : formatShortName(option, t)}
            </option>
          ))}
        </select>
      ) : (
        <span className="plan__none">{t("planBulkNone")}</span>
      )}
      <button type="button" className="small" onClick={() => set(SKIP, t("planSaidSkipped", { count }))}>
        {t("planSkip")}
      </button>
      <Tooltip label={t("planBulkFollowTitle")}>
        <button type="button" className="small" aria-description={t("planBulkFollowTitle")} onClick={() => set(null, t("planSaidFollow", { count }))}>
          {t("planBulkFollow")}
        </button>
      </Tooltip>
      <span className="bar__grow" />
      <button type="button" className="ghost small" onClick={props.onClear}>
        {t("planBulkClear")}
      </button>
    </div>
  );
}
