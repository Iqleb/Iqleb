import { invoke } from "@tauri-apps/api/core";
import { useT } from "../../hooks/useI18n";
import { COMMAND_CHOOSE_OUTPUT_FOLDER } from "../../ipc.generated";
import { folderLabels, withFolder, type Saving } from "../../saving";

const CHOOSE = ":choose";

export function chooseFolder(saving: Saving, onChange: (next: Saving) => void, onFailed: (failed: boolean) => void) {
  onFailed(false);
  void Promise.resolve()
    .then(() => invoke<string | null>(COMMAND_CHOOSE_OUTPUT_FOLDER))
    .then(
      (folder) => {
        if (typeof folder === "string") onChange(withFolder(saving, folder));
      },
      () => onFailed(true),
    );
}

export function SaveToSelect({
  id,
  saving,
  describedBy,
  onChange,
  onFailed,
}: {
  id?: string;
  saving: Saving;
  describedBy?: string;
  onChange: (next: Saving) => void;
  onFailed: (failed: boolean) => void;
}) {
  const t = useT();
  const labels = folderLabels(saving.recentFolders);
  return (
    <select
      id={id}
      value={saving.saveTo ?? ""}
      aria-describedby={describedBy}
      onChange={(e) => {
        const { value } = e.target;
        if (value !== CHOOSE) {
          onFailed(false);
          return onChange(withFolder(saving, value === "" ? null : value));
        }
        e.target.value = saving.saveTo ?? "";
        chooseFolder(saving, onChange, onFailed);
      }}
    >
      <option value="">{t("planNextToOriginal")}</option>
      {saving.recentFolders.map((folder, i) => (
        <option key={folder} value={folder}>
          {labels[i]}
        </option>
      ))}
      <option value={CHOOSE}>{t("saveToChoose")}</option>
    </select>
  );
}
