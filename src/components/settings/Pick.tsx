import type { ReactNode } from "react";

export function Pick({ children }: { children: ReactNode }) {
  return (
    <span className="pick">
      {children}
      <span className="icon icon--chevron-down" aria-hidden="true" />
    </span>
  );
}
