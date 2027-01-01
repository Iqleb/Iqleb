import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";
import { useT } from "../../hooks/useI18n";
import { COMMAND_IMAGE_THUMBNAIL } from "../../ipc.generated";
import { createRequestQueue } from "../../requestQueue";
import { shownName } from "../../shownName";

const THUMBNAIL_CONCURRENCY = 4;
const enqueueThumbnail = createRequestQueue(THUMBNAIL_CONCURRENCY);

export function ImageThumbnail({
  path,
  className,
  frame,
  label,
  silent,
  onShown,
}: {
  path: string;
  className?: string;
  frame?: number;
  label?: string;
  silent?: boolean;
  onShown?: () => void;
}) {
  const t = useT();
  const canvas = useRef<HTMLCanvasElement>(null);
  const hasBitmap = useRef(false);
  const currentKey = `${path}\0${frame ?? ""}`;
  const [loaded, setLoaded] = useState<{ key: string; status: "loading" | "shown" | "failed" }>({
    key: currentKey,
    status: "loading",
  });
  const status = loaded.key === currentKey ? loaded.status : "loading";
  const shown = useRef(onShown);
  shown.current = onShown;

  useEffect(() => {
    let live = true;
    const targetCanvas = canvas.current;
    if (hasBitmap.current && targetCanvas) {
      targetCanvas.getContext("2d")?.clearRect?.(0, 0, targetCanvas.width, targetCanvas.height);
      hasBitmap.current = false;
    }
    setLoaded({ key: currentKey, status: "loading" });
    const request = enqueueThumbnail(() => invoke<ArrayBuffer>(COMMAND_IMAGE_THUMBNAIL, frame === undefined ? { path } : { path, frame }));
    request.result
      .then((bytes) => createImageBitmap(new Blob([bytes], { type: "image/png" })))
      .then((bitmap) => {
        const target = canvas.current;
        if (live && target) {
          target.width = bitmap.width;
          target.height = bitmap.height;
          target.getContext("2d")?.drawImage(bitmap, 0, 0);
          hasBitmap.current = true;
          setLoaded({ key: currentKey, status: "shown" });
          shown.current?.();
        }
        bitmap.close();
      })
      .catch(() => live && setLoaded({ key: currentKey, status: "failed" }));
    return () => {
      live = false;
      request.cancel();
    };
  }, [path, frame, currentKey]);

  return (
    <section className={className}>
      <canvas ref={canvas} role="img" aria-label={label ?? t("imagePreview", { name: shownName(path, t) })} hidden={status !== "shown"} />
      {status === "failed" && !silent && <p className="muted">{t("imagePreviewFailed")}</p>}
    </section>
  );
}
