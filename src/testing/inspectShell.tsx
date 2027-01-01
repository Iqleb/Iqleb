import type { ComponentProps, ReactNode } from "react";
import { AppShell } from "../components/AppShell";
import { I18nContext } from "../hooks/useI18n";
import { RemoveShownContext } from "../hooks/useStageActions";
import { makeTranslator, type Lang } from "../i18n";
import type { Phase } from "../state";
import { settingsControl } from "./settingsControl";

const noop = () => {};

export function InspectShell({
  phase,
  lang = "en",
  remove = noop,
  children,
  ...shell
}: {
  phase: Phase;
  lang?: Lang;
  remove?: () => void;
  children?: ReactNode;
} & Partial<ComponentProps<typeof AppShell>>) {
  return (
    <I18nContext.Provider value={makeTranslator(lang)}>
      <RemoveShownContext.Provider value={remove}>
        <AppShell phase={phase} dragging={false} settings={settingsControl()} onOpen={noop} onOpenFolder={noop} onNew={noop} {...shell}>
          {children}
        </AppShell>
      </RemoveShownContext.Provider>
    </I18nContext.Provider>
  );
}
