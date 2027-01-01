import { cleanup } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { MODEL_TARGET_KEEPS } from "../../formats.generated";
import { makeTranslator, type TKey } from "../../i18n";
import { inspection } from "../../testing/inspection";
import { mesh } from "../../testing/stageFixtures";
import { captionItems, factPairs, showPreview } from "../../testing/stagePreview";

afterEach(cleanup);

const t = makeTranslator("en");
const obj = (over: Parameters<typeof mesh>[0] = {}) => inspection({ format: "obj", family: "model", model: mesh(over) });
const FEATURES: [keyof (typeof MODEL_TARGET_KEEPS)[string], TKey][] = [
  ["normals", "modelNormals"],
  ["groups", "modelGroups"],
  ["materials", "modelMaterials"],
];
const listed = (target: string, keep: boolean) =>
  new Intl.ListFormat("en-GB", { style: "long", type: "conjunction" }).format(
    FEATURES.filter(([feature]) => MODEL_TARGET_KEEPS[target][feature] === keep).map(([, key], at) => (at === 0 ? t(key) : t(key).toLowerCase())),
  );
const row = (label: string) => factPairs().find(([name]) => name === label)?.[1];

describe("3D model facts", () => {
  it("states the counts and the caption", () => {
    showPreview(obj(), { target: "stl", name: "part.obj" });
    expect(factPairs().slice(0, 4)).toEqual([
      ["Triangles", "212,440"],
      ["Vertices", "106,300"],
      ["Groups", "3"],
      ["Materials", "2"],
    ]);
    expect(document.querySelector(".kvfacts")!.getAttribute("aria-label")).toBe("Facts about part.obj");
    expect(captionItems()).toEqual(["No picture: Iqleb doesn’t draw 3D models"]);
  });

  it("lists normals, groups and materials under Left out for a target that keeps none of them", () => {
    expect(FEATURES.every(([feature]) => !MODEL_TARGET_KEEPS.stl[feature])).toBe(true);
    showPreview(obj(), { target: "stl" });
    expect(row("Left out")).toBe("Vertex normals, groups and materials");
    expect(row("Kept")).toBeUndefined();
  });

  it("keeps the capital letters of German nouns in the list", () => {
    const german = makeTranslator("de");
    showPreview(obj(), { target: "stl", lang: "de" });
    const names = FEATURES.map(([, key]) => german(key));
    expect(row(german("factLeftOut"))).toBe(`${names[0]}, ${names[1]} und ${names[2]}`);
  });

  it("lists nothing under Left out for a target that keeps all three", () => {
    expect(FEATURES.every(([feature]) => MODEL_TARGET_KEEPS.obj[feature])).toBe(true);
    showPreview(obj(), { target: "obj" });
    expect(row("Left out")).toBeUndefined();
    expect(row("Kept")).toBe(listed("obj", true));
  });

  it("splits the features by every target's row of the table", () => {
    for (const target of Object.keys(MODEL_TARGET_KEEPS)) {
      showPreview(obj(), { target });
      expect(row("Kept") ?? "", target).toBe(listed(target, true));
      expect(row("Left out") ?? "", target).toBe(listed(target, false));
      cleanup();
    }
  });

  it("says polygons become triangles only when the reader split some", () => {
    showPreview(obj(), { target: "stl" });
    expect(row("Converted")).toBeUndefined();
    cleanup();
    showPreview(obj({ polygonsTriangulated: 12 }), { target: "stl" });
    expect(row("Converted")).toBe("Polygons become triangles");
  });

  it("lists no feature the file does not have, and no keeps after a conversion", () => {
    showPreview(obj({ hasNormals: false, groups: 0, materials: 0 }), { target: "stl" });
    expect(factPairs()).toHaveLength(4);
    cleanup();
    showPreview(obj(), { target: "stl", readBack: "file" });
    expect(factPairs()).toHaveLength(4);
  });
});
