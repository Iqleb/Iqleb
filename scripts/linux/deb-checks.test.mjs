import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { test } from "node:test";
import { ROOT } from "./build-deb.mjs";
import { COMMENT_KEYS, controlProblems, desktopProblems, parseControl, parseDesktopEntry } from "./deb-checks.mjs";

const CONTROL = `Package: iqleb
Version: 0.1.0
Architecture: amd64
Installed-Size: 123
Depends: libwebkit2gtk-4.1-0, libgtk-3-0
Description: Iqleb
 flips a data file
`;

const template = parseDesktopEntry(fs.readFileSync(path.join(ROOT, "src-tauri", "linux", "iqleb.desktop"), "utf8"));
const rendered = () => ({ ...template, Name: "Iqleb", Exec: "iqleb-app %F", Icon: "iqleb-app", StartupWMClass: "iqleb-app" });

test("control fields are read, continuation lines included", () => {
  const fields = parseControl(CONTROL);
  assert.equal(fields.Package, "iqleb");
  assert.equal(fields.Depends, "libwebkit2gtk-4.1-0, libgtk-3-0");
  assert.equal(fields.Description, "Iqleb\nflips a data file");
});

test("a control file with the workspace version, amd64 and both libraries passes", () => {
  assert.deepEqual(controlProblems(parseControl(CONTROL), "0.1.0"), []);
});

test("a wrong version, architecture or missing library is named", () => {
  const fields = { ...parseControl(CONTROL), Version: "0.0.9", Architecture: "arm64", Depends: "libgtk-3-0 (>= 3.24)" };
  const problems = controlProblems(fields, "0.1.0");
  assert.equal(problems.length, 3, problems.join("\n"));
  assert.match(problems[0], /Version is 0\.0\.9, not the workspace version 0\.1\.0/);
  assert.match(problems[1], /Architecture is arm64/);
  assert.match(problems[2], /does not name libwebkit2gtk-4\.1-0/);
  assert.deepEqual(controlProblems({ ...fields, Version: "0.1.0", Architecture: "amd64", Depends: "libwebkit2gtk-4.1-0 (>= 2.40), libgtk-3-0 (>= 3.24)" }, "0.1.0"), []);
});

test("the committed template has the four comments, the generated MIME list and file arguments", () => {
  for (const key of COMMENT_KEYS) assert.ok(template[key], key);
  assert.ok(template.MimeType.split(";").includes("text/csv"));
  assert.equal(template.Exec, "{{exec}} %F");
});

test("the rendered desktop entry passes and each defect is named", () => {
  assert.deepEqual(desktopProblems(rendered(), template), []);
  const broken = { ...rendered(), Exec: "iqleb-app", Categories: "", MimeType: "text/csv;", Icon: "{{icon}}" };
  delete broken["Comment[fr]"];
  const problems = desktopProblems(broken, template);
  assert.ok(problems.some((problem) => problem.includes("%F")), problems.join("\n"));
  assert.ok(problems.some((problem) => problem.includes("Categories")));
  assert.ok(problems.some((problem) => problem.includes("MimeType")));
  assert.ok(problems.some((problem) => problem.includes("Comment[fr] is missing")));
  assert.ok(problems.some((problem) => problem.includes("Icon keeps an unfilled template variable")));
});

test("only the Desktop Entry group is read and comments are ignored", () => {
  const entry = parseDesktopEntry("# Name=nope\n[Desktop Entry]\nName=Iqleb\n[Desktop Action x]\nName=Other\n");
  assert.deepEqual(entry, { Name: "Iqleb" });
});
