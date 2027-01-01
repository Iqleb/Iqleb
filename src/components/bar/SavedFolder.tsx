import { useT } from "../../hooks/useI18n";
import { displayName } from "../../names";
import { cutPath } from "../../paths";
import { shownName } from "../../shownName";
import { CutText } from "../controls/CutText";

export function SavedFolder({ folder }: { folder: string }) {
  const t = useT();
  const shown = cutPath(folder);
  return (
    <CutText className="bar__path" dir="ltr" label={shownName(folder, t, false)} shortened={shown !== displayName(folder)}>
      {shown}
    </CutText>
  );
}
