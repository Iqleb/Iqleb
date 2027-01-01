import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { test } from "node:test";
import {
  BUILD_IMAGE,
  CLI_IMAGES,
  CLI_TARBALL,
  DOCKER_DIR,
  INSTALL_IMAGES,
  ROOT,
  VOLUMES,
  buildRunArgs,
  debName,
  manifestMatches,
  parseArgs,
  pnpmVersion,
  workspaceVersion,
} from "./build-deb.mjs";

const read = (...parts) => fs.readFileSync(path.join(ROOT, ...parts), "utf8");
const dockerfile = (name) => fs.readFileSync(path.join(DOCKER_DIR, name), "utf8");

function aptLists(text) {
  const joined = text.replace(/\\\r?\n\s*/g, " ");
  return [...joined.matchAll(/apt-get install -y(?: --no-install-recommends)? ([^&\n]+)/g)].map((match) =>
    match[1].trim().split(/\s+/).filter((word) => !word.startsWith("-")),
  );
}

test("--out defaults to target/linux and unknown arguments are refused", () => {
  assert.deepEqual(parseArgs([]), { out: "target/linux", check: null, help: false });
  assert.equal(parseArgs(["--out", "x/y"]).out, "x/y");
  assert.equal(parseArgs(["--check", "dist/release"]).check, "dist/release");
  assert.equal(parseArgs(["--help"]).help, true);
  assert.throws(() => parseArgs(["--out"]), /--out needs a value/);
  assert.throws(() => parseArgs(["--check"]), /--check needs a value/);
  assert.throws(() => parseArgs(["--fast"]), /unknown argument '--fast'/);
});

test("the version, the pnpm version and the package name come from the repository", () => {
  const version = workspaceVersion(read("Cargo.toml"));
  assert.match(version, /^\d+\.\d+\.\d+/);
  assert.equal(debName(version), `Iqleb_${version}_amd64.deb`);
  assert.equal(JSON.parse(read("src-tauri", "tauri.conf.json")).version, version);
  assert.equal(pnpmVersion('{"packageManager":"pnpm@10.33.0"}'), "10.33.0");
  assert.throws(() => pnpmVersion('{"packageManager":"npm@10.0.0"}'), /no packageManager pnpm/);
});

test("the build image installs exactly the CI apt list, the pinned base, Node 22 and the pnpm of package.json", () => {
  const build = dockerfile("Dockerfile.build");
  const action = aptLists(read(".github", "actions", "setup-rust", "action.yml"));
  assert.equal(action.length, 2);
  assert.deepEqual(aptLists(build).slice(1), action);
  assert.match(build, new RegExp(`^FROM ${INSTALL_IMAGES["ubuntu-24.04"].replace(/[.:]/g, "\\$&")}$`, "m"));
  assert.match(build, /^ARG NODE_VERSION=22\.\d+\.\d+$/m);
  assert.match(build, /npm install -g "pnpm@\$\{PNPM_VERSION\}"/);
});

function toolchainDefault(yaml) {
  const lines = yaml.split(/\r?\n/);
  const start = lines.findIndex((line) => /^\s+toolchain:\s*$/.test(line));
  assert.ok(start >= 0, "missing toolchain input");
  const indent = lines[start].match(/^(\s+)/)[1].length;
  for (let i = start + 1; i < lines.length; i += 1) {
    const line = lines[i];
    if (line.trim() === "") continue;
    const current = line.match(/^(\s*)/)[1].length;
    if (current <= indent) break;
    const match = line.match(/^\s+default:\s*"?([^"\s]+)"?\s*$/);
    if (match) return match[1];
  }
  return null;
}

test("rust-toolchain.toml pins an exact Rust release shared by Docker and CI defaults", () => {
  const channel = /^channel = "([^"]+)"/m.exec(read("rust-toolchain.toml"))[1];
  assert.match(channel, /^\d+\.\d+\.\d+$/);
  const escaped = channel.replaceAll(".", "\\.");
  assert.match(dockerfile("Dockerfile.build"), new RegExp(`--default-toolchain ${escaped} `));
  assert.equal(toolchainDefault(read(".github", "actions", "setup-rust", "action.yml")), channel);
});

test("the e2e image shares the pinned base and the Node release of the build image", () => {
  const build = dockerfile("Dockerfile.build");
  const e2e = dockerfile("Dockerfile.e2e");
  const line = (text, prefix) => text.split("\n").find((entry) => entry.startsWith(prefix));
  for (const prefix of ["FROM ", "ARG NODE_VERSION=", "ARG NODE_SHA256="]) assert.equal(line(e2e, prefix), line(build, prefix));
});

test("the check images are digest-pinned, and the CLI is also started on Fedora", () => {
  assert.deepEqual(Object.keys(INSTALL_IMAGES), ["ubuntu-24.04", "debian-12", "debian-13", "ubuntu-26.04"]);
  assert.deepEqual(Object.keys(CLI_IMAGES), [...Object.keys(INSTALL_IMAGES), "fedora-45"]);
  for (const [label, image] of Object.entries(CLI_IMAGES)) {
    assert.match(image, /@sha256:[0-9a-f]{64}$/);
    assert.equal(image.split("@")[0], label.replace("-", ":"));
  }
});

const releaseJob = (name) => {
  const workflow = read(".github", "workflows", "release.yml").replaceAll("\r\n", "\n");
  return workflow.slice(workflow.indexOf(`\n  ${name}:\n`) + 1).split(/\n  (?=[a-z]+:\n)/)[0];
};

test("the release builds Linux on the system of the build image and links no system libbz2 or liblzma", () => {
  const linux = releaseJob("linux");
  const system = /^FROM ubuntu:([\d.]+)@/m.exec(dockerfile("Dockerfile.build"))[1];
  assert.ok(linux.includes(`\n    runs-on: ubuntu-${system}\n`));
  assert.ok(linux.includes(`cache-key: release-linux-${system}\n`));
  for (const name of ["LZMA_API_STATIC", "BZIP2_NO_PKG_CONFIG"]) {
    assert.ok(linux.includes(`\n      ${name}: "1"\n`), name);
    assert.match(dockerfile("Dockerfile.build"), new RegExp(`\\b${name}=1\\b`));
  }
});

test("the release installs and starts its own Linux packages before it uploads them", () => {
  const linux = releaseJob("linux");
  const checked = linux.indexOf("node scripts/linux/build-deb.mjs --check dist/release");
  assert.ok(checked > linux.indexOf(CLI_TARBALL));
  assert.ok(checked < linux.indexOf("Attest build provenance for"));
  assert.ok(checked < linux.indexOf("actions/upload-artifact@"));
});

test("the container builds from the archive on stdin with its own named volumes, never a host directory", () => {
  const args = buildRunArgs({ out: "C:\\out", version: "1.2.3", epoch: "1700000000", commit: "abc123def" });
  assert.deepEqual(args.slice(0, 3), ["run", "--rm", "-i"]);
  const mounts = args.flatMap((arg, i) => (args[i - 1] === "-v" ? [arg] : []));
  assert.deepEqual(mounts, [
    `${VOLUMES.target}:/src/target`,
    `${VOLUMES.registry}:/usr/local/cargo/registry`,
    `${VOLUMES.git}:/usr/local/cargo/git`,
    `${VOLUMES.pnpm}:/pnpm-store`,
    "C:\\out:/out",
  ]);
  assert.ok(args.includes("SOURCE_DATE_EPOCH=1700000000"));
  assert.ok(args.includes("IQLEB_BUILD_COMMIT=abc123def"));
  const command = args.slice(args.lastIndexOf(BUILD_IMAGE) + 1);
  assert.equal(command[0], "sh");
  assert.match(command[2], /tar -xf - -C \/src/);
  assert.match(command[2], /build-in-container\.sh/);
  assert.equal(command[3], "1.2.3");
});

test("the container script builds the deb and runs every check before copying it out", () => {
  const script = dockerfile("build-in-container.sh");
  const order = [
    "pnpm install --frozen-lockfile",
    "pnpm build",
    "pnpm tauri build --bundles deb",
    "dpkg-deb -x",
    "cargo xtask check-release-layout --layout deb",
    "desktop-file-validate",
    "node scripts/linux/deb-checks.mjs",
    "cp ",
    "cargo xtask sha256sums",
  ].map((step) => script.indexOf(step));
  assert.ok(order.every((at) => at >= 0), JSON.stringify(order));
  assert.deepEqual([...order].sort((a, b) => a - b), order);
  assert.match(script, /^set -eu$/m);
});

test("the manifest must name the package with its digest", () => {
  const digest = "a".repeat(64);
  assert.equal(manifestMatches(`${digest}  Iqleb_1_amd64.deb\n`, "Iqleb_1_amd64.deb", digest), true);
  assert.equal(manifestMatches(`${digest} *Iqleb_1_amd64.deb\n`, "Iqleb_1_amd64.deb", digest), true);
  assert.equal(manifestMatches(`${"b".repeat(64)}  Iqleb_1_amd64.deb\n`, "Iqleb_1_amd64.deb", digest), false);
  assert.equal(manifestMatches(`${digest}  other.deb\n`, "Iqleb_1_amd64.deb", digest), false);
});
