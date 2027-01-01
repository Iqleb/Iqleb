import { formatShortName, isImageTarget } from "../../formats";
import { useT } from "../../hooks/useI18n";
import type { DesktopInspection } from "../../ipc.generated";
import { keepsEverySample, tagsLeftOut } from "../../stageFacts";
import { slideMarks } from "../../stageMarks";
import { encodingName, type AudioOptions } from "../../state";
import { ArchiveList } from "./ArchiveList";
import { AudioTags } from "./AudioTags";
import { CueList } from "./CueList";
import { FontFacts, isCollection } from "./FontFacts";
import { ModelFacts } from "./ModelFacts";
import { SlideMap } from "./SlideMap";
import { StageCaption } from "./StageCaption";
import { AudioStream, VideoStreams } from "./StreamList";

export function hasStagePreview(info: DesktopInspection): boolean {
  return !!(info.presentation || info.video || info.audio || info.subtitle || info.archive || info.font || info.model);
}

export function StagePreview({
  info,
  name,
  target,
  audio,
  readBack,
  view,
}: {
  info: DesktopInspection;
  name: string;
  target: string;
  audio: AudioOptions;
  readBack?: "file" | "original";
  view?: "streams" | "tags";
}) {
  const t = useT();
  const before = readBack === undefined;
  const caption = (own: string[], written: string[] = own) =>
    readBack === "original" ? [t("captionSourceView")] : readBack === "file" ? written : own;

  if (info.presentation) {
    const boxed = [...slideMarks(info.presentation).values()].some((mark) => mark.boxed);
    const drawn = before && boxed && (isImageTarget(target) || target === "pdf");
    return (
      <>
        <SlideMap deck={info.presentation} name={name} />
        <StageCaption items={caption([t("captionSlides"), ...(drawn ? [t("captionSlidesGrey")] : [])], [t("captionSlides")])} />
      </>
    );
  }
  if (info.video) {
    return (
      <>
        <VideoStreams video={info.video} name={name} />
        <StageCaption items={caption([t("captionStreams")], [t("readBackHeader")])} />
      </>
    );
  }
  if (info.audio) {
    const leftOut = before ? tagsLeftOut(info.audio, target) : null;
    const tagged = info.audio.tags !== undefined || info.audio.coverBytes !== undefined;
    const format = formatShortName(target, t);
    const stream = keepsEverySample(info.audio, target, audio) ? t("captionAudioKeeps", { format }) : t("captionAudioStream");
    const tags = !tagged || leftOut === null ? [] : [leftOut.length > 0 ? t("captionTagsLeftOut", { format }) : t("captionTagsCopied")];
    return (
      <>
        {view !== "tags" && <AudioStream audio={info.audio} name={name} />}
        {view !== "streams" && <AudioTags audio={info.audio} name={name} leftOut={leftOut ?? []} />}
        <StageCaption items={caption(view === "tags" ? tags : view === "streams" ? [stream] : [stream, ...tags], [t("readBackHeader")])} />
      </>
    );
  }
  if (info.subtitle) {
    const cues = info.subtitle.firstCues;
    if (cues === undefined) return null;
    const all = info.subtitle.cues <= cues.length;
    return (
      <>
        <CueList cues={cues} name={name} />
        <StageCaption
          items={caption([t(all ? "captionCuesAll" : "captionCuesFirst", { count: cues.length, encoding: encodingName(info.subtitle.encoding) })])}
        />
      </>
    );
  }
  if (info.archive) {
    if (info.archive.topLevelEntries === undefined) return null;
    return (
      <>
        <ArchiveList archive={info.archive} name={name} />
        <StageCaption items={caption([t("captionArchive")])} />
      </>
    );
  }
  if (info.font) {
    const cut = isCollection(info.font) && info.font.members !== undefined && info.font.members > info.font.memberFonts!.length;
    return (
      <>
        <FontFacts font={info.font} name={name} />
        <StageCaption
          items={caption([
            ...(cut ? [t("fontsFirst", { shown: info.font.memberFonts!.length, fonts: info.font.members! })] : []),
            t(isCollection(info.font) ? "captionFonts" : "captionFont"),
          ])}
        />
      </>
    );
  }
  if (info.model) {
    return (
      <>
        <ModelFacts model={info.model} name={name} target={before ? target : undefined} />
        <StageCaption items={caption([t("captionModel")])} />
      </>
    );
  }
  return null;
}
