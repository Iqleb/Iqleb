import { MIXED } from "./components/plan/model";
import { isImageTarget } from "./formats";
import type { TKey } from "./i18n";
import type { CheckLevel } from "./ipc.generated";

type CheckCover = { claim: TKey; rows: [TKey, TKey][]; unchecked: TKey };

const TABLE_ROWS: [TKey, TKey][] = [
  ["checkOpens", "checkOpensAfter"],
  ["checkRowCount", "checkRowCountDetail"],
  ["checkColumnCount", "checkColumnCountDetail"],
];

const IMAGE_ROWS: [TKey, TKey][] = [
  ["checkOpens", "checkOpensBefore"],
  ["checkImageSize", "checkImageSizeDetail"],
];

export function checkCover(level: CheckLevel | null | undefined, to: string): CheckCover | null {
  if (!level) return null;
  if (level === "counts") return { claim: "claimCounts", rows: TABLE_ROWS, unchecked: "uncheckedValues" };
  if (level === "values") {
    return { claim: "claimValues", rows: [...TABLE_ROWS, ["checkValues", "checkValuesDetail"]], unchecked: "uncheckedDisplay" };
  }
  if (level === "sample-exact") {
    return {
      claim: "claimPixels",
      rows: [...IMAGE_ROWS, ["checkPixels", "checkPixelsDetail"], ["checkProfile", "checkProfileDetail"]],
      unchecked: "uncheckedMetadata",
    };
  }
  if (to === MIXED) return null;
  if (isImageTarget(to)) return { claim: "claimSize", rows: IMAGE_ROWS, unchecked: "uncheckedPixels" };
  if (to === "markdown") {
    return {
      claim: "claimMarkdown",
      rows: [
        ["checkOpens", "checkOpensBefore"],
        ["checkBlocks", "checkBlocksDetail"],
        ["checkTableShape", "checkTableShapeDetail"],
      ],
      unchecked: "uncheckedRendering",
    };
  }
  return {
    claim: "claimDocument",
    rows: [
      ["checkOpens", "checkOpensDocument"],
      ["checkTextOrder", "checkTextOrderDetail"],
      ["checkCounts", "checkCountsDetail"],
    ],
    unchecked: "uncheckedLayout",
  };
}
