import { useId } from "react";
import { useT } from "../../hooks/useI18n";
import type { Message } from "../../messages";
import { detailLines, sentenceDir } from "./Notices";

export function NoticeList({ notices, act }: { notices: readonly Message[]; act: (run: () => void) => void }) {
  const t = useT();
  const id = useId();
  return (
    <ul className="npop__list">
      {notices.map((notice) => {
        const loss = notice.tone === "loss";
        return (
          <li key={notice.id} data-tone={loss ? "loss" : "note"} data-once={notice.once ? "" : undefined}>
            <span className={`icon icon--${loss ? "alert-triangle" : "info-circle"}`} aria-hidden="true" />
            <div>
              <b>
                {loss && <span className="visually-hidden">{t("warningPrefix")} </span>}
                {notice.title}
              </b>
              {notice.body && <span dir={sentenceDir(notice.body)}>{notice.body}</span>}
              {notice.choices && (
                <ul className="npop__choices">
                  {notice.choices.map((choice, i) => (
                    <li key={choice.label}>
                      <span id={`${id}-${i}`} dir={sentenceDir(choice.line)}>{choice.line}</span>
                      <button type="button" className="npop__action" aria-describedby={`${id}-${i}`} onClick={() => act(choice.run)}>
                        {choice.label}
                      </button>
                    </li>
                  ))}
                </ul>
              )}
              {notice.details && (
                <ul>
                  {detailLines(notice, t).map((detail, i) => (
                    <li key={i}>
                      <bdi dir={sentenceDir(detail)}>{detail}</bdi>
                    </li>
                  ))}
                </ul>
              )}
            </div>
            {notice.action && (
              <button type="button" className="npop__action" onClick={() => act(notice.action!.run)}>
                {notice.action.label}
              </button>
            )}
          </li>
        );
      })}
    </ul>
  );
}
