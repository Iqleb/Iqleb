import { createContext } from "react";

type BetaNoticeState = {
  seen: readonly string[];
  markSeen: (routes: string[]) => void;
};

export const BetaNoticeContext = createContext<BetaNoticeState>({ seen: [], markSeen: () => {} });
