import type { ReactNode } from "react";
import { useCut } from "../../hooks/useCut";
import { Tooltip } from "./Tooltip";

export function CutText({
  label,
  shortened = false,
  children,
  ...box
}: {
  label: string;
  shortened?: boolean;
  className: string;
  dir?: "ltr";
  children: ReactNode;
}) {
  const [text, clipped] = useCut<HTMLSpanElement>();
  const cut = clipped || shortened;
  return (
    <Tooltip label={label} disabled={!cut}>
      <span {...box} ref={text} tabIndex={cut ? 0 : undefined}>
        {children}
      </span>
    </Tooltip>
  );
}
