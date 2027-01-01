import { useContext, useEffect, useRef } from "react";
import { AnnounceContext } from "../../hooks/useAnnounce";
import { useT } from "../../hooks/useI18n";
import { displayName } from "../../names";

const NEXT_FOCUS = [".filehead__more", '[data-focus="start"]', '[data-focus="progress"]'];

export function RemovedNotice({ removed }: { removed: { name: string } | null }) {
  const announce = useContext(AnnounceContext);
  const translate = useT();
  const t = useRef(translate);
  t.current = translate;
  useEffect(() => {
    if (removed === null) return;
    announce(t.current("removedFromList", { name: displayName(removed.name) }));
    NEXT_FOCUS.map((selector) => document.querySelector<HTMLElement>(selector)).find(Boolean)?.focus();
  }, [announce, removed]);
  return null;
}
