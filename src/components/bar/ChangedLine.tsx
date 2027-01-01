import { useState } from "react";
import { useT } from "../../hooks/useI18n";
import type { Message } from "../../messages";
import { sentenceDir } from "./Notices";

export function ChangedLine({ changed }: { changed: readonly Message[] }) {
  const t = useT();
  const [open, setOpen] = useState(false);
  if (changed.length === 0) return null;
  return (
    <div className="nline" role="note" aria-label={t("changedTitle")}>
      {(open ? changed : changed.slice(0, 1)).map((notice, i) => (
        <div className="nline__row" key={notice.id} data-tone={notice.tone === "loss" ? "loss" : "note"}>
          <span className={`icon icon--${notice.tone === "loss" ? "alert-triangle" : "info-circle"}`} aria-hidden="true" />
          <p className="nline__text">
            <span className="visually-hidden">{t("changedPrefix")} </span>
            <span className="nline__title">{notice.title}</span>
            {notice.body && (
              <span className="nline__detail" dir={sentenceDir(notice.body)}>
                {notice.body}
              </span>
            )}
          </p>
          {i === 0 && changed.length > 1 && (
            <button
              type="button"
              className="ghost small"
              aria-expanded={open}
              aria-label={t("changedMore", { count: changed.length - 1 })}
              onClick={() => setOpen(!open)}
            >
              <span dir="ltr">+{changed.length - 1}</span>
            </button>
          )}
        </div>
      ))}
    </div>
  );
}
