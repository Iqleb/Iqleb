import { useId } from "react";
import { useT } from "../../hooks/useI18n";
import {
  IMAGE_QUALITY_MAX,
  IMAGE_QUALITY_MIN,
  clampImageQuality,
  formatShortName,
  supportsLossless,
  usesQuality,
} from "../../formats";
import type { TKey } from "../../i18n";
import type { ImageOptions as ImageOptionsValue } from "../../state";
import { SettingRow, SettingSelect } from "./SettingRow";

const PNG_PRESETS: Record<string, TKey> = { "": "pngPresetFast", default: "pngPresetDefault", best: "pngPresetBest" };

export function ImageOptions(props: {
  target: string | readonly string[];
  options: ImageOptionsValue;
  setOptions: (next: ImageOptionsValue) => void;
}) {
  const nameId = useId();
  const t = useT();
  const { options, setOptions } = props;
  const targets = [props.target].flat();
  const [target] = targets;
  const losslessAvailable = targets.every(supportsLossless);
  const qualityApplies = targets.some(usesQuality);

  return (
    <>
      <SettingRow setting="quality">
        <label className="field">
          <span id={nameId}>
            {qualityApplies
              ? t("imageQuality", {
                  min: IMAGE_QUALITY_MIN,
                  max: IMAGE_QUALITY_MAX,
                })
              : t("imageQualityIgnored", {
                  format: formatShortName(target, t),
                })}
          </span>
          <input
            type="range"
            min={IMAGE_QUALITY_MIN}
            max={IMAGE_QUALITY_MAX}
            step={1}
            value={options.quality}
            disabled={!qualityApplies}
            aria-labelledby={nameId}
            onChange={(e) =>
              setOptions({
                ...options,
                quality: clampImageQuality(e.target.value),
              })
            }
          />
          <output className="muted">{options.quality}</output>
        </label>
      </SettingRow>

      {targets.includes("png") && (
        <SettingSelect
          setting="pngPreset"
          label={t("pngPreset")}
          value={options.pngPreset ?? ""}
          options={Object.entries(PNG_PRESETS).map(([value, text]) => ({ value, text: t(text) }))}
          onChange={(value) => setOptions({ ...options, pngPreset: value || undefined })}
        />
      )}

      <SettingRow setting="lossless">
        <label className="check">
          <input
            type="checkbox"
            checked={losslessAvailable && options.lossless}
            disabled={!losslessAvailable}
            onChange={(e) =>
              setOptions({ ...options, lossless: e.target.checked })
            }
          />
          <span>
            {losslessAvailable
              ? t("imageLossless")
              : t("imageLosslessUnavailable", { format: formatShortName(target, t) })}
          </span>
        </label>
      </SettingRow>
    </>
  );
}
