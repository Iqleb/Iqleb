import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useRef, useState } from "react";
import {
  COMMAND_CLEAR_HISTORY,
  COMMAND_LOAD_HISTORY,
  COMMAND_REMOVE_HISTORY_ENTRIES,
  EVENT_HISTORY_CHANGED,
  type HistoryEntry,
} from "../ipc.generated";

const START_WAIT_MS = 500;

export function useHistory(onError: (e: unknown) => void) {
  const [entries, setEntries] = useState<HistoryEntry[]>([]);
  const [loaded, setLoaded] = useState(false);
  const [loadFailed, setLoadFailed] = useState(false);
  const onErrorRef = useRef(onError);
  onErrorRef.current = onError;
  const reload = useRef(() => {});

  useEffect(() => {
    let live = true;
    let generation = 0;
    const late = window.setTimeout(() => setLoaded(true), START_WAIT_MS);
    const load = () => {
      const mine = ++generation;
      void Promise.resolve()
        .then(() => invoke<HistoryEntry[]>(COMMAND_LOAD_HISTORY))
        .then(
          (stored) => {
            if (!live || mine !== generation) return;
            window.clearTimeout(late);
            setLoaded(true);
            setLoadFailed(false);
            if (Array.isArray(stored)) setEntries(stored);
          },
          (e) => {
            if (!live || mine !== generation) return;
            window.clearTimeout(late);
            setLoaded(true);
            setLoadFailed(true);
            onErrorRef.current(e);
          },
        );
    };
    reload.current = load;
    load();
    const unlisten = Promise.resolve()
      .then(() => listen(EVENT_HISTORY_CHANGED, load))
      .catch(() => undefined);
    return () => {
      live = false;
      window.clearTimeout(late);
      void unlisten.then((stop) => stop?.());
    };
  }, []);

  const clear = useCallback(
    () =>
      Promise.resolve()
        .then(() => invoke<boolean>(COMMAND_CLEAR_HISTORY))
        .catch((e) => {
          onError(e);
          return null;
        }),
    [onError],
  );

  const remove = useCallback(
    (ids: readonly string[]) => {
      setEntries((current) => current.filter((entry) => !ids.includes(entry.id)));
      void Promise.resolve()
        .then(() => invoke<boolean>(COMMAND_REMOVE_HISTORY_ENTRIES, { ids }))
        .then(
          (removed) => {
            if (removed !== true) reload.current();
          },
          (e) => {
            reload.current();
            onError(e);
          },
        );
    },
    [onError],
  );

  return { entries, loaded, loadFailed, clear, remove };
}
