import { makeTranslator } from "../i18n";
import { DEFAULT_PDF_OPTIONS } from "../state";

export const CONVERSION_ARGS = {
  t: makeTranslator("en"),
  codec: "snappy" as const,
  zstdLevel: "3",
  rowGroupSize: "",
  image: { quality: 90, lossless: false, stripMetadata: false },
  pdf: DEFAULT_PDF_OPTIONS,
};
