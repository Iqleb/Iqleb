import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { test } from "node:test";
import { DOCKER_DIR } from "./build-deb.mjs";
import { E2E_IMAGE, HARNESS_PATHS, harnessCommand, parseArgs, runArgs } from "./e2e-deb.mjs";

test("--deb is required and --shots and --only are passed on", () => {
  assert.throws(() => parseArgs([]), /--deb <path> is required/);
  assert.deepEqual(parseArgs(["--deb", "a.deb", "--shots", "s", "--only", "launch"]), { deb: "a.deb", shots: "s", only: "launch", help: false });
  assert.equal(parseArgs(["--help"]).help, true);
  assert.throws(() => parseArgs(["--deb"]), /--deb needs a value/);
  assert.throws(() => parseArgs(["--deb", "a", "--fast"]), /unknown argument '--fast'/);
});

test("the container runs with no network under Xvfb with a window manager", () => {
  const args = runArgs({ shots: null, only: null });
  assert.equal(args[args.indexOf("--network") + 1], "none");
  assert.ok(args.includes("--init"));
  assert.ok(!args.includes("-v"));
  const command = args.slice(args.lastIndexOf(E2E_IMAGE) + 1);
  assert.deepEqual(command.slice(0, 2), ["xvfb-run", "-a"]);
  assert.match(command.at(-1), /^openbox .*& exec node scripts\/e2e\/run\.mjs --exe \/usr\/bin\/iqleb-app --cli \/usr\/bin\/iqleb --transport webdriver$/);
});

test("--shots mounts the folder and passes it to the harness", () => {
  const args = runArgs({ shots: "C:\\shots", only: "launch" });
  assert.equal(args[args.indexOf("-v") + 1], "C:\\shots:/shots");
  assert.match(harnessCommand({ shots: "C:\\shots", only: "launch" }), /--shots \/shots --only launch$/);
});

test("the harness archive carries the scenarios, the workspace version and every repository file a scenario reads", () => {
  const dir = path.resolve(DOCKER_DIR, "../../e2e/scenarios");
  const sources = fs.readdirSync(dir).map((name) => fs.readFileSync(path.join(dir, name), "utf8"));
  const joined = sources.flatMap((source) => [...source.matchAll(/ctx\.root, ("[^)]+")\)/g)].map(([, parts]) => parts.replaceAll('"', "").split(", ").join("/")));
  const named = sources.flatMap((source) => [...source.matchAll(/"((?:core|src)\/[^"]+)"/g)].map(([, file]) => file));
  const imported = sources.flatMap((source) => [...source.matchAll(/from "\.\.\/\.\.\/([^"]+)"/g)].map(([, file]) => `scripts/${file}`));
  const read = [...joined, ...named, ...imported];
  for (const file of ["src/locales", "scripts/locales.mjs", "core/fuzz/corpus/image_decode/progressive.jpg"]) assert.ok(read.includes(file), file);
  for (const file of ["Cargo.toml", "scripts/e2e/run.mjs", ...read]) assert.ok(HARNESS_PATHS.some((kept) => `${file}/`.startsWith(`${kept}/`)), file);
});
