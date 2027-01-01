import { cleanup } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { makeTranslator, type Lang } from "../../i18n";
import type { VideoStreamInspection } from "../../ipc.generated";
import { inspection } from "../../testing/inspection";
import { FAMILY_FIXTURES, movie, sound } from "../../testing/stageFixtures";
import { showPreview } from "../../testing/stagePreview";

afterEach(cleanup);

const t = makeTranslator("ar");
const codecCell = (codec: string, bitDepth: number | null) => {
  showPreview(inspection({ format: "flac", family: "audio", audio: sound({ codec, bitDepth }) }), { lang: "ar" });
  return document.querySelector("tbody tr")!.children[2];
};

const streamCells = (over: Partial<VideoStreamInspection>, lang: Lang) => {
  const video = movie({ streams: [{ ...movie().streams[1], ...over }] });
  showPreview(inspection({ format: "mkv", family: "video", video }), { lang });
  const cells = [...document.querySelector("tbody tr")!.children].map((cell) => cell.textContent);
  cleanup();
  return { codec: cells[2], language: cells[4] };
};

describe("a stream's codec and language", () => {
  it.each([
    ["S_TEXT/UTF8", "SubRip"],
    ["S_TEXT/ASS", "ASS"],
    ["S_TEXT/WEBVTT", "WebVTT"],
    ["S_HDMV/PGS", "PGS"],
    ["S_VOBSUB", "VobSub"],
    ["A_DTS", "DTS"],
    ["A_TRUEHD", "Dolby TrueHD"],
    ["A_PCM/INT/LIT", "PCM"],
    ["X_LATER", "X_LATER"],
  ])("names the codec %s as %s", (codec, name) => {
    expect(streamCells({ codec }, "en").codec).toBe(name);
  });

  it.each([
    ["en", "Unreadable", "ASS (compressed or encrypted)", "English"],
    ["ar", "غير مقروء", "\u2068ASS\u2069 (مضغوط أو مشفّر)", "الإنجليزية"],
    ["es", "Ilegible", "ASS (comprimido o cifrado)", "Inglés"],
    ["fr", "Illisible", "ASS (compressé ou chiffré)", "Anglais"],
  ] as const)("says in %s what can't be read or is locked, and names the language", (lang, unreadable, locked, language) => {
    expect(streamCells({ codec: "unreadable" }, lang).codec).toBe(unreadable);
    expect(streamCells({ codec: "S_TEXT/ASS (compressed or encrypted)" }, lang).codec).toBe(locked);
    expect(streamCells({ language: "eng" }, lang).language).toBe(language);
  });

  it.each([
    ["en", "Private data", "Text subtitles", "Interactive graphics", "Stream type 0x05", "MPEG-4 object 0x6D", "avc1 (its settings change on the way)"],
    ["ar", "بيانات خاصة", "ترجمة نصية", "رسومات تفاعلية", "مسار من النوع \u20680x05\u2069", "كائن MPEG-4 \u20680x6D\u2069", "\u2068avc1\u2069 (تتغيّر إعداداته في الأثناء)"],
    ["es", "Datos privados", "Subtítulos de texto", "Gráficos interactivos", "Pista de tipo 0x05", "Objeto MPEG-4 0x6D", "avc1 (su configuración cambia a mitad)"],
    ["fr", "Données privées", "Sous-titres texte", "Graphismes interactifs", "Piste de type 0x05", "Objet MPEG-4 0x6D", "avc1 (ses réglages changent en cours de route)"],
  ] as const)("says in %s what a stream holds that has no codec name", (lang, ...names) => {
    const codecs = ["private data", "text subtitles", "interactive graphics", "stream type 0x05", "MPEG-4 object 0x6D", "avc1 with several sample descriptions"];
    expect(codecs.map((codec) => streamCells({ codec }, lang).codec)).toEqual(names);
  });

  it.each(["qaa", "not a code", ""])("keeps a language code nobody can name as the file has it (%j)", (language) => {
    expect(streamCells({ language }, "fr").language).toBe(language);
  });
});

describe("the codec of a stream in Arabic", () => {
  it.each(["FLAC", "Codec (0x1F)"])("lets %s with a bit depth follow the direction of the page", (codec) => {
    const cell = codecCell(codec, 16);
    expect(cell.textContent).toBe(t("codecWithDepth", { codec, bits: 16 }));
    expect(cell.querySelector("bdi, [dir]")).toBeNull();
  });

  it.each(["MP3", "Codec (0x1F)"])("draws %s without a bit depth left to right", (codec) => {
    expect(codecCell(codec, null).querySelector("[dir=ltr]")?.textContent).toBe(codec);
  });

  it("draws the codecs of a video file left to right", () => {
    showPreview(FAMILY_FIXTURES.video, { lang: "ar" });
    const cells = [...document.querySelectorAll("tbody tr")].map((row) => row.children[2]);
    expect(cells.map((cell) => cell.querySelector("[dir=ltr]")?.textContent)).toEqual(["h264", "aac", "aac"]);
  });
});
