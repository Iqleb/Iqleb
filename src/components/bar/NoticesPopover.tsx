import { useEffect, useRef } from "react";
import { useT } from "../../hooks/useI18n";
import type { Message } from "../../messages";
import { NoticeList } from "./NoticeList";

export function NoticesPopover({ id, notices, done, onClose }: { id?: string; notices: readonly Message[]; done?: boolean; onClose: () => void }) {
  const t = useT();
  const root = useRef<HTMLDivElement>(null);
  const count = t("noticesCount", { count: notices.length });
  useEffect(() => root.current?.focus(), []);
  const act = (run: () => void) => {
    const next = notices.length === 1 ? root.current?.closest('[role="group"]')?.querySelector<HTMLElement>("[data-focus]") : root.current;
    next?.focus();
    run();
  };
  return (
    <div
      ref={root}
      id={id}
      className="npop"
      role="dialog"
      tabIndex={0}
      aria-label={t(done ? "changedTokenOne" : "noticesTokenOne", { title: count })}
      data-dismissable=""
      onKeyDown={(e) => {
        if (e.key !== "Escape") return;
        e.stopPropagation();
        onClose();
      }}
    >
      <div className="npop__head">
        <h2>{t(done ? "changedTitle" : "noticesTitle")}</h2>
        <span>{count}</span>
      </div>
      <NoticeList notices={notices} act={act} />
    </div>
  );
}
