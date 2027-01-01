import type { Translator } from "./i18n";
import type { PathKind } from "./ipc.generated";
import { shownName } from "./shownName";

export function dragHeading(paths: string[], t: Translator, kind: PathKind | null = null): string {
  if (paths.length === 0) return t("dragOpen");
  if (paths.length > 1) return t("dragOpenMany", { count: paths.length });
  const name = shownName(paths[0], t);
  return kind === "folder" ? t("dragOpenFolder", { name }) : t("dragOpenOne", { name });
}

export function askDragKind(
  ask: (paths: string[]) => Promise<(PathKind | null)[]>,
  answer: (paths: string[], kind: PathKind | null) => void,
): (paths: string[]) => void {
  let latest: string[] = [];
  return (paths) => {
    latest = paths;
    if (paths.length !== 1) return;
    ask(paths).then(
      (kinds) => {
        if (latest === paths) answer(paths, kinds[0] ?? null);
      },
      () => undefined,
    );
  };
}
