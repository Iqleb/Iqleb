import { useContext } from "react";
import { AnnounceContext } from "../../hooks/useAnnounce";
import { CommandLineContext, copyCommand } from "../../hooks/useCommandLine";
import { useT } from "../../hooks/useI18n";
import { appInfo, platform } from "../../platform";
import { Tooltip } from "../controls/Tooltip";

export function CommandRow() {
  const t = useT();
  const command = useContext(CommandLineContext);
  const announce = useContext(AnnounceContext);
  if (command === null) return null;
  const title = [command.text, ...(appInfo()?.cliInstalled === false ? [t(platform() === "macos" ? "commandNeedsCliMac" : "commandNeedsCli")] : [])].join(" · ");
  return (
    <div className="inspect__command" role="group" aria-label={t("commandLineTitle")}>
      <span className="inspect__prompt" aria-hidden="true">
        ›
      </span>
      <Tooltip label={title}>
        <code dir="ltr" tabIndex={0}>
          {command.text}
        </code>
      </Tooltip>
      <Tooltip label={t("copyAsCommand")}>
        <button type="button" className="iconbtn" aria-label={t("copyAsCommand")} onClick={() => copyCommand(command.text, announce, t)}>
          <span className="icon icon--copy" aria-hidden="true" />
        </button>
      </Tooltip>
    </div>
  );
}
