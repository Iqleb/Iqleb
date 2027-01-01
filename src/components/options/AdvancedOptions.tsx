import { useT } from "../../hooks/useI18n";
import {
  CODECS,
  ROW_GROUP_SIZE_MAX,
  ROW_GROUP_SIZE_MIN,
  ZSTD_MAX_LEVEL,
  ZSTD_MIN_LEVEL,
  clampRowGroupSize,
  clampZstdLevel,
} from "../../formats";
import { SettingRow, SettingSelect } from "./SettingRow";

export function AdvancedOptions(props: {
  codec: string;
  setCodec: (c: string) => void;
  zstdLevel: string;
  setZstdLevel: (v: string) => void;
  rowGroupSize: string;
  setRowGroupSize: (v: string) => void;
}) {
  const t = useT();
  return (
    <>
      <SettingSelect
        setting="codec"
        label={t("compression")}
        value={props.codec}
        options={CODECS.map((value) => ({ value, text: value }))}
        onChange={props.setCodec}
      />
      {props.codec === "zstd" && (
        <SettingRow setting="zstdLevel">
          <label className="field">
            <span>
              {t("zstdLevel", {
                min: ZSTD_MIN_LEVEL,
                max: ZSTD_MAX_LEVEL,
              })}
            </span>
            <input
              type="number"
              min={ZSTD_MIN_LEVEL}
              max={ZSTD_MAX_LEVEL}
              step={1}
              value={props.zstdLevel}
              onChange={(e) => props.setZstdLevel(e.target.value)}
              onBlur={(e) =>
                props.setZstdLevel(String(clampZstdLevel(e.target.value)))
              }
            />
          </label>
        </SettingRow>
      )}
      <SettingRow setting="rowGroupSize">
        <label className="field">
          <span>
            {t("rowGroupSize", {
              min: ROW_GROUP_SIZE_MIN,
              max: ROW_GROUP_SIZE_MAX,
            })}
          </span>
          <input
            type="number"
            min={ROW_GROUP_SIZE_MIN}
            max={ROW_GROUP_SIZE_MAX}
            step={1}
            value={props.rowGroupSize}
            onChange={(e) => props.setRowGroupSize(e.target.value)}
            onBlur={(e) =>
              props.setRowGroupSize(String(clampRowGroupSize(e.target.value)))
            }
          />
        </label>
      </SettingRow>
    </>
  );
}
