#!/usr/bin/env node
import { spawn, spawnSync } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

export const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..");
export const DOCKER_DIR = path.join(ROOT, "scripts", "linux", "docker");
export const BUILD_IMAGE = "iqleb-deb-build";
const BUILD_CONTAINER = "iqleb-deb-build";
export const VOLUMES = {
  target: "iqleb-deb-target",
  registry: "iqleb-deb-cargo-registry",
  git: "iqleb-deb-cargo-git",
  pnpm: "iqleb-deb-pnpm-store",
};
export const INSTALL_IMAGES = {
  "ubuntu-24.04": "ubuntu:24.04@sha256:168a88cc61bdd95c8f871e3903d4e0a525e340c2b28a70dadd6d1503ecc7c391",
  "debian-12": "debian:12@sha256:1d04200c2ece1d4d75a2a6f8e11ebce7d86a2ae28b34bb2c9cbb3ee9f4953e75",
  "debian-13": "debian:13@sha256:db311a288aef4e4e0a3c2c1de9a948150774c7a16ac449fc117c899faff8902c",
  "ubuntu-26.04": "ubuntu:26.04@sha256:a8417def3fc37c2d8cf513fe69ef871d415a45a27847779fae461c5047710edd",
};
export const CLI_IMAGES = {
  ...INSTALL_IMAGES,
  "fedora-45": "fedora:45@sha256:a7d72ba2745b100a3351087472e5ee7b2450af7cf331e7673007e3817612839c",
};
export const CLI_TARBALL = "iqleb-cli-x64.tar.gz";
const APT = "apt-get -o Acquire::Retries=5";
const PREFETCH = `rm -f /etc/apt/apt.conf.d/docker-clean /etc/dpkg/dpkg.cfg.d/excludes && ${APT} update && ${APT} install -y --download-only`;
const CLI_CHECK = "cd \"$(mktemp -d)\" && /cli/iqleb --version && printf 'id,name\\n1,Ada\\n' > data.csv && /cli/iqleb convert data.csv --to parquet && /cli/iqleb inspect data.parquet --json | grep -q '\"rowCount\": 1'";

const USAGE = `usage: node scripts/watch-command.mjs --name build-deb -- node scripts/linux/build-deb.mjs [--out <dir> | --check <dir>]

Builds the Linux .deb in Docker from the tracked files of this checkout and
checks it: the layout, the desktop entry and the control fields in the build
container, then install, a CLI conversion read back, man iqleb and removal in
clean Ubuntu 24.04 and 26.04 and Debian 12 and 13 containers started with
--network none. --out defaults to target/linux. It is a heavy cargo job: run it
alone. --check builds nothing: it runs the install checks on the .deb in <dir>
and starts the CLI of ${CLI_TARBALL} there in the same systems and in Fedora.`;

export function parseArgs(argv) {
  const options = { out: "target/linux", check: null, help: false };
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];
    if (arg === "--help" || arg === "-h") options.help = true;
    else if (arg === "--out" || arg === "--check") {
      const value = argv[++i];
      if (!value || value.startsWith("--")) throw new Error(`${arg} needs a value`);
      options[arg.slice(2)] = value;
    } else throw new Error(`unknown argument '${arg}'`);
  }
  return options;
}

export function workspaceVersion(cargoToml) {
  const match = /^\[workspace\.package\][^[]*?^version = "([^"]+)"/m.exec(cargoToml);
  if (!match) throw new Error("no [workspace.package] version in Cargo.toml");
  return match[1];
}

export function pnpmVersion(packageJson) {
  const match = /^pnpm@(\d+\.\d+\.\d+)$/.exec(JSON.parse(packageJson).packageManager ?? "");
  if (!match) throw new Error("package.json has no packageManager pnpm@<version>");
  return match[1];
}

export const debName = (version) => `Iqleb_${version}_amd64.deb`;

export function buildRunArgs({ out, version, epoch, commit }) {
  return [
    "run", "--rm", "-i", "--name", BUILD_CONTAINER,
    "-e", `SOURCE_DATE_EPOCH=${epoch}`,
    "-e", `IQLEB_BUILD_COMMIT=${commit}`,
    "-e", "npm_config_store_dir=/pnpm-store",
    "-v", `${VOLUMES.target}:/src/target`,
    "-v", `${VOLUMES.registry}:/usr/local/cargo/registry`,
    "-v", `${VOLUMES.git}:/usr/local/cargo/git`,
    "-v", `${VOLUMES.pnpm}:/pnpm-store`,
    "-v", `${out}:/out`,
    BUILD_IMAGE,
    "sh", "-c", 'mkdir -p /src && tar -xf - -C /src && exec sh /src/scripts/linux/docker/build-in-container.sh "$0"', version,
  ];
}

export function manifestMatches(manifest, name, digest) {
  return manifest.split("\n").some((line) => {
    const [hash, file] = line.trim().split(/\s+\*?/);
    return hash === digest && file === name;
  });
}

const run = (command, args, options = {}) => spawnSync(command, args, { stdio: ["ignore", "inherit", "inherit"], ...options });

function must(command, args, what, options) {
  const result = run(command, args, options);
  if (result.status !== 0) throw new Error(`${what} failed (exit ${result.status ?? result.error?.message})`);
  return result;
}

const git = (...args) => spawnSync("git", ["-C", ROOT, ...args], { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }).stdout.trim();

export function sourceTree() {
  const stashed = git("stash", "create");
  return { tree: stashed || "HEAD", dirty: !!stashed };
}

function buildInContainer(args, tree) {
  return new Promise((resolve, reject) => {
    const archive = spawn("git", ["-C", ROOT, "archive", "--format=tar", tree], { stdio: ["ignore", "pipe", "inherit"] });
    const docker = spawn("docker", args, { stdio: ["pipe", "inherit", "inherit"] });
    archive.stdout.pipe(docker.stdin);
    archive.on("exit", (code) => code !== 0 && reject(new Error(`git archive ${tree} exited ${code}`)));
    docker.on("error", reject);
    docker.on("exit", (code) => (code === 0 ? resolve() : reject(new Error(`the container build exited ${code}`))));
  });
}

function pull(image) {
  for (let attempt = 1; attempt < 4; attempt++) {
    if (run("docker", ["pull", "-q", image]).status === 0) return;
    console.log(`build-deb: pulling ${image} failed (attempt ${attempt}/4); retrying in 15s`);
    Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 15_000);
  }
  must("docker", ["pull", "-q", image], `pulling ${image}`);
}

function checkPackages(dir, version) {
  const name = debName(version);
  for (const file of [name, CLI_TARBALL]) {
    if (!fs.existsSync(path.join(dir, file))) throw new Error(`${dir} holds no ${file}`);
  }
  for (const [label, image] of Object.entries(INSTALL_IMAGES)) installCheck(label, image, dir, name, version);
  const cli = fs.mkdtempSync(path.join(os.tmpdir(), "iqleb-cli-"));
  try {
    fs.chmodSync(cli, 0o755);
    must("tar", ["-xzf", path.join(dir, CLI_TARBALL), "-C", cli], `unpacking ${CLI_TARBALL}`);
    for (const [label, image] of Object.entries(CLI_IMAGES)) {
      pull(image);
      must("docker", ["run", "--rm", "--network", "none", "-v", `${cli}:/cli:ro`, image, "sh", "-c", CLI_CHECK], `the ${label} check of ${CLI_TARBALL}`);
      console.log(`build-deb: PASS ${CLI_TARBALL} on ${label} (--network none)`);
    }
  } finally {
    fs.rmSync(cli, { recursive: true, force: true });
  }
}

function installCheck(label, image, out, name, version) {
  const prefetchImage = `iqleb-deb-install-${label}`;
  const container = `iqleb-deb-prefetch-${label}`;
  run("docker", ["rm", "-f", container], { stdio: "ignore" });
  pull(image);
  console.log(`build-deb: ${label}: pre-fetching the package's dependencies`);
  must("docker", ["run", "--name", container, "-v", `${out}:/deb:ro`, image, "sh", "-c", `${PREFETCH} /deb/${name} man-db`], `pre-fetching for ${label}`);
  must("docker", ["commit", container, prefetchImage], `saving the ${label} pre-fetch`, { stdio: ["ignore", "ignore", "inherit"] });
  run("docker", ["rm", "-f", container], { stdio: "ignore" });
  console.log(`build-deb: ${label}: install, convert, read back, man and remove with --network none`);
  must(
    "docker",
    ["run", "--rm", "-i", "--network", "none", "-v", `${out}:/deb:ro`, prefetchImage, "sh", "-s", "--", `/deb/${name}`, version],
    `the ${label} install check`,
    { input: fs.readFileSync(path.join(DOCKER_DIR, "install-check.sh")), stdio: ["pipe", "inherit", "inherit"] },
  );
  console.log(`build-deb: PASS install check on ${label} (--network none)`);
}

async function main() {
  let options;
  try {
    options = parseArgs(process.argv.slice(2));
  } catch (error) {
    console.error(`build-deb: ${error.message}\n\n${USAGE}`);
    return 2;
  }
  if (options.help) {
    console.log(USAGE);
    return 0;
  }
  if (run("docker", ["version", "--format", "{{.Server.Version}}"], { stdio: "ignore" }).status !== 0) {
    console.error("build-deb: Docker is not reachable; start Docker Desktop (Linux containers) and run again");
    return 2;
  }
  const version = workspaceVersion(fs.readFileSync(path.join(ROOT, "Cargo.toml"), "utf8"));
  if (options.check) {
    checkPackages(path.resolve(ROOT, options.check), version);
    return 0;
  }
  const name = debName(version);
  const out = path.resolve(ROOT, options.out);
  fs.mkdirSync(out, { recursive: true });
  for (const stale of fs.readdirSync(out).filter((file) => /^Iqleb_.*_amd64\.deb$/.test(file) || file === "SHA256SUMS")) {
    fs.rmSync(path.join(out, stale));
  }

  must(
    "docker",
    ["build", "-t", BUILD_IMAGE, "-f", path.join(DOCKER_DIR, "Dockerfile.build"), "--build-arg", `PNPM_VERSION=${pnpmVersion(fs.readFileSync(path.join(ROOT, "package.json"), "utf8"))}`, DOCKER_DIR],
    "building the build image",
  );
  const { tree, dirty } = sourceTree();
  console.log(`build-deb: exporting ${dirty ? `the working tree's tracked files (${tree})` : `HEAD ${git("rev-parse", "--short=9", "HEAD")}`} with git archive`);
  run("docker", ["rm", "-f", BUILD_CONTAINER], { stdio: "ignore" });
  const epoch = git("log", "-1", "--format=%ct");
  const commit = git("rev-parse", "--short=9", "HEAD");
  await buildInContainer(buildRunArgs({ out, version, epoch, commit }), tree);

  const deb = path.join(out, name);
  if (!fs.existsSync(deb)) throw new Error(`the build left no ${deb}`);
  const digest = crypto.createHash("sha256").update(fs.readFileSync(deb)).digest("hex");
  if (!manifestMatches(fs.readFileSync(path.join(out, "SHA256SUMS"), "utf8"), name, digest)) {
    throw new Error(`SHA256SUMS does not hold ${digest} for ${name}`);
  }
  console.log(`build-deb: ${name} sha256 ${digest} matches SHA256SUMS`);
  for (const [label, image] of Object.entries(INSTALL_IMAGES)) installCheck(label, image, out, name, version);
  console.log(`build-deb: done: ${deb}`);
  return 0;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    process.exitCode = await main();
  } catch (error) {
    console.error(`build-deb: ${error.message}`);
    process.exitCode = 1;
  }
}
