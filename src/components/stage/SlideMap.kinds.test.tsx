import { cleanup } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { LANGS, makeTranslator, type Lang } from "../../i18n";
import { inspection } from "../../testing/inspection";
import { deck } from "../../testing/stageFixtures";
import { captionItems, showPreview } from "../../testing/stagePreview";
import { familyOutline } from "../inspect/outlines";

afterEach(cleanup);

const engine = Object.values(
  import.meta.glob<string>(["../../../core/src/rich_content/model/presentation.rs", "../../../core/src/rich_content/pptx/inspection.rs"], { query: "?raw", import: "default", eager: true }),
).join("\n");
const declared = /pub enum UnsupportedKind \{([^}]*)\}/.exec(engine)![1].match(/\w+/g)!;
const nameOf = (variant: string) => new RegExp(`Self::${variant} => "([a-z0-9-]+)"`).exec(engine)![1];
const KINDS = declared.map(nameOf);
const WITHOUT_BOX = [...engine.matchAll(/tally\.unsupported\(UnsupportedKind::(\w+), number\)/g)].map(([, variant]) => nameOf(variant));
const BOXED = KINDS.filter((kind) => !WITHOUT_BOX.includes(kind));

const talk = (over: Parameters<typeof deck>[0]) => inspection({ format: "pptx", family: "presentation", presentation: deck({ hiddenSlides: [], ...over }) });
const oneKindEach = (kinds: string[]) => talk({ slides: kinds.length, unsupported: kinds.map((kind, index) => ({ kind, count: 1, slides: [index + 1] })) });
const cells = () => [...document.querySelectorAll<HTMLElement>(".slidemap__grid > li")];
const words = (cell: Element) => [...cell.querySelectorAll("small > span:not(.icon, .visually-hidden)")].map((word) => word.textContent!.trim());
const outline = (info: ReturnType<typeof talk>, lang: Lang = "en") => familyOutline("preview", info, { held: "list", target: "png" }, makeTranslator(lang))!.rows;

describe("what a slide holds, in words", () => {
  it("has a word for every kind the engine names", () => {
    showPreview(oneKindEach(KINDS));
    expect(cells().map(words)).toEqual(
      ["Chart", "SmartArt", "Object", "Media", "Ink", "3D model", "Picture", "Picture", "Other object", "Animation", "Transition"].map((word) => [word]),
    );
  });

  it.each(LANGS.map(({ code }) => code))("shows no engine name in %s, on the map or in the outline", (lang) => {
    const info = oneKindEach([...KINDS, "something-new"]);
    showPreview(info, { lang });
    const said = cells().map((cell) => words(cell).join());
    const unknown = said.at(-1);
    KINDS.forEach((kind, index) => {
      expect(said[index]).not.toBe("");
      expect(said[index]).not.toBe(kind);
      if (kind !== "other") expect(said[index], kind).not.toBe(unknown);
    });
    expect(unknown).toBe(said[KINDS.indexOf("other")]);
    expect(outline(info, lang).map((row) => row.note)).toEqual(said);
  });

  it("warns about the kinds a picture shows as a grey box, and about no other", () => {
    expect(WITHOUT_BOX).toEqual(["animation", "transition"]);
    const info = oneKindEach(KINDS);
    showPreview(info, { target: "png" });
    const kindsOf = (found: (index: number) => boolean) => KINDS.filter((_, index) => found(index));
    expect(kindsOf((index) => cells()[index].dataset.mark === "unsupported")).toEqual(BOXED);
    expect(kindsOf((index) => cells()[index].querySelector(".icon--warning[aria-hidden=true] + bdi") !== null)).toEqual(BOXED);
    expect(kindsOf((index) => outline(info)[index].warn === true)).toEqual(BOXED);
  });

  it("promises no grey box and draws no warning for a deck that only has animations and transitions", () => {
    showPreview(oneKindEach(WITHOUT_BOX), { target: "png" });
    const warnings = document.querySelectorAll(".slidemap :is(.icon, [data-mark], .visually-hidden)").length;
    expect({ warnings, caption: captionItems().length }).toEqual({ warnings: 0, caption: 1 });
  });

  it("gives each word its own line, a repeated one once and Hidden last", () => {
    const kinds = ["chart", "smartart", "metafile", "picture-format", "transition"];
    const info = talk({ slides: 1, hiddenSlides: [1], unsupported: kinds.map((kind) => ({ kind, count: 1, slides: [1] })) });
    showPreview(info);
    expect(words(cells()[0])).toEqual(["Chart", "SmartArt", "Picture", "Transition", "Hidden"]);
    expect(outline(info)[0].note).toBe("Chart, SmartArt, Picture, Transition, Hidden");
  });
});
