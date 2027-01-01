import { invoke } from "@tauri-apps/api/core";
import { useT } from "../../hooks/useI18n";
import {
  COMMAND_CHOOSE_APP_FOR_PATH,
  COMMAND_OPEN_OUTPUT_PATH,
  COMMAND_OPEN_SOURCE_PATH,
  COMMAND_REVEAL_OUTPUT_PATH,
  COMMAND_REVEAL_SOURCE_PATH,
} from "../../ipc.generated";
import { platform } from "../../platform";
import { displayName } from "../../names";
import { showInFolderLabel, showInFolderTitle } from "../../shownName";
import { baseName } from "../../state";
import { Menu } from "./Menu";

export type OpenTarget = { path: string; role: "result" | "source" };

const COMMANDS = {
  result: { open: COMMAND_OPEN_OUTPUT_PATH, reveal: COMMAND_REVEAL_OUTPUT_PATH },
  source: { open: COMMAND_OPEN_SOURCE_PATH, reveal: COMMAND_REVEAL_SOURCE_PATH },
} as const;

export function OpenWith({ path, role, onError }: OpenTarget & { onError: (e: unknown) => void }) {
  const t = useT();
  const name = displayName(baseName(path));
  const windows = platform() === "windows";
  const run = (command: string) => () =>
    void Promise.resolve()
      .then(() => invoke(command, { path }))
      .catch(onError);
  return (
    <Menu
      className="small filehead__open"
      wide
      footer={t(role === "result" ? "openWithFootResult" : "openWithFootSource", { name })}
      items={[
        { id: "default", label: t("openWithDefault"), run: run(COMMANDS[role].open) },
        ...(windows ? [{ id: "choose", label: t("openWithChoose"), run: run(COMMAND_CHOOSE_APP_FOR_PATH) }] : []),
        {
          id: "reveal",
          label: showInFolderLabel(t),
          title: showInFolderTitle(path, t),
          separated: true,
          run: run(COMMANDS[role].reveal),
        },
      ]}
    >
      {t("openWith")}
      <span className="icon icon--chevron-down" aria-hidden="true" />
    </Menu>
  );
}
