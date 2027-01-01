import { useT } from "../../hooks/useI18n";
import type { ImageOptions } from "../../state";
import { SettingRow } from "./SettingRow";

export function StripMetadataField({ options, setOptions }: { options: ImageOptions; setOptions: (next: ImageOptions) => void }) {
  const t = useT();
  return (
    <SettingRow setting="stripMetadata">
      <label className="check">
        <input type="checkbox" checked={options.stripMetadata} onChange={(e) => setOptions({ ...options, stripMetadata: e.target.checked })} />
        <span>{t("imageStripMetadata")}</span>
      </label>
    </SettingRow>
  );
}
