import { useT } from "../../hooks/useI18n";
import type { Message } from "../../messages";
import { NoticeList } from "../bar/NoticeList";

export function ChangesTab({
  messages,
  done,
  act,
}: {
  messages: readonly Message[];
  done: boolean;
  act: (run: () => void) => void;
}) {
  const t = useT();
  if (messages.length === 0) return <p className="inspect__note">{t(done ? "inspectNoChanges" : "inspectNothingToNote")}</p>;
  return <NoticeList notices={messages} act={act} />;
}
