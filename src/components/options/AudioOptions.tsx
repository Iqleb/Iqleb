import { useT } from "../../hooks/useI18n";
import { AUDIO_CHANNELS, AUDIO_SAMPLE_RATES, FLAC_LEVEL_DEFAULT, FLAC_LEVELS } from "../../formats";
import type { TKey } from "../../i18n";
import {
  AUDIO_QUALITIES,
  AU_ENCODINGS,
  isAudioQuality,
  isAuEncoding,
  type AudioControl,
  type AudioOptions as AudioOptionsValue,
  type AudioQuality,
  type AuEncoding,
} from "../../state";
import { SettingSelect } from "./SettingRow";

const QUALITY_LABELS: Record<AudioQuality, TKey> = {
  small: "audioQualitySmall",
  balanced: "audioQualityBalanced",
  high: "audioQualityHigh",
};

const AU_ENCODING_LABELS: Record<AuEncoding, TKey> = {
  pcm: "audioAuEncodingPcm",
  mulaw: "audioAuEncodingMulaw",
  alaw: "audioAuEncodingAlaw",
};

const CHANNEL_LABELS: Readonly<Record<number, TKey>> = {
  1: "audioChannelsMono",
  2: "audioChannelsStereo",
};

const numberOrNull = (value: string): number | null => (value === "" ? null : Number(value));

export function AudioOptions(props: {
  controls: readonly AudioControl[];
  options: AudioOptionsValue;
  setOptions: (next: AudioOptionsValue) => void;
}) {
  const t = useT();
  const { controls, options, setOptions } = props;
  if (controls.length === 0) return null;
  return (
    <>
      {controls.includes("quality") && (
        <SettingSelect
          setting="audioQuality"
          label={t("audioQuality")}
          value={options.quality ?? ""}
          options={[{ value: "", text: t("audioQualityDefault") }, ...AUDIO_QUALITIES.map((value) => ({ value, text: t(QUALITY_LABELS[value]) }))]}
          onChange={(value) => setOptions({ ...options, quality: isAudioQuality(value) ? value : null })}
        />
      )}
      {controls.includes("sampleRate") && (
        <SettingSelect
          setting="sampleRate"
          label={t("audioSampleRate")}
          value={options.sampleRate ?? ""}
          options={[{ value: "", text: t("audioKeepSource") }, ...AUDIO_SAMPLE_RATES.map((rate) => ({ value: rate, text: t("audioHertz", { rate }) }))]}
          onChange={(value) => setOptions({ ...options, sampleRate: numberOrNull(value) })}
        />
      )}
      {controls.includes("channels") && (
        <SettingSelect
          setting="channels"
          label={t("audioChannels")}
          value={options.channels ?? ""}
          options={[{ value: "", text: t("audioKeepSource") }, ...AUDIO_CHANNELS.map((value) => ({ value, text: t(CHANNEL_LABELS[value]) }))]}
          onChange={(value) => setOptions({ ...options, channels: numberOrNull(value) })}
        />
      )}
      {controls.includes("flacLevel") && (
        <SettingSelect
          setting="flacLevel"
          label={t("audioFlacLevel")}
          value={options.flacLevel ?? ""}
          options={[{ value: "", text: t("audioFlacLevelDefault", { level: FLAC_LEVEL_DEFAULT }) }, ...FLAC_LEVELS.map((value) => ({ value, text: String(value) }))]}
          onChange={(value) => setOptions({ ...options, flacLevel: numberOrNull(value) })}
        />
      )}
      {controls.includes("auEncoding") && (
        <SettingSelect
          setting="auEncoding"
          label={t("audioAuEncoding")}
          value={options.auEncoding ?? "pcm"}
          options={AU_ENCODINGS.map((value) => ({ value, text: t(AU_ENCODING_LABELS[value]) }))}
          onChange={(value) => setOptions({ ...options, auEncoding: isAuEncoding(value) ? value : null })}
        />
      )}
    </>
  );
}
