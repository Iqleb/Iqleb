import { IMAGE_QUALITY_DEFAULT, PICTURE_KEEPING_TARGETS, ROW_GROUP_SIZE_DEFAULT, holdsVideoTags, isImageTarget, usesQuality } from "./formats";
import type {
  AudioArgs,
  ConvertExtras,
  DelimitedOutputArgs,
  DialectArgs,
  ImageArgs,
  MirrorArgs,
  PdfArgs,
  PlanItem,
  PlanMode,
  PlannedOutput,
  VideoArgs,
} from "./ipc.generated";
import { folderOf } from "./paths";
import type { Platform } from "./platform";
import { SETTINGS, type SettingId } from "./settingsRegistry";
import { CAPTION_FORMATS, DIALECT_FORMATS, HTML_TABLES } from "./state";

type ConvertCommand =
  | "convert_file"
  | "convert_sheets"
  | "convert_frames"
  | "convert_slides"
  | "convert_members"
  | "convert_combined_pdf"
  | "convert_plan";

export type ConvertArgs = {
  input?: string;
  inputs?: readonly string[];
  items?: readonly PlanItem[];
  to?: string;
  codec?: string;
  rowGroupSize?: number;
  sheet?: string;
  dialect?: DialectArgs;
  image?: ImageArgs;
  pdf?: PdfArgs;
  audio?: AudioArgs;
  video?: VideoArgs;
  delimited?: DelimitedOutputArgs;
  extras?: ConvertExtras;
  keepPartial?: boolean;
  mirror?: MirrorArgs;
};

export type ConvertRequest = { command: ConvertCommand; args: ConvertArgs; formats: readonly string[] };

const MODES: Record<ConvertCommand, PlanMode> = {
  convert_file: "files",
  convert_sheets: "sheets",
  convert_frames: "frames",
  convert_slides: "slides",
  convert_members: "members",
  convert_combined_pdf: "combined",
  convert_plan: "files",
};

export const requestMode = (request: ConvertRequest): PlanMode => MODES[request.command];

export function requestInputs({ args }: ConvertRequest): string[] {
  if (args.input !== undefined) return [args.input];
  return [...(args.inputs ?? args.items?.map((item) => item.input) ?? [])];
}

export function requestTarget({ command, args }: ConvertRequest): string | null {
  if (command === "convert_combined_pdf") return "pdf";
  if (args.to !== undefined) return args.to;
  const targets = new Set(args.items?.map((item) => item.to));
  return targets.size === 1 ? [...targets][0] : null;
}

const TEXT_TABLES = [...DIALECT_FORMATS, "fwf"];

const option = (flag: string, value: string | number): string[] => {
  const text = String(value);
  return text.startsWith("-") ? [`${flag}=${text}`] : [flag, text];
};

const when = (on: unknown, ...args: string[]): string[] => (on ? args : []);

function destination(request: ConvertRequest, planned: readonly PlannedOutput[]): { saveTo: string[]; ifExists: string[] } | null {
  const { args } = request;
  const replace = args.extras?.saving?.onExisting === "replace";
  if (planned.length === 0) return null;
  if (request.command === "convert_combined_pdf" || (planned.length === 1 && request.command === "convert_file")) {
    const [output] = planned;
    const combine = request.command === "convert_combined_pdf" ? ["--combine"] : [];
    return { saveTo: [...combine, "-o", output.path], ifExists: when(output.replaces, "--overwrite") };
  }
  if (planned.some((output) => output.renamed) || (args.mirror && (!replace || args.extras?.saving?.keep?.length))) return null;
  const folder = args.extras?.saving?.folder ?? (request.formats.includes(HTML_TABLES) ? folderOf(planned[0].path) : undefined);
  const root = args.mirror && folder ? option("--source-root", args.mirror.root) : [];
  return { saveTo: folder ? [...option("--output-dir", folder), ...root] : [], ifExists: when(replace, "--overwrite") };
}

export function commandArgs(request: ConvertRequest | null, planned: readonly PlannedOutput[] | null): string[] | null {
  if (request === null || planned === null || request.command === "convert_members" || request.args.sheet === "all") return null;
  const target = requestTarget(request);
  const inputs = requestInputs(request);
  const place = destination(request, planned);
  if (target === null || inputs.length === 0 || place === null) return null;
  const { command, args } = request;
  const pdf = target === "pdf" ? args.pdf : undefined;
  const dialect = args.dialect;
  const { encoding, ...layout } = dialect ?? {};
  const onlySome = (formats: readonly string[]) => {
    const count = request.formats.filter((format) => formats.includes(format)).length;
    return count > 0 && count < request.formats.length;
  };
  if (Object.values(layout).some(Boolean) && onlySome(TEXT_TABLES)) return null;
  if (encoding && onlySome([...TEXT_TABLES, ...CAPTION_FORMATS])) return null;
  const text = request.formats.length > 0 && request.formats.every((format) => TEXT_TABLES.includes(format));
  const table = text ? dialect : undefined;
  const image = args.image;
  const audio = args.audio;
  const extras = args.extras;
  const parquet = target === "parquet";
  const flags: Record<SettingId, string[]> = {
    separator: table?.delimiter ? option("--delimiter", table.delimiter) : [],
    encoding: dialect?.encoding ? option("--input-encoding", dialect.encoding) : [],
    firstLine: when(table?.noHeader, "--no-header"),
    quote: table?.quote ? option("--quote", table.quote) : [],
    escape: table?.escape ? option("--escape", table.escape) : [],
    comment: table?.comment ? option("--comment", table.comment) : [],
    fixedWidths: table?.fixedWidths ? option("--fixed-widths", table.fixedWidths) : [],
    columnTypes: text
      ? [
          ...when(dialect?.allStrings, "--all-strings"),
          ...(extras?.columnTypes ?? []).flatMap((column) => option("--column-type", `${column.name}=${column.readAs}`)),
        ]
      : [],
    htmlTables: when(request.formats.includes(HTML_TABLES), "--from", "html-tables"),
    sheet:
      command === "convert_sheets" || pdf?.allSheets ? ["--sheet", "all"] : args.sheet !== undefined ? option("--sheet", args.sheet) : [],
    parts: command === "convert_frames" || command === "convert_slides" || pdf?.allFrames ? ["--page", "all"] : [],
    videoStream: args.video?.videoStream != null ? option("--video-stream", args.video.videoStream) : [],
    audioStream: args.video?.audioStream != null ? option("--audio-stream", args.video.audioStream) : [],
    pageSize: pdf?.pageSize && pdf.pageSize !== "original" ? option("--page-size", pdf.pageSize) : [],
    margin: pdf?.marginMm ? option("--margin", pdf.marginMm) : [],
    orientation: pdf?.orientation && pdf.orientation !== "auto" ? option("--orientation", pdf.orientation) : [],
    repeatHeader: when(pdf?.repeatHeader === false, "--no-repeat-header"),
    pdfSheets: when(command === "convert_sheets" && target === "pdf", "--split-sheets"),
    codec: parquet && args.codec && args.codec !== "snappy" ? option("--codec", args.codec) : [],
    zstdLevel: [],
    rowGroupSize:
      parquet && args.rowGroupSize !== undefined && args.rowGroupSize !== ROW_GROUP_SIZE_DEFAULT
        ? option("--row-group-size", args.rowGroupSize)
        : [],
    split: extras?.split === undefined ? [] : extras.split.by === "rows" ? ["--split-rows"] : option("--split-by", extras.split.column),
    outputDelimiter: args.delimited?.delimiter ? option("--output-delimiter", args.delimited.delimiter) : [],
    outputHeader: when(args.delimited?.header === false, "--output-no-header"),
    lineEnding: args.delimited?.lineEnding ? option("--line-ending", args.delimited.lineEnding) : [],
    quality:
      image && usesQuality(target) && image.quality !== null && image.quality !== IMAGE_QUALITY_DEFAULT
        ? option("--quality", image.quality)
        : [],
    pngPreset: target === "png" && image?.pngPreset ? option("--png-preset", image.pngPreset) : [],
    stripMetadata: when(image?.stripMetadata && (request.formats.some(holdsVideoTags) || PICTURE_KEEPING_TARGETS.includes(target)), "--strip-metadata"),
    slideDpi: extras?.slideDpi !== undefined ? option("--dpi", extras.slideDpi) : [],
    svgSize: image?.svgSize ? option("--svg-size", image.svgSize) : [],
    archiveLevel: extras?.archiveLevel !== undefined ? option("--archive-level", extras.archiveLevel) : [],
    audioQuality: audio?.quality ? option("--audio-quality", audio.quality) : [],
    sampleRate: audio?.sampleRate != null ? option("--sample-rate", audio.sampleRate) : [],
    channels: audio?.channels != null ? option("--channels", audio.channels) : [],
    flacLevel: audio?.flacLevel != null ? option("--flac-level", audio.flacLevel) : [],
    auEncoding: audio?.auEncoding && audio.auEncoding !== "pcm" ? option("--au-encoding", audio.auEncoding) : [],
    saveTo: place.saveTo,
    ifExists: place.ifExists,
    keepPartial: when(command === "convert_slides" && args.keepPartial, "--keep-partial"),
    lossless: when(image && isImageTarget(target) && image.lossless, "--lossless"),
    failOnLoss: when(extras?.failOnLoss, "--fail-on-loss"),
    verification: extras?.verification ? [`--verify=${extras.verification}`] : [],
  };
  return ["iqleb", "convert", ...inputs, "--to", target, ...SETTINGS.flatMap((row) => flags[row.id])];
}

const POSIX_BARE = /^[A-Za-z0-9_@%+=:,./-]+$/;
const WINDOWS_BARE = /^[A-Za-z0-9_+=:./\\-]+$/;
const WINDOWS_OPTION = /^--?[a-z][a-z0-9-]*(=[a-z0-9]+)?$/;
const SHELL_SPECIAL = /[$`"%^!“”„]/;
const POWERSHELL_SINGLE_QUOTE = /['‘’‚‛]/g;

export function quoteArg(arg: string, platform: Platform): string {
  if (platform !== "windows") return POSIX_BARE.test(arg) ? arg : `'${arg.replaceAll("'", "'\\''")}'`;
  if (WINDOWS_BARE.test(arg) && (!arg.startsWith("-") || WINDOWS_OPTION.test(arg))) return arg;
  return SHELL_SPECIAL.test(arg) ? `'${arg.replace(POWERSHELL_SINGLE_QUOTE, "$&$&")}'` : `"${arg}"`;
}

export function commandText(args: readonly string[], platform: Platform): string {
  return args.map((arg) => quoteArg(arg, platform)).join(" ");
}
