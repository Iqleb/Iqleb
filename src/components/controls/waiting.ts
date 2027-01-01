import type { MouseEventHandler } from "react";

export const unlessWaiting = (waitFor: string | undefined, run: MouseEventHandler<HTMLButtonElement>) =>
  waitFor === undefined ? { onClick: run } : { "aria-disabled": true, "aria-description": waitFor };
