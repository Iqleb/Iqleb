import { useT } from "../../hooks/useI18n";
import type { DesktopInspection } from "../../ipc.generated";
import { readingItems } from "../../preview";
import { isTableTarget, stageMarks } from "../../stageMarks";
import { DocumentPreview } from "./DocumentPreview";
import { PdfTables } from "./PdfTables";
import { StageCaption } from "./StageCaption";
import { StructureFacts } from "./StructureFacts";

export function DocumentStage({
  info,
  name,
  text,
  target,
  notices,
  before,
  structure,
}: {
  info: DesktopInspection;
  name: string;
  text: string;
  target: string;
  notices: readonly { id: string }[];
  before: boolean;
  structure?: boolean;
}) {
  const t = useT();
  if (structure) return <StructureFacts info={info} name={name} />;
  if (before && info.pdf && isTableTarget(target)) return <PdfTables pdf={info.pdf} name={name} />;
  const marks = before ? stageMarks(info, target, notices) : { scanned: null, picture: null };
  const drawn = text !== "" || readingItems(info.previewBlocks).length > 0;
  const caption = !info.previewTruncated ? "captionWholeFile" : info.pdf ? "captionFirstPages" : "captionFirstPart";
  return (
    <>
      <DocumentPreview
        blocks={info.previewBlocks}
        text={text}
        marks={{ scanned: marks.scanned && t(marks.scanned), picture: marks.picture && t(marks.picture) }}
      />
      {before && drawn && <StageCaption items={[t(caption)]} />}
    </>
  );
}
