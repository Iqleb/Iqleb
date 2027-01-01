import { useT } from "../../hooks/useI18n";
import type { DesktopInspection } from "../../ipc.generated";
import { structureRows } from "../inspect/views";
import { KeyValueFacts } from "./KeyValueFacts";
import { StageCaption } from "./StageCaption";

export function StructureFacts({ info, name }: { info: DesktopInspection; name: string }) {
  const t = useT();
  return (
    <>
      <KeyValueFacts label={t("factsOf", { name })} rows={structureRows(info, t).map((row) => ({ label: row.label, value: <bdi>{row.value}</bdi> }))} />
      <StageCaption items={[t("captionStructure")]} />
    </>
  );
}
