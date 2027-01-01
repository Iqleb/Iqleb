import { useEffect, useRef, type ReactNode } from "react";
import { useT } from "../../hooks/useI18n";
import { useBinding } from "../../hooks/useKeymap";
import { focusQuietly } from "../../hooks/usePhaseFocus";
import { pointerLed, Tooltip } from "../controls/Tooltip";

const CONTROLS = ".endpanel__body :is(button, select, input):not(:disabled)";

export function PanelPage({
  title,
  back,
  closeLabel,
  onClose,
  focus,
  children,
}: {
  title: string;
  back?: { label: string; text: string; onBack: () => void };
  closeLabel: string;
  onClose: () => void;
  focus?: string | null;
  children: ReactNode;
}) {
  const t = useT();
  const root = useRef<HTMLDivElement>(null);
  const close = useBinding("closePanel");
  useEffect(() => {
    const page = root.current;
    const first = (focus && page?.querySelector<HTMLElement>(`[data-nav="${focus}"]`)) || page?.querySelector<HTMLElement>(CONTROLS);
    const target = first ?? page?.querySelector<HTMLElement>("button");
    if (target && pointerLed()) focusQuietly(target);
    else target?.focus();
  }, [focus]);
  return (
    <div ref={root} className="endpanel__page">
      <header className="endpanel__head">
        {back && (
          <>
            <button type="button" className="endpanel__back" data-nav="back" aria-label={back.label} onClick={back.onBack}>
              <span className="icon icon--arrow-left" aria-hidden="true" />
              {back.text}
            </button>
            <span className="icon icon--chevron-right endpanel__crumb" aria-hidden="true" />
          </>
        )}
        <h2>{title}</h2>
        <Tooltip label={t("close")}>
          <button type="button" className="iconbtn" aria-label={closeLabel} onClick={onClose} {...close}>
            <span className="icon icon--x" aria-hidden="true" />
          </button>
        </Tooltip>
      </header>
      <div className="endpanel__body">{children}</div>
    </div>
  );
}
