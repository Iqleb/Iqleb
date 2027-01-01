import { useEffect, useId } from "react";
import { useT } from "../../hooks/useI18n";
import { HIGHLIGHT_KEYS, HIGHLIGHTS_VERSION } from "../../whatsNew";

export type WhatsNewControl = { onShown: () => void; onDismiss: () => void };

export function WhatsNew({ onShown, onDismiss }: WhatsNewControl) {
  const t = useT();
  const title = useId();
  useEffect(onShown, [onShown]);
  return (
    <section className="whatsnew" aria-labelledby={title}>
      <div className="whatsnew__text">
        <h2 id={title} className="whatsnew__title">
          {t("whatsNewTitle", { version: HIGHLIGHTS_VERSION })}
        </h2>
        <ul className="whatsnew__list">
          {HIGHLIGHT_KEYS.map((key) => (
            <li key={key}>{t(key)}</li>
          ))}
        </ul>
      </div>
      <button
        type="button"
        className="ghost"
        data-action="dismissWhatsNew"
        onClick={(event) => {
          event.currentTarget.closest("main")?.querySelector<HTMLElement>('[data-focus="start"]')?.focus();
          onDismiss();
        }}
      >
        {t("dismiss")}
      </button>
    </section>
  );
}
