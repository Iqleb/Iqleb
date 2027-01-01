import { useT } from "../../hooks/useI18n";
import type { Translator } from "../../i18n";
import type { AudioInspection, Family, VideoInspection, VideoStreamInspection } from "../../ipc.generated";
import { formatNumber } from "../../numbers";
import { channelsName, codecName, codecWord, kilohertz, languageName, pixelSize, streamCodec } from "../../stageFacts";
import { clockText } from "../../state";
import { FactList, Ltr, Untrusted } from "./FactList";
import { FAMILY_ICONS } from "./StageHeader";

const STREAM_KEYS = { video: "streamVideo", audio: "streamAudio" } as const;

function pair(parts: string[], t: Translator): string {
  return parts.reduce((first, second) => t("factPair", { first, second }));
}

function detail({ width, height, ...stream }: VideoStreamInspection, t: Translator): string {
  const parts: string[] = [];
  if (width !== null && height !== null) parts.push(pixelSize({ width, height }, t));
  const fps = stream.frameRate?.fps ?? null;
  if (fps !== null) parts.push(t("streamFps", { fps: formatNumber(t.lang, fps, Number.isInteger(fps) ? 0 : 2) }));
  if (stream.sampleRate !== null) parts.push(kilohertz(stream.sampleRate, t));
  if (stream.channels !== null) parts.push(channelsName(stream.channels, t));
  return parts.length === 0 ? "" : pair(parts, t);
}

export function streamName(stream: VideoStreamInspection, seen: Record<string, number>, t: Translator): string {
  const index = (seen[stream.kind] = (seen[stream.kind] ?? 0) + 1);
  const key = stream.kind === "video" || stream.kind === "audio" ? STREAM_KEYS[stream.kind] : null;
  return key ? t(key, { index }) : t("streamOther", { index: stream.index + 1 });
}

function StreamName({ kind, name }: { kind: string; name: string }) {
  return (
    <span className="factlist__stream">
      <span className={`icon icon--${FAMILY_ICONS[kind as Family] ?? "file"}`} aria-hidden="true" />
      <bdi>{name}</bdi>
    </span>
  );
}

export function VideoStreams({ video, name }: { video: VideoInspection; name: string }) {
  const t = useT();
  const seen: Record<string, number> = {};
  const length = video.durationSeconds === null ? "" : clockText(video.durationSeconds);
  return (
    <FactList
      label={t("previewOf", { name })}
      columns={[t("colStream"), t("audioCodec"), t("colDetail"), t("colLanguage"), t("colLength")]}
      numbers={[4]}
      marked
      rows={video.streams.map((stream) => {
        return [
          <StreamName kind={stream.kind} name={streamName(stream, seen, t)} />,
          codecWord(stream.codec, t) ?? <Ltr>{streamCodec(stream.codec, t)}</Ltr>,
          <bdi>{detail(stream, t)}</bdi>,
          stream.language === undefined ? "" : <Untrusted text={languageName(stream.language, t)} />,
          <Ltr>{length}</Ltr>,
        ];
      })}
    />
  );
}

export function AudioStream({ audio, name }: { audio: AudioInspection; name: string }) {
  const t = useT();
  return (
    <FactList
      label={t("previewOf", { name })}
      marked
      columns={[t("colStream"), t("audioCodec"), t("audioSampleRate"), t("audioChannels"), t("colLength")]}
      numbers={[2, 4]}
      rows={[
        [
          <StreamName kind="audio" name={t("streamAudio", { index: 1 })} />,
          audio.bitDepth === null ? <Ltr>{audio.codec}</Ltr> : codecName(audio.codec, audio.bitDepth, t),
          <bdi>{kilohertz(audio.sampleRate, t)}</bdi>,
          channelsName(audio.channels, t),
          <Ltr>{audio.durationSeconds === null ? "" : clockText(audio.durationSeconds)}</Ltr>,
        ],
      ]}
    />
  );
}
