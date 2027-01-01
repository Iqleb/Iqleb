import { useContext, type ReactNode } from "react";
import { copyText } from "../../clipboard";
import { AnnounceContext } from "../../hooks/useAnnounce";
import { useT } from "../../hooks/useI18n";
import { RemoveShownContext } from "../../hooks/useStageActions";
import { Menu, type MenuItem } from "./Menu";
import { Tooltip } from "../controls/Tooltip";
import { OpenWith, type OpenTarget } from "./OpenWith";

export type HeaderToolsProps = {
  copyName?: string;
  removable?: boolean;
  open?: OpenTarget | null;
  inspect?: { open: boolean; toggle: () => void } | null;
  onError?: (e: unknown) => void;
  extra?: MenuItem[];
};

export function HeaderTools({ copyName, removable = false, open, inspect, onError, extra = [], children }: HeaderToolsProps & { children?: ReactNode }) {
  const t = useT();
  const announce = useContext(AnnounceContext);
  const remove = useContext(RemoveShownContext);
  const items: MenuItem[] = [...extra];
  if (copyName !== undefined) {
    items.push({
      id: "copy",
      label: t("copyFileName"),
      run: () => void copyText(copyName).then((copied) => announce(t(copied ? "copiedFileName" : "copyFileNameFailed"))),
    });
  }
  if (removable && remove) items.push({ id: "remove", label: t("removeFromList"), run: remove });
  const target = open && onError ? open : null;
  if (!children && items.length === 0 && target === null && !inspect) return null;
  return (
    <div className="filehead__tools">
      {children}
      {inspect && (
        <Tooltip label={t("inspectTitle")}>
          <button
            type="button"
            className="small filehead__inspect"
            aria-pressed={inspect.open}
            aria-description={t("inspectTitle")}
            onClick={inspect.toggle}
          >
            {t("inspect")}
          </button>
        </Tooltip>
      )}
      {target && <OpenWith {...target} onError={onError!} />}
      {items.length > 0 && (
        <Menu className="iconbtn filehead__more" label={t("more")} items={items}>
          <span className="icon icon--dots" aria-hidden="true" />
        </Menu>
      )}
    </div>
  );
}
