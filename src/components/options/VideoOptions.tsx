import { useT } from "../../hooks/useI18n";
import type { Translator } from "../../i18n";
import type { VideoInspection, VideoStreamInspection } from "../../ipc.generated";
import { pixelSize, streamCodec } from "../../stageFacts";
import { SettingRow } from "./SettingRow";
import { PLAN_ID, hasStreamChoice, streamsOfKind, type VideoSelection } from "../../video";

function optionLabel(stream: VideoStreamInspection, t: Translator): string {
  return stream.kind === "video"
    ? t("videoStreamOptionVideo", {
        index: stream.index,
        codec: streamCodec(stream.codec, t),
        pixels: pixelSize({ width: stream.width ?? 0, height: stream.height ?? 0 }, t),
      })
    : t("videoStreamOptionAudio", {
        index: stream.index,
        codec: streamCodec(stream.codec, t),
        rate: stream.sampleRate ?? 0,
        channels: stream.channels ?? 0,
      });
}

function StreamField(props: {
  kind: "video" | "audio";
  streams: VideoStreamInspection[];
  planned: boolean;
  value: number | null;
  onChange: (index: number) => void;
}) {
  const t = useT();
  if (props.streams.length < 2) return null;
  const chosen = props.value ?? props.streams[0].index;
  return (
    <SettingRow setting={props.kind === "video" ? "videoStream" : "audioStream"}>
    <label className="field">
      <span>{t(props.kind === "video" ? "videoStreamVideoField" : "videoStreamAudioField")}</span>
      <select
        value={chosen}
        aria-describedby={props.planned ? PLAN_ID : undefined}
        onChange={(e) => props.onChange(Number(e.target.value))}
      >
        {props.streams.map((stream) => (
          <option key={stream.index} value={stream.index}>
            {optionLabel(stream, t)}
          </option>
        ))}
      </select>
    </label>
    </SettingRow>
  );
}

export function VideoOptions(props: {
  video: VideoInspection;
  planned: boolean;
  selection: VideoSelection;
  setSelection: (next: VideoSelection) => void;
}) {
  const { video, planned, selection, setSelection } = props;
  if (!hasStreamChoice(video)) return null;
  return (
    <>
      <StreamField
        kind="video"
        streams={streamsOfKind(video, "video")}
        planned={planned}
        value={selection.videoStream}
        onChange={(videoStream) => setSelection({ ...selection, videoStream })}
      />
      <StreamField
        kind="audio"
        streams={streamsOfKind(video, "audio")}
        planned={planned}
        value={selection.audioStream}
        onChange={(audioStream) => setSelection({ ...selection, audioStream })}
      />
    </>
  );
}
