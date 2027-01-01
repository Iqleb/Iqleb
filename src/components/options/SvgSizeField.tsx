import { useId } from "react";
import { useT } from "../../hooks/useI18n";
import type { ImageOptions } from "../../state";
import { SettingRow } from "./SettingRow";

export function SvgSizeField(props: {
  options: ImageOptions;
  setOptions: (next: ImageOptions) => void;
}) {
  const t = useT();
  const nameId = useId();
  const hintId = useId();
  const { options, setOptions } = props;
  return (
    <SettingRow setting="svgSize">
    <label className="field">
      <span id={nameId}>{t("svgSize")}</span>
      <input
        type="text"
        inputMode="text"
        autoComplete="off"
        placeholder="2x, 800w, 600h"
        aria-labelledby={nameId}
        aria-describedby={hintId}
        value={options.svgSize ?? ""}
        onChange={(e) => setOptions({ ...options, svgSize: e.target.value })}
      />
      <small id={hintId} className="muted">{t("svgSizeHint")}</small>
    </label>
    </SettingRow>
  );
}
