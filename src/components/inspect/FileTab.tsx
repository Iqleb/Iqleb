import { readingFacts } from "../../fileFacts";
import { formatName } from "../../formats";
import { useT } from "../../hooks/useI18n";
import type { DesktopInspection } from "../../ipc.generated";
import { displayName } from "../../names";
import { contentFacts } from "../../stageFacts";
import { folderOf } from "../../paths";
import { baseName, formatBytes } from "../../state";

export function FileTab({ path, info }: { path: string; info: DesktopInspection }) {
  const t = useT();
  const folder = folderOf(path);
  const read = [...readingFacts(info, t), ...contentFacts(info, t)];
  return (
    <>
      <dl className="inspect__facts">
        <dt>{t("inspectName")}</dt>
        <dd>
          <bdi>{displayName(baseName(path))}</bdi>
        </dd>
        {folder !== "" && (
          <>
            <dt>{t("inspectFolder")}</dt>
            <dd>
              <span dir="ltr">{displayName(folder)}</span>
            </dd>
          </>
        )}
        {info.fileBytes !== null && (
          <>
            <dt>{t("inspectSize")}</dt>
            <dd>{formatBytes(info.fileBytes, t.lang)}</dd>
          </>
        )}
        <dt>{t("inspectFormat")}</dt>
        <dd>{formatName(info.format, t)}</dd>
        {read.length > 0 && <dt>{t("inspectReadAs")}</dt>}
        {read.map((fact, index) => (
          <dd key={index}>{fact}</dd>
        ))}
      </dl>
      <p className="inspect__note">{t("inspectReadOnly")}</p>
    </>
  );
}
