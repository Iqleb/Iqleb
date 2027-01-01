import { formatShortName } from "../../formats";
import { useT } from "../../hooks/useI18n";
import type { DesktopInspection } from "../../ipc.generated";
import { pixelSize } from "../../stageFacts";
import { formatBytes } from "../../state";
import { ImageThumbnail } from "./ImagePreview";
import { StageCaption } from "./StageCaption";

export type PictureView = "result" | "original" | "both";

export type PictureResult = {
  path: string;
  format: string;
  bytes: number;
  sourceBytes: number;
  read: DesktopInspection | null;
};

function Figure({ path, title, detail }: { path: string; title?: string; detail?: string }) {
  return (
    <figure className="picpair__fig">
      {title !== undefined && (
        <figcaption>
          <b>{title}</b>
          <span>{detail}</span>
        </figcaption>
      )}
      <ImageThumbnail path={path} className="picpair__box" />
    </figure>
  );
}

export function PicturePair({
  info,
  path,
  result,
  view,
}: {
  info: DesktopInspection;
  path: string;
  result: PictureResult | null;
  view: PictureView;
}) {
  const t = useT();
  const written = result?.read?.image ?? null;
  if (!result || !written) {
    return (
      <>
        <div className="image-preview picpair">{info.image && <Figure path={path} />}</div>
        {!result && info.image && <StageCaption items={[t("captionFileAsIs"), pixelSize(info.image, t)]} />}
      </>
    );
  }
  if (!info.image) {
    return (
      <div className="image-preview picpair">
        <Figure path={result.path} />
      </div>
    );
  }
  const detail = (format: string, bytes: number) => `${formatShortName(format, t)} · ${formatBytes(bytes, t.lang)}`;
  const original = view !== "result";
  const outcome = view !== "original";
  return (
    <>
      <div className="image-preview picpair" data-count={original && outcome ? 2 : 1}>
        {original && <Figure path={path} title={t("pictureOriginal")} detail={detail(info.format, result.sourceBytes)} />}
        {outcome && <Figure path={result.path} title={t("pictureResult")} detail={detail(result.format, result.bytes)} />}
      </div>
      <StageCaption
        items={
          outcome
            ? [t("captionPictureHolds", { format: formatShortName(result.format, t) }), pixelSize(written, t)]
            : [t("captionFileAsIs"), pixelSize(info.image, t)]
        }
      />
    </>
  );
}
