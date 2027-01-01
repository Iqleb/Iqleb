import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { COMMAND_FINDER_MENU_STATUS, COMMAND_SET_FINDER_MENU, type FinderMenu } from "../ipc.generated";
import { platform } from "../platform";

export type ShownFinderMenu = FinderMenu & { pending?: boolean };

export function useFinderMenu() {
  const [menu, setMenu] = useState<ShownFinderMenu | null>(null);
  const read = useCallback(() => invoke<FinderMenu>(COMMAND_FINDER_MENU_STATUS).then(setMenu, () => {}), []);
  useEffect(() => {
    if (platform() === "macos") void read();
  }, [read]);
  const setFinderMenu = useCallback(
    async (enabled: boolean) => {
      setMenu((current) => current && { ...current, enabled, pending: true });
      try {
        setMenu(await invoke<FinderMenu>(COMMAND_SET_FINDER_MENU, { enabled }));
      } catch (failure) {
        await read();
        throw failure;
      }
    },
    [read],
  );
  return { finderMenu: menu?.state === "unavailable" ? null : menu, setFinderMenu };
}
