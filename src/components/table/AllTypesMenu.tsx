import { useId } from "react";
import { useT } from "../../hooks/useI18n";
import { MenuChoice, TableMenu, type MenuAnchor } from "./TypeMenu";

export function AllTypesMenu({
  mode,
  detects,
  column,
  anchor,
  within,
  onAll,
  onColumn,
  onClose,
}: {
  mode: "text" | "detected" | "perColumn";
  detects: boolean;
  column: { name: string; type: string; icon: string } | null;
  anchor: MenuAnchor;
  within: HTMLElement | null;
  onAll: (allText: boolean) => void;
  onColumn: () => void;
  onClose: (refocus: boolean) => void;
}) {
  const t = useT();
  const head = useId();
  return (
    <TableMenu label={t("typesAllColumns")} anchor={anchor} within={within} onClose={onClose}>
      <MenuChoice icon="text" label={t("typesEveryText")} hint={t("typesEveryTextHint")} checked={mode === "text"} onChoose={() => onAll(true)} />
      {detects && (
        <MenuChoice icon="refresh" label={t("typesDetect")} hint={t("typesDetectHint")} checked={mode === "detected"} onChoose={() => onAll(false)} />
      )}
      {column && (
        <>
          <div className="menu__sep" role="separator" />
          <div role="group" aria-labelledby={head}>
            <div className="menu__head" id={head} dir="auto" aria-hidden="true">
              {column.name}
            </div>
            <MenuChoice icon={column.icon} label={t("typeChange")} hint={column.type} onChoose={onColumn} />
          </div>
        </>
      )}
    </TableMenu>
  );
}
