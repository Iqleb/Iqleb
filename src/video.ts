import { errorSentence, type Translator, type TKey } from "./i18n";
import { formatShortName } from "./formats";
import type {
  PlannedStream,
  VideoInspection,
  VideoPlan,
  VideoPlanWarning,
  VideoStreamInspection,
} from "./ipc.generated";
import type { Message } from "./messages";
import { streamCodec } from "./stageFacts";
import { formatBytes } from "./state";

export type VideoSelection = { videoStream: number | null; audioStream: number | null };

export const DEFAULT_VIDEO_SELECTION: VideoSelection = { videoStream: null, audioStream: null };

export const PLAN_ID = "video-plan";

export const streamsOfKind = (video: VideoInspection, kind: "video" | "audio"): VideoStreamInspection[] =>
  video.streams.filter((stream) => stream.kind === kind);

export const hasStreamChoice = (video: VideoInspection): boolean =>
  streamsOfKind(video, "video").length > 1 || streamsOfKind(video, "audio").length > 1;

const STREAM_KEYS: Record<string, TKey> = {
  video: "videoStreamVideo",
  audio: "videoStreamAudio",
  subtitle: "videoStreamSubtitle",
  data: "videoStreamData",
  attachment: "videoStreamAttachment",
};

const streamName = (stream: PlannedStream, t: Translator): string =>
  t(STREAM_KEYS[stream.kind] ?? "videoStreamData", { index: stream.index, codec: streamCodec(stream.codec, t) });

const joined = (items: string[], t: Translator): string =>
  new Intl.ListFormat(t.lang, { style: "long", type: "conjunction" }).format(items);

export function planMessages(plan: VideoPlan, t: Translator): Message[] {
  const messages: Message[] = [];
  if (plan.refusal) {
    messages.push({
      id: PLAN_ID,
      title: t("videoPlanRefusedTitle"),
      body: errorSentence(t, plan.refusal),
    });
  } else if (plan.outcome === "remux") {
    const copies = t("videoPlanRemux", {
      streams: joined(plan.copies.map((stream) => streamName(stream, t)), t),
      format: formatShortName(plan.target.toLowerCase(), t),
    });
    const left =
      plan.leftOut.length > 0
        ? ` ${t("videoPlanLeftOut", { streams: joined(plan.leftOut.map((stream) => streamName(stream, t)), t) })}`
        : "";
    messages.push({ id: PLAN_ID, title: t("videoPlanTitle"), body: `${copies}${left}` });
  }
  return [...messages, ...plan.warnings.map((warning) => warningMessage(warning, t))];
}

function warningMessage(warning: VideoPlanWarning, t: Translator): Message {
  const bytes = warning.bytes ?? 0;
  if (warning.code === "video-low-disk") {
    return {
      id: warning.code,
      title: t("videoPlanLowDisk", {
        needed: formatBytes(bytes, t.lang),
        free: formatBytes(warning.available ?? 0, t.lang),
      }),
    };
  }
  return { id: warning.code, title: t("videoPlanLargeFile", { size: formatBytes(bytes, t.lang) }) };
}
