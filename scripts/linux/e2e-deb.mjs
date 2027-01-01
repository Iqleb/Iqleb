#!/usr/bin/env node
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { DOCKER_DIR, ROOT, sourceTree } from "./build-deb.mjs";

export const E2E_IMAGE = "iqleb-deb-e2e";
const E2E_CONTAINER = "iqleb-deb-e2e";
export const HARNESS_PATHS = [
  "Cargo.toml",
  "THIRD-PARTY-NOTICES.md",
  "core/fuzz/corpus/ass_read/arabic.ass",
  "core/fuzz/corpus/flac_decode/flac_ffmpeg_tags",
  "core/fuzz/corpus/image_decode/chroma_plane.jpg",
  "core/fuzz/corpus/image_decode/progressive.jpg",
  "core/tests/fixtures/archives/windows/explorer.zip",
  "core/tests/fixtures/deck-render/decks/hidden-slide.pptx",
  "core/tests/fixtures/deck-render/decks/multi-slide.pptx",
  "core/tests/fixtures/deck-render/decks/unsupported-chart.pptx",
  "core/tests/fixtures/docx/interop-libreoffice-writer.docx",
  "core/tests/fixtures/fonts/cff.otf",
  "core/tests/fixtures/fonts/cjk-pair.ttc",
  "core/tests/fixtures/hidden-sheets/hidden_first.xls",
  "core/tests/fixtures/models/cube.obj",
  "core/tests/fixtures/pdf/interop-libreoffice-writer.pdf",
  "core/tests/fixtures/producer-interop/libreoffice-24.2.xlsx",
  "core/tests/fixtures/stata/dates_118_le.dta",
  "core/tests/fixtures/stata/labelled_118_le.dta",
  "core/tests/fixtures/video/mov-hevc-aac-rotated.mov",
  "core/tests/fixtures/xls/byte_order_marks_sheets.xls",
  "scripts/e2e",
  "scripts/locales.mjs",
  "src/locales",
  "src/testing/writtenSamples.json",
];
const SCREEN = "1920x1080x24";

const USAGE = `usage: node scripts/watch-command.mjs --name e2e-deb -- node scripts/linux/e2e-deb.mjs --deb <Iqleb_<version>_amd64.deb> [--shots <dir>] [--only <scenario>]

Installs the .deb in a clean ubuntu:24.04 container with Xvfb, openbox and
WebKitWebDriver, then runs the real-app scenarios against /usr/bin/iqleb-app
with --network none:
  xvfb-run node scripts/e2e/run.mjs --exe /usr/bin/iqleb-app --cli /usr/bin/iqleb --transport webdriver
--shots writes one PNG per face into <dir>. Exits with the harness's exit code.`;

export function parseArgs(argv) {
  const options = { deb: null, shots: null, only: null, help: false };
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];
    if (arg === "--help" || arg === "-h") {
      options.help = true;
      continue;
    }
    if (!["--deb", "--shots", "--only"].includes(arg)) throw new Error(`unknown argument '${arg}'`);
    const value = argv[++i];
    if (!value || value.startsWith("--")) throw new Error(`${arg} needs a value`);
    options[arg.slice(2)] = value;
  }
  if (!options.help && !options.deb) throw new Error("--deb <path> is required; build it with node scripts/linux/build-deb.mjs");
  return options;
}

export function harnessCommand({ shots, only }) {
  const args = ["--exe", "/usr/bin/iqleb-app", "--cli", "/usr/bin/iqleb", "--transport", "webdriver"];
  if (shots) args.push("--shots", "/shots");
  if (only) args.push("--only", only);
  return `openbox >/dev/null 2>&1 & exec node scripts/e2e/run.mjs ${args.join(" ")}`;
}

export function runArgs({ shots, only }) {
  return [
    "run", "--rm", "--name", E2E_CONTAINER, "--init", "--network", "none", "--shm-size", "1g",
    ...(shots ? ["-v", `${shots}:/shots`] : []),
    E2E_IMAGE,
    "xvfb-run", "-a", "-s", `-screen 0 ${SCREEN}`, "sh", "-c", harnessCommand({ shots, only }),
  ];
}

function docker(args, what, options = {}) {
  const result = spawnSync("docker", args, { stdio: ["ignore", "inherit", "inherit"], ...options });
  if (result.status !== 0 && what) throw new Error(`${what} failed (exit ${result.status ?? result.error?.message})`);
  return result;
}

function main() {
  let options;
  try {
    options = parseArgs(process.argv.slice(2));
  } catch (error) {
    console.error(`e2e-deb: ${error.message}\n\n${USAGE}`);
    return 2;
  }
  if (options.help) {
    console.log(USAGE);
    return 0;
  }
  const deb = path.resolve(options.deb);
  if (!fs.existsSync(deb)) {
    console.error(`e2e-deb: no .deb at ${deb}`);
    return 2;
  }
  if (docker(["version", "--format", "{{.Server.Version}}"], null, { stdio: "ignore" }).status !== 0) {
    console.error("e2e-deb: Docker is not reachable; start Docker Desktop (Linux containers) and run again");
    return 2;
  }
  const shots = options.shots && path.resolve(options.shots);
  if (shots) fs.mkdirSync(shots, { recursive: true });
  const context = fs.mkdtempSync(path.join(os.tmpdir(), "iqleb-e2e-deb-"));
  try {
    fs.copyFileSync(deb, path.join(context, "iqleb.deb"));
    const { tree, dirty } = sourceTree();
    const archive = spawnSync("git", ["-C", ROOT, "archive", "--format=tar", "-o", path.join(context, "harness.tar"), tree, ...HARNESS_PATHS], {
      stdio: ["ignore", "inherit", "inherit"],
    });
    if (archive.status !== 0) throw new Error(`git archive ${tree} failed`);
    console.log(`e2e-deb: harness from ${dirty ? `the working tree's tracked files (${tree})` : "HEAD"}; app from ${path.basename(deb)}`);
    docker(["build", "-t", E2E_IMAGE, "-f", path.join(DOCKER_DIR, "Dockerfile.e2e"), context], "building the e2e image");
  } finally {
    fs.rmSync(context, { recursive: true, force: true });
  }
  docker(["rm", "-f", E2E_CONTAINER], null, { stdio: "ignore" });
  console.log("e2e-deb: running the scenarios in a container started with --network none");
  return docker(runArgs({ shots, only: options.only })).status ?? 1;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    process.exitCode = main();
  } catch (error) {
    console.error(`e2e-deb: ${error.message}`);
    process.exitCode = 1;
  }
}
