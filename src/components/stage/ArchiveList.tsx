import { useT } from "../../hooks/useI18n";
import type { ArchiveInspection } from "../../ipc.generated";
import { displayName } from "../../names";
import { formatNumber } from "../../numbers";
import { formatBytes } from "../../state";
import { FactList, Untrusted } from "./FactList";

export function ArchiveList({ archive, name }: { archive: ArchiveInspection; name: string }) {
  const t = useT();
  if (archive.topLevelEntries === undefined) return null;
  return (
    <FactList
      label={t("previewOf", { name })}
      marked
      columns={[t("colName"), t("colFiles"), t("colDeclaredSize")]}
      numbers={[1, 2]}
      rows={archive.topLevelEntries.map((entry) => [
        <Untrusted text={displayName(entry.directory && !entry.name.endsWith("/") ? `${entry.name}/` : entry.name)} />,
        formatNumber(t.lang, entry.files),
        formatBytes(entry.bytes, t.lang),
      ])}
      foot={archive.topLevelTruncated ? t("archiveMoreEntries") : undefined}
    />
  );
}
