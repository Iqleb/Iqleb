import { OPENED_EXTENSIONS, knownUnsupported } from "./formats";
import type { AppError, PlannedFile } from "./ipc.generated";
import { appInfo } from "./platform";
import { baseName } from "./state";

export type Offer = { extension?: string };

const UNSUPPORTED_KINDS = ["unsupported-compressed-input", "unsupported-parquet-column", "unsupported-arrow-column"];
const UNSUPPORTED_CODES = ["unsupported-feature", "unsupported-content", "unsupported-encoding"];
const UNSUPPORTED_TAGS = [
  "orc-codec-unsupported",
  "parquet-codec-unsupported",
  "parquet-encoding-unsupported",
  "input-variant-unsupported",
  "jpeg-variant-unsupported",
  "bmp-variant-unsupported",
  "tiff-page-unsupported",
];

export function updatePageUrl(): string | undefined {
  const info = appInfo();
  return info?.installKind === "microsoft-store" ? undefined : info?.updatePageUrl;
}

function offeredExtension(path: string): string | undefined {
  const name = baseName(path);
  const dot = name.lastIndexOf(".");
  const extension = dot > 0 ? name.slice(dot + 1).toLowerCase() : "";
  return /^(?=.*[a-z])[a-z0-9]{1,16}$/.test(extension) && !OPENED_EXTENSIONS.includes(extension) ? extension : undefined;
}

export function unsupportedOffer(path: string): Offer | null {
  const extension = offeredExtension(path);
  const known = knownUnsupported(path);
  if (!known) return { extension };
  const addable = !known.addon && (known.reason === "no-specification" || known.reason === "no-qualifying-engine");
  return addable && extension ? { extension } : null;
}

export function errorOffer({ kind, fields = {} }: AppError): Offer | null {
  if (kind === "unsupported-input") return unsupportedOffer(fields.path ?? fields.name ?? "");
  const unsupported =
    UNSUPPORTED_KINDS.includes(kind) ||
    (kind === "document-refused" && UNSUPPORTED_CODES.includes(fields.code)) ||
    (kind === "video-refused" && fields.refusal === "video-container-unsupported") ||
    UNSUPPORTED_TAGS.includes(fields.detailTag);
  return unsupported ? {} : null;
}

export function planOffer(files: readonly PlannedFile[]): Offer | null {
  const extensions = new Set(
    files.flatMap((file) => {
      if (file.skip?.kind !== "unsupported" && file.skip?.kind !== "unknown-extension") return [];
      return unsupportedOffer(file.path)?.extension ?? [];
    }),
  );
  if (extensions.size === 0) return null;
  return extensions.size === 1 ? { extension: [...extensions][0] } : {};
}
