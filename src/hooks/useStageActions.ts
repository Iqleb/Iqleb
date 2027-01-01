import { createContext } from "react";

export const RemoveShownContext = createContext<(() => void) | null>(null);
