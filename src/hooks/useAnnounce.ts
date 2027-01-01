import { createContext, useCallback, useContext, useEffect, useRef, useState } from "react";

const AGAIN_MS = 100;

export const AnnounceContext = createContext<(text: string) => void>(() => {});

export function useLiveText(): [string, (text: string) => void] {
  const [shown, setShown] = useState("");
  const last = useRef("");
  const say = useCallback((text: string) => {
    const again = text !== "" && text === last.current;
    last.current = text;
    setShown(again ? "" : text);
    if (again) setTimeout(() => last.current === text && setShown(text), AGAIN_MS);
  }, []);
  return [shown, say];
}

export function useAnnounce(text: string) {
  const announce = useContext(AnnounceContext);
  useEffect(() => {
    announce(text);
    return () => announce("");
  }, [announce, text]);
}
