import { createContext, useContext, type ReactNode } from "react";

export const PanelHandle = createContext<ReactNode>(null);

export function EndPanel({
  label,
  children,
  host,
}: {
  label: string;
  children?: ReactNode;
  host?: (aside: HTMLElement | null) => void;
}) {
  const handle = useContext(PanelHandle);
  return (
    <aside ref={host} className="endpanel" aria-label={label} data-region="panel" data-dismissable="" data-panel="">
      {handle}
      {children}
    </aside>
  );
}
