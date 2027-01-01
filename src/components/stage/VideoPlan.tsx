import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { useT } from "../../hooks/useI18n";
import { COMMAND_PLAN_VIDEO, type AppError, type AudioArgs, type VideoPlan as VideoPlanValue } from "../../ipc.generated";
import { errorSentence, toAppError } from "../../i18n";
import { PLAN_ID, type VideoSelection } from "../../video";

export function VideoPlan(props: {
  path: string;
  target: string;
  selection: VideoSelection;
  audio?: AudioArgs;
  stripMetadata: boolean;
  onPlan: (plan: VideoPlanValue | null) => void;
}) {
  const t = useT();
  const { path, target, selection, audio, stripMetadata, onPlan } = props;
  const [checking, setChecking] = useState(true);
  const [failed, setFailed] = useState<AppError | null>(null);
  const { videoStream, audioStream } = selection;

  useEffect(() => {
    let current = true;
    setChecking(true);
    setFailed(null);
    onPlan(null);
    invoke<VideoPlanValue>(COMMAND_PLAN_VIDEO, {
      input: path,
      to: target,
      video: { videoStream, audioStream },
      audio,
      stripMetadata,
    })
      .then((next) => {
        if (!current) return;
        setChecking(false);
        onPlan(next);
      })
      .catch((e) => {
        if (current) setFailed(toAppError(e));
      });
    return () => {
      current = false;
    };
  }, [path, target, videoStream, audioStream, audio, stripMetadata, onPlan]);

  return (
    <div id={PLAN_ID} role="status" aria-live="polite">
      {checking && !audio && failed === null && <p className="muted">{t("videoPlanChecking")}</p>}
      {failed !== null && <p className="muted">{errorSentence(t, failed)}</p>}
    </div>
  );
}
