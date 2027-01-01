import { writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const BULLET = "\\225";
const BODY = "The quick brown fox jumps over the lazy dog once more.";

const line = (font, size, x, y, string) =>
  `BT /${font} ${size} Tf 1 0 0 1 ${x} ${y} Tm (${string}) Tj ET\n`;
const marked = (tag, mcid, body) => `/${tag} <</MCID ${mcid}>> BDC\n${body}EMC\n`;
const body = (y, count = 1) =>
  Array.from({ length: count }, (_, index) => line("F1", 12, 72, y - 16 * index, BODY)).join("");

function structure(roots) {
  const elements = [];
  let next = 8;
  const emit = (node, parent) => {
    const id = next++;
    const slot = elements.length;
    elements.push(null);
    const kids = node.kids.map((kid) =>
      typeof kid === "number" ? String(kid) : `${emit(kid, id)} 0 R`,
    );
    elements[slot] = `<< /Type /StructElem /S /${node.role} /P ${parent} 0 R /Pg 3 0 R /K [${kids.join(" ")}] >>`;
    return id;
  };
  const kids = roots.map((root) => `${emit(root, 7)} 0 R`);
  return [`<< /Type /StructTreeRoot /K [${kids.join(" ")}] >>`, ...elements];
}

const el = (role, ...kids) => ({ role, kids });

function build(content, tree = []) {
  const objects = [
    `<< /Type /Catalog /Pages 2 0 R${tree.length ? " /StructTreeRoot 7 0 R /MarkInfo << /Marked true >>" : ""} >>`,
    "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R /F2 6 0 R >> >> /Contents 4 0 R >>",
    `<< /Length ${content.length} >>\nstream\n${content}endstream`,
    "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
    "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>",
    ...tree,
  ];
  let out = "%PDF-1.7\n";
  objects.forEach((object, index) => {
    out += `${index + 1} 0 obj\n${object}\nendobj\n`;
  });
  out += `xref\n0 1\n0000000000 65535 f \ntrailer\n<< /Size ${objects.length + 1} /Root 1 0 R >>\nstartxref\n0\n%%EOF\n`;
  return Buffer.from(out, "latin1");
}

const item = (y, x, label, labelId, text, textId) =>
  `BT /F1 12 Tf 1 0 0 1 ${x} ${y} Tm\n/Lbl <</MCID ${labelId}>> BDC (${label}) Tj EMC\n1 0 0 1 ${x + 12} ${y} Tm\n/LBody <</MCID ${textId}>> BDC (${text}) Tj EMC ET\n`;

const taggedContent =
  marked("H1", 0, line("F1", 12, 72, 700, "Overview")) +
  marked("P", 1, line("F1", 12, 72, 680, "Plain paragraph text.")) +
  marked("H2", 2, line("F1", 12, 72, 660, "Details")) +
  item(640, 72, "1.", 3, "first", 4) +
  item(620, 72, "2.", 5, "second", 6) +
  item(600, 90, "-", 7, "nested", 8) +
  marked("P", 9, line("F1", 12, 72, 570, "Closing words."));
const taggedTree = structure([
  el("H1", 0),
  el("P", 1),
  el("H2", 2),
  el(
    "L",
    el("LI", el("Lbl", 3), el("LBody", 4)),
    el("LI", el("Lbl", 5), el("LBody", 6), el("L", el("LI", el("Lbl", 7), el("LBody", 8))))
  ),
  el("P", 9),
]);

const heading = (size, y, string) => line("F1", size, 72, y, string);
const sizeContent =
  heading(28, 740, "Annual Report") +
  body(700, 3) +
  heading(22, 630, "Results") +
  body(600, 2) +
  heading(17, 560, "Regional Notes") +
  body(530, 2) +
  heading(15, 490, "Fourth Size Line") +
  body(460) +
  heading(22, 430, "This large line ends a sentence.") +
  body(400) +
  heading(17, 370, "A wrapped heading that runs onto") +
  heading(17, 350, "a second line") +
  body(320) +
  line("F2", 12, 72, 290, "Bold Same Size") +
  body(260) +
  line("F1", 14.5, 20, 230, "x".repeat(130)) +
  body(200);

const glyphContent =
  body(740) +
  line("F1", 12, 72, 724, "- alpha") +
  line("F1", 12, 72, 708, `${BULLET} beta`) +
  line("F1", 12, 90, 692, "- gamma nested") +
  line("F1", 12, 72, 676, "- delta") +
  body(644) +
  line("F1", 12, 72, 628, "1. one") +
  line("F1", 12, 72, 612, "2\\) two") +
  line("F1", 12, 72, 596, "(3) three") +
  body(580) +
  line("F1", 12, 72, 564, "- stray") +
  body(548);

const bodyOnlyContent = body(740, 6);

const brokenTree = [
  "<< /Type /StructTreeRoot /K [8 0 R] >>",
  "<< /Type /StructElem /S /H1 /P 7 0 R /Pg 3 0 R /K [8 0 R] >>",
];
const brokenContent = heading(24, 740, "Fallback Title") + body(700, 3);

const outputs = {
  "tagged.pdf": build(taggedContent, taggedTree),
  "size-headings.pdf": build(sizeContent),
  "glyph-lists.pdf": build(glyphContent),
  "body-only.pdf": build(bodyOnlyContent),
  "tagged-cyclic.pdf": build(brokenContent, brokenTree),
};
for (const [name, bytes] of Object.entries(outputs)) {
  writeFileSync(join(here, name), bytes);
}
