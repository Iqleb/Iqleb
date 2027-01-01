import { useId } from "react";
import { useT } from "../../hooks/useI18n";
import { useBinding } from "../../hooks/useKeymap";
import { Tooltip } from "../controls/Tooltip";

export function StartScreen({
  heading,
  onOpen,
  onOpenFolder,
  onFormats,
  onDropRoutes = [],
}: {
  heading: string | null;
  onOpen: () => void;
  onOpenFolder: () => void;
  onFormats: (opener: HTMLElement) => void;
  onDropRoutes?: { from: string; to: string }[];
}) {
  const t = useT();
  const title = useId();
  const open = useBinding("open");
  const openFolder = useBinding("openFolder");
  return (
    <section className="start" aria-labelledby={title} data-dragging={heading === null ? undefined : ""}>
      <div className="start__drop">
        <span className="icon icon--file-import-lg start__icon" aria-hidden="true" />
        <h2 id={title} className="start__title">
          {heading ?? t("startTitle")}
        </h2>
        <p className="start__lead">{t("startSub")}</p>
        {onDropRoutes.map((route) => (
          <p key={route.from} className="start__lead start__ondrop">
            {t("startOnDrop", route)}
          </p>
        ))}
      </div>
      <div className="start__actions">
        <button type="button" className="primary" data-focus="start" onClick={onOpen} {...open}>
          <span className="icon icon--file-upload" aria-hidden="true" />
          {t("startOpenFiles")}
        </button>
        <button type="button" onClick={onOpenFolder} {...openFolder}>
          <span className="icon icon--folder" aria-hidden="true" />
          {t("startOpenFolder")}
        </button>
      </div>
      <Tooltip label={t("startFormatsTitle")}>
        <button
          type="button"
          className="start__formats"
          aria-description={t("startFormatsTitle")}
          onClick={(event) => onFormats(event.currentTarget)}
        >
          {t("startFormats")}
        </button>
      </Tooltip>
    </section>
  );
}
