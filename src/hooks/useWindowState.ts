import { getCurrentWindow, type Window } from "@tauri-apps/api/window";
import { useEffect, useState } from "react";

export function withWindow(act: (window: Window) => Promise<unknown>) {
  try {
    void act(getCurrentWindow()).catch(() => {});
  } catch {
    return;
  }
}

export function useMaximized(): boolean {
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    let live = true;
    let unlisten = () => {};
    const read = (window: Window) => window.isMaximized().then((value) => live && setMaximized(value === true));
    withWindow(read);
    withWindow((window) =>
      window
        .onResized(() => void read(window).catch(() => {}))
        .then((stop) => (live ? (unlisten = stop) : stop())),
    );
    return () => {
      live = false;
      unlisten();
    };
  }, []);

  return maximized;
}

export function useWindowTitle(title: string) {
  useEffect(() => withWindow((window) => window.setTitle(title)), [title]);
}
