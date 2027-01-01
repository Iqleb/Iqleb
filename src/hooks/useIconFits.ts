import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { pathFormat, targetsFor } from "../formats";
import { COMMAND_ICON_FITS, type IconFit } from "../ipc.generated";

type IconFits = ReadonlyMap<string, IconFit | null>;

const NO_FITS: IconFits = new Map();

export function useIconFits(paths: readonly string[]): IconFits {
  const [fits, setFits] = useState<IconFits>(NO_FITS);
  const key = JSON.stringify(paths);
  useEffect(() => {
    const pictures = (JSON.parse(key) as string[]).filter((path) => {
      const format = pathFormat(path);
      return format !== undefined && targetsFor(format).includes("ico");
    });
    if (pictures.length === 0) {
      setFits(NO_FITS);
      return;
    }
    let live = true;
    invoke<(IconFit | null)[]>(COMMAND_ICON_FITS, { paths: pictures })
      .then((found) => {
        if (live && Array.isArray(found)) setFits(new Map(pictures.map((path, i) => [path, found[i] ?? null])));
      })
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [key]);
  return fits;
}
