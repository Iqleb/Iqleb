import { invoke } from "@tauri-apps/api/core";
import { useId, type MouseEvent, type ReactNode } from "react";
import { useT } from "../../hooks/useI18n";
import { COMMAND_OPEN_OUTPUT_PATH, COMMAND_REVEAL_OUTPUT_PATH } from "../../ipc.generated";
import { showInFolderLabel, showInFolderTitle, shownName } from "../../shownName";
import { formatBytes } from "../../state";
import { Tooltip } from "../controls/Tooltip";

export function WrittenFile(props: {
  path: string;
  bytes?: number | null;
  pages?: number | null;
  nameId: string;
  onError: (e: unknown) => void;
  children?: ReactNode;
}) {
  const t = useT();
  const id = useId();
  const { path } = props;
  const folder = showInFolderTitle(path, t);
  const run = (command: string) => (event: MouseEvent) => {
    if (event.detail < 2) void invoke(command, { path }).catch(props.onError);
  };
  return (
    <div className="plan__result">
      <span className="plan__path" dir="ltr">
        {shownName(path, t)}
      </span>
      {props.bytes != null && <span className="plan__size">{formatBytes(props.bytes, t.lang)}</span>}
      {props.pages != null && <span className="plan__size">{t("pageCount", { count: props.pages })}</span>}
      <span className="plan__acts">
        <button type="button" className="ghost small" id={`${id}open`} aria-labelledby={`${id}open ${props.nameId}`} onClick={run(COMMAND_OPEN_OUTPUT_PATH)}>
          {t("open")}
        </button>
        <Tooltip label={folder}>
          <button
            type="button"
            className="ghost small"
            id={`${id}show`}
            aria-labelledby={`${id}show ${props.nameId}`}
            aria-description={folder}
            onClick={run(COMMAND_REVEAL_OUTPUT_PATH)}
          >
            {showInFolderLabel(t)}
          </button>
        </Tooltip>
      </span>
      {props.children}
    </div>
  );
}
